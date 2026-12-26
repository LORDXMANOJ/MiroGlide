package com.mirrorforge.companion.glide

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.PixelFormat
import android.hardware.display.DisplayManager
import android.net.LocalServerSocket
import android.net.LocalSocket
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.util.Log
import android.view.Display
import android.view.Gravity
import android.view.WindowManager
import java.io.BufferedReader
import java.io.InputStreamReader
import java.io.OutputStream

/**
 * Glide cursor overlay (EDIT 25).
 *
 * The PC (MirrorForge / glide-core) decides exactly where the cursor is and tells this service to
 * draw it; clicks are injected at the same exact position by scrcpy-server. Because we draw the
 * cursor ourselves, there is no Android pointer acceleration to estimate and rotation is exact.
 *
 * Transport: abstract local socket [SOCKET_NAME], reached from the PC with
 * `adb forward tcp:N localabstract:mirrorforge_glide`. Only adb (shell uid 2000) or root may
 * connect, so other apps on the phone can't drive the cursor.
 *
 * Line protocol (PC -> phone):  "M x y" move, "S" show, "H" hide, "C size argb" style, "Q" quit.
 * Phone -> PC:                  "SCREEN width height rotation densityDpi" on connect and on change.
 */
class GlideCursorService : Service() {

    companion object {
        const val SOCKET_NAME = "mirrorforge_glide"
        private const val TAG = "GlideCursor"
        private const val CHANNEL_ID = "glide_cursor"
        private const val NOTIFICATION_ID = 4825
        private const val SHELL_UID = 2000

        /** The service instance currently handling connections (null while stopped). */
        @Volatile private var instance: GlideCursorService? = null
        private var acceptThread: Thread? = null

        /**
         * One server socket per process, created once and never closed: closing a
         * LocalServerSocket doesn't release its name while accept() is blocked, so re-creating
         * it on the next service start would fail with "address in use".
         */
        @Synchronized
        private fun ensureServer() {
            if (acceptThread != null) return
            val server = try {
                LocalServerSocket(SOCKET_NAME)
            } catch (e: Exception) {
                Log.e(TAG, "cannot open socket", e)
                return
            }
            acceptThread = Thread({
                while (true) {
                    val socket = try { server.accept() } catch (e: Exception) { continue }
                    val uid = runCatching { socket.peerCredentials.uid }.getOrDefault(-1)
                    val svc = instance
                    if ((uid != SHELL_UID && uid != 0) || svc == null) {
                        Log.w(TAG, "rejected connection (uid $uid, service running: ${svc != null})")
                        runCatching { socket.close() }
                        continue
                    }
                    svc.handle(socket)
                }
            }, "glide-cursor-socket").apply { isDaemon = true; start() }
        }
    }

    private val main = Handler(Looper.getMainLooper())
    private lateinit var windowManager: WindowManager
    private lateinit var displayManager: DisplayManager
    private var cursor: GlideCursorView? = null
    private var params: WindowManager.LayoutParams? = null
    @Volatile private var client: OutputStream? = null
    @Volatile private var clientSocket: LocalSocket? = null
    @Volatile private var running = true

