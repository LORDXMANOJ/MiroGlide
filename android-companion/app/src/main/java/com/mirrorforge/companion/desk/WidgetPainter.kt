package com.mirrorforge.companion.desk

import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.util.Base64
import android.view.View
import java.io.ByteArrayOutputStream

/**
 * Turns one widget into pictures. Packing happens on a thread of its own, and only what looks
 * different from the last picture is sent.
 *
 * Drawn without the graphics chip: views in a window that is never shown give it nothing to draw
 * (tried on Android 17, the pictures were empty).
 */
class WidgetPainter(private val width: Int, private val height: Int, private val send: (String) -> Unit) {
    @Volatile private var sent = 0
    @Volatile private var closed = false

    /** The next picture goes out even if it looks the same. */
    fun forget() {
        sent = 0
    }

    /** On the main thread. */
    fun paint(view: View) {
        val picture = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        view.draw(Canvas(picture))
        worker.post { pack(picture) }
    }

    fun close() {
        closed = true
    }

    private fun pack(picture: Bitmap) {
        try {
            if (closed) return
            val pixels = java.nio.ByteBuffer.allocate(picture.byteCount)
            picture.copyPixelsToBuffer(pixels)
            val look = pixels.array().contentHashCode()
            if (look == sent) return
            val bytes = ByteArrayOutputStream()
            @Suppress("DEPRECATION")
            val format = if (Build.VERSION.SDK_INT >= 30) Bitmap.CompressFormat.WEBP_LOSSY else Bitmap.CompressFormat.WEBP
            picture.compress(format, 90, bytes)
            sent = look
            send(Base64.encodeToString(bytes.toByteArray(), Base64.NO_WRAP))
        } finally {
            picture.recycle()
        }
    }

    private companion object {
        val worker by lazy { Handler(HandlerThread("widget-pictures").apply { start() }.looper) }
    }
}
