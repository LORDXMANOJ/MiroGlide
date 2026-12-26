package com.mirrorforge.companion.games

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.round

/** [word]: its name in the file. [size]: how big a new one is, as part of the game's height. */
enum class ControlKind(val word: String, val size: Double, val pads: List<String>) {
    BUTTON(
        "button", 0.07,
        listOf("a", "b", "x", "y", "rb", "lb", "rt", "lt", "r3", "l3", "up", "down", "left", "right", "start", "back"),
    ),
    STICK("stick", 0.16, listOf("leftStick", "rightStick", "dpad")),
    LOOK("look", 0.28, listOf("rightStick", "leftStick")),
}

/** A place on the game's screen that a pad button (or keys, on the PC) touches. */
data class Control(
    val id: String,
    val kind: ControlKind,
    val x: Double,
    val y: Double,
    val r: Double,
    val pad: String?,
    /** As it came, with the keys and anything this version doesn't know. */
    private val source: JsonObject,
) {
    fun toJson() = JsonObject(
        source + mapOf(
            "id" to JsonPrimitive(id),
            "kind" to JsonPrimitive(kind.word),
            "x" to number(x),
            "y" to number(y),
            "r" to number(r),
            "pad" to (pad?.let(::JsonPrimitive) ?: JsonNull),
            "keys" to (source["keys"] ?: JsonArray(emptyList())),
        )
    )

    private fun number(v: Double) = JsonPrimitive(round(v * 10_000) / 10_000)
}

/** Where a game's buttons are. Changing it gives a new one. */
data class GameMap(
    val controls: List<Control> = emptyList(),
    /** What this version can't show. It is saved again as it was. */
    private val unknown: List<JsonElement> = emptyList(),
    private val source: JsonObject = JsonObject(emptyMap()),
) {
    val usedPads: Set<String> get() = controls.mapNotNull { it.pad }.toSet()

    operator fun get(id: String?): Control? = controls.firstOrNull { it.id == id }

    fun add(kind: ControlKind, x: Double = 0.5, y: Double = 0.5): GameMap {
        val taken = (controls.map { it.id } + unknown.mapNotNull { (it as? JsonObject)?.text("id") }).toSet()
        val id = generateSequence(1) { it + 1 }.map { "c$it" }.first { it !in taken }
        val pad = kind.pads.firstOrNull { it !in usedPads }
        val keys = if (kind == ControlKind.STICK) freeKeys(pad) else emptyList()
        val source = JsonObject(mapOf("keys" to JsonArray(keys.map(::JsonPrimitive))))
        return copy(controls = controls + Control(id, kind, x, y, kind.size, pad, source))
    }

    fun move(id: String, x: Double, y: Double) = change(id) { it.copy(x = x.coerceIn(0.0, 1.0), y = y.coerceIn(0.0, 1.0)) }

    fun resize(id: String, r: Double) = change(id) { it.copy(r = r.coerceIn(SMALLEST, LARGEST)) }

    /** One pad button belongs to one place: whoever had it before loses it. */
    fun setPad(id: String, pad: String?) = copy(
        controls = controls.map {
            when {
                it.id == id -> it.copy(pad = pad)
                pad != null && it.pad == pad -> it.copy(pad = null)
                else -> it
            }
        }
    )

    fun remove(id: String) = copy(controls = controls.filter { it.id != id })

    fun toJson() = JsonObject(
        mapOf<String, JsonElement>("version" to JsonPrimitive(1), "look" to JsonObject(mapOf("speed" to JsonPrimitive(1.0)))) +
            source + mapOf("controls" to JsonArray(controls.map { it.toJson() } + unknown))
    )

    private fun change(id: String, how: (Control) -> Control) = copy(controls = controls.map { if (it.id == id) how(it) else it })

    /** A stick always has four keys (up, left, down, right). A new one gets some that nobody uses yet. */
    private fun freeKeys(pad: String?): List<String> {
        val used = controls.flatMap { c -> (c.toJson()["keys"] as? JsonArray).orEmpty().mapNotNull { (it as? JsonPrimitive)?.contentOrNull } }
        val sets = STICK_KEYS.values.toList()
        return (listOfNotNull(STICK_KEYS[pad]) + sets).firstOrNull { set -> set.none { it in used } } ?: sets.last()
    }

    companion object {
        const val SMALLEST = 0.02
        const val LARGEST = 0.5

        private val STICK_KEYS = linkedMapOf(
            "leftStick" to listOf("KeyW", "KeyA", "KeyS", "KeyD"),
            "dpad" to listOf("ArrowUp", "ArrowLeft", "ArrowDown", "ArrowRight"),
            "rightStick" to listOf("KeyI", "KeyJ", "KeyK", "KeyL"),
            "" to listOf("Numpad8", "Numpad4", "Numpad5", "Numpad6"),
        )

        /** Null if [text] is no game map. */
        fun read(text: String): GameMap? {
            val source = runCatching { Json.parseToJsonElement(text) as? JsonObject }.getOrNull() ?: return null
            val unknown = mutableListOf<JsonElement>()
            val controls = (source["controls"] as? JsonArray).orEmpty().mapNotNull { e -> control(e) ?: null.also { unknown += e } }
            return GameMap(controls, unknown, source)
        }

        private fun control(e: JsonElement): Control? {
            val o = e as? JsonObject ?: return null
            return Control(
                id = o.text("id") ?: return null,
                kind = ControlKind.entries.firstOrNull { it.word == o.text("kind") } ?: return null,
                x = o.number("x")?.coerceIn(0.0, 1.0) ?: return null,
                y = o.number("y")?.coerceIn(0.0, 1.0) ?: return null,
                r = o.number("r")?.coerceIn(SMALLEST, LARGEST) ?: return null,
                pad = o.text("pad"),
                source = o,
            )
        }

        private fun JsonObject.text(key: String) = (this[key] as? JsonPrimitive)?.contentOrNull
        private fun JsonObject.number(key: String) = (this[key] as? JsonPrimitive)?.doubleOrNull?.takeIf { it.isFinite() }
    }
}

/** The game's picture inside the mapper's screen, as large as fits, and what is where on it (pixels). */
class MapFrame(boxWidth: Float, boxHeight: Float, pictureWidth: Int, pictureHeight: Int) {
    private val scale = min(boxWidth / pictureWidth, boxHeight / pictureHeight)
    val width = pictureWidth * scale
    val height = pictureHeight * scale
    val left = (boxWidth - width) / 2
    val top = (boxHeight - height) / 2

    fun x(c: Control) = left + (c.x * width).toFloat()
    fun y(c: Control) = top + (c.y * height).toFloat()
    fun r(c: Control) = (c.r * height).toFloat()
    fun partX(px: Float) = ((px - left) / width).toDouble()
    fun partY(py: Float) = ((py - top) / height).toDouble()
    fun partR(pr: Float) = (pr / height).toDouble()

    /** The control under a finger. Small ones lie on top of big ones; [least]: tiny ones are easier to hit than they look. */
    fun at(map: GameMap, px: Float, py: Float, least: Float): Control? =
        map.controls.filter { hypot(px - x(it), py - y(it)) <= max(r(it), least) }.minByOrNull { r(it) }
}
