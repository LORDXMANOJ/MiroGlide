package com.mirrorforge.companion.network

import android.content.Context
import android.os.Build
import com.mirrorforge.companion.network.models.CompanionMessage
import com.mirrorforge.companion.network.models.ConnectionState
import com.mirrorforge.companion.network.models.DeviceTelemetry
import com.mirrorforge.companion.network.models.GamepadButtonPacket
import com.mirrorforge.companion.network.models.HandshakePacket
import com.mirrorforge.companion.network.models.MessageType
import com.mirrorforge.companion.network.models.NotificationPacket
import com.mirrorforge.companion.network.models.PcGameSummary
import com.mirrorforge.companion.network.models.PcLaunchResult
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonObject
import org.json.JSONObject
import java.io.BufferedReader
import java.io.InputStreamReader
import java.io.PrintWriter
import java.net.InetSocketAddress
import java.net.Socket
import java.util.concurrent.Executors

class CompanionSocketClient private constructor() {

    companion object {
        @Volatile
        private var instance: CompanionSocketClient? = null

        fun getInstance(): CompanionSocketClient {
            return instance ?: synchronized(this) {
                instance ?: CompanionSocketClient().also { instance = it }
            }
        }
    }

    private val json = Json { ignoreUnknownKeys = true }
    private var socket: Socket? = null
    private var writer: PrintWriter? = null
    private var reader: BufferedReader? = null

    private val _connectionState = MutableStateFlow(ConnectionState.DISCONNECTED)
    val connectionState: StateFlow<ConnectionState> = _connectionState.asStateFlow()

    private val _incomingMessages = MutableSharedFlow<CompanionMessage>(extraBufferCapacity = 64)
    val incomingMessages: SharedFlow<CompanionMessage> = _incomingMessages.asSharedFlow()

    private val _pcGames = MutableStateFlow<List<PcGameSummary>>(emptyList())
    val pcGames: StateFlow<List<PcGameSummary>> = _pcGames.asStateFlow()

    private val _launchResults = MutableSharedFlow<PcLaunchResult>(extraBufferCapacity = 8)
    val launchResults: SharedFlow<PcLaunchResult> = _launchResults.asSharedFlow()

    private var clientScope = CoroutineScope(Dispatchers.IO + SupervisorJob())

    // Gamepad events must reach the PC in the order they happened; a release
    // overtaking its press on the shared IO pool would leave a key stuck down.
    private val orderedWriteDispatcher = Executors.newSingleThreadExecutor().asCoroutineDispatcher()

    suspend fun connect(host: String, port: Int, pinOrToken: String): Boolean = withContext(Dispatchers.IO) {
        disconnect()
        clientScope = CoroutineScope(Dispatchers.IO + SupervisorJob())
        _connectionState.value = ConnectionState.CONNECTING

        try {
            val s = Socket()
            s.connect(InetSocketAddress(host, port), 4000)
            socket = s
            writer = PrintWriter(s.getOutputStream(), true)
            reader = BufferedReader(InputStreamReader(s.getInputStream()))

            val deviceId = com.mirrorforge.companion.util.DeviceIdentifier.deviceId
            val deviceName = com.mirrorforge.companion.util.DeviceIdentifier.deviceName

            val handshakeObj = buildJsonObject {
                put("type", "Handshake")
                putJsonObject("data") {
                    put("device_id", deviceId)
                    put("device_name", deviceName)
                    put("companion_version", "1.0.0")
                    put("token", pinOrToken)
                }
            }.toString()

            writer?.println(handshakeObj)
            writer?.flush()
            _connectionState.value = ConnectionState.CONNECTED

            // Launch listener loop
            clientScope.launch {
                listenLoop()
            }
            true
        } catch (e: Exception) {
            e.printStackTrace()
            _connectionState.value = ConnectionState.ERROR
            false
        }
    }

    private suspend fun listenLoop() = withContext(Dispatchers.IO) {
        try {
            while (isActive && socket?.isConnected == true && !socket!!.isClosed) {
                val line = reader?.readLine() ?: break
                if (line.isNotBlank()) {
                    handleIncomingLine(line)
                }
            }
        } catch (_: Exception) {
        } finally {
            _connectionState.value = ConnectionState.DISCONNECTED
        }
    }

