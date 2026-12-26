package com.mirrorforge.companion.util

import android.os.Build

object DeviceIdentifier {
    val deviceId: String by lazy {
        "${Build.MANUFACTURER}_${Build.MODEL}".replace("[^a-zA-Z0-9_]".toRegex(), "_")
    }

    val deviceName: String by lazy {
        "${Build.MANUFACTURER} ${Build.MODEL}"
    }
}
