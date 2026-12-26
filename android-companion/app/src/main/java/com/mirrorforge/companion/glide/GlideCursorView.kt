package com.mirrorforge.companion.glide

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.view.View

/**
 * The Glide cursor: a classic arrow whose tip is at the window's top-left corner.
 * Size and fill colour are customisable from the PC ("C size argb").
 */
class GlideCursorView(context: Context) : View(context) {

    private val density = context.resources.displayMetrics.density
    private var sizeDp = 22
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.WHITE; style = Paint.Style.FILL }
    private val outline = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.BLACK
        style = Paint.Style.STROKE
        strokeJoin = Paint.Join.ROUND
    }
    private val path = Path()

    /** Window edge length in px (arrow plus a little room for the outline). */
    val windowSize: Int get() = ((sizeDp + 4) * density).toInt()

    var visible: Boolean = true
        set(v) {
            field = v
            visibility = if (v) VISIBLE else INVISIBLE
        }

    fun setStyle(sizeDp: Int, argb: Int) {
        this.sizeDp = sizeDp.coerceIn(12, 64)
        fill.color = argb
        invalidate()
    }

    override fun onDraw(canvas: Canvas) {
        val s = sizeDp * density
        outline.strokeWidth = (s / 14f).coerceAtLeast(1.5f)
        val o = outline.strokeWidth / 2f // keep the outline inside the window
        // Arrow: tip at (o, o), classic proportions.
        path.reset()
        path.moveTo(o, o)
        path.lineTo(o, o + s)
        path.lineTo(o + s * 0.28f, o + s * 0.74f)
        path.lineTo(o + s * 0.46f, o + s * 1.0f)
        path.lineTo(o + s * 0.58f, o + s * 0.94f)
        path.lineTo(o + s * 0.40f, o + s * 0.68f)
        path.lineTo(o + s * 0.72f, o + s * 0.68f)
        path.close()
        canvas.drawPath(path, fill)
        canvas.drawPath(path, outline)
    }
}
