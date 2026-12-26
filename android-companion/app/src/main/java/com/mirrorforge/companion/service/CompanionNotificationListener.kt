package com.mirrorforge.companion.service

import android.app.ActivityOptions
import android.app.KeyguardManager
import android.app.Notification
import android.app.NotificationManager
import android.app.RemoteInput
import android.content.ComponentName
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.graphics.Bitmap
import android.os.Build
import android.os.Bundle
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import android.util.Base64
import androidx.core.app.NotificationCompat
import androidx.core.graphics.drawable.toBitmap
import com.mirrorforge.companion.desk.Widgets
import com.mirrorforge.companion.games.Games
import com.mirrorforge.companion.notify.Calls
import com.mirrorforge.companion.notify.NotificationBridge
import com.mirrorforge.companion.sound.MediaWatcher
import com.mirrorforge.companion.sound.VolumeWatcher
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.util.concurrent.ConcurrentHashMap

/**
 * Reads the phone's notifications, calls, music and volumes for MiroGlide and carries out what
 * the PC asks for. [NotificationBridge] owns the connection.
 */
class CompanionNotificationListener : NotificationListenerService() {

    /** Last content sent per notification key: apps re-post without changing anything. */
    private val sent = HashMap<String, String>()
    /** The same for calls, which can't be dismissed and are shown differently. */
    private val sentCalls = HashMap<String, String>()
    private val labels = ConcurrentHashMap<String, String>()
    private var media: MediaWatcher? = null
    private var volume: VolumeWatcher? = null
    val widgets by lazy { Widgets(this, NotificationBridge::send) }
    val games by lazy { Games(this, NotificationBridge::send) }

    override fun onListenerConnected() {
        stopSound()
        val me = ComponentName(this, CompanionNotificationListener::class.java)
        media = MediaWatcher(this, me, ::label, NotificationBridge::send).also { it.start() }
        volume = VolumeWatcher(this, NotificationBridge::send).also { it.start() }
        NotificationBridge.attach(this)
    }

    override fun onListenerDisconnected() {
        stopSound()
        games.lost()
        NotificationBridge.detach(this)
    }

    override fun onDestroy() {
        stopSound()
        widgets.close()
        games.close()
        NotificationBridge.detach(this)
        super.onDestroy()
    }

    private fun stopSound() {
        media?.stop()
        volume?.stop()
        media = null
        volume = null
    }

    override fun onNotificationPosted(sbn: StatusBarNotification?) {
        sbn ?: return
        if (Calls.isCall(sbn)) {
            forget(sbn.key)
            sendCall(sbn)
            return
        }
        endCall(sbn.key)
        val message = describe(sbn)
        if (message == null) {
            // It may have been a normal notification before (e.g. it became ongoing).
            forget(sbn.key)
            return
        }
        val content = contentOf(message)
        val before = synchronized(sent) { sent.put(sbn.key, content) }
        if (before == content) return
        val quietUpdate = before != null && sbn.notification.flags and Notification.FLAG_ONLY_ALERT_ONCE != 0
        sendIcon(sbn.packageName)
        NotificationBridge.send(message.put("alert", !quietUpdate && !isOwnMessage(sbn.notification)))
    }

    override fun onNotificationRemoved(sbn: StatusBarNotification?) {
        sbn ?: return
        forget(sbn.key)
        endCall(sbn.key)
    }

    private fun sendCall(sbn: StatusBarNotification) {
        val n = sbn.notification
        fun read(key: String) = n.extras.getCharSequence(key)?.toString()?.trim().orEmpty()
        val system = runCatching {
            packageManager.getApplicationInfo(sbn.packageName, 0).flags and ApplicationInfo.FLAG_SYSTEM != 0
        }.getOrDefault(false)
        val message = JSONObject()
            .put("type", "call")
            .put("key", sbn.key)
            .put("package", sbn.packageName)
            .put("app", label(sbn.packageName))
            .put("name", read(Notification.EXTRA_TITLE).take(200))
            .put("text", read(Notification.EXTRA_TEXT).take(200))
            .put("ringing", Calls.isRinging(n))
            .put("system", system)
        val content = message.toString()
        if (synchronized(sentCalls) { sentCalls.put(sbn.key, content) } == content) return
        sendIcon(sbn.packageName)
        NotificationBridge.send(message)
    }

