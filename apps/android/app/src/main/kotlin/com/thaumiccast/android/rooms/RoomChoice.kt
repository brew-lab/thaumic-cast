package com.thaumiccast.android.rooms

import android.content.Context
import android.content.SharedPreferences
import android.util.Log
import androidx.core.content.edit
import com.thaumiccast.android.core.TAG
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.atomic.AtomicBoolean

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

    /** The chosen rooms, in order; empty if none have been chosen yet. */
    fun get(context: Context): List<ChosenRoom> {
        val prefs = prefs(context)
        val (rooms, old) = migrated(
            prefs.getString(ROOMS, null),
            prefs.getString(OLD_ID, null),
            prefs.getString(OLD_NAME, null),
            prefs.getString(OLD_IP, null),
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

    /**
     * Chooses [rooms], in order, with the names and addresses of those found now ([Rooms]). A
     * change is logged, since the tile casts to them.
     */
    @Synchronized
    fun set(context: Context, rooms: List<ChosenRoom>) {
        val fresh = refreshed(rooms, Rooms.list.value.map(::chosenOf))
        val before = get(context)
        if (before.map { it.id } != fresh.map { it.id }) Log.i(TAG, "rooms: chose ${fresh.joinToString { it.name }}")
        if (before != fresh) prefs(context).edit { putString(ROOMS, encode(fresh)) }
    }

    private val watching = AtomicBoolean()

    /**
     * From the first call, for the process's life: keeps the chosen rooms' names and addresses in
     * step with each room list core finds, so the tile, the consent screen and the notification
     * see a renamed room or a new address with no screen open. Not on a level or play state.
     */
    fun watch(context: Context) {
        if (!watching.compareAndSet(false, true)) return
        val app = context.applicationContext
        CoroutineScope(Dispatchers.Default).launch {
            Rooms.list.map { it.map(::chosenOf) }.distinctUntilChanged().collect { refresh(app) }
        }
    }

    /** Takes the names and addresses found now; read and written as one, so it never undoes a choice. */
    @Synchronized
    private fun refresh(context: Context) = set(context, get(context))

    private fun prefs(context: Context): SharedPreferences = context.getSharedPreferences(FILE, Context.MODE_PRIVATE)
}

/** [room] as a [ChosenRoom]. */
fun chosenOf(room: Room): ChosenRoom = ChosenRoom(room.id, room.name, room.ip)

/** [chosen] with the name and address of each found in [found] taken from there; the rest kept. */
internal fun refreshed(chosen: List<ChosenRoom>, found: List<ChosenRoom>): List<ChosenRoom> =
    chosen.map { c -> found.firstOrNull { it.id == c.id } ?: c }

/**
 * [rooms] with the name each has in [found], where it is found. Only the name, unlike
 * [refreshed]: a live cast plays at the address it started with, which its levels are kept by.
 */
internal fun named(rooms: List<ChosenRoom>, found: List<Room>): List<ChosenRoom> =
    rooms.map { c -> found.firstOrNull { it.id == c.id }?.let { c.copy(name = it.name) } ?: c }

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
 * version kept as [oldId], [oldName] and [oldIp]. @return the rooms, and whether they came from
 * the old keys, which are then written in the new form and removed.
 */
internal fun migrated(rooms: String?, oldId: String?, oldName: String?, oldIp: String?): Pair<List<ChosenRoom>, Boolean> {
    if (rooms != null) return decode(rooms) to false
    if (oldId == null) return emptyList<ChosenRoom>() to false
    return listOf(ChosenRoom(oldId, oldName.orEmpty(), oldIp.orEmpty())) to true
}
