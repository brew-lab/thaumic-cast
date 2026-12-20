package com.thaumiccast.android.core

import android.util.Log
import com.thaumiccast.android.motion.MotionTrace
import com.thaumiccast.android.rooms.Rooms
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import org.json.JSONObject
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

/**
 * A control-only `/ws` connection to core: it sends no handshake, so it carries no stream. Core
 * sends `INITIAL_STATE` on connect and topology, Sonos and network broadcasts after, which go to
 * [Rooms] and [Connection]. A dropped connection is opened again after [RECONNECT_S] until
 * [close], after which nothing more is passed on.
 */
internal class ControlConnection(private val core: CoreAddress) {
    private val timer = Executors.newSingleThreadScheduledExecutor { Thread(it, "core-watch") }
    private val lock = Any()
    private var closed = false // Under lock, as are the two below.
    private var redialled: WebSocket? = null // The last connection a reconnect replaced.
    private var socket: WebSocket = loopbackClient.newWebSocket(core.wsRequest(), Listener())

    init {
        timer.scheduleWithFixedDelay(
            { synchronized(lock) { socket }.send(HEARTBEAT) },
            HEARTBEAT_MS,
            HEARTBEAT_MS,
            TimeUnit.MILLISECONDS,
        )
    }

    /** Closes the connection for good. */
    fun close() {
        val last = synchronized(lock) {
            closed = true
            socket
        }
        timer.shutdownNow()
        last.close(NORMAL_CLOSURE, "core stopping")
    }

    /** Opens a new connection after [RECONNECT_S], if [dropped] is still the one in use. */
    private fun reconnect(dropped: WebSocket, why: String) {
        synchronized(lock) {
            // onClosing and onFailure may both come for one connection: reconnect once.
            if (closed || dropped !== socket || dropped === redialled) return
            redialled = dropped
        }
        Log.i(TAG, "control: $why; connecting again in $RECONNECT_S s")
        runCatching {
            timer.schedule(
                {
                    synchronized(lock) {
                        if (!closed) socket = loopbackClient.newWebSocket(core.wsRequest(), Listener())
                    }
                },
                RECONNECT_S,
                TimeUnit.SECONDS,
            )
        } // Rejected only once closed.
    }

    private inner class Listener : WebSocketListener() {
        override fun onMessage(webSocket: WebSocket, text: String) {
            // On OkHttp's reader thread; debug and benchmark builds trace both steps (MotionTrace).
            val message = MotionTrace.section("ws.decode") { runCatching { JSONObject(text) }.getOrNull() } ?: return
            MotionTrace.section("ws.apply") {
                synchronized(lock) {
                    if (closed) return
                    Rooms.heard(message)
                    Connection.heard(message)
                }
            }
        }

        override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
            webSocket.close(NORMAL_CLOSURE, null)
            reconnect(webSocket, "core closed it ($code $reason)")
        }

        override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) =
            reconnect(webSocket, "failed: ${t.javaClass.simpleName}: ${t.message}")
    }

    private companion object {
        const val RECONNECT_S = 3L
        const val NORMAL_CLOSURE = 1000
    }
}
