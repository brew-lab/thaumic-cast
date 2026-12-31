package com.thaumiccast.android.core

import okhttp3.OkHttpClient
import okhttp3.Request
import java.net.InetAddress
import java.net.Socket
import java.util.concurrent.TimeUnit
import javax.net.SocketFactory

/**
 * Where a running core listens: its loopback [port] and the per-launch [token] that `/ws` and
 * the stream routes need. [toString] leaves the token out, so it never reaches a log.
 */
class CoreAddress(val port: Int, val token: String) {
    /** A `/ws` upgrade request to this core, carrying the token as a bearer header. */
    fun wsRequest(): Request = Request.Builder()
        .url("ws://127.0.0.1:$port/ws")
        .header("Authorization", "Bearer $token")
        .build()

    override fun toString(): String = "CoreAddress(port=$port)"
}

/** The log tag for the whole app. */
const val TAG = "Thaumic"

/** How often a `/ws` client says `HEARTBEAT`: core closes a connection that is quiet for 30 s. */
const val HEARTBEAT_MS = 5_000L

/** The `HEARTBEAT` message. */
const val HEARTBEAT = """{"type":"HEARTBEAT"}"""

/**
 * The process's one OkHttp client, for core's loopback `/ws`. It sends no WebSocket pings: the
 * protocol has its own [HEARTBEAT].
 */
val loopbackClient: OkHttpClient by lazy {
    OkHttpClient.Builder().pingInterval(0, TimeUnit.SECONDS).socketFactory(NoDelaySockets).build()
}

/**
 * Sockets that send each message at once. Otherwise a frame of audio can wait until core's end
 * has acknowledged the one before, which it may put off for 40 ms.
 */
private object NoDelaySockets : SocketFactory() {
    override fun createSocket(): Socket = Socket().apply { tcpNoDelay = true }

    // OkHttp connects its sockets itself, so it uses none of these.
    override fun createSocket(host: String, port: Int) = throw UnsupportedOperationException()
    override fun createSocket(host: String, port: Int, localHost: InetAddress, localPort: Int) =
        throw UnsupportedOperationException()
    override fun createSocket(host: InetAddress, port: Int) = throw UnsupportedOperationException()
    override fun createSocket(host: InetAddress, port: Int, localAddress: InetAddress, localPort: Int) =
        throw UnsupportedOperationException()
}
