package com.mirrorforge.companion.games

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PadStateTest {
    @Test
    fun `bits are XInput's`() {
        val expected = mapOf(
            "up" to 1, "down" to 2, "left" to 4, "right" to 8, "start" to 0x10, "back" to 0x20, "l3" to 0x40, "r3" to 0x80,
            "lb" to 0x100, "rb" to 0x200, "guide" to 0x400, "a" to 0x1000, "b" to 0x2000, "x" to 0x4000, "y" to 0x8000,
        )
        assertEquals(expected, PadBits.of)
    }

    @Test
    fun `stick reaches its full range and up is positive`() {
        assertEquals(0 to 32767, PadMath.stick(0f, -100f, 100f))
        assertEquals(0 to -32768, PadMath.stick(0f, 100f, 100f))
        assertEquals(32767 to 0, PadMath.stick(500f, 0f, 100f))
        assertEquals(-32768 to 0, PadMath.stick(-500f, 0f, 100f))
    }

    @Test
    fun `stick ignores a resting thumb and starts softly behind it`() {
        assertEquals(0 to 0, PadMath.stick(0f, 0f, 100f))
        assertEquals(0 to 0, PadMath.stick(8f, 8f, 100f))
        val (x, _) = PadMath.stick(13f, 0f, 100f)
        assertTrue("$x", x in 1..600)
    }

    @Test
    fun `a diagonal push stays on the circle`() {
        val (x, y) = PadMath.stick(300f, -300f, 100f)
        assertEquals(x, y)
        assertEquals(23170.0, x.toDouble(), 2.0)
    }

    @Test
    fun `dpad has diagonals and a quiet middle`() {
        fun at(dx: Int, dy: Int) = PadMath.dpad(dx.toFloat(), dy.toFloat(), 100f)
        assertEquals(0, at(5, 5))
        assertEquals(PadBits.UP, at(10, -80))
        assertEquals(PadBits.UP or PadBits.RIGHT, at(60, -60))
        assertEquals(PadBits.RIGHT, at(80, 10))
        assertEquals(PadBits.DOWN or PadBits.RIGHT, at(60, 60))
        assertEquals(PadBits.DOWN, at(0, 80))
        assertEquals(PadBits.DOWN or PadBits.LEFT, at(-60, 60))
        assertEquals(PadBits.LEFT, at(-80, 0))
        assertEquals(PadBits.UP or PadBits.LEFT, at(-60, -60))
    }

    @Test
    fun `trigger goes from noticeable to full`() {
        assertTrue(PadMath.trigger(-1f) > 30)
        assertTrue(PadMath.trigger(0.3f) in 100..200)
        assertEquals(255, PadMath.trigger(0.6f))
        assertEquals(255, PadMath.trigger(3f))
    }

    @Test
    fun `rumble joins both motors`() {
        assertEquals(0, PadMath.rumble(0, 0))
        assertEquals(255, PadMath.rumble(255, 10))
        assertEquals(153, PadMath.rumble(0, 255))
        assertEquals(255, PadMath.rumble(9999, -4))
    }

    @Test
    fun `queue sends changes only and keeps the gap`() {
        val q = PadQueue(4)
        assertNull(q.waitNanos(0))
        assertTrue(q.offer(PadState(lx = 1)))
        assertEquals(0L, q.waitNanos(100))
        assertEquals(PadState(lx = 1), q.take(100))
        assertFalse(q.offer(PadState(lx = 1)))
        assertTrue(q.offer(PadState(lx = 2)))
        assertEquals(3L, q.waitNanos(101))
        assertEquals(0L, q.waitNanos(104))
        assertEquals(PadState(lx = 2), q.take(104))
        assertNull(q.take(105))
    }

    @Test
    fun `queue merges stick movement but never a tap`() {
        val q = PadQueue(4)
        q.offer(PadState(lx = 1))
        q.offer(PadState(lx = 2))
        q.offer(PadState(buttons = 1, lx = 2))
        q.offer(PadState(buttons = 1, lx = 3))
        q.offer(PadState(lx = 3))
        q.offer(PadState(lx = 3, rt = 200))
        q.offer(PadState(lx = 3))
        assertEquals(
            listOf(PadState(lx = 2), PadState(buttons = 1, lx = 3), PadState(lx = 3), PadState(lx = 3, rt = 200), PadState(lx = 3)),
            generateSequence { q.take(0) }.toList(),
        )
    }

    @Test
    fun `there and back again while waiting is no change`() {
        val q = PadQueue(4)
        q.offer(PadState(lx = 1))
        q.take(0)
        q.offer(PadState(lx = 5))
        assertFalse(q.offer(PadState(lx = 1)))
        assertNull(q.waitNanos(9))
    }

    @Test
    fun `after a new connection even neutral is news`() {
        val q = PadQueue(4)
        q.offer(PadState.NEUTRAL)
        q.take(0)
        assertFalse(q.offer(PadState.NEUTRAL))
        q.offer(PadState(buttons = 1))
        q.forget()
        assertTrue(q.offer(PadState.NEUTRAL))
        assertEquals(PadState.NEUTRAL, q.take(1))
        assertNull(q.take(2))
    }
}
