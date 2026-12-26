package com.mirrorforge.companion.service

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Intent
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import com.mirrorforge.companion.R
import com.mirrorforge.companion.network.CompanionSocketClient
import com.mirrorforge.companion.network.models.ConnectionState
import com.mirrorforge.companion.telemetry.TelemetryCollector
import kotlinx.coroutines.*

class CompanionForegroundService : Service() {

    private val serviceScope = CoroutineScope(Dispatchers.IO + SupervisorJob())
    private lateinit var telemetryCollector: TelemetryCollector
    private val socketClient = CompanionSocketClient.getInstance()

    companion object {
        const val CHANNEL_ID = "mirrorforge_companion_channel"
        const val NOTIFICATION_ID = 1001
        const val ACTION_START = "com.mirrorforge.companion.START"
        const val ACTION_STOP = "com.mirrorforge.companion.STOP"
        const val EXTRA_HOST = "host"
        const val EXTRA_PORT = "port"
        const val EXTRA_PIN = "pin"

        var isRunning = false
            private set
    }

    override fun onCreate() {
        super.onCreate()
        telemetryCollector = TelemetryCollector(this)
        createNotificationChannel()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
            isRunning = false
            return START_NOT_STICKY
        }

        val host = intent?.getStringExtra(EXTRA_HOST) ?: "127.0.0.1"
        val port = intent?.getIntExtra(EXTRA_PORT, 48842) ?: 48842

        val notification = buildNotification("MirrorForge Companion: Active on $host:$port")
        startForeground(NOTIFICATION_ID, notification)
        isRunning = true

        // Observe socket client connection state to update notification
        serviceScope.launch {
            socketClient.connectionState.collect { state ->
                val statusText = when (state) {
                    ConnectionState.CONNECTED -> "MirrorForge Linked: Active"
                    ConnectionState.CONNECTING -> "Connecting to desktop..."
                    ConnectionState.ERROR -> "Connection error"
                    ConnectionState.DISCONNECTED -> "Idle"
                }
                val manager = getSystemService(NotificationManager::class.java)
                manager?.notify(NOTIFICATION_ID, buildNotification(statusText))
            }
        }

        return START_STICKY
    }

    private fun createNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                CHANNEL_ID,
                getString(R.string.channel_name),
                NotificationManager.IMPORTANCE_LOW
            ).apply {
                description = getString(R.string.channel_description)
            }
            val manager = getSystemService(NotificationManager::class.java)
            manager?.createNotificationChannel(channel)
        }
    }

    private fun buildNotification(status: String): Notification {
        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setContentTitle("MirrorForge Companion")
            .setContentText(status)
            .setSmallIcon(android.R.drawable.stat_notify_sync)
            .setOngoing(true)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .build()
    }

    override fun onDestroy() {
        isRunning = false
        serviceScope.cancel()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null
}
