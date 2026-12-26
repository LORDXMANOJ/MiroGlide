package com.mirrorforge.companion.network.models

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

enum class ConnectionState {
    DISCONNECTED,
    CONNECTING,
    CONNECTED,
    ERROR
}

enum class MessageType {
    HANDSHAKE,
    TELEMETRY,
    NOTIFICATION,
    CLIPBOARD_PUSH,
    GAMEPAD_BUTTON,
    PING,
    PONG,
    DISCONNECT
}

@Serializable
data class DeviceTelemetry(
    @SerialName("device_id") val deviceId: String = "",
    @SerialName("manufacturer") val manufacturer: String = "",
    @SerialName("model") val model: String = "",
    @SerialName("android_version") val androidVersion: String = "",
    val sdkInt: Int = 0,
    @SerialName("build_number") val buildNumber: String = "",
    val securityPatch: String = "",
    @SerialName("battery_percent") val batteryLevel: Int = 0,
    @SerialName("is_charging") val isCharging: Boolean = false,
    @SerialName("battery_temperature") val batteryTemperatureC: Float = 0f,
    @SerialName("battery_health") val batteryHealth: String = "Good",
    @SerialName("battery_voltage_mv") val batteryVoltageMv: Int = 0,
    @SerialName("cpu_usage_percent") val cpuUsagePercent: Float = 0f,
    @SerialName("ram_used_mb") val usedRamMb: Long = 0,
    @SerialName("ram_total_mb") val totalRamMb: Long = 0,
    val freeStorageMb: Long = 0,
    val totalStorageMb: Long = 0,
    @SerialName("storage_used_gb") val storageUsedGb: Float = 0f,
    @SerialName("storage_total_gb") val storageTotalGb: Float = 0f,
    @SerialName("wifi_ssid") val wifiSsid: String = "",
    @SerialName("wifi_rssi_dbm") val wifiRssi: Int = 0,
    @SerialName("ip_address") val ipAddress: String = "",
    val linkSpeedMbps: Int = 0,
    val wifiFrequencyMhz: Int = 0,
    @SerialName("timestamp") val timestamp: Long = System.currentTimeMillis() / 1000
)

@Serializable
data class DiscoveredDesktop(
    val name: String,
    val ip: String,
    val port: Int,
    val version: String = "1.0.0"
)

@Serializable
data class CompanionMessage(
    val type: MessageType,
    val payload: String? = null
)

@Serializable
data class PairingResponse(
    val success: Boolean,
    val message: String? = null
)

@Serializable
data class NotificationPacket(
    val id: String,
    val package_name: String,
    val app_name: String,
    val title: String,
    val text: String,
    val timestamp: Long,
    val is_ongoing: Boolean
)

@Serializable
data class ClipboardPacket(
    val text: String,
    val source: String
)

@Serializable
data class HandshakePacket(
    val device_id: String,
    val device_name: String,
    val companion_version: String,
    val token: String
)

@Serializable
data class GamepadButtonPacket(
    val button: String,
    val pressed: Boolean
)

/** A game from the PC library. The PC only shares names and ids, never paths. */
data class PcGameSummary(
    val id: String,
    val name: String
)

data class PcLaunchResult(
    val ok: Boolean,
    val message: String
)

@Serializable
data class InboundMessage(
    val type: String,
    val data: String? = null,
    val status: String? = null,
    val text: String? = null
)
