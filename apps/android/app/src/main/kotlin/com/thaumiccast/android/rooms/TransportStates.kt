package com.thaumiccast.android.rooms

import com.thaumiccast.android.cast.TRANSPORT_SETTLE_MS

/**
 * Each speaker's Sonos transport state as the rooms' "In use" reads it, by the web apps' rule
 * (packages/protocol `transportSettler`).
 *
 * A new state counts only once it has held for [TRANSPORT_SETTLE_MS], so a room passing through
 * another state at the end of a track does not read as free and then in use again. The first
 * state heard for a speaker counts at once: there is nothing it could blink from.
 *
 * A speaker this phone casts to is playing the cast, so its state says nothing of anyone else and
 * is left out ([now]). Once the cast has left it, for whatever reason, the state that counted is
 * forgotten and what it last said has to hold again: after a Stop that is the cast's own `Playing`
 * for a moment, and every Stop would leave its rooms "In use" until the speaker says it stopped.
 *
 * Not thread-safe: [Rooms] calls it, and runs its tasks, under its lock.
 *
 * @param after runs a task once `delayMs` have passed.
 * @param changed called when what [now] says may have changed, but for a [snapshot], whose
 *   caller has more of it to fold in.
 */
internal class TransportStates(
    private val after: (delayMs: Long, task: () -> Unit) -> Unit,
    private val changed: () -> Unit,
) {
    /** A [state] that has yet to hold. Each is told apart, so a replaced one's task does nothing. */
    private class Wait(val state: String)

    private val counted = mutableMapOf<String, String>()
    private val waiting = mutableMapOf<String, Wait>()

    /** The stream this phone casts to each speaker, by IP. */
    private var casting = emptyMap<String, String>()

    /** The state that counts for each speaker, by IP, but for those this phone casts to. */
    fun now(): Map<String, String> = counted - casting.keys

    /**
     * Core's snapshot as a connection opens: its [states] count at once, and it casts to
     * [castTo], the stream in each speaker by IP.
     */
    fun snapshot(states: Map<String, String>, castTo: Map<String, String>) {
        waiting.clear()
        counted -= casting.keys - castTo.keys
        casting = castTo
        counted += states
    }

    /** The speaker at [ip] reported [state]. */
    fun heard(ip: String, state: String) {
        val waited = waiting.remove(ip)
        when {
            state == counted[ip] -> return
            ip !in counted && waited == null -> count(ip, state)
            else -> hold(ip, state)
        }
    }

    /** Counts [state] for the speaker at [ip] once it has held. */
    private fun hold(ip: String, state: String) {
        val wait = Wait(state)
        waiting[ip] = wait
        after(TRANSPORT_SETTLE_MS) { if (waiting.remove(ip, wait)) count(ip, state) }
    }

    private fun count(ip: String, state: String) {
        counted[ip] = state
        changed()
    }

    /** This phone's cast [stream] plays in the speaker at [ip]. */
    fun castStarted(ip: String, stream: String) {
        casting = casting + (ip to stream)
        changed()
    }

    /** The cast has left the speaker at [ip]. */
    fun castStopped(ip: String) = left(casting.filterKeys { it == ip }.keys)

    /**
     * The cast [stream] is over, and has left every speaker it still played in: core says no more
     * than that when a cast is stopped. A speaker that another cast has by then is not touched.
     */
    fun castEnded(stream: String) = left(casting.filterValues { it == stream }.keys)

    /** The cast has left the speakers at [ips], if any: told as one change. */
    private fun left(ips: Set<String>) {
        if (ips.isEmpty()) return
        casting = casting - ips
        for (ip in ips) {
            val counts = counted.remove(ip)
            (waiting[ip]?.state ?: counts)?.let { hold(ip, it) }
        }
        changed()
    }
}
