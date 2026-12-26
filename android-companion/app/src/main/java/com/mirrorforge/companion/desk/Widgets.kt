package com.mirrorforge.companion.desk

import android.app.PendingIntent
import android.app.Presentation
import android.appwidget.AppWidgetHost
import android.appwidget.AppWidgetHostView
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProviderInfo
import android.content.ComponentName
import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import android.content.IntentSender
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.Parcel
import android.os.SystemClock
import android.util.Log
import android.util.SizeF
import android.view.MotionEvent
import android.view.View
import android.widget.FrameLayout
import android.widget.RemoteViews
import androidx.core.os.HandlerCompat
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.roundToInt

/**
 * The phone's widgets on the PC's desktop. This is a widget host like a home screen: Android
 * keeps the widgets up to date here, and every change goes to the PC as a picture. Clicks come back.
 *
 * The widgets live in a window on an own display that is never shown, so that their clocks run
 * and their buttons work. MiroGlide lets this app host widgets over adb (`appwidget grantbind`).
 */
class Widgets(private val service: Context, private val send: (JSONObject) -> Unit) {
    private class Shown(val provider: String, val width: Int, val height: Int, val view: AppWidgetHostView, val painter: WidgetPainter) {
        /** Draws are waiting or on their way. */
        var due = false
        /** Changes one after the other: these need fewer pictures. */
        var busySince = 0L
        var lastDraw = 0L
    }

    private val main = Handler(Looper.getMainLooper())
    private val manager = AppWidgetManager.getInstance(service)
    private val ids = service.getSharedPreferences("widgets", Context.MODE_PRIVATE)
    private val shown = LinkedHashMap<String, Shown>()
    private var host: AppWidgetHost? = null
    private var stage: Presentation? = null
    private var display: VirtualDisplay? = null
    private var root: FrameLayout? = null

    /** Shows exactly these widgets: [{key, provider, width, height}] in dp. `null`: the PC's desktop is closed. */
    fun set(wanted: JSONArray?) {
        main.post {
            runCatching { if (wanted == null) close() else show(wanted) }.onFailure { Log.w(TAG, "widgets", it) }
        }
    }

    /** x and y as a part (0..1) of the widget. */
    fun tap(key: String, x: Double, y: Double) {
        main.post {
            val w = shown[key] ?: return@post
            val now = SystemClock.uptimeMillis()
            fun touch(action: Int, at: Long) = MotionEvent.obtain(now, at, action, (x * w.width).toFloat(), (y * w.height).toFloat(), 0).let {
                w.view.dispatchTouchEvent(it)
                it.recycle()
            }
            touch(MotionEvent.ACTION_DOWN, now)
            HandlerCompat.postDelayed(main, { touch(MotionEvent.ACTION_UP, SystemClock.uptimeMillis()) }, WORK, 60)
        }
    }

    /** Every widget this phone has, for the PC's "Add a widget". */
    fun sendKinds() {
        val list = JSONArray()
        val density = service.resources.displayMetrics.density
        for (info in manager.installedProviders) {
            if (info.widgetCategory and AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN == 0) continue
            val name = info.provider.packageName
            list.put(
                JSONObject()
                    .put("provider", info.provider.flattenToString())
                    .put("package", name)
                    .put("app", runCatching { service.packageManager.let { it.getApplicationLabel(it.getApplicationInfo(name, 0)) } }.getOrDefault(name).toString())
                    .put("label", info.loadLabel(service.packageManager))
                    .put("width", (info.minWidth / density).roundToInt())
                    .put("height", (info.minHeight / density).roundToInt())
            )
        }
        send(JSONObject().put("type", "widgetKinds").put("list", list))
    }

    fun close() {
        main.removeCallbacksAndMessages(WORK)
        shown.values.forEach { it.painter.close() }
        shown.clear()
        root = null
        host?.stopListening()
        host = null
        stage?.dismiss()
        stage = null
        display?.release()
        display = null
    }

