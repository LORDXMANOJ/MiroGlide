package com.mirrorforge.companion.games

import android.graphics.Bitmap
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.unit.toSize
import kotlinx.coroutines.delay
import kotlin.math.hypot
import kotlin.math.roundToInt

private const val PICTURE_LATE_MS = 8_000L
/** 45 degrees: the size handle sits at the lower right of its circle. */
private const val DIAGONAL = 0.7071f

/**
 * Puts the controller's buttons onto a picture of the phone game: drag them where the game
 * has its own, pull the handle for the size. Keys that were set on the PC stay as they are.
 */
@Composable
fun MapperScreen(offer: Offer, picture: Bitmap?, connected: Boolean, onClose: () -> Unit) {
    /** What the PC has. */
    var saved by remember { mutableStateOf(offer.map ?: GameMap()) }
    var map by remember { mutableStateOf(saved) }
    var selected by remember { mutableStateOf<String?>(null) }
    var dragging by remember { mutableStateOf(false) }
    var asking by remember { mutableStateOf(false) }
    var asked by remember { mutableIntStateOf(0) }
    var late by remember { mutableStateOf(false) }
    val changed = map != saved

    FullScreen(portrait = picture != null && picture.height > picture.width)
    LaunchedEffect(offer.map) {
        // Changed on the PC meanwhile. What the user is doing here goes first.
        if (map == saved) map = offer.map ?: GameMap()
        saved = offer.map ?: GameMap()
    }
    LaunchedEffect(asked, connected) {
        late = false
        if (!connected) return@LaunchedEffect
        Games.current?.askPicture()
        delay(PICTURE_LATE_MS)
        late = true
    }

    val close = {
        Games.current?.forgetPicture()
        onClose()
    }
    val save = {
        Games.current?.saveMap(offer.game, map)
        close()
    }
    BackHandler {
        when {
            asking -> asking = false
            selected != null -> selected = null
            changed -> asking = true
            else -> close()
        }
    }

    Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)) {
        Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.displayCutout)) {
            Row(
                Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 8.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                fun add(kind: ControlKind) {
                    val next = map.add(kind)
                    selected = next.controls.last().id
                    map = next
                }
                Button(onClick = save, enabled = changed && connected) { Text("Save") }
                FilledTonalButton(onClick = { add(ControlKind.BUTTON) }, enabled = picture != null) { Text("Add button") }
                FilledTonalButton(onClick = { add(ControlKind.STICK) }, enabled = picture != null) { Text("Add stick") }
                FilledTonalButton(
                    onClick = { add(ControlKind.LOOK) },
                    enabled = picture != null && map.controls.none { it.kind == ControlKind.LOOK },
                ) { Text("Add look area") }
                TextButton(onClick = { asked++ }, enabled = connected) { Text("New picture") }
                TextButton(onClick = { if (changed) asking = true else close() }) { Text("Close") }
            }
            Box(Modifier.weight(1f).fillMaxWidth()) {
                if (picture == null) {
                    Column(
                        Modifier.align(Alignment.Center).padding(24.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        Text(
                            when {
                                !connected -> "Your PC isn't connected. Waiting…"
                                late -> "The picture of the game didn't come. Is the game still open on your PC?"
                                else -> "Getting a picture of ${offer.title}…"
                            },
                            color = MaterialTheme.colorScheme.onBackground,
                            textAlign = TextAlign.Center,
                        )
                        if (late && connected) FilledTonalButton(onClick = { asked++ }) { Text("Try again") }
                    }
                } else {
                    MapPicture(
                        picture, map, selected,
                        onMap = { map = it },
                        onSelect = { selected = it },
                        onDragging = { dragging = it },
                    )
                    val control = map[selected]
                    if (control != null && !dragging) {
                        ControlPanel(
                            control,
                            wide = picture.width >= picture.height,
                            used = map.usedPads,
                            onPad = { map = map.setPad(control.id, it) },
                            onSize = { map = map.resize(control.id, it) },
                            onDelete = {
                                map = map.remove(control.id)
                                selected = null
                            },
                        )
                    } else if (map.controls.isEmpty()) {
                        Text(
                            "Add a button, then drag it onto the button in the game.",
                            Modifier.align(Alignment.Center).background(MaterialTheme.colorScheme.surface, RoundedCornerShape(12.dp)).padding(16.dp),
                            color = MaterialTheme.colorScheme.onSurface,
                        )
                    }
                }
            }
        }
        if (asking) {
            PadCard("Save your buttons?", onDismiss = { asking = false }) {
                if (!connected) Text("Your PC isn't connected, so they can't be saved right now.", color = MaterialTheme.colorScheme.onSurfaceVariant)
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp, Alignment.End)) {
                    TextButton(onClick = { asking = false }) { Text("Go on") }
                    TextButton(onClick = close) { Text("Don't save") }
                    Button(onClick = save, enabled = connected) { Text("Save") }
                }
            }
        }
    }
}

