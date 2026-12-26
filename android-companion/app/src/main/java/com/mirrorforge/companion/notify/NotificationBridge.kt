package com.mirrorforge.companion.notify

import android.net.LocalServerSocket
import android.net.LocalSocket
import android.os.Handler
import android.os.HandlerThread
import android.util.Log
import com.mirrorforge.companion.service.CompanionNotificationListener
import org.json.JSONObject
import java.io.BufferedReader
import java.io.InputStreamReader
import java.util.concurrent.atomic.AtomicInteger

/**
 * The phone's end of the connection to MiroGlide on the PC: notifications, calls, music,
 * volumes and app icons.
 *
 * Lives in the app process that Android keeps running for [CompanionNotificationListener], so
 * it works with the companion's own screen closed. Same transport as the Glide cursor: an
 * abstract local socket that the PC reaches with
 * `adb forward tcp:N localabstract:mirrorforge_notify`. Nothing listens on the network.
 *
 * Who may talk to whom:
 *  - only adb (shell uid 2000) or root may connect, so other apps can't read notifications;
 *  - the PC first hands a one-time token to [BridgeReceiver], which only adb can reach, and
 *    this side sends it back in "hello". Another app that grabbed the socket name can't know
 *    it, so the PC never talks to an impostor.
 *
 * One JSON object per line. Phone to PC: hello, icon, iconsDone, posted, synced, removed, call,
 * callEnded, media, art, volume, widget, widgetOpens, widgetKinds, padOpen, padClosed, padState,
 * mapPictureAsk, mapSave, result, pong. PC to phone: ping, dismiss, icons, widgets, widgetTap,
 * widgetKinds, pad, padOff, rumble, mapPicture, and (answered with "result") reply, call, media, open. Notification text is never logged.
 */
object NotificationBridge {
    private const val SOCKET_NAME = "mirrorforge_notify"
    private const val PROTOCOL = 2
    private const val TAG = "NotificationBridge"
    private const val SHELL_UID = 2000
    /** A PC that stopped reading must not make this app pile up messages. */
    private const val MAX_QUEUED = 1000

    @Volatile private var service: CompanionNotificationListener? = null
    @Volatile private var token: String? = null
    @Volatile private var client: Client? = null
    private var acceptThread: Thread? = null

    private val writer by lazy { Handler(HandlerThread("notify-writer").apply { start() }.looper) }

    fun setToken(value: String) {
        token = value
        ensureServer()
    }

    fun attach(listener: CompanionNotificationListener) {
        service = listener
        ensureServer()
        client?.let { hello(it) }
    }

    fun detach(listener: CompanionNotificationListener) {
        if (service !== listener) return
        service = null
        client?.let { hello(it) }
    }

    /** Sends one message to the PC, if it is connected. */
    fun send(message: JSONObject) {
        client?.send(message)
    }

    /** True the first time this connection meets [pkg]: its icon goes out once. */
    fun needsIcon(pkg: String): Boolean = client?.icons?.add(pkg) == true

    /** Created once per process and never closed, see GlideCursorService. */
    @Synchronized
    private fun ensureServer() {
        if (acceptThread != null) return
        val server = try {
            LocalServerSocket(SOCKET_NAME)
        } catch (e: Exception) {
            Log.e(TAG, "cannot open socket", e)
            return
        }
        acceptThread = Thread({
            while (true) {
                val socket = try { server.accept() } catch (e: Exception) { continue }
                val uid = runCatching { socket.peerCredentials.uid }.getOrDefault(-1)
                if (uid != SHELL_UID && uid != 0) {
                    Log.w(TAG, "rejected connection from uid $uid")
                    runCatching { socket.close() }
                    continue
                }
                val next = Client(socket)
                client?.close() // the newest PC connection wins (USB <-> Wi-Fi)
                client = next
                Thread({ next.read() }, "notify-reader").apply { isDaemon = true; start() }
                hello(next)
            }
        }, "notify-accept").apply { isDaemon = true; start() }
    }

    private fun hello(c: Client) {
        val listener = service
        c.send(
            JSONObject()
                .put("type", "hello")
                .put("version", PROTOCOL)
                .put("token", token ?: "")
                .put("access", listener != null)
        )
        listener?.sendAll()
        listener?.games?.connected()
    }

    private fun onCommand(message: JSONObject) {
        val listener = service
        when (message.optString("type")) {
            "ping" -> send(JSONObject().put("type", "pong"))
            "dismiss" -> listener?.dismiss(message.optString("key"))
            "icons" -> listener?.sendIcons(message.optJSONObject("have") ?: JSONObject())
            "widgets" -> listener?.widgets?.set(message.optJSONArray("want"))
            "widgetTap" -> listener?.widgets?.tap(message.optString("key"), message.optDouble("x", 0.5), message.optDouble("y", 0.5))
            "widgetKinds" -> listener?.widgets?.sendKinds()
            "pad", "padOff", "rumble", "mapPicture" -> listener?.games?.receive(message)
            "reply" -> answer(message) { it.reply(message.optString("key"), message.optString("text")) }
            "call" -> answer(message) { it.call(message.optString("key"), message.optString("action")) }
            "media" -> answer(message) {
                it.media(message.optInt("session"), message.optString("action"), message.optLong("position"))
            }
            "open" -> answer(message) { it.open(message.optString("key"), message.optInt("display", -1)) }
        }
    }

    /** Runs [action] and tells the PC what came of it: null, or what went wrong. */
    private fun answer(message: JSONObject, action: (CompanionNotificationListener) -> String?) {
        val listener = service
        val error = if (listener == null) "off" else action(listener)
        send(
            JSONObject()
                .put("type", "result")
                .put("id", message.optLong("id"))
                .put("error", error ?: JSONObject.NULL)
        )
    }

    private class Client(private val socket: LocalSocket) {
        val icons: MutableSet<String> = java.util.concurrent.ConcurrentHashMap.newKeySet()
        private val queued = AtomicInteger()

        fun send(message: JSONObject) {
            if (queued.incrementAndGet() > MAX_QUEUED) {
                close()
                return
            }
            writer.post {
                queued.decrementAndGet()
                try {
                    socket.outputStream.write((message.toString() + "\n").toByteArray())
                    socket.outputStream.flush()
                } catch (_: Exception) {
                    close()
                }
            }
        }

        fun read() {
            try {
                BufferedReader(InputStreamReader(socket.inputStream)).use { reader ->
                    while (true) {
                        val line = reader.readLine() ?: break
                        val message = runCatching { JSONObject(line) }.getOrNull() ?: continue
                        onCommand(message)
                    }
                }
            } catch (_: Exception) {
            } finally {
                close()
            }
        }

        fun close() {
            if (client === this) {
                client = null
                service?.widgets?.set(null) // nobody looks at them
                service?.games?.lost()
            }
            // shutdown first: close() alone doesn't wake a blocked read or write
            runCatching { socket.shutdownInput() }
            runCatching { socket.shutdownOutput() }
            runCatching { socket.close() }
        }
    }
}
