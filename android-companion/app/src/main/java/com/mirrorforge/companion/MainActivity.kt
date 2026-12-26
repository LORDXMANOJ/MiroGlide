package com.mirrorforge.companion

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.viewModels
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Dashboard
import androidx.compose.material.icons.filled.Memory
import androidx.compose.material.icons.filled.QrCodeScanner
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.SportsEsports
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import com.mirrorforge.companion.ui.screens.DashboardScreen
import com.mirrorforge.companion.ui.screens.GamepadScreen
import com.mirrorforge.companion.ui.screens.PairingScreen
import com.mirrorforge.companion.ui.screens.SyncSettingsScreen
import com.mirrorforge.companion.ui.screens.TelemetryScreen
import com.mirrorforge.companion.ui.theme.MirrorForgeCompanionTheme
import com.mirrorforge.companion.ui.viewmodels.MainViewModel

sealed class NavTab(val index: Int, val title: String, val icon: ImageVector) {
    object Dashboard : NavTab(0, "Dashboard", Icons.Default.Dashboard)
    object Telemetry : NavTab(1, "Vitals", Icons.Default.Memory)
    object Pairing : NavTab(2, "Pairing", Icons.Default.QrCodeScanner)
    object Settings : NavTab(3, "Sync", Icons.Default.Settings)
    object Console : NavTab(4, "Console", Icons.Default.SportsEsports)
}

class MainActivity : ComponentActivity() {

    private val viewModel: MainViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        // Check if opened via mirrorforge://pair URI
        handleDeepLink(intent)

        setContent {
            MirrorForgeCompanionTheme {
                Surface(
                    modifier = Modifier.fillMaxSize(),
                    color = MaterialTheme.colorScheme.background
                ) {
                    CompanionAppContent(
                        viewModel = viewModel
                    )
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleDeepLink(intent)
    }

    private fun handleDeepLink(intent: Intent?) {
        intent?.data?.let { uri ->
            viewModel.parseAndConnectPairingUri(uri.toString())
        }
    }
}

@Composable
fun CompanionAppContent(viewModel: MainViewModel) {
    val state by viewModel.uiState.collectAsState()
    var selectedTabIndex by rememberSaveable { mutableIntStateOf(0) }

    androidx.compose.runtime.LaunchedEffect(state.connectionState) {
        if (state.connectionState == com.mirrorforge.companion.network.models.ConnectionState.CONNECTED &&
            selectedTabIndex != NavTab.Console.index
        ) {
            selectedTabIndex = 0
        }
    }

    val navTabs = listOf(
        NavTab.Dashboard,
        NavTab.Telemetry,
        NavTab.Pairing,
        NavTab.Settings,
        NavTab.Console
    )
    val inConsole = selectedTabIndex == NavTab.Console.index

    Scaffold(
        bottomBar = {
            // Console mode is full-screen; it has its own exit button.
            if (!inConsole) {
                NavigationBar {
                    navTabs.forEach { tab ->
                        NavigationBarItem(
                            icon = { Icon(imageVector = tab.icon, contentDescription = tab.title) },
                            label = { Text(tab.title) },
                            selected = selectedTabIndex == tab.index,
                            onClick = { selectedTabIndex = tab.index }
                        )
                    }
                }
            }
        }
    ) { padding ->
        Surface(modifier = Modifier.padding(padding)) {
            when (selectedTabIndex) {
                0 -> DashboardScreen(
                    state = state,
                    onNavigateToPairing = { selectedTabIndex = 2 },
                    onDisconnect = { viewModel.disconnect() },
                    onRefreshTelemetry = { viewModel.refreshTelemetry() },
                    onToggleClipboard = { viewModel.toggleClipboardSync(it) },
                    onToggleNotifications = { viewModel.toggleNotificationSync(it) }
                )
                1 -> TelemetryScreen(
                    state = state,
                    onBack = { selectedTabIndex = 0 },
                    onRefresh = { viewModel.refreshTelemetry() }
                )
                2 -> PairingScreen(
                    state = state,
                    onBack = { selectedTabIndex = 0 },
                    onStartDiscovery = { viewModel.startDiscovery() },
                    onConnectManual = { host, port, pin -> viewModel.connect(host, port, pin) },
                    onParsePairingUri = { viewModel.parseAndConnectPairingUri(it) },
                    onSetManualHost = { viewModel.setManualHost(it) },
                    onSetManualPort = { viewModel.setManualPort(it) },
                    onSetManualPin = { viewModel.setManualPin(it) }
                )
                3 -> SyncSettingsScreen(
                    state = state,
                    onBack = { selectedTabIndex = 0 },
                    onToggleClipboard = { viewModel.toggleClipboardSync(it) },
                    onToggleNotifications = { viewModel.toggleNotificationSync(it) }
                )
                4 -> GamepadScreen(
                    state = state,
                    launchResults = viewModel.launchResults,
                    onButton = { button, pressed -> viewModel.sendGamepadButton(button, pressed) },
                    onRequestGames = { viewModel.requestPcGames() },
                    onLaunchGame = { viewModel.launchPcGame(it) },
                    onExit = { selectedTabIndex = NavTab.Dashboard.index }
                )
            }
        }
    }
}