    private fun show(wanted: JSONArray) {
        val list = (0 until wanted.length()).map { wanted.getJSONObject(it) }
        val keys = list.map { it.getString("key") }.toSet()
        if (list.isNotEmpty()) {
            try {
                open()
            } catch (e: Exception) {
                close()
                keys.forEach { problem(it, "failed") }
                throw e
            }
        }
        val host = host ?: AppWidgetHost(service, HOST_ID)
        for (key in ids.all.keys - keys) {
            shown.remove(key)?.let { it.painter.close(); root?.removeView(it.view) }
            ids.edit().remove(key).apply()
        }
        // Also ones left over from a crash.
        val used = ids.all.values.toSet()
        host.appWidgetIds.filter { it !in used }.forEach(host::deleteAppWidgetId)
        if (list.isEmpty()) return close()
        for (w in list) {
            val key = w.getString("key")
            val density = service.resources.displayMetrics.density
            val (wide, high) = listOf("width", "height").map { (w.getInt(it).coerceIn(40, 1200) * density).roundToInt() }
            val old = shown[key]
            if (old != null && old.provider == w.getString("provider") && old.width == wide && old.height == high) {
                old.painter.forget() // the PC asks again: it doesn't have the picture
                drawSoon(key)
                continue
            }
            old?.let { it.painter.close(); root?.removeView(it.view) }
            shown.remove(key)
            runCatching { add(host, key, w.getString("provider"), wide, high) }
                .getOrElse { Log.w(TAG, "cannot show a widget", it); "failed" }
                ?.let { problem(key, it) }
        }
    }

    private fun problem(key: String, what: String) = send(JSONObject().put("type", "widget").put("key", key).put("error", what))

    private fun open() {
        if (host != null) return
        val metrics = service.resources.displayMetrics
        val d = service.getSystemService(DisplayManager::class.java)
            .createVirtualDisplay("MiroGlide widgets", 1200, 1200, metrics.densityDpi, null, DisplayManager.VIRTUAL_DISPLAY_FLAG_OWN_CONTENT_ONLY)
        display = d
        stage = Presentation(service, d.display).also {
            it.window?.setBackgroundDrawable(ColorDrawable(Color.TRANSPARENT))
            root = FrameLayout(it.context)
            it.setContentView(root!!)
            it.show()
        }
        host = object : AppWidgetHost(service, HOST_ID) {
            override fun onCreateView(context: Context, id: Int, info: AppWidgetProviderInfo?): AppWidgetHostView = HostView(context)
        }.also { it.startListening() }
    }

    /** Returns what went wrong, or null. */
    private fun add(host: AppWidgetHost, key: String, provider: String, width: Int, height: Int): String? {
        val name = ComponentName.unflattenFromString(provider) ?: return "gone"
        val density = service.resources.displayMetrics.density
        val options = Bundle().apply {
            for (k in listOf(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, AppWidgetManager.OPTION_APPWIDGET_MAX_WIDTH)) putInt(k, (width / density).toInt())
            for (k in listOf(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT, AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT)) putInt(k, (height / density).toInt())
            if (Build.VERSION.SDK_INT >= 31) putParcelableArrayList(AppWidgetManager.OPTION_APPWIDGET_SIZES, arrayListOf(SizeF(width / density, height / density)))
        }
        var id = ids.getInt(key, 0)
        if (id == 0 || manager.getAppWidgetInfo(id)?.provider != name) {
            if (id != 0) host.deleteAppWidgetId(id)
            id = host.allocateAppWidgetId()
            if (!manager.bindAppWidgetIdIfAllowed(id, name, options)) {
                host.deleteAppWidgetId(id)
                return if (manager.installedProviders.any { it.provider == name }) "notAllowed" else "gone"
            }
            ids.edit().putInt(key, id).apply()
        } else {
            manager.updateAppWidgetOptions(id, options)
        }
        val info = manager.getAppWidgetInfo(id) ?: return "gone"
        if (needsSetup(info)) return "setup"
        // Clicks go through this context, see Opener.
        val view = host.createView(Opener(root!!.context, name.packageName, send), id, info) as HostView
        root!!.addView(view, FrameLayout.LayoutParams(width, height))
        val painter = WidgetPainter(width, height) { webp ->
            send(JSONObject().put("type", "widget").put("key", key).put("webp", webp))
        }
        shown[key] = Shown(provider, width, height, view, painter)
        view.changed = { drawSoon(key) }
        view.onEmptyTap = { send(JSONObject().put("type", "widgetOpens").put("package", name.packageName)) }
        drawSoon(key)
        return null
    }

