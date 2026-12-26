package com.mirrorforge.companion.games

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class GameMapTest {
    private val text = """
        {"version":1,"look":{"speed":1.5},"extra":true,"controls":[
          {"id":"c1","kind":"button","x":0.9,"y":0.8,"r":0.06,"pad":"a","keys":["Space"],"note":"jump"},
          {"id":"c2","kind":"stick","x":0.2,"y":0.7,"r":0.2,"pad":"leftStick","keys":["KeyW","KeyA","KeyS","KeyD"]},
          {"id":"c3","kind":"look","x":0.7,"y":0.5,"r":0.3,"pad":null,"keys":[]},
          {"id":"c5","kind":"swipe","x":0.1,"y":0.1}
        ]}"""
    private val map = GameMap.read(text)!!

    private fun keys(m: GameMap, id: String) = m[id]!!.toJson()["keys"].toString()

    @Test
    fun `reading and writing changes nothing`() {
        val before = Json.parseToJsonElement(text) as JsonObject
        assertEquals(before, map.toJson())
    }

    @Test
    fun `an edit keeps keys and everything unknown`() {
        val c1 = map.move("c1", 0.123456, 2.0).resize("c1", 0.1).setPad("c1", "b").toJson().let { (it["controls"] as JsonArray)[0] }
        assertEquals(Json.parseToJsonElement("""{"id":"c1","kind":"button","x":0.1235,"y":1.0,"r":0.1,"pad":"b","keys":["Space"],"note":"jump"}"""), c1)
    }

    @Test
    fun `a pad button moves to its new place`() {
        val m = map.add(ControlKind.BUTTON).setPad("c4", "a")
        assertEquals("a", m["c4"]?.pad)
        assertNull(m["c1"]?.pad)
    }

    @Test
    fun `new controls get a free id, a free pad button and free keys`() {
        val m = map.add(ControlKind.BUTTON).add(ControlKind.STICK).add(ControlKind.LOOK)
        assertEquals("b", m["c4"]?.pad)
        assertEquals("[]", keys(m, "c4"))
        // c5 belongs to a control this version doesn't know
        assertEquals("rightStick", m["c6"]?.pad)
        assertEquals("""["KeyI","KeyJ","KeyK","KeyL"]""", keys(m, "c6"))
        assertNull(m["c7"]?.pad)
        assertEquals("[]", keys(m, "c7"))
        // W A S D is taken by c2, although its pad stick is free again
        assertEquals("""["ArrowUp","ArrowLeft","ArrowDown","ArrowRight"]""", keys(map.setPad("c2", null).add(ControlKind.STICK), "c4"))
    }

    @Test
    fun `an empty map is complete`() {
        assertEquals(Json.parseToJsonElement("""{"version":1,"look":{"speed":1.0},"controls":[]}"""), GameMap().toJson())
        assertNull(GameMap.read("no json"))
        assertNull(GameMap.read("[]"))
        assertNotNull(GameMap.read("{}"))
    }

    @Test
    fun `sizes stay sensible`() {
        assertEquals(GameMap.SMALLEST, map.resize("c1", 0.0)["c1"]!!.r, 0.0)
        assertEquals(GameMap.LARGEST, map.resize("c1", 3.0)["c1"]!!.r, 0.0)
        assertNull(map.remove("c1")["c1"])
    }

    @Test
    fun `the picture fits and small controls are on top`() {
        val f = MapFrame(1000f, 1000f, 2000, 1000)
        assertEquals(listOf(0f, 250f, 1000f, 500f), listOf(f.left, f.top, f.width, f.height))
        val m = GameMap().add(ControlKind.LOOK).add(ControlKind.BUTTON)
        assertEquals(500f, f.x(m["c1"]!!), 0.01f)
        assertEquals("c2", f.at(m, 510f, 500f, 5f)?.id)
        assertEquals("c1", f.at(m, 600f, 500f, 5f)?.id)
        assertNull(f.at(m, 900f, 500f, 5f))
        assertEquals(0.5, f.partX(500f), 0.0001)
        assertEquals(0.5, f.partY(500f), 0.0001)
    }
}
