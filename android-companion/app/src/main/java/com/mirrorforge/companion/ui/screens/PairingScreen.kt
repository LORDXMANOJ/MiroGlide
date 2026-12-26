package com.mirrorforge.companion.ui.screens

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowBack
import androidx.compose.material.icons.filled.Computer
import androidx.compose.material.icons.filled.Key
import androidx.compose.material.icons.filled.QrCode
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Tab
import androidx.compose.material3.TabRow
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.mirrorforge.companion.network.models.ConnectionState
import com.mirrorforge.companion.ui.viewmodels.MainUiState

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PairingScreen(
    state: MainUiState,
    onBack: () -> Unit,
    onStartDiscovery: () -> Unit,
    onConnectManual: (String, Int, String) -> Unit,
    onParsePairingUri: (String) -> Boolean,
    onSetManualHost: (String) -> Unit,
    onSetManualPort: (String) -> Unit,
    onSetManualPin: (String) -> Unit
) {
    var selectedTab by remember { mutableIntStateOf(0) }
    var qrUriInput by remember { mutableStateOf("") }
    val isConnecting = state.connectionState == ConnectionState.CONNECTING

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Pair MirrorForge Desktop") },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(imageVector = Icons.Default.ArrowBack, contentDescription = "Back")
                    }
                }
            )
        }
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
        ) {
            TabRow(selectedTabIndex = selectedTab) {
                Tab(
                    selected = selectedTab == 0,
                    onClick = { selectedTab = 0 },
                    text = { Text("Auto Discover") }
                )
                Tab(
                    selected = selectedTab == 1,
                    onClick = { selectedTab = 1 },
                    text = { Text("Manual / PIN") }
                )
                Tab(
                    selected = selectedTab == 2,
                    onClick = { selectedTab = 2 },
                    text = { Text("QR Code") }
                )
            }

            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .verticalScroll(rememberScrollState())
                    .padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp)
            ) {
                when (selectedTab) {
                    0 -> AutoDiscoverTab(
                        state = state,
                        isConnecting = isConnecting,
                        onRefresh = onStartDiscovery,
                        onSelectHost = { host ->
                            onConnectManual(host.ip, host.port, state.manualPin)
                        }
                    )
                    1 -> ManualPairingTab(
                        state = state,
                        isConnecting = isConnecting,
                        onSetHost = onSetManualHost,
                        onSetPort = onSetManualPort,
                        onSetPin = onSetManualPin,
                        onConnect = {
                            val port = state.manualPort.toIntOrNull() ?: 48842
                            onConnectManual(state.manualHost, port, state.manualPin)
                        }
                    )
                    2 -> QrPairingTab(
                        qrUri = qrUriInput,
                        onUriChanged = { qrUriInput = it },
                        onSubmitUri = {
                            onParsePairingUri(qrUriInput)
                        }
                    )
                }
            }
        }
    }
}

