package com.mirrorforge.companion.desk

import android.annotation.SuppressLint
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.os.Bundle
import android.os.IBinder
import android.os.ParcelFileDescriptor
import kotlin.system.exitProcess

/**
 * Prints the home screen's wallpaper as a JPEG. Apps may not read it, adb may, so MiroGlide
 * starts this over adb when the user copies the home screen:
 *
 *   CLASSPATH=<this apk> app_process / com.mirrorforge.companion.desk.WallpaperReader
 */
@SuppressLint("PrivateApi", "DiscouragedPrivateApi", "BlockedPrivateApi", "SoonBlockedPrivateApi")
object WallpaperReader {
    private const val HOME_SCREEN = 1
    private const val LONGEST = 3840

    @JvmStatic
    fun main(args: Array<String>) {
        try {
            val picture = read() ?: error("none") // a moving wallpaper, or the one the phone came with
            picture.compress(Bitmap.CompressFormat.JPEG, 92, System.out)
            System.out.flush()
            exitProcess(0)
        } catch (e: Throwable) {
            val cause = generateSequence(e) { it.cause }.last()
            System.err.println("${cause.javaClass.simpleName}: ${cause.message}")
            exitProcess(1)
        }
    }

    private fun read(): Bitmap? {
        val binder = Class.forName("android.os.ServiceManager").getMethod("getService", String::class.java).invoke(null, "wallpaper")
        val manager = Class.forName("android.app.IWallpaperManager\$Stub").getMethod("asInterface", IBinder::class.java).invoke(null, binder)!!
        // Its parameters differ between Android versions: caller, (feature), callback, which, out, user, (cropped).
        val method = manager.javaClass.methods
            .filter { it.name.startsWith("getWallpaper") && it.returnType == ParcelFileDescriptor::class.java }
            .maxByOrNull { it.parameterCount } ?: return null
        var strings = 0
        var numbers = 0
        val values = method.parameterTypes.map { type ->
            when (type) {
                String::class.java -> if (strings++ == 0) "com.android.shell" else null
                Int::class.javaPrimitiveType -> if (numbers++ == 0) HOME_SCREEN else 0
                Boolean::class.javaPrimitiveType -> false // the whole picture, not the part on the phone
                Bundle::class.java -> Bundle()
                else -> null
            }
        }
        val file = method.invoke(manager, *values.toTypedArray()) as ParcelFileDescriptor? ?: return null
        val bytes = ParcelFileDescriptor.AutoCloseInputStream(file).use { it.readBytes() }
        val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, size)
        val options = BitmapFactory.Options().apply {
            inSampleSize = 1
            while (maxOf(size.outWidth, size.outHeight) / inSampleSize > LONGEST) inSampleSize *= 2
        }
        return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
    }
}
