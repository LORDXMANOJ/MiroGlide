package com.mirrorforge.companion.games

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.os.Handler
import android.os.HandlerThread
import android.os.Process
import android.util.Base64
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import org.json.JSONObject
import java.util.Collections
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.locks.LockSupport

/** A game on the PC (or in a PC window) that can be played with the phone as its controller. */
data class Offer(
    /** The phone game's package; for a PC game whatever the PC calls it. */
    val game: String,
    val title: String,
    /** Runs on the PC, so there is nothing to map: it understands a controller. */
    val onPc: Boolean,
    val map: GameMap?,
)

/** A picture of [game] for the key mapper. */
class GamePicture(val game: String, val bitmap: Bitmap)

/**
 * Playing with the phone as an Xbox controller. The connection to the PC hands its messages
 * to [receive] and tells when it comes and goes; what the phone has to say goes out through [send].
 *
 * PC to phone: pad (offers the controller), padOff, rumble, mapPicture.
 * Phone to PC: padOpen, padClosed, padState, mapPictureAsk, mapSave.
 *
 * The controller's screen looks at [state] and calls [current], so it works without this
 * class knowing about screens. Button presses are never logged.
 */
class Games(private val context: Context, private val send: (JSONObject) -> Unit) {

    data class State(
        val offer: Offer? = null,
        val connected: Boolean = false,
        /** Goes up whenever everything has to be let go. */
        val releases: Int = 0,
        val picture: GamePicture? = null,
    )

    private val pad = PadSender(send)
    private val alert = OfferAlert(context)

    init {
        current = this
        alert.hide() // may be left over from a process that was ended
    }

    fun receive(message: JSONObject) {
        when (message.optString("type")) {
            "pad" -> offer(
                Offer(
                    game = message.optString("package"),
                    title = message.optString("title").take(100),
                    onPc = message.optString("mode") == "pc",
                    map = message.optJSONObject("map")?.let { GameMap.read(it.toString()) },
                )
            )
            "padOff" -> takeBack()
            "rumble" -> if (showing) Buzz.rumble(context, message.optInt("strong"), message.optInt("weak"))
            "mapPicture" -> showPicture(message.optString("package"), message.optString("jpeg"))
        }
    }

    /** A PC has just connected and knows nothing yet. */
    @Synchronized
    fun connected() {
        if (_state.value.connected) return
        _state.update { it.copy(connected = true) }
        if (showing) begin()
    }

    /** The PC is gone: nothing may stay pressed, and there is nothing to offer. */
    @Synchronized
    fun lost() {
        Buzz.stop()
        alert.hide()
        pad.forget()
        // An open controller waits for the PC to come back.
        _state.update { State(offer = it.offer.takeIf { showing }, releases = it.releases + 1) }
    }

    fun close() {
        if (current === this) {
            lost()
            current = null
        }
        pad.close()
    }

    @Synchronized
    private fun offer(offer: Offer) {
        val before = _state.value
        _state.update { s -> s.copy(offer = offer, connected = true, picture = s.picture?.takeIf { it.game == offer.game }) }
        val same = before.offer?.let { it.game == offer.game && it.title == offer.title } == true
        when {
            !showing -> alert.show(offer, quiet = same)
            !same || !before.connected -> begin()
        }
    }

    @Synchronized
    private fun takeBack() {
        Buzz.stop()
        alert.hide()
        pad.set(PadState.NEUTRAL)
        _state.update { it.copy(offer = null, picture = null, releases = it.releases + 1) }
    }

    private fun begin() {
        val offer = _state.value.offer ?: return
        pad.begin(message("padOpen", offer))
    }

    @Synchronized
    private fun screenOpened() {
        alert.hide()
        if (_state.value.connected) begin()
    }

    /** The user left the controller. It is offered again, silently, while the game is open. */
    @Synchronized
    private fun screenLeft() {
        Buzz.stop()
        val s = _state.value
        if (s.connected) pad.end(JSONObject().put("type", "padClosed"))
        when {
            !s.connected -> _state.update { it.copy(offer = null, picture = null) }
            s.offer != null -> alert.show(s.offer, quiet = true)
        }
    }

