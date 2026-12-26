package com.mirrorforge.companion.telemetry

import android.app.ActivityManager
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.wifi.WifiManager
import android.os.BatteryManager
import android.os.Build
import android.os.Environment
import android.os.StatFs
import com.mirrorforge.companion.network.models.DeviceTelemetry
import com.mirrorforge.companion.util.DeviceIdentifier
import java.io.RandomAccessFile
import java.net.Inet4Address
import java.net.NetworkInterface

class TelemetryCollector(private val context: Context) {

    private val deviceId: String get() = DeviceIdentifier.deviceId

    fun collect(): DeviceTelemetry {
        // Battery Info
        val batteryIntent = context.registerReceiver(
            null,
            IntentFilter(Intent.ACTION_BATTERY_CHANGED)
        )
        val level = batteryIntent?.getIntExtra(BatteryManager.EXTRA_LEVEL, -1) ?: 50
        val scale = batteryIntent?.getIntExtra(BatteryManager.EXTRA_SCALE, -1) ?: 100
        val batteryPct = if (level >= 0 && scale > 0) ((level.toFloat() / scale) * 100).toInt() else 50

        val status = batteryIntent?.getIntExtra(BatteryManager.EXTRA_STATUS, -1) ?: -1
        val isCharging = status == BatteryManager.BATTERY_STATUS_CHARGING ||
                status == BatteryManager.BATTERY_STATUS_FULL

        val tempRaw = batteryIntent?.getIntExtra(BatteryManager.EXTRA_TEMPERATURE, 0) ?: 0
        val batteryTemp = tempRaw / 10.0f
        val voltageMv = batteryIntent?.getIntExtra(BatteryManager.EXTRA_VOLTAGE, 0) ?: 0

        val healthCode = batteryIntent?.getIntExtra(BatteryManager.EXTRA_HEALTH, BatteryManager.BATTERY_HEALTH_UNKNOWN)
        val healthStr = when (healthCode) {
            BatteryManager.BATTERY_HEALTH_GOOD -> "Good"
            BatteryManager.BATTERY_HEALTH_OVERHEAT -> "Overheat"
            BatteryManager.BATTERY_HEALTH_DEAD -> "Dead"
            BatteryManager.BATTERY_HEALTH_OVER_VOLTAGE -> "Over Voltage"
            else -> "Normal"
        }

        // RAM Info
        val actManager = context.getSystemService(Context.ACTIVITY_SERVICE) as? ActivityManager
        val memInfo = ActivityManager.MemoryInfo()
        actManager?.getMemoryInfo(memInfo)
        val totalRamMb = (memInfo.totalMem / (1024 * 1024))
        val availRamMb = (memInfo.availMem / (1024 * 1024))
        val usedRamMb = (totalRamMb - availRamMb).coerceAtLeast(0)

        // Storage Info
        val stat = StatFs(Environment.getDataDirectory().path)
        val totalBytes = stat.blockCountLong * stat.blockSizeLong
        val availBytes = stat.availableBlocksLong * stat.blockSizeLong
        val totalStorageGb = totalBytes / (1024f * 1024f * 1024f)
        val availStorageGb = availBytes / (1024f * 1024f * 1024f)
        val usedStorageGb = (totalStorageGb - availStorageGb).coerceAtLeast(0f)
        val totalStorageMb = totalBytes / (1024 * 1024)
        val freeStorageMb = availBytes / (1024 * 1024)

        // Wi-Fi Info
        val wifiManager = context.applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
        val connectionInfo = wifiManager?.connectionInfo
        val ssid = connectionInfo?.ssid?.replace("\"", "") ?: "Connected Wi-Fi"
        val rssi = connectionInfo?.rssi ?: -50
        val linkSpeed = connectionInfo?.linkSpeed ?: 0
        val frequency = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.LOLLIPOP) {
            connectionInfo?.frequency ?: 0
        } else {
            0
        }

        val ip = resolveLocalIp()
        val securityPatch = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            Build.VERSION.SECURITY_PATCH
        } else {
            "N/A"
        }

        return DeviceTelemetry(
            deviceId = deviceId,
            manufacturer = Build.MANUFACTURER,
            model = Build.MODEL,
            androidVersion = Build.VERSION.RELEASE,
            sdkInt = Build.VERSION.SDK_INT,
            buildNumber = Build.DISPLAY,
            securityPatch = securityPatch,
            batteryLevel = batteryPct,
            isCharging = isCharging,
            batteryTemperatureC = batteryTemp,
            batteryHealth = healthStr,
            batteryVoltageMv = voltageMv,
            cpuUsagePercent = estimateCpuUsage(),
            usedRamMb = usedRamMb,
            totalRamMb = totalRamMb,
            freeStorageMb = freeStorageMb,
            totalStorageMb = totalStorageMb,
            storageUsedGb = usedStorageGb,
            storageTotalGb = totalStorageGb,
            wifiSsid = ssid,
            wifiRssi = rssi,
            ipAddress = ip,
            linkSpeedMbps = linkSpeed,
            wifiFrequencyMhz = frequency,
            timestamp = System.currentTimeMillis() / 1000
        )
    }

    private fun resolveLocalIp(): String {
        try {
            val interfaces = NetworkInterface.getNetworkInterfaces()
            for (intf in interfaces) {
                val addrs = intf.inetAddresses
                for (addr in addrs) {
                    if (!addr.isLoopbackAddress && addr is Inet4Address) {
                        return addr.hostAddress ?: "127.0.0.1"
                    }
                }
            }
        } catch (_: Exception) {}
        return "127.0.0.1"
    }

    private fun estimateCpuUsage(): Float {
        return try {
            val reader = RandomAccessFile("/proc/stat", "r")
            val load = reader.readLine()
            reader.close()
            val toks = load.split(" +".toRegex())
            if (toks.size >= 5) {
                val idle = toks[4].toLong()
                val total = toks.subList(1, toks.size).fold(0L) { acc, s -> acc + (s.toLongOrNull() ?: 0L) }
                val usage = ((total - idle).toFloat() / total.coerceAtLeast(1L)) * 100f
                usage.coerceIn(0f, 100f)
            } else 15f
        } catch (_: Exception) {
            15f // Fallback nominal value
        }
    }
}
