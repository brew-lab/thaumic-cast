package com.thaumiccast.android.rooms

import android.content.Context
import android.util.Log
import androidx.core.content.edit
import com.thaumiccast.android.core.TAG

/**
 * The room the next cast plays in, kept across launches so the Quick Settings tile can cast
 * with no screen open, even before core has found the rooms again.
 *
 * @property id the room's player UUID, which outlives a change of address.
 * @property name the room's name, for the notification.
 * @property ip the address it had when last seen.
 */
data class ChosenRoom(val id: String, val name: String, val ip: String)

/** Reads and writes the [ChosenRoom]. */
object RoomChoice {
    private const val FILE = "room_choice"
    private const val ID = "id"
    private const val NAME = "name"
    private const val IP = "ip"

    /** The chosen room, or null if none has been chosen yet. */
    fun get(context: Context): ChosenRoom? {
        val prefs = context.getSharedPreferences(FILE, Context.MODE_PRIVATE)
        val id = prefs.getString(ID, null) ?: return null
        return ChosenRoom(id, prefs.getString(NAME, null).orEmpty(), prefs.getString(IP, null).orEmpty())
    }

    /** Chooses [room], and returns it as chosen. */
    fun set(context: Context, room: Room): ChosenRoom =
        ChosenRoom(room.id, room.name, room.ip).also { set(context, it) }

    /** Chooses [room]. A change of room is logged, since the tile casts to it. */
    fun set(context: Context, room: ChosenRoom) {
        val prefs = context.getSharedPreferences(FILE, Context.MODE_PRIVATE)
        if (prefs.getString(ID, null) != room.id) Log.i(TAG, "rooms: chose ${room.name}")
        prefs.edit {
            putString(ID, room.id)
            putString(NAME, room.name)
            putString(IP, room.ip)
        }
    }

    /** Keeps the chosen room's name and address up to date with [rooms], if it is among them. */
    fun refresh(context: Context, rooms: List<Room>) {
        val chosen = get(context) ?: return
        val room = rooms.firstOrNull { it.id == chosen.id } ?: return
        if (room.name != chosen.name || room.ip != chosen.ip) set(context, room)
    }
}