    private fun handleIncomingLine(line: String) {
        try {
            val jsonObject = JSONObject(line)
            val typeStr = jsonObject.optString("type", "")

            when (typeStr) {
                "Clipboard" -> {
                    val data = jsonObject.optJSONObject("data")
                    val text = data?.optString("text") ?: jsonObject.optString("text", "")
                    if (text.isNotBlank()) {
                        _incomingMessages.tryEmit(
                            CompanionMessage(type = MessageType.CLIPBOARD_PUSH, payload = text)
                        )
                    }
                }
                "Ping" -> {
                    _incomingMessages.tryEmit(CompanionMessage(type = MessageType.PING))
                }
                "Pong" -> {
                    _incomingMessages.tryEmit(CompanionMessage(type = MessageType.PONG))
                }
                "HandshakeAck" -> {
                    _connectionState.value = ConnectionState.CONNECTED
                }
                "PcGames" -> {
                    val games = jsonObject.optJSONObject("data")?.optJSONArray("games")
                    val list = buildList {
                        if (games != null) {
                            for (i in 0 until games.length()) {
                                val g = games.optJSONObject(i) ?: continue
                                add(PcGameSummary(id = g.optString("id"), name = g.optString("name")))
                            }
                        }
                    }
                    _pcGames.value = list
                }
                "PcGameLaunched" -> {
                    val data = jsonObject.optJSONObject("data")
                    _launchResults.tryEmit(
                        PcLaunchResult(
                            ok = data?.optBoolean("ok") ?: false,
                            message = data?.optString("message").orEmpty()
                        )
                    )
                }
            }
        } catch (_: Exception) {}
    }

    fun sendTelemetry(telemetry: DeviceTelemetry) {
        clientScope.launch {
            try {
                val dataObj = JSONObject().apply {
                    put("device_id", telemetry.deviceId)
                    put("manufacturer", telemetry.manufacturer)
                    put("model", telemetry.model)
                    put("android_version", telemetry.androidVersion)
                    put("build_number", telemetry.buildNumber)
                    put("battery_percent", telemetry.batteryLevel)
                    put("is_charging", telemetry.isCharging)
                    put("battery_temperature", telemetry.batteryTemperatureC.toDouble())
                    put("battery_health", telemetry.batteryHealth)
                    put("battery_voltage_mv", telemetry.batteryVoltageMv)
                    put("cpu_usage_percent", telemetry.cpuUsagePercent.toDouble())
                    put("ram_used_mb", telemetry.usedRamMb)
                    put("ram_total_mb", telemetry.totalRamMb)
                    put("storage_used_gb", telemetry.storageUsedGb.toDouble())
                    put("storage_total_gb", telemetry.storageTotalGb.toDouble())
                    put("wifi_ssid", telemetry.wifiSsid)
                    put("wifi_rssi_dbm", telemetry.wifiRssi)
                    put("ip_address", telemetry.ipAddress)
                    put("timestamp", telemetry.timestamp)
                }

                val payload = JSONObject().apply {
                    put("type", "Telemetry")
                    put("data", dataObj)
                }.toString()

                writer?.println(payload)
                writer?.flush()
            } catch (_: Exception) {}
        }
    }

    fun sendNotification(notification: NotificationPacket) {
        clientScope.launch {
            try {
                val payload = buildJsonObject {
                    put("type", "Notification")
                    putJsonObject("data") {
                        put("id", notification.id)
                        put("package_name", notification.package_name)
                        put("app_name", notification.app_name)
                        put("title", notification.title)
                        put("text", notification.text)
                        put("timestamp", notification.timestamp)
                        put("is_ongoing", notification.is_ongoing)
                    }
                }.toString()
                writer?.println(payload)
                writer?.flush()
            } catch (_: Exception) {}
        }
    }

    fun sendClipboard(text: String) {
        clientScope.launch {
            try {
                val payload = buildJsonObject {
                    put("type", "Clipboard")
                    putJsonObject("data") {
                        put("text", text)
                        put("source", "android")
                    }
                }.toString()
                writer?.println(payload)
                writer?.flush()
            } catch (_: Exception) {}
        }
    }

    fun requestPcGames() {
        clientScope.launch {
            try {
                writer?.println("""{"type":"RequestPcGames"}""")
                writer?.flush()
            } catch (_: Exception) {}
        }
    }

    fun launchPcGame(id: String) {
        clientScope.launch(orderedWriteDispatcher) {
            try {
                val payload = buildJsonObject {
                    put("type", "LaunchPcGame")
                    putJsonObject("data") { put("id", id) }
                }.toString()
                writer?.println(payload)
                writer?.flush()
            } catch (_: Exception) {}
        }
    }

    fun sendGamepadButton(button: String, pressed: Boolean) {
        clientScope.launch(orderedWriteDispatcher) {
            try {
                val payload = buildJsonObject {
                    put("type", "GamepadButton")
                    putJsonObject("data") {
                        put("button", button)
                        put("pressed", pressed)
                    }
                }.toString()
                writer?.println(payload)
                writer?.flush()
            } catch (_: Exception) {}
        }
    }

    fun sendMessage(message: CompanionMessage) {
        clientScope.launch {
            try {
                val typeName = when (message.type) {
                    MessageType.PING -> "Ping"
                    MessageType.PONG -> "Pong"
                    MessageType.DISCONNECT -> "Disconnect"
                    else -> message.type.name
                }
                val payload = buildJsonObject {
                    put("type", typeName)
                    message.payload?.let { put("data", it) }
                }.toString()
                writer?.println(payload)
                writer?.flush()
            } catch (_: Exception) {}
        }
    }

    fun disconnect() {
        clientScope.cancel()
        try {
            socket?.close()
        } catch (_: Exception) {}
        socket = null
        writer = null
        reader = null
        _connectionState.value = ConnectionState.DISCONNECTED
    }
}
