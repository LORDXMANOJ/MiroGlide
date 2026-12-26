package com.mirrorforge.companion.notify

import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.service.notification.NotificationListenerService
import com.mirrorforge.companion.service.CompanionNotificationListener

/**
 * MiroGlide sends this over adb before it connects: it wakes the app and delivers the
 * one-time token (see [NotificationBridge]). The manifest restricts the sender to holders of
 * DUMP, which adb has and normal apps don't.
 */
class BridgeReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val token = intent.getStringExtra("token") ?: return
        if (token.length !in 16..128) return
        NotificationBridge.setToken(token)
        // Android sometimes leaves the listener unbound after an app update.
        runCatching {
            NotificationListenerService.requestRebind(
                ComponentName(context, CompanionNotificationListener::class.java)
            )
        }
    }
}
