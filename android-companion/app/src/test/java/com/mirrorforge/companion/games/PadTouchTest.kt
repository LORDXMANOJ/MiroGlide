package com.mirrorforge.companion.games

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs

class PadTouchTest {
    private val layout = PadLayout(2400f, 1080f, 90f)
    private val touch = PadTouch(layout)

    private fun press(finger: Int, name: String) = layout[name].let { touch.down(finger, it.x, it.y) }

    @Test
    fun `everything is on the screen and nothing overlaps`() {
        for ((w, h, side) in listOf(Triple(2400f, 1080f, 90f), Triple(640f, 360f, 0f), Triple(1280f, 800f, 0f), Triple(2100f, 900f, 120f))) {
            val parts = PadLayout(w, h, side).parts
            for (p in parts) {
                assertTrue("${p.name} on ${w}x$h", p.x - p.w / 2 >= side && p.x + p.w / 2 <= w - side && p.y - p.h / 2 >= 0 && p.y + p.h / 2 <= h)
            }
            for ((i, a) in parts.withIndex()) for (b in parts.drop(i + 1)) {
                // A Y B X are circles on a diamond, their squares may touch.
                if (a.name in "abxy" && b.name in "abxy") continue
                val apart = abs(a.x - b.x) >= (a.w + b.w) / 2 || abs(a.y - b.y) >= (a.h + b.h) / 2
                assertTrue("${a.name} and ${b.name} on ${w}x$h", apart)
            }
        }
    }

    @Test
    fun `every part is hit in its own centre`() {
        for (p in layout.parts) assertEquals(p.name, layout.at(p.x, p.y)?.name)
    }

    @Test
    fun `ten fingers at once`() {
        listOf("a", "b", "x", "y", "lb", "rb", "lt", "rt", "l3").forEachIndexed { i, name -> press(i, name) }
        val stick = layout["leftStick"]
        touch.down(9, stick.x, stick.y)
        touch.move(9, stick.x, stick.y - stick.radius)
        assertEquals(PadState(buttons = 0xF000 or 0x300 or 0x40, lt = PadMath.trigger(0.5f), rt = PadMath.trigger(0.5f), ly = 32767), touch.state())
    }

    @Test
    fun `a finger keeps its control wherever it goes`() {
        press(1, "a")
        touch.move(1, layout["b"].x, layout["b"].y)
        assertEquals(0x1000, touch.state().buttons)
        press(2, "b")
        assertEquals(0x3000, touch.state().buttons)
        touch.up(1)
        assertEquals(0x2000, touch.state().buttons)
        touch.up(2)
        assertEquals(PadState.NEUTRAL, touch.state())
    }

    @Test
    fun `two fingers on one button need both to let go`() {
        press(1, "a")
        press(2, "a")
        touch.up(1)
        assertEquals(0x1000, touch.state().buttons)
    }

    @Test
    fun `the stick starts where the finger comes down`() {
        val stick = layout["leftStick"]
        val x = stick.x + 60
        val y = stick.y + 150
        assertEquals("leftStick", touch.down(4, x, y)?.name)
        assertEquals(PadState.NEUTRAL, touch.state())
        touch.move(4, x + stick.radius, y)
        assertEquals(PadState(lx = 32767), touch.state())
        assertNull("a second finger can't take the same stick", touch.down(5, x, y - 100))
    }

    @Test
    fun `a stick at the edge can still be pushed outwards`() {
        touch.down(1, 60f, 700f)
        touch.move(1, 0f, 700f)
        assertTrue("${touch.state().lx}", touch.state().lx < -20000)
    }

    @Test
    fun `triggers are pulled towards the middle`() {
        val lt = layout["lt"]
        touch.down(1, lt.x - lt.w * 0.45f, lt.y)
        val little = touch.state().lt
        touch.move(1, lt.x + lt.w * 0.3f, lt.y)
        assertTrue(little in 31..90)
        assertEquals(255, touch.state().lt)
        val rt = layout["rt"]
        touch.down(2, rt.x + rt.w * 0.45f, rt.y)
        assertEquals(little, touch.state().rt)
    }

    @Test
    fun `release lets go and old fingers stay dead`() {
        press(1, "a")
        touch.release()
        touch.move(1, layout["a"].x, layout["a"].y)
        assertEquals(PadState.NEUTRAL, touch.state())
        assertNull(touch.up(1))
    }
}
