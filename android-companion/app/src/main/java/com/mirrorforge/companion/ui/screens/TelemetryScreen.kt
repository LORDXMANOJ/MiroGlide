package com.mirrorforge.companion.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowBack
import androidx.compose.material.icons.filled.BatteryStd
import androidx.compose.material.icons.filled.Memory
import androidx.compose.material.icons.filled.PhoneAndroid
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Storage
import androidx.compose.material.icons.filled.Wifi
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.mirrorforge.companion.network.models.DeviceTelemetry
import com.mirrorforge.companion.ui.viewmodels.MainUiState

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TelemetryScreen(
    state: MainUiState,
    onBack: () -> Unit,
    onRefresh: () -> Unit
) {
    val telemetry = state.telemetry

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Device Telemetry") },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(imageVector = Icons.Default.ArrowBack, contentDescription = "Back")
                    }
                },
                actions = {
                    IconButton(onClick = onRefresh) {
                        Icon(imageVector = Icons.Default.Refresh, contentDescription = "Refresh")
                    }
                }
            )
        }
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp)
        ) {
            if (telemetry == null) {
                Text("Collecting telemetry...", style = MaterialTheme.typography.bodyLarge)
            } else {
                // Device Hardware & OS
                TelemetrySection(title = "Device & Operating System", icon = Icons.Default.PhoneAndroid) {
                    TelemetryRow("Device", "${telemetry.manufacturer} ${telemetry.model}")
                    TelemetryRow("Android Version", "Android ${telemetry.androidVersion} (API ${telemetry.sdkInt})")
                    TelemetryRow("Build Number", telemetry.buildNumber)
                    TelemetryRow("Security Patch", telemetry.securityPatch)
                }

                // Battery & Power
                TelemetrySection(title = "Power & Thermal", icon = Icons.Default.BatteryStd) {
                    TelemetryRow("Battery Level", "${telemetry.batteryLevel}%")
                    TelemetryRow("Charging Status", if (telemetry.isCharging) "Charging" else "On Battery")
                    TelemetryRow("Battery Temperature", "${telemetry.batteryTemperatureC}°C")
                    TelemetryRow("Battery Voltage", "${telemetry.batteryVoltageMv} mV")
                    TelemetryRow("Battery Health", telemetry.batteryHealth)
                }

                // Memory (RAM)
                TelemetrySection(title = "Memory (RAM)", icon = Icons.Default.Memory) {
                    val ramPct = if (telemetry.totalRamMb > 0) ((telemetry.usedRamMb.toFloat() / telemetry.totalRamMb) * 100).toInt() else 0
                    TelemetryRow("RAM Load", "$ramPct% (${telemetry.usedRamMb} MB / ${telemetry.totalRamMb} MB)")
                    Spacer(modifier = Modifier.height(4.dp))
                    val ramProgress = if (telemetry.totalRamMb > 0) telemetry.usedRamMb.toFloat() / telemetry.totalRamMb else 0f
                    LinearProgressIndicator(
                        progress = { ramProgress.coerceIn(0f, 1f) },
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(8.dp)
                            .clip(RoundedCornerShape(4.dp))
                    )
                }

                // Internal Storage
                TelemetrySection(title = "Internal Storage", icon = Icons.Default.Storage) {
                    val usedStorageMb = telemetry.totalStorageMb - telemetry.freeStorageMb
                    val storagePct = if (telemetry.totalStorageMb > 0) ((usedStorageMb.toFloat() / telemetry.totalStorageMb) * 100).toInt() else 0
                    TelemetryRow("Storage Used", "$storagePct% (${usedStorageMb / 1024} GB / ${telemetry.totalStorageMb / 1024} GB)")
                    Spacer(modifier = Modifier.height(4.dp))
                    val storageProgress = if (telemetry.totalStorageMb > 0) usedStorageMb.toFloat() / telemetry.totalStorageMb else 0f
                    LinearProgressIndicator(
                        progress = { storageProgress.coerceIn(0f, 1f) },
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(8.dp)
                            .clip(RoundedCornerShape(4.dp))
                    )
                }

                // Network & Wi-Fi
                TelemetrySection(title = "Network & Wi-Fi", icon = Icons.Default.Wifi) {
                    TelemetryRow("Wi-Fi SSID", telemetry.wifiSsid)
                    TelemetryRow("IP Address", telemetry.ipAddress)
                    TelemetryRow("Signal Strength", "${telemetry.wifiRssi} dBm")
                    TelemetryRow("Link Speed", "${telemetry.linkSpeedMbps} Mbps")
                    TelemetryRow("Frequency", "${telemetry.wifiFrequencyMhz} MHz")
                }
            }
        }
    }
}

@Composable
fun TelemetrySection(
    title: String,
    icon: ImageVector,
    content: @Composable () -> Unit
) {
    Card(
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceVariant),
        shape = RoundedCornerShape(16.dp),
        modifier = Modifier.fillMaxWidth()
    ) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(imageVector = icon, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
                Spacer(modifier = Modifier.height(8.dp))
                Text(
                    text = "  $title",
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold
                )
            }
            content()
        }
    }
}

@Composable
fun TelemetryRow(label: String, value: String) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween
    ) {
        Text(text = label, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(text = value, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold)
    }
}