@Composable
private fun MapPicture(
    picture: Bitmap,
    map: GameMap,
    selected: String?,
    onMap: (GameMap) -> Unit,
    onSelect: (String?) -> Unit,
    onDragging: (Boolean) -> Unit,
) {
    val image = remember(picture) { picture.asImageBitmap() }
    val words = rememberTextMeasurer()
    val accent = MaterialTheme.colorScheme.primary
    // The gesture below lives longer than one composition and has to see the newest ones.
    val latest = remember { arrayOf<Any?>(map, selected) }
    latest[0] = map
    latest[1] = selected

    Canvas(
        Modifier
            .fillMaxSize()
            .semantics { contentDescription = "Picture of the game with your buttons on it" }
            .pointerInput(picture) {
                val frame = MapFrame(size.width.toFloat(), size.height.toFloat(), picture.width, picture.height)
                val least = 24.dp.toPx()
                val away = HANDLE_AWAY.toPx()
                awaitEachGesture {
                    val down = awaitFirstDown()
                    val before = latest[0] as GameMap
                    val chosen = before[latest[1] as String?]
                    val at = down.position
                    val resizing = chosen != null && (at - handle(frame, chosen, away)).getDistance() <= least
                    val control = if (resizing) chosen else frame.at(before, at.x, at.y, least)
                    onSelect(control?.id)
                    if (control == null) return@awaitEachGesture
                    // The control keeps its place under the finger instead of jumping to it.
                    val offX = frame.x(control) - at.x
                    val offY = frame.y(control) - at.y
                    val offR = frame.r(control) - hypot(offX, offY)
                    var moving = false
                    try {
                        while (true) {
                            val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                            if (!change.pressed) break
                            val to = change.position
                            if (!moving && (to - at).getDistance() < viewConfiguration.touchSlop) continue
                            if (!moving) onDragging(true)
                            moving = true
                            change.consume()
                            val now = latest[0] as GameMap
                            onMap(
                                if (resizing) now.resize(control.id, frame.partR(hypot(to.x - frame.x(control), to.y - frame.y(control)) + offR))
                                else now.move(control.id, frame.partX(to.x + offX), frame.partY(to.y + offY))
                            )
                        }
                    } finally {
                        if (moving) onDragging(false)
                    }
                }
            }
    ) {
        if (size.minDimension <= 0) return@Canvas
        val frame = MapFrame(size.width, size.height, picture.width, picture.height)
        drawImage(
            image,
            dstOffset = IntOffset(frame.left.roundToInt(), frame.top.roundToInt()),
            dstSize = IntSize(frame.width.roundToInt(), frame.height.roundToInt()),
        )
        for (c in map.controls.sortedByDescending { it.r }) drawControl(frame, c, c.id == selected, accent, words)
    }
}

private val HANDLE_AWAY = 14.dp

