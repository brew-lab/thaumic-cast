package com.thaumiccast.android.rooms

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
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

    private val lock = Any()
    private var groups: JSONArray? = null // Under lock, as is the one below.
    private var levels = Levels()

    /**
     * Takes [message] from core if it carries rooms or their levels: `INITIAL_STATE`, the
     * `groupsDiscovered` topology broadcast, and Sonos group volume and transport changes.
     * Anything else is ignored.
     */
    fun heard(message: JSONObject) {
        val category = message.optString("category")
        when (message.optString("type")) {
            "INITIAL_STATE" -> {
                val payload = message.optJSONObject("payload")
                update(payload?.optJSONArray("groups"), Levels.of(payload))
            }
            // Core's first discovery usually finishes after the connection opens.
            "groupsDiscovered" -> if (category == "topology") {
                update(message.optJSONArray("groups"), Levels())
            }
            // A group's level; a room's own level (sent with `own`) is not what its row shows.
            "groupVolume" -> if (category == "sonos" && !message.optBoolean("own")) {
                val ip = message.optString("speakerIp")
                val volume = message.optInt("volume", -1)
                if (ip.isEmpty() || volume < 0) return
                val fixed = if (message.has("fixed")) mapOf(ip to message.optBoolean("fixed")) else emptyMap()
                update(null, Levels(volumes = mapOf(ip to volume), fixed = fixed))
            }
            "transportState" -> if (category == "sonos") {
                val ip = message.optString("speakerIp")
                if (ip.isNotEmpty()) update(null, Levels(transport = mapOf(ip to message.optString("state"))))
            }
        }
    }

    /**
     * Folds in [newGroups] (null or empty keeps the last) and [newLevels], merged over the levels
     * heard so far, so a connection that opened before discovery never blanks a known level. An
     * empty result keeps the last list.
     */
    private fun update(newGroups: JSONArray?, newLevels: Levels) {
        synchronized(lock) {
            if (newGroups != null && newGroups.length() > 0) groups = newGroups
            levels += newLevels
            val rooms = roomsOf(groups, levels)
            if (rooms.isNotEmpty()) current.value = rooms
        }
    }
}