    private val displayListener = object : DisplayManager.DisplayListener {
        override fun onDisplayAdded(displayId: Int) {}
        override fun onDisplayRemoved(displayId: Int) {}
        override fun onDisplayChanged(displayId: Int) {
            if (displayId == Display.DEFAULT_DISPLAY) sendScreen()
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        windowManager = getSystemService(WINDOW_SERVICE) as WindowManager
        displayManager = getSystemService(DISPLAY_SERVICE) as DisplayManager
        startAsForeground()
        displayManager.registerDisplayListener(displayListener, main)
        instance = this
        ensureServer()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int = START_NOT_STICKY

    override fun onDestroy() {
        running = false
        if (instance === this) instance = null
        runCatching { clientSocket?.close() } // ends handle() for the current PC connection
        displayManager.unregisterDisplayListener(displayListener)
        removeCursor()
        super.onDestroy()
    }

    // ---------------------------------------------------------------- foreground + notification

    private fun startAsForeground() {
        val nm = getSystemService(NOTIFICATION_SERVICE) as NotificationManager
        nm.createNotificationChannel(
            NotificationChannel(CHANNEL_ID, "Glide", NotificationManager.IMPORTANCE_LOW)
        )
        val notification = Notification.Builder(this, CHANNEL_ID)
            .setSmallIcon(android.R.drawable.ic_menu_mylocation)
            .setContentTitle("MirrorForge Glide is active")
            .setContentText("Your PC mouse and keyboard can control this phone.")
            .setOngoing(true)
            .build()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        } else {
            startForeground(NOTIFICATION_ID, notification)
        }
    }

    // ---------------------------------------------------------------- socket

    private fun handle(socket: LocalSocket) {
        clientSocket = socket
        client = socket.outputStream
        sendScreen()
        try {
            BufferedReader(InputStreamReader(socket.inputStream)).use { reader ->
                while (running) {
                    val line = reader.readLine() ?: break
                    onCommand(line.trim())
                }
            }
        } catch (_: Exception) {
        } finally {
            client = null
            clientSocket = null
            runCatching { socket.close() }
            // PC went away: never leave a stale cursor on screen.
            main.post { cursor?.visible = false; removeCursor() }
        }
    }

    private fun onCommand(line: String) {
        val parts = line.split(' ')
        when (parts.firstOrNull()) {
            "M" -> if (parts.size >= 3) {
                val x = parts[1].toIntOrNull() ?: return
                val y = parts[2].toIntOrNull() ?: return
                main.post { moveTo(x, y) }
            }
            "S" -> main.post { ensureCursor(); cursor?.visible = true }
            "H" -> main.post { cursor?.visible = false }
            "C" -> if (parts.size >= 3) {
                val size = parts[1].toIntOrNull() ?: return
                val color = parts[2].toLongOrNull(16)?.toInt() ?: return
                main.post { ensureCursor(); cursor?.setStyle(size, color); relayout() }
            }
            "Q" -> main.post { stopSelf() }
        }
    }

    private fun sendScreen() {
        val out = client ?: return
        val display = displayManager.getDisplay(Display.DEFAULT_DISPLAY)
        val (w, h) = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val b = windowManager.currentWindowMetrics.bounds
            b.width() to b.height()
        } else {
            val p = android.graphics.Point()
            @Suppress("DEPRECATION")
            display?.getRealSize(p)
            p.x to p.y
        }
        val rotation = display?.rotation ?: 0
        val dpi = resources.displayMetrics.densityDpi
        val overlay = if (android.provider.Settings.canDrawOverlays(this)) 1 else 0
        val line = "SCREEN $w $h $rotation $dpi\nOVERLAY $overlay\n"
        Thread {
            runCatching { synchronized(out) { out.write(line.toByteArray()); out.flush() } }
        }.start()
    }

    // ---------------------------------------------------------------- overlay window

    private fun ensureCursor() {
        if (cursor != null) return
        val view = GlideCursorView(this)
        val lp = WindowManager.LayoutParams(
            view.windowSize, view.windowSize,
            WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
                WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE or
                WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN or
                WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS,
            PixelFormat.TRANSLUCENT
        ).apply {
            gravity = Gravity.TOP or Gravity.START
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
            } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
            title = "MirrorForge Glide cursor"
        }
        try {
            windowManager.addView(view, lp)
            cursor = view
            params = lp
        } catch (e: Exception) {
            // Most likely the "display over other apps" permission is missing.
            Log.e(TAG, "cannot add cursor overlay", e)
        }
    }

    private fun moveTo(x: Int, y: Int) {
        ensureCursor()
        val lp = params ?: return
        // The window starts 1 px right/below the hotspot, so the click point itself is never
        // covered by our overlay (Android 12+ blocks touches passing through other apps' overlays).
        lp.x = x + 1
        lp.y = y + 1
        cursor?.visible = true
        runCatching { windowManager.updateViewLayout(cursor, lp) }
    }

    private fun relayout() {
        val view = cursor ?: return
        val lp = params ?: return
        lp.width = view.windowSize
        lp.height = view.windowSize
        runCatching { windowManager.updateViewLayout(view, lp) }
    }

    private fun removeCursor() {
        cursor?.let { runCatching { windowManager.removeView(it) } }
        cursor = null
        params = null
    }
}
