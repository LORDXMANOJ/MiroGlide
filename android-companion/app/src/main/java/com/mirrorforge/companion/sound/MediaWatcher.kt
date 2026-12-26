package com.mirrorforge.companion.sound

import android.content.ComponentName
import android.content.Context
import android.graphics.Bitmap
import android.media.MediaMetadata
import android.media.session.MediaController
import android.media.session.MediaSession
import android.media.session.MediaSessionManager
import android.media.session.PlaybackState
import android.os.Handler
import android.os.HandlerThread
import android.os.SystemClock
import android.util.Base64
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.abs
import kotlin.math.max

/**
 * What every app on the phone is playing, and play / pause / next / seek for it.
 *
 * Uses Android's media sessions, which notification access already opens; no extra permission.
 * Titles go to the PC only and are never logged.
 */
class MediaWatcher(
    context: Context,
    private val component: ComponentName,
    private val label: (String) -> String,
    private val send: (JSONObject) -> Unit,
) {
    private class Watched(val id: Int, val controller: MediaController, val callback: MediaController.Callback)

    private val manager = context.getSystemService(MediaSessionManager::class.java)
    private val thread = HandlerThread("media-watcher").apply { start() }
    private val handler = Handler(thread.looper)
    private val watched = LinkedHashMap<MediaSession.Token, Watched>()
    /** For commands, which arrive on another thread. */
    private val controllers = ConcurrentHashMap<Int, MediaController>()
    private var nextId = 1

    private var sentContent = ""
    private var sentAnchors = emptyMap<Int, Long>()
    private val sentArt = HashMap<Int, String>()

    private val onSessions = MediaSessionManager.OnActiveSessionsChangedListener { update(it.orEmpty()) }
    private val report = Runnable { sendIfChanged() }

    fun start() = handler.post {
        runCatching {
            manager.addOnActiveSessionsChangedListener(onSessions, component, handler)
            update(manager.getActiveSessions(component))
        }
    }

    fun stop() {
        runCatching { manager.removeOnActiveSessionsChangedListener(onSessions) }
        handler.post {
            watched.values.forEach { w -> runCatching { w.controller.unregisterCallback(w.callback) } }
            watched.clear()
            controllers.clear()
            thread.quitSafely()
        }
    }

    /** A PC has just connected and knows nothing yet. */
    fun sendAll() = handler.post {
        sentContent = ""
        sentArt.clear()
        sendIfChanged()
    }

    /** Returns null, or what went wrong. */
    fun command(id: Int, action: String, position: Long): String? {
        val controls = controllers[id]?.transportControls ?: return "gone"
        return try {
            when (action) {
                "play" -> controls.play()
                "pause" -> controls.pause()
                "next" -> controls.skipToNext()
                "previous" -> controls.skipToPrevious()
                "seek" -> controls.seekTo(max(0L, position))
                else -> return "unsupported"
            }
            null
        } catch (_: Exception) {
            "failed"
        }
    }

    private fun update(active: List<MediaController>) {
        val tokens = active.map { it.sessionToken }.toSet()
        watched.entries.removeAll { (token, w) ->
            (token !in tokens).also { gone ->
                if (gone) {
                    runCatching { w.controller.unregisterCallback(w.callback) }
                    controllers.remove(w.id)
                    sentArt.remove(w.id)
                }
            }
        }
        for (controller in active) {
            if (controller.sessionToken in watched) continue
            val callback = object : MediaController.Callback() {
                override fun onPlaybackStateChanged(state: PlaybackState?) = soon()
                override fun onMetadataChanged(metadata: MediaMetadata?) = soon()
                override fun onSessionDestroyed() = soon()
            }
            val w = Watched(nextId++, controller, callback)
            watched[controller.sessionToken] = w
            controllers[w.id] = controller
            runCatching { controller.registerCallback(callback, handler) }
        }
        soon()
    }

    /** Apps change title, picture and state one after the other: wait for all of them. */
    private fun soon() {
        handler.removeCallbacks(report)
        handler.postDelayed(report, 150)
    }

    private fun sendIfChanged() {
        val now = SystemClock.elapsedRealtime()
        val sessions = JSONArray()
        val anchors = HashMap<Int, Long>()
        val positions = HashMap<Int, Long>()
        val pictures = ArrayList<JSONObject>()
        for (w in watched.values) {
            val state = w.controller.playbackState
            val data = w.controller.metadata
            val playing = state?.state == PlaybackState.STATE_PLAYING || state?.state == PlaybackState.STATE_BUFFERING
            val title = data.text(MediaMetadata.METADATA_KEY_TITLE).ifEmpty { data.text(MediaMetadata.METADATA_KEY_DISPLAY_TITLE) }
            // Many apps keep an empty session around all the time.
            if (!playing && (title.isEmpty() || state == null || state.state == PlaybackState.STATE_NONE)) continue

            val artist = data.text(MediaMetadata.METADATA_KEY_ARTIST)
                .ifEmpty { data.text(MediaMetadata.METADATA_KEY_ALBUM_ARTIST) }
                .ifEmpty { data.text(MediaMetadata.METADATA_KEY_DISPLAY_SUBTITLE) }
            val speed = if (playing) state?.playbackSpeed ?: 1f else 0f
            val position = position(state, speed, now)
            positions[w.id] = position
            anchors[w.id] = if (playing) position - (now * speed).toLong() else position
            val actions = state?.actions ?: 0L
            fun can(action: Long) = actions and action != 0L
            sessions.put(
                JSONObject()
                    .put("id", w.id)
                    .put("package", w.controller.packageName)
                    .put("app", label(w.controller.packageName))
                    .put("title", title.take(200))
                    .put("artist", artist.take(200))
                    .put("playing", playing)
                    .put("speed", speed.toDouble())
                    .put("duration", max(0L, data?.getLong(MediaMetadata.METADATA_KEY_DURATION) ?: 0L))
                    .put("canNext", can(PlaybackState.ACTION_SKIP_TO_NEXT))
                    .put("canPrevious", can(PlaybackState.ACTION_SKIP_TO_PREVIOUS))
                    .put("canSeek", can(PlaybackState.ACTION_SEEK_TO))
            )
            picture(w.id, data, "$title\u0000$artist")?.let(pictures::add)
        }

        val content = sessions.toString()
        val jumped = anchors.any { (id, at) -> abs(at - (sentAnchors[id] ?: Long.MIN_VALUE / 2)) > 1500 }
        if (content != sentContent || jumped) {
            sentContent = content
            sentAnchors = anchors
            for (i in 0 until sessions.length()) {
                sessions.getJSONObject(i).let { it.put("position", positions[it.getInt("id")] ?: 0L) }
            }
            send(JSONObject().put("type", "media").put("sessions", sessions))
        }
        pictures.forEach(send)
    }

    private fun position(state: PlaybackState?, speed: Float, now: Long): Long {
        if (state == null || state.position < 0) return 0
        val since = if (speed != 0f && state.lastPositionUpdateTime > 0) now - state.lastPositionUpdateTime else 0
        return max(0L, state.position + (since * speed).toLong())
    }

    /** The cover, small, once per song. */
    private fun picture(id: Int, data: MediaMetadata?, song: String): JSONObject? {
        val bitmap = COVERS.firstNotNullOfOrNull { key -> runCatching { data?.getBitmap(key) }.getOrNull() }
        // The picture often arrives a moment after the title.
        val key = "$song\u0000${bitmap?.width ?: 0}"
        if (sentArt.put(id, key) == key) return null
        val jpeg = bitmap?.let { runCatching { encode(it) }.getOrNull() }
        return JSONObject().put("type", "art").put("id", id).put("jpeg", jpeg ?: "")
    }

    private fun encode(source: Bitmap): String {
        val scale = COVER_PX.toFloat() / max(source.width, source.height)
        val small = if (scale >= 1f) source else Bitmap.createScaledBitmap(
            source, max(1, (source.width * scale).toInt()), max(1, (source.height * scale).toInt()), true
        )
        val out = ByteArrayOutputStream()
        small.compress(Bitmap.CompressFormat.JPEG, 82, out)
        return Base64.encodeToString(out.toByteArray(), Base64.NO_WRAP)
    }

    private fun MediaMetadata?.text(key: String): String = this?.getText(key)?.toString()?.trim().orEmpty()

    private companion object {
        const val COVER_PX = 192
        val COVERS = listOf(
            MediaMetadata.METADATA_KEY_ALBUM_ART, MediaMetadata.METADATA_KEY_ART, MediaMetadata.METADATA_KEY_DISPLAY_ICON
        )
    }
}
