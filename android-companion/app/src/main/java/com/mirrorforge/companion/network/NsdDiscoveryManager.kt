package com.mirrorforge.companion.network

import android.content.Context
import android.net.wifi.WifiManager
import com.mirrorforge.companion.network.models.DiscoveredDesktop
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import org.json.JSONObject
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetSocketAddress

class NsdDiscoveryManager(private val context: Context) {

    private val _discoveredHosts = MutableStateFlow<List<DiscoveredDesktop>>(emptyList())
    val discoveredHosts: StateFlow<List<DiscoveredDesktop>> = _discoveredHosts.asStateFlow()

    private var listenJob: Job? = null
    private var discoveryScope: CoroutineScope? = null
    private var multicastLock: WifiManager.MulticastLock? = null

    fun startDiscovery() {
        stopDiscovery()

        try {
            val wifi = context.applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
            multicastLock = wifi?.createMulticastLock("mirrorforge_beacon_lock")?.apply {
                setReferenceCounted(true)
                acquire()
            }
        } catch (_: Exception) {}

        discoveryScope = CoroutineScope(Dispatchers.IO + SupervisorJob())
        listenJob = discoveryScope?.launch {
            var socket: DatagramSocket? = null
            try {
                socket = DatagramSocket(null).apply {
                    reuseAddress = true
                    broadcast = true
                    bind(InetSocketAddress("0.0.0.0", 48843))
                }

                val buffer = ByteArray(2048)
                while (isActive) {
                    val packet = DatagramPacket(buffer, buffer.size)
                    socket.receive(packet)
                    val message = String(packet.data, 0, packet.length)

                    try {
                        val obj = JSONObject(message)
                        if (obj.optString("service") == "mirrorforge-companion") {
                            val senderIp = packet.address.hostAddress ?: "127.0.0.1"
                            val port = obj.optInt("port", 48842)
                            val desktop = DiscoveredDesktop(
                                name = obj.optString("hostname", "MirrorForge PC"),
                                ip = senderIp,
                                port = port,
                                version = obj.optString("version", "1.0.0")
                            )
                            _discoveredHosts.update { current ->
                                val filtered = current.filter { it.ip != desktop.ip }
                                filtered + desktop
                            }
                        }
                    } catch (_: Exception) {}
                }
            } catch (_: Exception) {
            } finally {
                socket?.close()
            }
        }
    }

    fun stopDiscovery() {
        listenJob?.cancel()
        listenJob = null
        discoveryScope?.cancel()
        discoveryScope = null

        try {
            if (multicastLock?.isHeld == true) {
                multicastLock?.release()
            }
        } catch (_: Exception) {}
        multicastLock = null
    }
}
