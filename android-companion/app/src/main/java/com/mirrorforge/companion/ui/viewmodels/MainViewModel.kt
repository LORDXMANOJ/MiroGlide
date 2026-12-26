package com.mirrorforge.companion.ui.viewmodels

import android.app.Application
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.mirrorforge.companion.network.CompanionSocketClient
import com.mirrorforge.companion.network.NsdDiscoveryManager
import com.mirrorforge.companion.network.models.CompanionMessage
import com.mirrorforge.companion.network.models.ConnectionState
import com.mirrorforge.companion.network.models.DeviceTelemetry
import com.mirrorforge.companion.network.models.DiscoveredDesktop
import com.mirrorforge.companion.network.models.MessageType
import com.mirrorforge.companion.network.models.PairingResponse
import com.mirrorforge.companion.network.models.PcGameSummary
import com.mirrorforge.companion.network.models.PcLaunchResult
import kotlinx.coroutines.flow.SharedFlow
import com.mirrorforge.companion.service.ClipboardSyncManager
import com.mirrorforge.companion.service.CompanionForegroundService
import com.mirrorforge.companion.telemetry.TelemetryCollector
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

data class MainUiState(
    val connectionState: ConnectionState = ConnectionState.DISCONNECTED,
    val connectedHost: String? = null,
    val connectedPort: Int = 48842,
    val telemetry: DeviceTelemetry? = null,
    val discoveredDesktops: List<DiscoveredDesktop> = emptyList(),
    val isScanning: Boolean = false,
    val isClipboardSyncEnabled: Boolean = true,
    val isNotificationSyncEnabled: Boolean = true,
    val manualHost: String = "",
    val manualPort: String = "48842",
    val manualPin: String = "",
    val errorMessage: String? = null,
    val statusMessage: String? = null,
    val pcGames: List<PcGameSummary> = emptyList()
)

class MainViewModel(application: Application) : AndroidViewModel(application) {

    private val _uiState = MutableStateFlow(MainUiState())
    val uiState: StateFlow<MainUiState> = _uiState.asStateFlow()

    private val telemetryCollector = TelemetryCollector(application)
    private val socketClient = CompanionSocketClient.getInstance()
    private val nsdManager = NsdDiscoveryManager(application)
    private val clipboardSyncManager = ClipboardSyncManager.getInstance(application)

    private var telemetryJob: Job? = null

    init {
        // Collect initial telemetry
        _uiState.update { it.copy(telemetry = telemetryCollector.collect()) }

        // Observe socket client connection state
        viewModelScope.launch {
            socketClient.connectionState.collect { state ->
                _uiState.update { it.copy(connectionState = state) }
                if (state == ConnectionState.CONNECTED) {
                    startTelemetryStream()
                } else if (state == ConnectionState.DISCONNECTED) {
                    stopTelemetryStream()
                }
            }
        }

        // Observe socket messages
        viewModelScope.launch {
            socketClient.incomingMessages.collect { msg ->
                handleIncomingMessage(msg)
            }
        }

        viewModelScope.launch {
            socketClient.pcGames.collect { games ->
                _uiState.update { it.copy(pcGames = games) }
            }
        }

        // Observe discovered desktops via mDNS
        viewModelScope.launch {
            nsdManager.discoveredHosts.collect { hosts ->
                _uiState.update { it.copy(discoveredDesktops = hosts) }
            }
        }

        // Auto-start discovery on launch
        startDiscovery()
    }

    fun startDiscovery() {
        _uiState.update { it.copy(isScanning = true) }
        nsdManager.startDiscovery()
    }

    fun stopDiscovery() {
        _uiState.update { it.copy(isScanning = false) }
        nsdManager.stopDiscovery()
    }

    fun setManualHost(host: String) {
        _uiState.update { it.copy(manualHost = host) }
    }

    fun setManualPort(port: String) {
        _uiState.update { it.copy(manualPort = port) }
    }

    fun setManualPin(pin: String) {
        _uiState.update { it.copy(manualPin = pin) }
    }

