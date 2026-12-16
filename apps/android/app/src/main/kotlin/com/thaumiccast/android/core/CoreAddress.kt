package com.thaumiccast.android.core

import okhttp3.OkHttpClient
import okhttp3.Request
import java.util.concurrent.TimeUnit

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
    OkHttpClient.Builder().pingInterval(0, TimeUnit.SECONDS).build()
}
