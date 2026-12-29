package com.thaumiccast.android.rooms

import com.thaumiccast.android.cast.transportOf
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

/**
 * The rooms core has found, sorted by name; empty until the first speaker answers.
 *
 * The control connection feeds it every message from core ([heard]); it folds the groups and
 * levels heard so far into [list]. The last list is kept after core stops, so the screen still
 * shows real rooms when core starts again. Thread-safe.
 */
object Rooms {
    private val current = MutableStateFlow<List<Room>>(emptyList())

    /** The rooms now, and each new list. */
    val list: StateFlow<List<Room>> = current.asStateFlow()

    private val timers = CoroutineScope(Dispatchers.Default)
    private val lock = Any()
    private var groups: JSONArray? = null // Under lock, as are the two below.
    private var levels = Levels()
    private val transports = TransportStates(
        after = { delayMs, task ->
            timers.launch {
                delay(delayMs)
                synchronized(lock) { task() }
            }
        },
        changed = { update() },
    )

    /**
     * Takes [message] from core if it carries rooms or their levels: `INITIAL_STATE`, the
     * `groupsDiscovered` topology broadcast, and Sonos group volume and transport changes; or if
     * it says which speakers this phone casts to, whose rooms are then not "In use"
     * ([TransportStates]). Anything else is ignored.
     */
    fun heard(message: JSONObject) = synchronized(lock) { take(message) }

    /** Folds [message] in ([heard]). Under lock. */
    private fun take(message: JSONObject) {
        val category = message.optString("category")
        when (message.optString("type")) {
            "INITIAL_STATE" -> {
                val payload = message.optJSONObject("payload")
                val now = Levels.of(payload)
                // Core on the phone serves the phone alone, so every session is this phone's cast.
                val castTo = payload?.objects("sessions").orEmpty()
                    .associate { it.optString("speakerIp") to it.optString("streamId") }
                transports.snapshot(now.transport, castTo)
                update(payload?.optJSONArray("groups"), now)
            }
            // Core's first discovery usually finishes after the connection opens.
            "groupsDiscovered" -> if (category == "topology") {
                update(message.optJSONArray("groups"))
            }
            // A group's level; a room's own level (sent with `own`) is not what its row shows.
            "groupVolume" -> if (category == "sonos" && !message.optBoolean("own")) {
                val ip = message.optString("speakerIp")
                val volume = message.optInt("volume", -1)
                if (ip.isEmpty() || volume < 0) return
                val fixed = if (message.has("fixed")) mapOf(ip to message.optBoolean("fixed")) else emptyMap()
                update(null, Levels(volumes = mapOf(ip to volume), fixed = fixed))
            }
            "transportState" -> transportOf(message)?.let { (ip, state) -> transports.heard(ip, state) }
            "playbackStarted" -> if (category == "stream") {
                transports.castStarted(message.optString("speakerIp"), message.optString("streamId"))
            }
            "playbackStopped" -> if (category == "stream") transports.castStopped(message.optString("speakerIp"))
            "ended" -> if (category == "stream") transports.castEnded(message.optString("streamId"))
        }
    }

    /**
     * Folds in [newGroups] (null or empty keeps the last) and [newLevels], merged over the levels
     * heard so far, so a connection that opened before discovery never blanks a known level, with
     * the transport states that count now. An empty result keeps the last list. Under lock.
     */
    private fun update(newGroups: JSONArray? = null, newLevels: Levels = Levels()) {
        if (newGroups != null && newGroups.length() > 0) groups = newGroups
        levels += newLevels
        val rooms = roomsOf(groups, levels.copy(transport = transports.now()))
        if (rooms.isNotEmpty()) current.value = rooms
    }
}
