package com.mirrorforge.companion.games

import android.content.Context
import android.media.AudioAttributes
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.VibrationAttributes
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager

/** The controller's vibration: a tick for each button, and the game's own rumble. Has its own thread, so it can't delay a press. */
object Buzz {
    private val handler by lazy { Handler(HandlerThread("pad-buzz").apply { start() }.looper) }
    private var motor: Vibrator? = null
    /** 0: the game doesn't rumble. */
    private var level = 0

    fun tick(context: Context) = onMotor(context) {
        // A tick would end the rumble.
        if (level > 0) return@onMotor
        val effect = if (Build.VERSION.SDK_INT >= 29) VibrationEffect.createPredefined(VibrationEffect.EFFECT_TICK) else VibrationEffect.createOneShot(12, 120)
        play(it, effect, touch = true)
    }

    /** Goes on until the next call; 0 and 0 end it. */
    fun rumble(context: Context, strong: Int, weak: Int) = onMotor(context) {
        val next = PadMath.rumble(strong, weak)
        if (next == level) return@onMotor
        level = next
        when {
            next == 0 -> it.cancel()
            it.hasAmplitudeControl() -> play(it, VibrationEffect.createWaveform(longArrayOf(1000), intArrayOf(next), 0), touch = false)
            else -> {
                // This motor is only on or off: less strength means shorter pushes.
                val on = (next * 40L / 255).coerceAtLeast(8)
                play(it, VibrationEffect.createWaveform(longArrayOf(0, on, 48 - on), 0), touch = false)
            }
        }
    }

    fun stop() {
        handler.post {
            if (level > 0) motor?.cancel()
            level = 0
        }
    }

    private fun onMotor(context: Context, action: (Vibrator) -> Unit) {
        val app = context.applicationContext
        handler.post {
            val m = motor ?: find(app)?.takeIf { it.hasVibrator() }?.also { motor = it } ?: return@post
            runCatching { action(m) }
        }
    }

    private fun find(context: Context): Vibrator? =
        if (Build.VERSION.SDK_INT >= 31) context.getSystemService(VibratorManager::class.java)?.defaultVibrator
        else context.getSystemService(Vibrator::class.java)

    private fun play(m: Vibrator, effect: VibrationEffect, touch: Boolean) {
        if (Build.VERSION.SDK_INT >= 33) {
            m.vibrate(effect, VibrationAttributes.createForUsage(if (touch) VibrationAttributes.USAGE_TOUCH else VibrationAttributes.USAGE_MEDIA))
        } else {
            val usage = if (touch) AudioAttributes.USAGE_ASSISTANCE_SONIFICATION else AudioAttributes.USAGE_GAME
            @Suppress("DEPRECATION")
            m.vibrate(effect, AudioAttributes.Builder().setUsage(usage).build())
        }
    }
}
