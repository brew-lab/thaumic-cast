package com.thaumiccast.android.core

import android.util.Log
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.json.JSONObject
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

/** Why the speakers cannot be used, as the screen says it. */
enum class ConnectionProblem {
    /** The phone is not using Wi-Fi, and no speaker answers another way (on its hotspot, say). */
    NO_WIFI,

    /** No speaker answers. */
    UNREACHABLE,

    /** The speakers answer, but nothing they send arrives. */
    NOT_RESPONDING,

    /** The speakers refuse control: Sonos UPnP is switched off. */
    UPNP_OFF,
}

/**
 * What stands between the app and the speakers, or null when nothing does: the network health
 * core reports ([heard]), and whether the phone is on Wi-Fi ([NetworkWatch]). Thread-safe.
 */
object Connection {
    private val current = MutableStateFlow<ConnectionProblem?>(null)

    /** The problem now, and each change. */
    val problem: StateFlow<ConnectionProblem?> = current.asStateFlow()

    /**
     * How long core has to report its health after a change of network: a search runs a full 5 s,
     * then reading the rooms can take a few seconds more.
     */
    private const val HEALTH_DUE_MS = 10_000L

    private val lock = Any()
    private var state = ConnectionState() // Under lock.
    private var changes = 0 // Changes of network, under lock.
    private val timer = Executors.newSingleThreadScheduledExecutor {
        Thread(it, "connection").apply { isDaemon = true }
    }

    /** Takes [message] from core if it carries its network health or rooms; ignores any other. */
    fun heard(message: JSONObject) = update { it.heard(message) }

    /** Core stopped, so what it said last no longer counts. */
    internal fun coreStopped() = update { ConnectionState(onLan = it.onLan) }

    /**
     * The phone is [on] a network that speakers can be on, or not, and [moved] there: to another
     * network or address. What core said before then counts again after [HEALTH_DUE_MS], if core
     * has not said otherwise by then, as core only reports a change of health.
     */
    internal fun onNetwork(on: Boolean, moved: Boolean) {
        synchronized(lock) {
            val next = state.onNetwork(on, moved)
            if (next === state) return
            val change = ++changes
            timer.schedule(
                { update { if (change == changes) it.healthDue() else it } },
                HEALTH_DUE_MS,
                TimeUnit.MILLISECONDS,
            )
            update { next }
        }
    }

    private fun update(change: (ConnectionState) -> ConnectionState) {
        synchronized(lock) {
            state = change(state)
            if (state.problem != current.value) Log.i(TAG, "connection: ${state.problem ?: "no problem"}")
            current.value = state.problem
        }
    }
}

/**
 * What is known of the way to the speakers.
 *
 * @property onLan the phone is on Wi-Fi, or another network that speakers can be on.
 * @property answered core has the rooms, heard since the phone last left or joined a Wi-Fi. Core
 *   calls its health fine until a search fails, so that alone does not show a speaker answers.
 * @property health what core reports wrong, or null.
 * @property healthStale [health] is from before the phone's network last changed, and core has
 *   not reported since: it may be gone already, so it is no problem yet.
 */
internal data class ConnectionState(
    val onLan: Boolean = true,
    val answered: Boolean = false,
    val health: ConnectionProblem? = null,
    val healthStale: Boolean = false,
) {
    val problem: ConnectionProblem? get() = when {
        !onLan && !answered -> ConnectionProblem.NO_WIFI
        healthStale -> null
        else -> health
    }

    /** This, on a network [on] which speakers can be or not, [moved] there or not; itself if neither changed. */
    fun onNetwork(on: Boolean, moved: Boolean): ConnectionState =
        if (on == onLan && !moved) this else copy(onLan = on, answered = answered && on == onLan, healthStale = true)

    /** This, with [health] counted again, as core would have said by now if it had changed. */
    fun healthDue(): ConnectionState = copy(healthStale = false)

    /** This, after [message] from core: `INITIAL_STATE`, `groupsDiscovered` or `healthChanged`. */
    fun heard(message: JSONObject): ConnectionState = when (message.optString("type")) {
        "INITIAL_STATE" -> {
            val payload = message.optJSONObject("payload") ?: JSONObject()
            copy(
                answered = answered || payload.hasGroups(),
                health = healthOf(payload.optString("networkHealth"), payload.optString("networkHealthReason")),
                healthStale = false,
            )
        }
        "groupsDiscovered" -> copy(answered = message.hasGroups())
        "healthChanged" ->
            copy(health = healthOf(message.optString("health"), message.optString("reason")), healthStale = false)
        else -> this
    }

    private fun JSONObject.hasGroups(): Boolean = (optJSONArray("groups")?.length() ?: 0) > 0

    private fun healthOf(health: String, reason: String): ConnectionProblem? = when {
        health != "degraded" -> null
        reason == "speakers_unreachable" -> ConnectionProblem.UNREACHABLE
        reason == "speakers_upnp_disabled" -> ConnectionProblem.UPNP_OFF
        // "speakers_not_responding", and as the desktop app does for a reason it has no words for.
        else -> ConnectionProblem.NOT_RESPONDING
    }
}