    /** What the fingers do. Returns at once; another thread sends it. */
    fun play(state: PadState) {
        val s = _state.value
        if (showing && s.connected && s.offer != null) pad.set(state)
    }

    fun askPicture() {
        val offer = _state.value.offer ?: return
        send(message("mapPictureAsk", offer))
    }

    fun forgetPicture() = _state.update { it.copy(picture = null) }

    fun saveMap(game: String, map: GameMap) {
        _state.update { s -> if (s.offer?.game == game) s.copy(offer = s.offer.copy(map = map)) else s }
        send(JSONObject().put("type", "mapSave").put("package", game).put("map", JSONObject(map.toJson().toString())))
    }

    private fun message(type: String, offer: Offer) = JSONObject().put("type", type).put("package", offer.game)

    private fun showPicture(game: String, jpeg: String) {
        if (_state.value.offer?.game != game) return
        val bitmap = runCatching {
            val bytes = Base64.decode(jpeg, Base64.DEFAULT)
            val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
            options.inSampleSize = 1
            while (maxOf(options.outWidth, options.outHeight) / options.inSampleSize > LONGEST_PX) options.inSampleSize *= 2
            options.inJustDecodeBounds = false
            BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
        }.getOrNull() ?: return
        _state.update { it.copy(picture = GamePicture(game, bitmap)) }
    }

    companion object {
        private const val LONGEST_PX = 2800
        private val _state = MutableStateFlow(State())
        val state: StateFlow<State> = _state.asStateFlow()

        /** The one the connection uses right now; null while the phone's notification access is off. */
        @SuppressLint("StaticFieldLeak") // a service's, and [close] clears it
        @Volatile
        var current: Games? = null
            private set

        /** The controller screens that can be seen. When one replaces the other, both are for a moment. */
        private val screens = Collections.newSetFromMap(ConcurrentHashMap<Any, Boolean>())
        private val showing get() = screens.isNotEmpty()

        /** [screen] shows the controller now. */
        fun opened(screen: Any) {
            val first = !showing
            if (screens.add(screen) && first) current?.screenOpened()
        }

        fun left(screen: Any) {
            if (screens.remove(screen) && !showing) current?.screenLeft()
        }
    }
}

/** Sends what the controller does from its own thread, in order and never faster than every 4 ms. */
internal class PadSender(private val send: (JSONObject) -> Unit) {
    private val queue = PadQueue(GAP_NANOS)
    private val thread = HandlerThread("pad", Process.THREAD_PRIORITY_URGENT_DISPLAY).apply { start() }
    private val handler = Handler(thread.looper)

    private val flush = Runnable {
        while (true) {
            val wait = queue.waitNanos(System.nanoTime()) ?: break
            // Movements that come in meanwhile replace the waiting one, so the newest goes out.
            if (wait > 0) LockSupport.parkNanos(wait) else queue.take(System.nanoTime())?.let { send(message(it)) }
        }
    }

    fun set(state: PadState) {
        if (queue.offer(state)) handler.post(flush)
    }

    /** [opening] goes out first, then where everything stands: nothing pressed. */
    fun begin(opening: JSONObject) {
        queue.forget()
        handler.post { send(opening) }
        set(PadState.NEUTRAL)
    }

    /** Lets go of everything, then says [closing]. */
    fun end(closing: JSONObject) {
        set(PadState.NEUTRAL)
        handler.post { send(closing) }
    }

    fun forget() = queue.forget()

    fun close() {
        thread.quitSafely()
    }

    private fun message(s: PadState) = JSONObject()
        .put("type", "padState").put("b", s.buttons).put("lt", s.lt).put("rt", s.rt)
        .put("lx", s.lx).put("ly", s.ly).put("rx", s.rx).put("ry", s.ry)

    private companion object {
        const val GAP_NANOS = 4_000_000L
    }
}