    private fun endCall(key: String) {
        val known = synchronized(sentCalls) { sentCalls.remove(key) != null }
        if (known) NotificationBridge.send(JSONObject().put("type", "callEnded").put("key", key))
    }

    private fun forget(key: String) {
        val known = synchronized(sent) { sent.remove(key) != null }
        if (known) NotificationBridge.send(JSONObject().put("type", "removed").put("key", key))
    }

    /** Everything showing right now, closed by "synced" so the PC can drop what is gone. */
    fun sendAll() {
        val active = runCatching { activeNotifications }.getOrNull() ?: return
        synchronized(sent) { sent.clear() }
        synchronized(sentCalls) { sentCalls.clear() }
        for (sbn in active.sortedBy { it.postTime }) {
            if (Calls.isCall(sbn)) {
                sendCall(sbn)
                continue
            }
            val message = describe(sbn) ?: continue
            synchronized(sent) { sent[sbn.key] = contentOf(message) }
            sendIcon(sbn.packageName)
            NotificationBridge.send(message.put("alert", false))
        }
        NotificationBridge.send(JSONObject().put("type", "synced"))
        media?.sendAll()
        volume?.sendAll()
    }

    private fun find(key: String): StatusBarNotification? =
        runCatching { getActiveNotifications(arrayOf(key)) }.getOrNull()?.firstOrNull()

    /** Answers, declines or ends a call. Returns null, or what went wrong. */
    fun call(key: String, action: String): String? {
        val sbn = find(key) ?: return "gone"
        return Calls.act(this, sbn.notification, action)
    }

    fun media(session: Int, action: String, position: Long): String? =
        media?.command(session, action, position) ?: if (media == null) "off" else null

    /** Opens what the notification points to (e.g. the chat) on that display. */
    fun open(key: String, display: Int): String? {
        if (display < 0) return "unsupported"
        val intent = find(key)?.let { it.notification.contentIntent ?: return "unsupported" } ?: return "gone"
        return try {
            intent.send(this, 0, null, null, null, null, Calls.launchOptions().setLaunchDisplayId(display).toBundle())
            null
        } catch (_: Exception) {
            "failed"
        }
    }

    fun dismiss(key: String) {
        if (key.isNotEmpty()) runCatching { cancelNotification(key) }
    }

    /** Answers through the notification's own reply action. Returns null, or what went wrong. */
    fun reply(key: String, text: String): String? {
        if (text.isBlank()) return "empty"
        val sbn = find(key) ?: return "gone"
        val (action, input) = replyAction(sbn.notification) ?: return "unsupported"
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && action.isAuthenticationRequired &&
            getSystemService(KeyguardManager::class.java).isDeviceLocked
        ) return "locked"