@Composable
fun AutoDiscoverTab(
    state: MainUiState,
    isConnecting: Boolean,
    onRefresh: () -> Unit,
    onSelectHost: (com.mirrorforge.companion.network.models.DiscoveredDesktop) -> Unit
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically
    ) {
        Column {
            Text("LAN Auto-Discovery (mDNS)", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
            Text("Listening for MirrorForge beacons on local network", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        IconButton(onClick = onRefresh) {
            Icon(imageVector = Icons.Default.Refresh, contentDescription = "Scan")
        }
    }

    if (state.discoveredDesktops.isEmpty()) {
        Card(
            colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceVariant),
            shape = RoundedCornerShape(12.dp),
            modifier = Modifier.fillMaxWidth()
        ) {
            Column(modifier = Modifier.padding(20.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Icon(
                    imageVector = Icons.Default.Computer,
                    contentDescription = null,
                    modifier = Modifier.padding(bottom = 8.dp),
                    tint = MaterialTheme.colorScheme.primary
                )
                Text("No MirrorForge instances detected yet", fontWeight = FontWeight.SemiBold)
                Spacer(modifier = Modifier.height(4.dp))
                Text(
                    "Make sure your PC is on the same Wi-Fi and the Companion Server is enabled in MirrorForge.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )
            }
        }
    } else {
        state.discoveredDesktops.forEach { host ->
            Card(
                colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface),
                shape = RoundedCornerShape(12.dp),
                modifier = Modifier
                    .fillMaxWidth()
                    .clickable { onSelectHost(host) }
            ) {
                Row(
                    modifier = Modifier.padding(16.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(imageVector = Icons.Default.Computer, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
                        Spacer(modifier = Modifier.width(12.dp))
                        Column {
                            Text(host.name, fontWeight = FontWeight.Bold)
                            Text("${host.ip}:${host.port}", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                    Button(onClick = { onSelectHost(host) }, enabled = !isConnecting) {
                        Text(if (isConnecting) "Connecting..." else "Connect")
                    }
                }
            }
        }
    }
}

@Composable
fun ManualPairingTab(
    state: MainUiState,
    isConnecting: Boolean,
    onSetHost: (String) -> Unit,
    onSetPort: (String) -> Unit,
    onSetPin: (String) -> Unit,
    onConnect: () -> Unit
) {
    Card(
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceVariant),
        shape = RoundedCornerShape(16.dp),
        modifier = Modifier.fillMaxWidth()
    ) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Text("Direct IP & PIN Connection", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)

            OutlinedTextField(
                value = state.manualHost,
                onValueChange = onSetHost,
                label = { Text("Desktop LAN IP") },
                placeholder = { Text("e.g. 192.168.1.100") },
                modifier = Modifier.fillMaxWidth(),
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number)
            )

            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                OutlinedTextField(
                    value = state.manualPort,
                    onValueChange = onSetPort,
                    label = { Text("Port") },
                    modifier = Modifier.weight(1f),
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number)
                )

                OutlinedTextField(
                    value = state.manualPin,
                    onValueChange = onSetPin,
                    label = { Text("6-digit PIN") },
                    placeholder = { Text("123456") },
                    modifier = Modifier.weight(1f),
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number)
                )
            }

            if (state.errorMessage != null) {
                Text(
                    text = state.errorMessage,
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodyMedium
                )
            }
            if (state.statusMessage != null) {
                Text(
                    text = state.statusMessage,
                    color = MaterialTheme.colorScheme.primary,
                    style = MaterialTheme.typography.bodyMedium
                )
            }

            Button(
                onClick = onConnect,
                modifier = Modifier.fillMaxWidth(),
                enabled = state.manualHost.isNotBlank() && !isConnecting,
                shape = RoundedCornerShape(12.dp)
            ) {
                Icon(imageVector = Icons.Default.Key, contentDescription = null)
                Spacer(modifier = Modifier.width(8.dp))
                val btnText = when {
                    isConnecting -> "Establishing Connection..."
                    state.connectionState == com.mirrorforge.companion.network.models.ConnectionState.CONNECTED -> "Connected! Opening Dashboard..."
                    else -> "Connect to Desktop"
                }
                Text(btnText)
            }
        }
    }
}

@Composable
fun QrPairingTab(
    qrUri: String,
    onUriChanged: (String) -> Unit,
    onSubmitUri: () -> Unit
) {
    Card(
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceVariant),
        shape = RoundedCornerShape(16.dp),
        modifier = Modifier.fillMaxWidth()
    ) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Text("Point Camera at Desktop QR Code", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)

            com.mirrorforge.companion.ui.components.QrCameraScanner(
                onQrDetected = { detected ->
                    onUriChanged(detected)
                    onSubmitUri()
                }
            )

            Text(
                "Or manually paste the pairing URI:",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )

            OutlinedTextField(
                value = qrUri,
                onValueChange = onUriChanged,
                label = { Text("Pairing URI") },
                placeholder = { Text("mirrorforge://pair?ip=...&pin=...") },
                modifier = Modifier.fillMaxWidth(),
                maxLines = 2
            )

            Button(
                onClick = onSubmitUri,
                modifier = Modifier.fillMaxWidth(),
                enabled = qrUri.startsWith("mirrorforge://pair"),
                shape = RoundedCornerShape(12.dp)
            ) {
                Icon(imageVector = Icons.Default.QrCode, contentDescription = null)
                Spacer(modifier = Modifier.width(8.dp))
                Text("Connect via URI")
            }
        }
    }
}
