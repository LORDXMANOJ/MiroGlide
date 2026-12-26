package com.mirrorforge.companion.games

import android.content.Context
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.lifecycleScope
import com.mirrorforge.companion.ui.screens.ControllerScreen
import kotlinx.coroutines.launch

/**
 * The controller, and the key mapper for phone games. The notification opens it, so it works
 * with the companion's own screen closed. It goes away by itself when the game is closed.
 */
class ControllerActivity : ComponentActivity() {
    private var mapper by mutableStateOf(false)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        mapper = (savedInstanceState ?: intent.extras)?.getBoolean(MAPPER) == true
        lifecycleScope.launch {
            var game: String? = null
            Games.state.collect {
                val now = it.offer?.game ?: return@collect finishAndRemoveTask()
                if (game != null && game != now) mapper = false
                game = now
            }
        }
        setContent {
            PadTheme {
                val state by Games.state.collectAsState()
                val offer = state.offer ?: return@PadTheme
                key(offer.game) {
                    if (mapper && !offer.onPc) {
                        MapperScreen(offer, state.picture?.bitmap, state.connected, onClose = { mapper = false })
                    } else {
                        ControllerScreen(
                            title = offer.title,
                            note = if (state.connected) "" else "Your PC isn't connected. Waiting…",
                            used = offer.map?.usedPads?.takeIf { it.isNotEmpty() && !offer.onPc },
                            releases = state.releases,
                            onState = { Games.current?.play(it) },
                            onSetUp = if (offer.onPc) null else ({ mapper = true }),
                            onLeave = ::finishAndRemoveTask,
                        )
                    }
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        mapper = intent.getBooleanExtra(MAPPER, false)
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putBoolean(MAPPER, mapper)
    }

    override fun onStart() {
        super.onStart()
        Games.opened(this)
    }

    override fun onPause() {
        Games.current?.play(PadState.NEUTRAL)
        super.onPause()
    }

    override fun onStop() {
        Games.left(this)
        super.onStop()
    }

    companion object {
        private const val MAPPER = "mapper"

        fun intent(context: Context, mapper: Boolean): Intent = Intent(context, ControllerActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            .putExtra(MAPPER, mapper)
    }
}