        val intent = Intent().addFlags(Intent.FLAG_RECEIVER_FOREGROUND)
        RemoteInput.addResultsToIntent(
            action.remoteInputs, intent, Bundle().apply { putCharSequence(input.resultKey, text) }
        )
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            RemoteInput.setResultsSource(intent, RemoteInput.SOURCE_FREE_FORM_INPUT)
        }
        return try {
            val options = ActivityOptions.makeBasic().toBundle()
            action.actionIntent.send(this, 0, intent, null, null, null, options)
            null
        } catch (_: Exception) {
            "failed"
        }
    }

    private fun replyAction(n: Notification): Pair<Notification.Action, RemoteInput>? {
        val usable = n.actions.orEmpty().mapNotNull { action ->
            if (action.actionIntent == null) return@mapNotNull null
            action.remoteInputs?.firstOrNull { it.allowFreeFormInput }?.let { action to it }
        }
        return usable.firstOrNull { (action, _) ->
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.P &&
                action.semanticAction == Notification.Action.SEMANTIC_ACTION_REPLY
        } ?: usable.firstOrNull()
    }

    /** The message for one notification, or null when the PC shouldn't show it. */
    private fun describe(sbn: StatusBarNotification): JSONObject? {
        val n = sbn.notification
        if (sbn.packageName == packageName || sbn.isOngoing) return null
        if (n.flags and (Notification.FLAG_GROUP_SUMMARY or Notification.FLAG_FOREGROUND_SERVICE) != 0) return null

        val e = n.extras
        fun read(key: String) = e.getCharSequence(key)?.toString()?.trim().orEmpty()
        val title = read(Notification.EXTRA_TITLE).ifEmpty { read(Notification.EXTRA_TITLE_BIG) }
        val text = read(Notification.EXTRA_TEXT)
            .ifEmpty { read(Notification.EXTRA_BIG_TEXT) }
            .ifEmpty { e.getCharSequenceArray(Notification.EXTRA_TEXT_LINES)?.lastOrNull()?.toString().orEmpty() }
        if (title.isEmpty() && text.isEmpty()) return null

        return JSONObject()
            .put("type", "posted")
            .put("key", sbn.key)
            .put("package", sbn.packageName)
            .put("app", label(sbn.packageName))
            .put("title", title.take(200))
            .put("text", text.take(2000))
            .put("time", sbn.postTime)
            .put("canReply", replyAction(n) != null)
            .put("stamp", lastMessage(n)?.timestamp ?: 0L)
            .put("quiet", isQuiet(sbn.key))
    }

    /** "stamp" tells two chat messages with the same words apart. */
    private fun contentOf(m: JSONObject) =
        "${m.optString("title")}\u0000${m.optString("text")}\u0000${m.optBoolean("canReply")}\u0000${m.optLong("stamp")}"

    /** The app or the user made this notification silent on the phone. */
    private fun isQuiet(key: String): Boolean {
        val ranking = Ranking()
        val known = runCatching { currentRanking.getRanking(key, ranking) }.getOrDefault(false)
        return known && ranking.importance < NotificationManager.IMPORTANCE_DEFAULT
    }

    /** Chat apps update the notification with what you just answered; that is no news. */
    private fun isOwnMessage(n: Notification): Boolean = lastMessage(n)?.let { it.person == null } == true

    private fun lastMessage(n: Notification): NotificationCompat.MessagingStyle.Message? = runCatching {
        NotificationCompat.MessagingStyle.extractMessagingStyleFromNotification(n)?.messages?.lastOrNull()
    }.getOrNull()

    private fun label(pkg: String): String = labels.getOrPut(pkg) {
        runCatching {
            packageManager.getApplicationLabel(packageManager.getApplicationInfo(pkg, 0)).toString()
        }.getOrDefault(pkg)
    }

    private fun sendIcon(pkg: String) {
        if (!NotificationBridge.needsIcon(pkg)) return
        val png = runCatching {
            val out = ByteArrayOutputStream()
            packageManager.getApplicationIcon(pkg).toBitmap(ICON_PX, ICON_PX).compress(Bitmap.CompressFormat.PNG, 100, out)
            Base64.encodeToString(out.toByteArray(), Base64.NO_WRAP)
        }.getOrNull() ?: return
        NotificationBridge.send(
            JSONObject().put("type", "icon").put("package", pkg).put("app", label(pkg)).put("stamp", updatedAt(pkg)).put("png", png)
        )
    }

    private fun updatedAt(pkg: String): Long =
        runCatching { packageManager.getPackageInfo(pkg, 0).lastUpdateTime }.getOrDefault(0L)

    /** Icons of all apps a person can open, except those the PC already [have]: package -> stamp. */
    fun sendIcons(have: JSONObject) {
        Thread({
            // INFO: a few apps can be opened although they have no icon on the home screen.
            val packages = listOf(Intent.CATEGORY_LAUNCHER, Intent.CATEGORY_INFO).flatMap { category ->
                val open = Intent(Intent.ACTION_MAIN).addCategory(category)
                runCatching { packageManager.queryIntentActivities(open, 0) }.getOrNull().orEmpty()
            }.map { it.activityInfo.packageName }.distinct()
            for (pkg in packages) {
                if (have.optLong(pkg, -1L) == updatedAt(pkg)) continue
                sendIcon(pkg)
                Thread.sleep(4) // notifications go first
            }
            NotificationBridge.send(JSONObject().put("type", "iconsDone"))
        }, "icons").apply { isDaemon = true; priority = Thread.MIN_PRIORITY; start() }
    }

    private companion object {
        const val ICON_PX = 144
    }
}