    /** It shows nothing before the user has chosen something on its own page. */
    private fun needsSetup(info: AppWidgetProviderInfo): Boolean = info.configure != null &&
        !(Build.VERSION.SDK_INT >= 28 && info.widgetFeatures and AppWidgetProviderInfo.WIDGET_FEATURE_CONFIGURATION_OPTIONAL != 0)

    private fun drawSoon(key: String) {
        val w = shown[key] ?: return
        if (w.due) return
        w.due = true
        val now = SystemClock.uptimeMillis()
        if (now - w.lastDraw > 2 * SLOW_EVERY_MS) w.busySince = now
        val wait = if (now - w.busySince > BUSY_AFTER_MS) SLOW_EVERY_MS else DRAW_EVERY_MS
        HandlerCompat.postDelayed(main, {
            w.due = false
            w.lastDraw = SystemClock.uptimeMillis()
            if (shown[key] === w) runCatching { draw(w) }.onFailure { Log.w(TAG, "cannot draw a widget", it); problem(key, "failed") }
        }, WORK, wait)
    }

    private fun draw(w: Shown) {
        // The hidden display is never on, so Android itself doesn't lay anything out.
        if (w.view.isLayoutRequested || w.view.width != w.width) {
            w.view.measure(View.MeasureSpec.makeMeasureSpec(w.width, View.MeasureSpec.EXACTLY), View.MeasureSpec.makeMeasureSpec(w.height, View.MeasureSpec.EXACTLY))
            w.view.layout(0, 0, w.width, w.height)
        }
        w.painter.paint(w.view)
    }

    private class HostView(context: Context) : AppWidgetHostView(context) {
        var changed: () -> Unit = {}
        var onEmptyTap: () -> Unit = {}

        override fun setAppWidget(appWidgetId: Int, info: AppWidgetProviderInfo?) {
            super.setAppWidget(appWidgetId, info)
            setPadding(0, 0, 0, 0) // the PC leaves space around it
        }

        override fun updateAppWidget(remoteViews: RemoteViews?) {
            super.updateAppWidget(remoteViews)
            changed()
        }

        /** Shown until the widget has content; Android's own would open the app on the phone. */
        override fun getDefaultView(): View = super.getDefaultView().also { v -> v.setOnClickListener { onEmptyTap() } }

        override fun onDescendantInvalidated(child: View, target: View) {
            super.onDescendantInvalidated(child, target)
            changed()
        }
    }

    /** A widget that wants to open its app does that on the PC, not on the phone in the other room. */
    private class Opener(base: Context, private val app: String, private val send: (JSONObject) -> Unit) : ContextWrapper(base) {
        override fun startIntentSender(intent: IntentSender, fillIn: Intent?, mask: Int, values: Int, extra: Int, options: Bundle?) {
            if (isActivity(intent)) send(JSONObject().put("type", "widgetOpens").put("package", intent.creatorPackage ?: app))
            else super.startIntentSender(intent, fillIn, mask, values, extra, options)
        }

        override fun startIntentSender(intent: IntentSender, fillIn: Intent?, mask: Int, values: Int, extra: Int) =
            startIntentSender(intent, fillIn, mask, values, extra, null)

        private fun isActivity(intent: IntentSender): Boolean {
            if (Build.VERSION.SDK_INT < 31) return false
            val parcel = Parcel.obtain()
            return try {
                intent.writeToParcel(parcel, 0)
                parcel.setDataPosition(0)
                PendingIntent.readPendingIntentOrNullFromParcel(parcel)?.isActivity == true
            } finally {
                parcel.recycle()
            }
        }
    }

    private companion object {
        const val TAG = "Widgets"
        const val HOST_ID = 7
        const val DRAW_EVERY_MS = 200L
        /** Something that never stands still (a progress bar, a second hand). */
        const val SLOW_EVERY_MS = 1000L
        const val BUSY_AFTER_MS = 5000L
        /** Marks what must stop when the desktop closes, but not a newer `set`. */
        val WORK = Any()
    }
}
