package com.mirrorforge.companion.sound

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioManager
import android.os.Build
import androidx.core.content.ContextCompat
import org.json.JSONArray
import org.json.JSONObject

/**
 * Tells the PC how loud each kind of sound is. The PC changes the levels itself through adb:
 * newer Android versions ignore volume changes from apps in the background.
 */
class VolumeWatcher(private val context: Context, private val send: (JSONObject) -> Unit) {

    private val audio = context.getSystemService(AudioManager::class.java)
    private var sent = ""

    private val receiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) = sendIfChanged()
    }

    fun start() {
        val filter = IntentFilter().apply {
            addAction("android.media.VOLUME_CHANGED_ACTION")
            addAction("android.media.STREAM_MUTE_CHANGED_ACTION")
            addAction(AudioManager.RINGER_MODE_CHANGED_ACTION)
        }
        // Only the system may send these.
        ContextCompat.registerReceiver(context, receiver, filter, ContextCompat.RECEIVER_NOT_EXPORTED)
    }

    fun stop() {
        runCatching { context.unregisterReceiver(receiver) }
    }

    /** A PC has just connected and knows nothing yet. */
    fun sendAll() {
        synchronized(this) { sent = "" }
        sendIfChanged()
    }

    @Synchronized
    private fun sendIfChanged() {
        val streams = JSONArray()
        for ((id, stream) in STREAMS) {
            runCatching {
                streams.put(
                    JSONObject()
                        .put("id", id)
                        .put("level", audio.getStreamVolume(stream))
                        .put("min", if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) audio.getStreamMinVolume(stream) else 0)
                        .put("max", audio.getStreamMaxVolume(stream))
                )
            }
        }
        val ringer = when (audio.ringerMode) {
            AudioManager.RINGER_MODE_SILENT -> "silent"
            AudioManager.RINGER_MODE_VIBRATE -> "vibrate"
            else -> "normal"
        }
        val message = JSONObject().put("type", "volume").put("ringer", ringer).put("streams", streams)
        val content = message.toString()
        if (content == sent) return
        sent = content
        send(message)
    }

    private companion object {
        val STREAMS = listOf(
            "media" to AudioManager.STREAM_MUSIC,
            "ring" to AudioManager.STREAM_RING,
            "notification" to AudioManager.STREAM_NOTIFICATION,
            "alarm" to AudioManager.STREAM_ALARM,
            "call" to AudioManager.STREAM_VOICE_CALL,
            "system" to AudioManager.STREAM_SYSTEM,
        )
    }
}
