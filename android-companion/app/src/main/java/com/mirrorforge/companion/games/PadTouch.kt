package com.mirrorforge.companion.games

import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

enum class PartKind { BUTTON, TRIGGER, DPAD, STICK, MENU }

/** One thing on the controller: its centre and size in pixels. [zone]: where a finger may start a stick. */
class PadPart(val name: String, val kind: PartKind, val x: Float, val y: Float, val w: Float, val h: Float, val zone: Zone? = null) {
    val radius get() = min(w, h) / 2
    /** On the right half: its trigger is pulled the other way round. */
    var mirrored = false
        internal set

    /** 0 in the centre, 1 at the edge. */
    fun distance(px: Float, py: Float) = max(abs(px - x) / (w / 2), abs(py - y) / (h / 2))
}

class Zone(val left: Float, val top: Float, val right: Float, val bottom: Float) {
    fun contains(x: Float, y: Float) = x in left..right && y in top..bottom
}

/** Where everything is on a landscape screen. [side]: space kept free left and right, for the camera hole. */
class PadLayout(val width: Float, val height: Float, side: Float = 0f) {
    /** One unit is 1 dp on a small phone; the controller grows with the screen. */
    val u = min(height / 360f, (width - 2 * side) / 720f)
    val parts: List<PadPart>

    init {
        val left = side
        val right = width - side
        val middle = width / 2
        val list = mutableListOf<PadPart>()
        fun add(name: String, kind: PartKind, x: Float, y: Float, w: Float, h: Float = w, zone: Zone? = null) =
            PadPart(name, kind, x, y, w * u, h * u, zone).also { list += it }

        add("menu", PartKind.MENU, middle, 32 * u, 48f, 40f)
        add("lt", PartKind.TRIGGER, left + 78 * u, 36 * u, 124f, 52f)
        add("rt", PartKind.TRIGGER, right - 78 * u, 36 * u, 124f, 52f).mirrored = true
        add("lb", PartKind.BUTTON, left + 188 * u, 36 * u, 80f, 52f)
        add("rb", PartKind.BUTTON, right - 188 * u, 36 * u, 80f, 52f)

        val fx = right - 110 * u
        val fy = 195 * u
        add("y", PartKind.BUTTON, fx, fy - 56 * u, 60f)
        add("a", PartKind.BUTTON, fx, fy + 56 * u, 60f)
        add("x", PartKind.BUTTON, fx - 56 * u, fy, 60f)
        add("b", PartKind.BUTTON, fx + 56 * u, fy, 60f)

        add("back", PartKind.BUTTON, middle - 52 * u, 140 * u, 46f, 32f)
        add("guide", PartKind.BUTTON, middle, 140 * u, 46f, 32f)
        add("start", PartKind.BUTTON, middle + 52 * u, 140 * u, 46f, 32f)
        add("l3", PartKind.BUTTON, left + 222 * u, 140 * u, 44f)
        add("r3", PartKind.BUTTON, right - 222 * u, 140 * u, 44f)

        add("dpad", PartKind.DPAD, left + 270 * u, 278 * u, 116f)
        add("leftStick", PartKind.STICK, left + 112 * u, 230 * u, 128f, zone = Zone(0f, 74 * u, left + 200 * u, height))
        add(
            "rightStick", PartKind.STICK, right - 270 * u, 278 * u, 112f,
            zone = Zone(max(middle, right - 380 * u), 180 * u, right - 200 * u, height),
        )
        parts = list
    }

    operator fun get(name: String): PadPart = parts.first { it.name == name }

    /** What a finger that comes down here holds: the nearest button (a little beside it counts), else a stick. */
    fun at(x: Float, y: Float): PadPart? =
        parts.filter { it.kind != PartKind.STICK && it.distance(x, y) <= REACH }.minByOrNull { it.distance(x, y) }
            ?: parts.firstOrNull { it.zone?.contains(x, y) == true }

    private companion object {
        const val REACH = 1.25f
    }
}

/** Which finger holds what. A finger keeps its control until it is lifted, wherever it goes. */
class PadTouch(val layout: PadLayout) {
    /** [startX], [startY]: the centre of a stick, which is where the finger came down. */
    class Held(val part: PadPart, val startX: Float, val startY: Float, var x: Float, var y: Float)

    private val held = LinkedHashMap<Int, Held>()

    fun down(finger: Int, x: Float, y: Float): PadPart? {
        val part = layout.at(x, y) ?: return null
        if (part.kind == PartKind.STICK && holding(part.name) != null) return null
        // Close to the screen's edge the stick needs room to be pushed outwards.
        val room = if (part.kind == PartKind.STICK) part.radius * 0.75f else 0f
        val startX = x.coerceIn(room, layout.width - room)
        val startY = y.coerceIn(room, layout.height - room)
        held[finger] = Held(part, startX, startY, x, y)
        return part
    }

    fun move(finger: Int, x: Float, y: Float) {
        held[finger]?.let {
            it.x = x
            it.y = y
        }
    }

    /** Returns what the finger held. */
    fun up(finger: Int): Held? = held.remove(finger)

    /** Lets go of everything. Fingers still on the screen do nothing until they come down again. */
    fun release() = held.clear()

    fun holding(name: String): Held? = held.values.firstOrNull { it.part.name == name }

    fun state(): PadState {
        var s = PadState.NEUTRAL
        for (h in held.values) {
            val part = h.part
            when (part.kind) {
                PartKind.BUTTON -> s = s.copy(buttons = s.buttons or (PadBits.of[part.name] ?: 0))
                PartKind.DPAD -> s = s.copy(buttons = s.buttons or PadMath.dpad(h.x - part.x, h.y - part.y, part.radius))
                PartKind.TRIGGER -> {
                    val along = (h.x - (part.x - part.w / 2)) / part.w
                    val pulled = PadMath.trigger(if (part.mirrored) 1 - along else along)
                    s = if (part.mirrored) s.copy(rt = max(s.rt, pulled)) else s.copy(lt = max(s.lt, pulled))
                }
                PartKind.STICK -> {
                    val (x, y) = PadMath.stick(h.x - h.startX, h.y - h.startY, part.radius)
                    s = if (part.name == "leftStick") s.copy(lx = x, ly = y) else s.copy(rx = x, ry = y)
                }
                PartKind.MENU -> Unit
            }
        }
        return s
    }
}
