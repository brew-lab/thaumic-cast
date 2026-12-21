package com.thaumiccast.android.core

import android.content.Context
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import java.net.Inet4Address
import java.net.InetAddress

/**
 * Watches the network this app's traffic goes over, from when it is made until [close]: it tells
 * [Connection] whether speakers can be on it, and calls [joined], on a system thread, each time
 * it becomes such a network or gets another address there. Core itself looks only every 30 s.
 *
 * Only the network in use counts: a Wi-Fi just joined carries nothing until Android moves the
 * traffic to it.
 */
internal class NetworkWatch(context: Context, private val joined: () -> Unit) {
    private val manager = context.getSystemService(ConnectivityManager::class.java)

    // After init, on the callback's thread only.
    private var network: Network? = manager.activeNetwork
    private var onLan = network?.let(manager::getNetworkCapabilities).isLan()
    private var addresses = network?.let(manager::getLinkProperties).ipv4()
    private var place = place()

    private val callback = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) {
            if (network == this@NetworkWatch.network) return
            // What it can do and its addresses follow at once, each in a call of its own.
            this@NetworkWatch.network = network
            addresses = emptySet()
        }

        override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) {
            onLan = capabilities.isLan()
            changed()
        }

        override fun onLinkPropertiesChanged(network: Network, properties: LinkProperties) {
            addresses = properties.ipv4()
            changed()
        }

        override fun onLost(network: Network) {
            this@NetworkWatch.network = null
            onLan = false
            changed()
        }
    }

    init {
        Connection.onNetwork(onLan, moved = false)
        manager.registerDefaultNetworkCallback(callback)
    }

    /** Stops watching. Call it once. */
    fun close() = manager.unregisterNetworkCallback(callback)

    private fun changed() {
        val now = place()
        val moved = now != null && now != place
        place = now
        Connection.onNetwork(onLan, moved)
        if (moved) joined()
    }

    /** Where core can look for speakers: the network and the phone's addresses there, if any. */
    private fun place(): Pair<Network?, Set<InetAddress>>? =
        if (onLan && addresses.isNotEmpty()) network to addresses else null

    /** A VPN has the transports of what it runs over, or none when it does not say. */
    private fun NetworkCapabilities?.isLan(): Boolean = this != null &&
        (hasTransport(NetworkCapabilities.TRANSPORT_WIFI) || !hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR))

    private fun LinkProperties?.ipv4(): Set<InetAddress> =
        this?.linkAddresses.orEmpty().map { it.address }.filterIsInstance<Inet4Address>().toSet()
}
