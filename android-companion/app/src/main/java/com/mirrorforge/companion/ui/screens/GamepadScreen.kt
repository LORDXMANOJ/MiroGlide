package com.mirrorforge.companion.ui.screens

import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import com.mirrorforge.companion.games.FullScreen
import com.mirrorforge.companion.games.Games
import com.mirrorforge.companion.games.PadBits
import com.mirrorforge.companion.games.PadCard
import com.mirrorforge.companion.games.PadState
import com.mirrorforge.companion.games.PadTheme
import com.mirrorforge.companion.games.PadView
import com.mirrorforge.companion.games.findActivity
import com.mirrorforge.companion.network.models.ConnectionState
import com.mirrorforge.companion.network.models.PcLaunchResult
import com.mirrorforge.companion.ui.viewmodels.MainUiState
import kotlinx.coroutines.flow.SharedFlow

private enum class PadOverlay { NONE, LEAVE, MENU }

/**
 * An Xbox controller that fills the screen. Everything is let go when it is left, paused or
 * covered, and whenever [releases] changes. Going back asks first: it happens by accident.
 *
 * @param used pad names the game's own map uses, see [PadView.used].
 * @param onSetUp opens the key mapper; null if there is nothing to set up.
 */
@Composable
fun ControllerScreen(
    title: String,
    note: String,
    used: Set<String>?,
    releases: Int,
    onState: (PadState) -> Unit,
    onSetUp: (() -> Unit)?,
    onLeave: () -> Unit,
    menu: @Composable ColumnScope.(close: () -> Unit) -> Unit = {},
) {
    FullScreen()
    val context = LocalContext.current
    var overlay by remember { mutableStateOf(PadOverlay.NONE) }
    val send by rememberUpdatedState(onState)
    val pad = remember { PadView(context, onState = { send(it) }, onMenu = { overlay = PadOverlay.MENU }) }

    LaunchedEffect(releases, overlay) { pad.release() }
    DisposableEffect(pad) {
        val lifecycle = (context.findActivity() as? ComponentActivity)?.lifecycle
        val observer = LifecycleEventObserver { _, event -> if (event == Lifecycle.Event.ON_PAUSE) pad.release() }
        lifecycle?.addObserver(observer)
        onDispose {
            lifecycle?.removeObserver(observer)
            pad.release()
        }
    }
    BackHandler { overlay = if (overlay == PadOverlay.NONE) PadOverlay.LEAVE else PadOverlay.NONE }

    Box(Modifier.fillMaxSize()) {
        AndroidView(
            factory = { pad },
            update = {
                it.title = title
                it.note = note
                it.used = used
            },
            modifier = Modifier.fillMaxSize(),
        )
        val close = { overlay = PadOverlay.NONE }
        when (overlay) {
            PadOverlay.NONE -> Unit
            PadOverlay.LEAVE -> PadCard("Leave the controller?", close) {
                Text("The game goes on without it.", color = MaterialTheme.colorScheme.onSurfaceVariant)
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp, Alignment.End)) {
                    TextButton(onClick = onLeave) { Text("Leave") }
                    Button(onClick = close) { Text("Stay") }
                }
            }
            PadOverlay.MENU -> PadCard(title.ifEmpty { "Controller" }, close) {
                Button(onClick = close, Modifier.fillMaxWidth()) { Text("Go on playing") }
                if (onSetUp != null) {
                    OutlinedButton(
                        onClick = {
                            close()
                            onSetUp()
                        },
                        Modifier.fillMaxWidth(),
                    ) { Text("Set up buttons") }
                }
                menu(close)
                TextButton(onClick = onLeave, Modifier.fillMaxWidth()) { Text("Leave the controller") }
            }
        }
    }
}

/**
 * The companion's own "Console" tab. Plays the game MiroGlide offers; with the older
 * MirrorForge on the PC (paired on the Pairing tab) it presses the buttons that one knows.
 */
@Composable
fun GamepadScreen(
    state: MainUiState,
    launchResults: SharedFlow<PcLaunchResult>,
    onButton: (button: String, pressed: Boolean) -> Unit,
    onRequestGames: () -> Unit,
    onLaunchGame: (id: String) -> Unit,
    onExit: () -> Unit,
) {
    val games by Games.state.collectAsState()
    val offer = games.offer
    val paired = state.connectionState == ConnectionState.CONNECTED
    var status by remember { mutableStateOf("") }
    val old = remember { OldPresses() }

    val context = LocalContext.current
    DisposableEffect(Unit) {
        val screen = Any()
        val lifecycle = (context.findActivity() as? ComponentActivity)?.lifecycle
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_START) Games.opened(screen)
            if (event == Lifecycle.Event.ON_STOP) Games.left(screen)
        }
        lifecycle?.addObserver(observer) // tells about ON_START at once if it was before
        onDispose {
            lifecycle?.removeObserver(observer)
            Games.left(screen)
        }
    }
    LaunchedEffect(paired) { if (paired) onRequestGames() }
    LaunchedEffect(launchResults) { launchResults.collect { status = it.message } }

    PadTheme {
        ControllerScreen(
            title = offer?.title ?: "Phone controller",
            note = when {
                offer != null && games.connected -> ""
                paired -> status
                else -> "Open a game in MiroGlide on your PC"
            },
            used = offer?.map?.usedPads?.takeIf { it.isNotEmpty() && !offer.onPc },
            releases = games.releases,
            onState = {
                Games.current?.play(it)
                // Never both: the PC would press everything twice.
                old.update(if (Games.state.value.offer == null) it else PadState.NEUTRAL, onButton)
            },
            onSetUp = null,
            onLeave = onExit,
        ) { close ->
            if (offer == null && paired) {
                for (game in state.pcGames) {
                    OutlinedButton(
                        onClick = {
                            status = "Starting ${game.name}…"
                            onLaunchGame(game.id)
                            close()
                        },
                        Modifier.fillMaxWidth(),
                    ) { Text("Start ${game.name}") }
                }
                TextButton(onClick = onRequestGames, Modifier.fillMaxWidth()) { Text("Look for games again") }
            }
        }
    }
}

/** The older MirrorForge hears of each button on its own and knows no sticks. */
private class OldPresses {
    private var down = emptySet<String>()

    fun update(state: PadState, onButton: (String, Boolean) -> Unit) {
        val now = buildSet {
            for ((name, button) in NAMES) if (state.buttons and PadBits.of.getValue(name) != 0) add(button)
            if (state.lt > 0) add("l2")
            if (state.rt > 0) add("r2")
        }
        for (button in down - now) onButton(button, false)
        for (button in now - down) onButton(button, true)
        down = now
    }

    private companion object {
        val NAMES = mapOf(
            "a" to "a", "b" to "b", "x" to "x", "y" to "y", "lb" to "l1", "rb" to "r1", "back" to "select", "start" to "start",
            "up" to "dpad_up", "down" to "dpad_down", "left" to "dpad_left", "right" to "dpad_right",
        )
    }
}
