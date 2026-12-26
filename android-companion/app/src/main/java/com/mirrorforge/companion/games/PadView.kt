package com.mirrorforge.companion.games

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Rect
import android.graphics.RectF
import android.os.Build
import android.text.TextPaint
import android.text.TextUtils
import android.view.MotionEvent
import android.view.View
import kotlin.math.max

internal object PadColors {
    const val ACCENT = 0xFF5AC8FA.toInt()
    const val BACK = 0xFF0B0C0E.toInt()
    const val FILL = 0xFF1A1C20.toInt()
    const val LINE = 0xFF3A3E45.toInt()
    const val INK = 0xFFE6E8EB.toInt()
    const val MUTED = 0xFF9AA0A8.toInt()
    const val WARN = 0xFFF5C451.toInt()
    /** The letters have an Xbox controller's colours, because games show them that way. */
    val LETTERS = mapOf("a" to 0xFF6CCB5F.toInt(), "b" to 0xFFF1707A.toInt(), "x" to 0xFF5AA9F5.toInt(), "y" to 0xFFF2C94C.toInt())
}

/**
 * The controller itself: draws it and reads the fingers. A plain view, because it gets every
 * touch at once and with nothing in between; [onState] is called for every change.
 */
@SuppressLint("ViewConstructor")
class PadView(context: Context, private val onState: (PadState) -> Unit, private val onMenu: () -> Unit) : View(context) {
    /** What the game is called. */
    var title = ""
        set(value) = show(field != value) { field = value }
    /** One line below it: what is wrong, or a hint. */
    var note = ""
        set(value) = show(field != value) { field = value }
    /** The pad names the game's map uses; the others are shown faintly. Null: all of them. */
    var used: Set<String>? = null
        set(value) = show(field != value) { field = value }

    private var touch = PadTouch(PadLayout(1f, 1f))
    private var last = PadState.NEUTRAL
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
    private val ink = TextPaint(Paint.ANTI_ALIAS_FLAG).apply { textAlign = Paint.Align.CENTER }
    private val box = RectF()
    private val arrow = Path()

    init {
        contentDescription = "Game controller"
    }

    /** Lets go of everything, also if fingers are still on the screen. */
    fun release() {
        touch.release()
        publish()
    }

    private inline fun show(changed: Boolean, set: () -> Unit) {
        set()
        if (changed) invalidate()
    }