    fun connect(host: String, port: Int, pin: String) {
        viewModelScope.launch {
            _uiState.update { 
                it.copy(
                    errorMessage = null,
                    statusMessage = "Connecting to $host:$port...",
                    connectedHost = host,
                    connectedPort = port
                ) 
            }

            // Start foreground service to ensure background persistence
            startForegroundService(host, port)

            val success = socketClient.connect(host, port, pin)
            if (!success) {
                _uiState.update {
                    it.copy(
                        errorMessage = "Failed to connect to $host:$port. Ensure MirrorForge Companion Server is active on PC.",
                        statusMessage = null
                    )
                }
            } else {
                _uiState.update {
                    it.copy(
                        statusMessage = "Connected to MirrorForge at $host:$port",
                        errorMessage = null
                    )
                }
            }
        }
    }

    fun disconnect() {
        viewModelScope.launch {
            socketClient.disconnect()
            stopForegroundService()
            stopTelemetryStream()
            _uiState.update {
                it.copy(
                    connectedHost = null,
                    statusMessage = "Disconnected",
                    errorMessage = null
                )
            }
        }
    }

    fun parseAndConnectPairingUri(uriString: String): Boolean {
        return try {
            val uri = Uri.parse(uriString)
            if (uri.scheme == "mirrorforge" && uri.host == "pair") {
                val ip = uri.getQueryParameter("ip")
                val port = uri.getQueryParameter("port")?.toIntOrNull() ?: 48842
                val pin = uri.getQueryParameter("pin") ?: ""
                if (!ip.isNullOrBlank()) {
                    connect(ip, port, pin)
                    true
                } else false
            } else false
        } catch (e: Exception) {
            _uiState.update { it.copy(errorMessage = "Invalid QR code pairing URI: ${e.message}") }
            false
        }
    }

    fun toggleClipboardSync(enabled: Boolean) {
        _uiState.update { it.copy(isClipboardSyncEnabled = enabled) }
        clipboardSyncManager.setEnabled(enabled)
    }

    fun toggleNotificationSync(enabled: Boolean) {
        _uiState.update { it.copy(isNotificationSyncEnabled = enabled) }
    }

    val launchResults: SharedFlow<PcLaunchResult> = socketClient.launchResults

    fun sendGamepadButton(button: String, pressed: Boolean) {
        socketClient.sendGamepadButton(button, pressed)
    }

    fun requestPcGames() {
        socketClient.requestPcGames()
    }

    fun launchPcGame(id: String) {
        socketClient.launchPcGame(id)
    }

    fun refreshTelemetry() {
        _uiState.update { it.copy(telemetry = telemetryCollector.collect()) }
    }

    private fun startTelemetryStream() {
        telemetryJob?.cancel()
        telemetryJob = viewModelScope.launch {
            while (isActive) {
                val currentTelemetry = telemetryCollector.collect()
                _uiState.update { it.copy(telemetry = currentTelemetry) }
                socketClient.sendTelemetry(currentTelemetry)
                delay(2000) // update vitals every 2 seconds
            }
        }
    }

    private fun stopTelemetryStream() {
        telemetryJob?.cancel()
        telemetryJob = null
    }

    private fun handleIncomingMessage(message: CompanionMessage) {
        when (message.type) {
            MessageType.CLIPBOARD_PUSH -> {
                if (_uiState.value.isClipboardSyncEnabled) {
                    message.payload?.let { text ->
                        clipboardSyncManager.copyToLocalClipboard(text)
                    }
                }
            }
            MessageType.PING -> {
                socketClient.sendMessage(CompanionMessage(type = MessageType.PONG))
            }
            else -> Unit
        }
    }

    private fun startForegroundService(host: String, port: Int) {
        val context = getApplication<Application>()
        val intent = Intent(context, CompanionForegroundService::class.java).apply {
            action = CompanionForegroundService.ACTION_START
            putExtra(CompanionForegroundService.EXTRA_HOST, host)
            putExtra(CompanionForegroundService.EXTRA_PORT, port)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            context.startForegroundService(intent)
        } else {
            context.startService(intent)
        }
    }

    private fun stopForegroundService() {
        val context = getApplication<Application>()
        val intent = Intent(context, CompanionForegroundService::class.java).apply {
            action = CompanionForegroundService.ACTION_STOP
        }
        context.startService(intent)
    }

    override fun onCleared() {
        super.onCleared()
        stopDiscovery()
        stopTelemetryStream()
    }
}
