package com.mirrorforge.companion.games

import android.annotation.SuppressLint
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.graphics.PixelFormat
import android.graphics.drawable.GradientDrawable
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.app.NotificationCompat
import com.mirrorforge.companion.R
import kotlin.math.roundToInt

/**
 * "Play with phone controller": a notification that comes up over whatever is on the screen.
 * One tap opens the controller. If the phone doesn't let this app show notifications, a small
 * card over the other apps does the same (Glide's cursor already needs that permission).
 */
internal class OfferAlert(private val context: Context) {
    private val main = Handler(Looper.getMainLooper())
    private val notifications = context.getSystemService(NotificationManager::class.java)
    private var card: View? = null
    private val tooLate = Runnable { hideCard() }

    /** [quiet]: only in the list, doesn't come up. */
    fun show(offer: Offer, quiet: Boolean) {
        if (notifications.areNotificationsEnabled()) notify(offer, quiet)
        else if (!quiet && Settings.canDrawOverlays(context)) main.post { showCard(offer) }
    }

    fun hide() {
        notifications.cancel(ID)
        main.post { hideCard() }
    }

    // areNotificationsEnabled() was asked just before.
    @SuppressLint("MissingPermission", "NotificationPermission")
    private fun notify(offer: Offer, quiet: Boolean) {
        notifications.createNotificationChannel(
            NotificationChannel(CHANNEL, "Phone controller", NotificationManager.IMPORTANCE_HIGH).apply {
                description = "Shows up when you open a game on your PC"
                setSound(null, null) // the PC is where the game is
                enableVibration(true)
            }
        )
        val b = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_gamepad)
            .setContentTitle(TITLE)
            .setContentText(offer.title)
            .setContentIntent(open(mapper = false))
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
            .setShowWhen(false)
            .setOnlyAlertOnce(quiet)
            .setSilent(quiet)
        if (!offer.onPc) b.addAction(0, "Set up buttons", open(mapper = true))
        runCatching { notifications.notify(ID, b.build()) }
    }

    private fun open(mapper: Boolean): PendingIntent = PendingIntent.getActivity(
        context, if (mapper) 1 else 0, ControllerActivity.intent(context, mapper),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    @SuppressLint("SetTextI18n")
    private fun showCard(offer: Offer) {
        hideCard()
        val density = context.resources.displayMetrics.density
        fun dp(v: Int) = (v * density).roundToInt()
        fun text(words: String, size: Float, color: Int) = TextView(context).apply {
            text = words
            textSize = size
            setTextColor(color)
            maxLines = 1
        }
        val words = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            addView(text(TITLE, 15f, Color.WHITE))
            addView(text(offer.title, 13f, 0xFFB4B8BF.toInt()))
        }
        val icon = ImageView(context).apply {
            setImageResource(R.drawable.ic_gamepad)
            setColorFilter(PadColors.ACCENT)
        }
        val close = text("✕", 16f, 0xFFB4B8BF.toInt()).apply {
            contentDescription = "Not now"
            gravity = Gravity.CENTER
            setOnClickListener { hideCard() }
        }
        val view = LinearLayout(context).apply {
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(16), dp(4), dp(4), dp(4))
            background = GradientDrawable().apply {
                setColor(0xFF1C1E22.toInt())
                cornerRadius = 20 * density
                setStroke(dp(1), 0xFF35383E.toInt())
            }
            addView(icon, LinearLayout.LayoutParams(dp(28), dp(28)))
            addView(words, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = dp(12) })
            addView(close, LinearLayout.LayoutParams(dp(48), dp(56)))
            setOnClickListener {
                hideCard()
                runCatching { context.startActivity(ControllerActivity.intent(context, mapper = false)) }
            }
        }
        val screen = context.resources.displayMetrics.widthPixels
        val params = WindowManager.LayoutParams(
            minOf(screen - dp(24), dp(400)), WindowManager.LayoutParams.WRAP_CONTENT,
            WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY, WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE, PixelFormat.TRANSLUCENT,
        ).apply {
            gravity = Gravity.TOP or Gravity.CENTER_HORIZONTAL
            y = dp(12)
        }
        runCatching {
            context.getSystemService(WindowManager::class.java).addView(view, params)
            card = view
            main.postDelayed(tooLate, CARD_MS)
        }
    }

    private fun hideCard() {
        main.removeCallbacks(tooLate)
        card?.let { runCatching { context.getSystemService(WindowManager::class.java).removeViewImmediate(it) } }
        card = null
    }

    private companion object {
        const val TITLE = "Play with phone controller"
        const val CHANNEL = "phone_controller"
        const val ID = 4201
        const val CARD_MS = 12_000L
    }
}
