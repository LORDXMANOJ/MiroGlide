package com.mirrorforge.companion.notify

import android.app.ActivityOptions
import android.app.Notification
import android.app.PendingIntent
import android.content.Context
import android.os.Build
import android.service.notification.StatusBarNotification

/** Phone and app calls, read from the notification that every calling app shows. */
object Calls {
    // Notification.EXTRA_* since Android 12; apps built with AndroidX set them earlier too.
    private const val CALL_TYPE = "android.callType"
    private const val ANSWER = "android.answerIntent"
    private const val DECLINE = "android.declineIntent"
    private const val HANG_UP = "android.hangUpIntent"
    private const val TYPE_INCOMING = 1

    fun isCall(sbn: StatusBarNotification): Boolean {
        val n = sbn.notification
        if (n.flags and Notification.FLAG_GROUP_SUMMARY != 0) return false
        // A missed call also has this category, but it can be swiped away.
        return n.extras.getInt(CALL_TYPE, 0) != 0 || (n.category == Notification.CATEGORY_CALL && sbn.isOngoing)
    }

    fun isRinging(n: Notification): Boolean = when (n.extras.getInt(CALL_TYPE, 0)) {
        TYPE_INCOMING -> true
        0 -> n.fullScreenIntent != null
        else -> false
    }

    /** "answer", "decline" or "hangUp". Returns null, or what went wrong. */
    fun act(context: Context, n: Notification, action: String): String? {
        val intent = when (action) {
            "answer" -> intent(n, ANSWER)
            "decline" -> intent(n, DECLINE)
            "hangUp" -> intent(n, HANG_UP)
            else -> return "unsupported"
        } ?: return "noButton"
        return try {
            intent.send(context, 0, null, null, null, null, launchOptions().toBundle())
            null
        } catch (_: Exception) {
            "failed"
        }
    }

    /** Lets the other app open its own screen, although this app is in the background. */
    fun launchOptions(): ActivityOptions = ActivityOptions.makeBasic().apply {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            setPendingIntentBackgroundActivityStartMode(ActivityOptions.MODE_BACKGROUND_ACTIVITY_START_ALLOWED)
        }
    }

    @Suppress("DEPRECATION")
    private fun intent(n: Notification, key: String): PendingIntent? =
        runCatching { n.extras.getParcelable<PendingIntent>(key) }.getOrNull()
}
