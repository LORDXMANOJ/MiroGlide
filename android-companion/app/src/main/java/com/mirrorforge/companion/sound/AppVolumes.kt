package com.mirrorforge.companion.sound

import android.annotation.SuppressLint
import android.media.AudioAttributes
import android.media.AudioPlaybackConfiguration
import android.os.Binder
import android.os.IBinder
import android.os.Parcel
import org.json.JSONArray
import org.json.JSONObject
import java.io.PrintStream
import java.lang.reflect.Proxy
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Semaphore
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread
import kotlin.system.exitProcess

/**
 * Own volume for each app. Android has no setting for this and a normal app may not do it, so
 * this does not run inside the phone app: MiroGlide starts it over adb, with adb's rights:
 *
 *   CLASSPATH=<this apk> app_process / com.mirrorforge.companion.sound.AppVolumes
 *
 * It turns down the players of an app directly, on top of the phone's volume. A new player starts
 * at full volume, so Android tells it about every change. One JSON object per line.
 * In: {"package": "a.b", "volume": 0.4}. Out: {"apps": [{"package": "a.b", "playing": true}]} on
 * each change. When the PC goes away, every app is back at full volume.
 */
@SuppressLint("PrivateApi", "DiscouragedPrivateApi", "BlockedPrivateApi", "SoonBlockedPrivateApi")
object AppVolumes {
    /** If Android doesn't report changes, look by itself. */
    private const val LOOK_EVERY_MS = 400L
    /** Else only in case something was missed. */
    private const val LOOK_ANYWAY_MS = 30_000L
    private const val STATE_STARTED = 2

    private val wanted = ConcurrentHashMap<String, Float>()
    private val changed = Semaphore(0)
    private val names = HashMap<Int, String?>()
    private val audio = service("audio", "android.media.IAudioService")
    private val packages = service("package", "android.content.pm.IPackageManager")
    /** Player number -> the volume it was given. */
    private var given = HashMap<Int, Float>()

    @JvmStatic
    fun main(args: Array<String>) {
        val out = PrintStream(System.out, true)
        thread(name = "commands", isDaemon = true) {
            runCatching {
                System.`in`.bufferedReader().forEachLine { line ->
                    runCatching {
                        val m = JSONObject(line)
                        wanted[m.getString("package")] = m.getDouble("volume").toFloat().coerceIn(0f, 1f)
                        changed.release()
                    }
                }
            }
            // The PC is gone.
            wanted.keys.forEach { wanted[it] = 1f }
            runCatching { look() }
            exitProcess(0)
        }
        val told = runCatching { listen() }.isSuccess
        var sent = ""
        while (true) {
            val line = try {
                look()
            } catch (e: Exception) {
                val cause = generateSequence<Throwable>(e) { it.cause }.last()
                out.println(JSONObject().put("error", "${cause.javaClass.simpleName}: ${cause.message}"))
                exitProcess(1)
            }
            if (line != sent) out.println(line)
            sent = line
            changed.tryAcquire(if (told) LOOK_ANYWAY_MS else LOOK_EVERY_MS, TimeUnit.MILLISECONDS)
            changed.drainPermits()
        }
    }

    /** Android calls this binder whenever a player starts, stops, comes or goes. */
    private fun listen() {
        val binder = object : Binder() {
            override fun onTransact(code: Int, data: Parcel, reply: Parcel?, flags: Int): Boolean {
                if (code !in FIRST_CALL_TRANSACTION..LAST_CALL_TRANSACTION) return super.onTransact(code, data, reply, flags)
                changed.release()
                return true
            }
        }
        val type = Class.forName("android.media.IPlaybackConfigDispatcher")
        val callback = Proxy.newProxyInstance(type.classLoader, arrayOf(type)) { _, method, _ ->
            if (method.name == "asBinder") binder else null
        }
        audio.javaClass.getMethod("registerPlaybackCallback", type).invoke(audio, callback)
    }

    /** Gives each player its volume and returns who has one right now. */
    @Synchronized
    private fun look(): String {
        val now = HashMap<Int, Float>()
        val apps = sortedMapOf<String, Boolean>()
        for (player in players()) {
            if (player.audioAttributes.usage !in SOUNDS) continue
            val name = nameOf(call(player, "getClientUid") as Int) ?: continue
            val playing = call(player, "getPlayerState") as Int == STATE_STARTED
            apps[name] = playing || apps[name] == true
            val volume = wanted[name] ?: continue
            val id = call(player, "getPlayerInterfaceId") as Int
            if (given[id] != volume) {
                val proxy = call(player, "getPlayerProxy") ?: continue
                proxy.javaClass.getMethod("setVolume", Float::class.javaPrimitiveType).invoke(proxy, volume)
            }
            now[id] = volume
        }
        given = now
        val list = JSONArray()
        apps.forEach { (name, playing) -> list.put(JSONObject().put("package", name).put("playing", playing)) }
        return JSONObject().put("apps", list).toString()
    }

    private fun players(): List<AudioPlaybackConfiguration> =
        (call(audio, "getActivePlaybackConfigurations") as List<*>).filterIsInstance<AudioPlaybackConfiguration>()

    private fun nameOf(uid: Int): String? = names.getOrPut(uid) {
        // System programs share numbers below 10000; they are not apps.
        if (uid % 100_000 < 10_000) return@getOrPut null
        @Suppress("UNCHECKED_CAST")
        (packages.javaClass.getMethod("getPackagesForUid", Int::class.javaPrimitiveType).invoke(packages, uid) as? Array<String>)
            ?.firstOrNull()
    }

    private fun call(target: Any, name: String): Any? = target.javaClass.getMethod(name).invoke(target)

    private fun service(name: String, type: String): Any {
        val binder = Class.forName("android.os.ServiceManager").getMethod("getService", String::class.java).invoke(null, name)
        return Class.forName("$type\$Stub").getMethod("asInterface", IBinder::class.java).invoke(null, binder)!!
    }

    private val SOUNDS = setOf(AudioAttributes.USAGE_MEDIA, AudioAttributes.USAGE_GAME, AudioAttributes.USAGE_UNKNOWN)
}
