package com.mirrorforge.companion.games

import kotlin.math.atan2
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.roundToInt

/** What an Xbox controller reports. Sticks: up and right are positive. */
data class PadState(
    val buttons: Int = 0,
    val lt: Int = 0,
    val rt: Int = 0,
    val lx: Int = 0,
    val ly: Int = 0,
    val rx: Int = 0,
    val ry: Int = 0,
) {
    companion object {
        /** Nothing touched. */
        val NEUTRAL = PadState()
    }
}

/** XInput's bit for each button, by the names of the game map. The triggers are no buttons. */
object PadBits {
    const val UP = 0x1
    const val DOWN = 0x2
    const val LEFT = 0x4
    const val RIGHT = 0x8
    val of: Map<String, Int> = mapOf(
        "up" to UP, "down" to DOWN, "left" to LEFT, "right" to RIGHT,
        "start" to 0x10, "back" to 0x20, "l3" to 0x40, "r3" to 0x80,
        "lb" to 0x100, "rb" to 0x200, "guide" to 0x400,
        "a" to 0x1000, "b" to 0x2000, "x" to 0x4000, "y" to 0x8000,
    )
}

object PadMath {
    /** So little counts as "not moved": a resting thumb is never quite still. */
    const val STICK_DEAD = 0.12f
    private const val DPAD_DEAD = 0.22f
    /** A finger on the outer end of a trigger still pulls it enough for games to notice (they ignore up to 30). */
    private const val TRIGGER_LEAST = 0.15f
    /** From here on the trigger is pulled all the way. */
    private const val TRIGGER_FULL_AT = 0.55f

    /** Stick position for a finger [dx], [dy] (screen: down is positive) away from the centre: x, y in XInput's range. */
    fun stick(dx: Float, dy: Float, radius: Float, dead: Float = STICK_DEAD): Pair<Int, Int> {
        val distance = hypot(dx, dy)
        val part = (distance / radius).coerceAtMost(1f)
        if (part <= dead) return 0 to 0
        // Starts at 0 behind the dead zone, so there is no jump.
        val push = (part - dead) / (1 - dead)
        return axis(dx / distance * push) to axis(-dy / distance * push)
    }

    private fun axis(v: Float): Int = (v * if (v < 0) 32768 else 32767).roundToInt().coerceIn(-32768, 32767)

    /** The d-pad's bits: eight equal slices, the diagonal ones hold two directions. */
    fun dpad(dx: Float, dy: Float, radius: Float): Int {
        if (hypot(dx, dy) < radius * DPAD_DEAD) return 0
        val degrees = (Math.toDegrees(atan2(-dy, dx).toDouble()) + 360) % 360 // 0 = right, 90 = up
        return when (((degrees + 22.5) / 45).toInt() % 8) {
            0 -> PadBits.RIGHT
            1 -> PadBits.UP or PadBits.RIGHT
            2 -> PadBits.UP
            3 -> PadBits.UP or PadBits.LEFT
            4 -> PadBits.LEFT
            5 -> PadBits.DOWN or PadBits.LEFT
            6 -> PadBits.DOWN
            else -> PadBits.DOWN or PadBits.RIGHT
        }
    }

    /** How far a trigger is pulled (0..255). [along]: 0 = its outer end, 1 = its inner end. */
    fun trigger(along: Float): Int {
        val pulled = (along / TRIGGER_FULL_AT).coerceIn(0f, 1f)
        return ((TRIGGER_LEAST + (1 - TRIGGER_LEAST) * pulled) * 255).roundToInt()
    }

    /** Phones have one motor for the controller's two; the weak one feels lighter. 0..255. */
    fun rumble(strong: Int, weak: Int): Int = max(strong.coerceIn(0, 255), (weak.coerceIn(0, 255) * 0.6f).roundToInt())
}

/**
 * What still has to go to the PC. Sends only changes, one every [gapNanos] at most. While the
 * next one waits, stick movements replace each other, but a press or release is never skipped.
 */
class PadQueue(private val gapNanos: Long) {
    private val waiting = ArrayDeque<PadState>()
    private var sent: PadState? = null
    private var sentAt: Long? = null

    /** Returns true if there is something to send. */
    @Synchronized
    fun offer(state: PadState): Boolean {
        val last = waiting.lastOrNull()
        if (state == (last ?: sent)) return waiting.isNotEmpty()
        if (last != null && samePresses(last, state)) waiting.removeLast()
        if (waiting.isNotEmpty() || state != sent) waiting.addLast(state)
        return waiting.isNotEmpty()
    }

    /** How long until [take] may be called; null: nothing is waiting. */
    @Synchronized
    fun waitNanos(now: Long): Long? {
        if (waiting.isEmpty()) return null
        return sentAt?.let { (it + gapNanos - now).coerceAtLeast(0) } ?: 0
    }

    @Synchronized
    fun take(now: Long): PadState? {
        val next = waiting.removeFirstOrNull() ?: return null
        sent = next
        sentAt = now
        return next
    }

    /** A new connection knows nothing: whatever comes next is news. */
    @Synchronized
    fun forget() {
        waiting.clear()
        sent = null
    }

    private fun samePresses(a: PadState, b: PadState) =
        a.buttons == b.buttons && (a.lt > 0) == (b.lt > 0) && (a.rt > 0) == (b.rt > 0)
}