private fun handle(frame: MapFrame, c: Control, away: Float): Offset {
    val far = (frame.r(c) + away) * DIAGONAL
    return Offset(frame.x(c) + far, frame.y(c) + far)
}

private fun DrawScope.drawControl(frame: MapFrame, c: Control, selected: Boolean, accent: Color, words: TextMeasurer) {
    val centre = Offset(frame.x(c), frame.y(c))
    val r = frame.r(c)
    val color = if (selected) accent else Color.White
    drawCircle(Color.Black.copy(alpha = if (c.kind == ControlKind.LOOK) 0.25f else 0.5f), r, centre)
    // Dark below light: the ring shows on every game.
    drawCircle(Color.Black, r, centre, style = Stroke(4.dp.toPx()))
    drawCircle(color, r, centre, style = Stroke(2.dp.toPx()))
    if (c.kind == ControlKind.STICK) drawCircle(color.copy(alpha = 0.5f), r * 0.35f, centre)
    val text = if (c.kind == ControlKind.LOOK) "Look" else padLabel(c.pad)
    val laid = words.measure(text, TextStyle(color = color, fontSize = 13.sp, fontWeight = FontWeight.Bold))
    val half = laid.size.toSize()
    val place = Offset(centre.x - half.width / 2, centre.y - half.height / 2)
    if (half.width > r * 2) drawRect(Color.Black.copy(alpha = 0.6f), place, Size(half.width, half.height))
    drawText(laid, topLeft = place)
    if (selected) {
        val h = handle(frame, c, HANDLE_AWAY.toPx())
        drawCircle(Color.Black, 11.dp.toPx(), h)
        drawCircle(accent, 9.dp.toPx(), h)
    }
}

/** What the chosen control is. Lies on the side where the control isn't. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun BoxScope.ControlPanel(
    control: Control,
    wide: Boolean,
    used: Set<String>,
    onPad: (String?) -> Unit,
    onSize: (Double) -> Unit,
    onDelete: () -> Unit,
) {
    val place = when {
        wide -> Modifier.align(if (control.x > 0.5) Alignment.CenterStart else Alignment.CenterEnd).fillMaxHeight().width(248.dp)
        else -> Modifier.align(if (control.y > 0.5) Alignment.TopCenter else Alignment.BottomCenter).fillMaxWidth().heightIn(max = 300.dp)
    }
    Column(
        place
            .padding(8.dp)
            .background(MaterialTheme.colorScheme.surface, RoundedCornerShape(16.dp))
            .border(1.dp, MaterialTheme.colorScheme.outline, RoundedCornerShape(16.dp))
            .verticalScroll(rememberScrollState())
            .padding(12.dp),
    ) {
        Text(
            when (control.kind) {
                ControlKind.BUTTON -> "Which controller button presses here?"
                ControlKind.STICK -> "Which stick moves here?"
                ControlKind.LOOK -> "Which stick looks around here?"
            },
            style = MaterialTheme.typography.titleSmall,
            color = MaterialTheme.colorScheme.onSurface,
        )
        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            for (name in control.kind.pads) {
                val mine = control.pad == name
                FilterChip(
                    selected = mine,
                    onClick = { onPad(if (mine) null else name) },
                    label = { Text(if (name in used && !mine) "${padLabel(name)} ·" else padLabel(name)) },
                )
            }
        }
        if (used.any { it in control.kind.pads && it != control.pad }) {
            Text("· is used elsewhere. Choosing it moves it here.", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        Text("Size", Modifier.padding(top = 8.dp), style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurface)
        Slider(
            value = control.r.toFloat(),
            onValueChange = { onSize(it.toDouble()) },
            valueRange = GameMap.SMALLEST.toFloat()..GameMap.LARGEST.toFloat(),
            modifier = Modifier.semantics { contentDescription = "Size" },
        )
        TextButton(onClick = onDelete) { Text("Delete", color = MaterialTheme.colorScheme.error) }
    }
}
