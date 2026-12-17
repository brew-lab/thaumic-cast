package com.thaumiccast.android.core

import android.util.Log
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.json.JSONObject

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

    private val lock = Any()
    private var state = ConnectionState() // Under lock.

    /** Takes [message] from core if it carries its network health or rooms; ignores any other. */
    fun heard(message: JSONObject) = update { it.heard(message) }

    /** Core stopped, so what it said last no longer counts. */
    internal fun coreStopped() = update { ConnectionState(onLan = it.onLan) }

    /** The phone is [on] a network that speakers can be on, or not. */
    internal fun onLan(on: Boolean) = update { it.copy(onLan = on, answered = it.answered && on == it.onLan) }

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
 */
internal data class ConnectionState(
    val onLan: Boolean = true,
    val answered: Boolean = false,
    val health: ConnectionProblem? = null,
) {
    val problem: ConnectionProblem? get() = if (onLan || answered) health else ConnectionProblem.NO_WIFI

    /** This, after [message] from core: `INITIAL_STATE`, `groupsDiscovered` or `healthChanged`. */
    fun heard(message: JSONObject): ConnectionState = when (message.optString("type")) {
        "INITIAL_STATE" -> {
            val payload = message.optJSONObject("payload") ?: JSONObject()
            copy(
                answered = answered || payload.hasGroups(),
                health = healthOf(payload.optString("networkHealth"), payload.optString("networkHealthReason")),
            )
        }
        "groupsDiscovered" -> copy(answered = message.hasGroups())
        "healthChanged" -> copy(health = healthOf(message.optString("health"), message.optString("reason")))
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
