package com.thaumiccast.android.rooms

import android.icu.text.ListFormatter
import java.util.Locale
import org.json.JSONArray
import org.json.JSONObject

/**
 * One room, folded from core's Sonos groups the way `packages/protocol` `roomsOf` does it, with
 * what a room row shows: its level and whether it is busy.
 *
 * @property id the primary's player UUID (`RINCON_…`).
 * @property name the room's name (Sonos `zoneName`).
 * @property ip the primary's IP: what a cast to the room plays on.
 * @property groupedWith the other rooms in its Sonos group, by name, sorted; empty when alone.
 * @property volume its level before casting (0-100), or null while not known.
 * @property fixed a fixed (line level) output, whose level is never set.
 * @property playing its group is playing something now.
 */
data class Room(
    val id: String,
    val name: String,
    val ip: String,
    val groupedWith: List<String> = emptyList(),
    val volume: Int? = null,
    val fixed: Boolean = false,
    val playing: Boolean = false,
)

/**
 * [names] as one list in [locale]'s words, for display and speech: "Kitchen and Office" in
 * English, "Kitchen y Office" in Spanish. The screens pass Compose's locale, the services their
 * resources', so the list follows the app's language rather than the process default.
 */
fun listOfNames(names: List<String>, locale: Locale): String = ListFormatter.getInstance(locale).format(names)

/**
 * The per-IP maps a room's row needs, as core sends them in `INITIAL_STATE` and its Sonos
 * broadcasts.
 *
 * @property volumes each speaker's group level (0-100).
 * @property fixed whether each speaker's output is fixed.
 * @property transport each coordinator's transport state (`Playing`, `Stopped`, …).
 */
data class Levels(
    val volumes: Map<String, Int> = emptyMap(),
    val fixed: Map<String, Boolean> = emptyMap(),
    val transport: Map<String, String> = emptyMap(),
) {
    /** These levels with [other]'s on top. */
    operator fun plus(other: Levels): Levels =
        Levels(volumes + other.volumes, fixed + other.fixed, transport + other.transport)

    companion object {
        /** Reads the maps from an `INITIAL_STATE` payload; missing ones are empty. */
        fun of(payload: JSONObject?): Levels = Levels(
            volumes = payload?.optJSONObject("groupVolumes").entries { k, o -> o.optInt(k) },
            fixed = payload?.optJSONObject("groupVolumeFixed").entries { k, o -> o.optBoolean(k) },
            transport = payload?.optJSONObject("transportStates").entries { k, o -> o.optString(k) },
        )

        private fun <T> JSONObject?.entries(read: (String, JSONObject) -> T): Map<String, T> {
            val o = this ?: return emptyMap()
            return o.keys().asSequence().associateWith { read(it, o) }
        }
    }
}

/**
 * Folds core's zone groups into rooms, sorted by name, as `packages/protocol` `roomsOf` does:
 * bonded devices (`invisible`, or a second member with the same room name) play as their room's
 * primary. Levels and transport states come from [levels], keyed by IP.
 */
fun roomsOf(groups: JSONArray?, levels: Levels): List<Room> {
    val rooms = mutableListOf<Room>()
    for (g in 0 until (groups?.length() ?: 0)) {
        val group = groups?.optJSONObject(g) ?: continue
        val coordinatorUuid = group.optString("coordinatorUuid")
        val coordinatorIp = group.optString("coordinatorIp")
        val members = group.optJSONArray("members") ?: JSONArray()
        val primaries = (0 until members.length())
            .mapNotNull(members::optJSONObject)
            .sortedByDescending { it.optString("uuid") == coordinatorUuid }
            .filterNot { it.optBoolean("invisible", false) }
            .distinctBy { it.optString("zoneName") }
        val names = primaries.map { it.optString("zoneName") }
        val alone = primaries.size == 1
        for (member in primaries) {
            val name = member.optString("zoneName")
            val isCoordinator = member.optString("uuid") == coordinatorUuid
            // As protocol roomLevel: a grouped coordinator's own level is not known before a cast.
            val levelIp = if (alone) coordinatorIp else member.optString("ip")
            val known = alone || !isCoordinator
            rooms += Room(
                id = member.optString("uuid"),
                name = name,
                ip = member.optString("ip"),
                groupedWith = names.filter { it != name }.sorted(),
                volume = if (known) levels.volumes[levelIp] else null,
                fixed = known && levels.fixed[levelIp] == true,
                playing = levels.transport[coordinatorIp] == "Playing",
            )
        }
    }
    return rooms.sortedWith(compareBy(Room::name, Room::id))
}

/**
 * The rooms with ids in [chosen] that leave a Sonos group for a cast to them, sorted by name, as
 * the extension's cast plan works out `leaving`: each shares its group with a room not chosen.
 * Core plays exactly the chosen rooms, so such a room leaves its group until the cast stops.
 */
fun leavingRooms(chosen: Collection<String>, rooms: List<Room>): List<Room> {
    val picked = rooms.filter { it.id in chosen }
    val names = picked.map { it.name }.toSet()
    return picked.filter { room -> room.groupedWith.any { it !in names } }.sortedBy { it.name }
}
