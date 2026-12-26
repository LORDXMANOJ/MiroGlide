package com.mirrorforge.companion.service

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.Handler
import android.os.Looper

class ClipboardSyncManager private constructor(private val context: Context) {

    companion object {
        @Volatile
        private var instance: ClipboardSyncManager? = null

        fun getInstance(context: Context): ClipboardSyncManager {
            return instance ?: synchronized(this) {
                instance ?: ClipboardSyncManager(context.applicationContext).also { instance = it }
            }
        }
    }

    private val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
    private val mainHandler = Handler(Looper.getMainLooper())
    private var lastSyncedText: String = ""
    private var isEnabled: Boolean = true

    fun setEnabled(enabled: Boolean) {
        isEnabled = enabled
    }

    fun startListening(onClipboardChanged: (String) -> Unit) {
        clipboard.addPrimaryClipChangedListener {
            if (!isEnabled) return@addPrimaryClipChangedListener
            val clip = clipboard.primaryClip
            if (clip != null && clip.itemCount > 0) {
                val text = clip.getItemAt(0).text?.toString() ?: ""
                if (text.isNotBlank() && text != lastSyncedText) {
                    lastSyncedText = text
                    onClipboardChanged(text)
                }
            }
        }
    }

    fun copyToLocalClipboard(text: String) {
        if (!isEnabled || text == lastSyncedText) return
        lastSyncedText = text
        mainHandler.post {
            try {
                val clip = ClipData.newPlainText("MirrorForge", text)
                clipboard.setPrimaryClip(clip)
            } catch (_: Exception) {}
        }
    }
}