    private fun arrange() {
        if (width == 0 || height == 0) return
        val hole = if (Build.VERSION.SDK_INT >= 28) rootWindowInsets?.displayCutout else null
        // The same on both sides, so that turning the phone round changes nothing.
        val side = if (hole != null && Build.VERSION.SDK_INT >= 28) max(hole.safeInsetLeft, hole.safeInsetRight) else 0
        release()
        touch = PadTouch(PadLayout(width.toFloat(), height.toFloat(), side.toFloat()))
        // Sticks reach the edges, where a swipe would otherwise mean "back".
        if (Build.VERSION.SDK_INT >= 29) systemGestureExclusionRects = listOf(Rect(0, 0, width, height))
        invalidate()
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) = arrange()

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        arrange()
    }

    override fun onDetachedFromWindow() {
        release()
        super.onDetachedFromWindow()
    }

    @SuppressLint("ClickableViewAccessibility") // no button: a screen reader can't play for the user
    override fun onTouchEvent(event: MotionEvent): Boolean {
        val i = event.actionIndex
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
                if (event.actionMasked == MotionEvent.ACTION_DOWN) {
                    touch.release()
                    parent?.requestDisallowInterceptTouchEvent(true)
                    // Movements come as they happen, not once for each picture on the screen.
                    requestUnbufferedDispatch(event)
                }
                touch.down(event.getPointerId(i), event.getX(i), event.getY(i))
            }
            MotionEvent.ACTION_MOVE ->
                for (p in 0 until event.pointerCount) touch.move(event.getPointerId(p), event.getX(p), event.getY(p))
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> {
                val held = touch.up(event.getPointerId(i))
                if (held?.part?.kind == PartKind.MENU && held.part.distance(event.getX(i), event.getY(i)) <= 1.25f) {
                    release()
                    onMenu()
                }
            }
            MotionEvent.ACTION_CANCEL -> touch.release()
        }
        publish()
        return true
    }

    private fun publish() {
        val now = touch.state()
        if (now != last) {
            val pressed = now.buttons and last.buttons.inv() != 0 || (now.lt > 0 && last.lt == 0) || (now.rt > 0 && last.rt == 0)
            last = now
            onState(now)
            if (pressed) Buzz.tick(context)
        }
        invalidate()
    }

    override fun onDraw(canvas: Canvas) {
        canvas.drawColor(PadColors.BACK)
        val layout = touch.layout
        val u = layout.u
        line.strokeWidth = 1.5f * u
        for (part in layout.parts) {
            val on = touch.holding(part.name)
            val faint = used?.let { part.name !in it && part.kind != PartKind.MENU && !(part.kind == PartKind.DPAD && it.any(DPAD::contains)) } == true
            val alpha = if (faint && on == null) 80 else 255
            when (part.kind) {
                PartKind.BUTTON -> drawButton(canvas, part, on != null, alpha, u)
                PartKind.TRIGGER -> drawTrigger(canvas, part, alpha, u)
                PartKind.DPAD -> drawDpad(canvas, part, alpha, u)
                PartKind.STICK -> drawStick(canvas, part, on, alpha)
                PartKind.MENU -> drawMenu(canvas, part, on != null, u)
            }
        }
        val middle = layout.width / 2
        val room = layout["rb"].x - layout["lb"].x - 100 * u
        words(canvas, title, middle, 76 * u, 13 * u, PadColors.INK, 255, room)
        words(canvas, note, middle, 96 * u, 11 * u, PadColors.WARN, 255, room)
    }

    private fun drawButton(canvas: Canvas, p: PadPart, on: Boolean, alpha: Int, u: Float) {
        frame(p)
        val round = if (p.w == p.h) p.radius else 12 * u
        shape(canvas, round, on, alpha)
        val color = if (on) PadColors.BACK else PadColors.LETTERS[p.name] ?: PadColors.INK
        val size = if (p.name in PadColors.LETTERS) 24 * u else if (p.h > 40 * u) 15 * u else 11 * u
        words(canvas, padLabel(p.name), p.x, p.y, size, color, alpha, p.w)
    }

    private fun drawTrigger(canvas: Canvas, p: PadPart, alpha: Int, u: Float) {
        frame(p)
        shape(canvas, 12 * u, false, alpha)
        val pulled = if (p.mirrored) last.rt else last.lt
        if (pulled > 0) {
            // Fills up as far as the finger has pulled it.
            canvas.save()
            val part = p.w * pulled / 255
            if (p.mirrored) canvas.clipRect(box.right - part, box.top, box.right, box.bottom) else canvas.clipRect(box.left, box.top, box.left + part, box.bottom)
            shape(canvas, 12 * u, true, 255)
            canvas.restore()
        }
        words(canvas, padLabel(p.name), p.x, p.y, 15 * u, if (pulled > 128) PadColors.BACK else PadColors.INK, alpha, p.w)
    }

    private fun drawDpad(canvas: Canvas, p: PadPart, alpha: Int, u: Float) {
        val arm = p.w / 3
        for ((i, name) in DPAD.withIndex()) {
            val on = last.buttons and PadBits.of.getValue(name) != 0
            canvas.save()
            canvas.rotate(90f * i, p.x, p.y)
            box.set(p.x - arm / 2, p.y - p.h / 2, p.x + arm / 2, p.y - arm / 2 + 4 * u)
            shape(canvas, 8 * u, on, alpha)
            arrow.rewind()
            arrow.moveTo(p.x, p.y - p.h / 2 + 10 * u)
            arrow.lineTo(p.x + 7 * u, p.y - p.h / 2 + 20 * u)
            arrow.lineTo(p.x - 7 * u, p.y - p.h / 2 + 20 * u)
            arrow.close()
            paint(fill, if (on) PadColors.BACK else PadColors.INK, alpha)
            canvas.drawPath(arrow, fill)
            canvas.restore()
        }
    }

    private fun drawStick(canvas: Canvas, p: PadPart, on: PadTouch.Held?, alpha: Int) {
        val x = on?.startX ?: p.x
        val y = on?.startY ?: p.y
        paint(fill, PadColors.FILL, alpha / 2)
        canvas.drawCircle(x, y, p.radius, fill)
        paint(line, if (on != null) PadColors.ACCENT else PadColors.LINE, alpha)
        canvas.drawCircle(x, y, p.radius, line)
        val dx = (on?.x ?: x) - x
        val dy = (on?.y ?: y) - y
        val reach = (p.radius / max(1f, kotlin.math.hypot(dx, dy))).coerceAtMost(1f)
        paint(fill, if (on != null) PadColors.ACCENT else PadColors.LINE, alpha)
        canvas.drawCircle(x + dx * reach, y + dy * reach, p.radius * 0.42f, fill)
    }

    private fun drawMenu(canvas: Canvas, p: PadPart, on: Boolean, u: Float) {
        paint(line, if (on) PadColors.ACCENT else PadColors.MUTED, 255)
        for (i in -1..1) canvas.drawLine(p.x - 9 * u, p.y + i * 6 * u, p.x + 9 * u, p.y + i * 6 * u, line)
    }

    private fun frame(p: PadPart) = box.set(p.x - p.w / 2, p.y - p.h / 2, p.x + p.w / 2, p.y + p.h / 2)

    private fun shape(canvas: Canvas, round: Float, on: Boolean, alpha: Int) {
        paint(fill, if (on) PadColors.ACCENT else PadColors.FILL, alpha)
        canvas.drawRoundRect(box, round, round, fill)
        paint(line, if (on) PadColors.ACCENT else PadColors.LINE, alpha)
        canvas.drawRoundRect(box, round, round, line)
    }

    private fun words(canvas: Canvas, text: String, x: Float, y: Float, size: Float, color: Int, alpha: Int, room: Float) {
        if (text.isEmpty()) return
        ink.textSize = size
        paint(ink, color, alpha)
        val fits = TextUtils.ellipsize(text, ink, room, TextUtils.TruncateAt.END)
        canvas.drawText(fits, 0, fits.length, x, y - (ink.ascent() + ink.descent()) / 2, ink)
    }

    private fun paint(p: Paint, color: Int, alpha: Int) {
        p.color = Color.argb(alpha, Color.red(color), Color.green(color), Color.blue(color))
    }

    private companion object {
        /** Clockwise from the top, as they are drawn. */
        val DPAD = listOf("up", "right", "down", "left")
    }
}

/** What the user reads for a name of the game map. */
fun padLabel(name: String?): String = when (name) {
    null -> "–"
    "up" -> "Up"
    "down" -> "Down"
    "left" -> "Left"
    "right" -> "Right"
    "start" -> "Start"
    "back" -> "Back"
    "guide" -> "Guide"
    "leftStick" -> "Left stick"
    "rightStick" -> "Right stick"
    "dpad" -> "D-pad"
    else -> name.uppercase()
}
