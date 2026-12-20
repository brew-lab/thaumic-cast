package com.thaumiccast.android.rooms

import android.content.Context
import android.content.SharedPreferences
import android.util.Log
import androidx.core.content.edit
import com.thaumiccast.android.core.TAG
import org.json.JSONArray
import org.json.JSONObject

/**
 * A room the next cast plays in, kept across launches so the Quick Settings tile can cast with
 * no screen open, even before core has found the rooms again.
 *
 * @property id the room's player UUID, which outlives a change of address.
 * @property name the room's name, for the notification.
 * @property ip the address it had when last seen.
 */
data class ChosenRoom(val id: String, val name: String, val ip: String)

/**
 * Reads and writes the rooms the next cast plays in: the ones chosen on the screen, or the ones
 * the last cast played in, in order.
 */
object RoomChoice {
    private const val FILE = "room_choice"
    private const val ROOMS = "rooms"

    /** The single room an older version kept, read once into [ROOMS] ([migrated]). */
    private const val OLD_ID = "id"
    private const val OLD_NAME = "name"
    private const val OLD_IP = "ip"

    /** The kept form last read and its rooms, so an unchanged choice is not decoded again. */
    private val kept = LastDecoded(::decode)

    /** The chosen rooms, in order; empty if none have been chosen yet. */
    fun get(context: Context): List<ChosenRoom> {
        val prefs = prefs(context)
        val (rooms, old) = migrated(
            prefs.getString(ROOMS, null),
            prefs.getString(OLD_ID, null),
            prefs.getString(OLD_NAME, null),
            prefs.getString(OLD_IP, null),
            kept::get,
        )
        if (old) {
            prefs.edit {
                putString(ROOMS, encode(rooms))
                remove(OLD_ID)
                remove(OLD_NAME)
                remove(OLD_IP)
            }
        }
        return rooms
    }

    /** Chooses [rooms], in order. A change is logged, since the tile casts to them. */
    fun set(context: Context, rooms: List<ChosenRoom>) {
        val before = get(context)
        if (before.map { it.id } != rooms.map { it.id }) Log.i(TAG, "rooms: chose ${rooms.joinToString { it.name }}")
        if (before != rooms) prefs(context).edit { putString(ROOMS, encode(rooms)) }
    }

    /** Keeps the chosen rooms' names and addresses up to date with [found], for those among them. */
    fun refresh(context: Context, found: List<ChosenRoom>) {
        val chosen = get(context)
        val fresh = refreshed(chosen, found)
        if (fresh != chosen) set(context, fresh)
    }

    private fun prefs(context: Context): SharedPreferences = context.getSharedPreferences(FILE, Context.MODE_PRIVATE)
}

/** [room] as a [ChosenRoom]. */
fun chosenOf(room: Room): ChosenRoom = ChosenRoom(room.id, room.name, room.ip)

/** [chosen] with the name and address of each found in [found] taken from there; the rest kept. */
internal fun refreshed(chosen: List<ChosenRoom>, found: List<ChosenRoom>): List<ChosenRoom> =
    chosen.map { c -> found.firstOrNull { it.id == c.id } ?: c }

/**
 * [decode] with the last text and its result kept: the same text again gives the same result,
 * without decoding. Thread-safe.
 */
internal class LastDecoded<T>(private val decode: (String) -> T) {
    private var last: Pair<String, T>? = null // Under this.

    /** [text] decoded, or the result kept from when it was last given. */
    @Synchronized
    operator fun get(text: String): T {
        last?.let { (t, result) -> if (t == text) return result }
        return decode(text).also { last = text to it }
    }
}

/** [rooms] as kept: a JSON array of `{id, name, ip}`. */
internal fun encode(rooms: List<ChosenRoom>): String =
    JSONArray(rooms.map { JSONObject().put("id", it.id).put("name", it.name).put("ip", it.ip) }).toString()

/** The rooms kept as [text] ([encode]); none when it is missing or unreadable. */
internal fun decode(text: String?): List<ChosenRoom> {
    val array = runCatching { JSONArray(text ?: return emptyList()) }.getOrNull() ?: return emptyList()
    return (0 until array.length()).mapNotNull { i ->
        val o = array.optJSONObject(i) ?: return@mapNotNull null
        val id = o.optString("id").takeIf { it.isNotEmpty() } ?: return@mapNotNull null
        ChosenRoom(id, o.optString("name"), o.optString("ip"))
    }.distinctBy { it.id }
}

/**
 * The chosen rooms from what is kept: [rooms] ([encode]) when set, else the single room an older
 * version kept as [oldId], [oldName] and [oldIp]. [rooms] is read with [read]. @return the rooms,
 * and whether they came from the old keys, which are then written in the new form and removed.
 */
internal fun migrated(
    rooms: String?,
    oldId: String?,
    oldName: String?,
    oldIp: String?,
    read: (String) -> List<ChosenRoom> = ::decode,
): Pair<List<ChosenRoom>, Boolean> {
    if (rooms != null) return read(rooms) to false
    if (oldId == null) return emptyList<ChosenRoom>() to false
    return listOf(ChosenRoom(oldId, oldName.orEmpty(), oldIp.orEmpty())) to true
}
