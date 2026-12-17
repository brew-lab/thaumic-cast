package com.thaumiccast.android.cast

import com.thaumiccast.android.rooms.ChosenRoom

/**
 * The rooms of one cast and the calls that ask core for more, apart from the connection so it
 * can be tested. Not thread-safe: the sender locks.
 *
 * A room is added by a `START_PLAYBACK` naming it ([add], then [takeWaiting] and [call] once
 * the stream is ready), as the extension's ADD_ROOMS does, and waits as joining until core
 * answers that call ([answered]): each room the answer says plays joins [playing], each other
 * fails. A room is removed with `STOP_PLAYBACK_SPEAKER` ([remove]); the last room playing is
 * never removed, as Stop ends the cast. "Only this room" ([only], the switcher's move) adds the
 * room and, once it plays, removes every other.
 *
 * A room asked for that should not play once it answers (removed while joining, or the room of
 * a move that a newer move replaced) is stopped when it does, as nothing else would stop it: it
 * would play on with the cast until Stop.
 */
internal class RoomSet {
    private val playingRooms = mutableListOf<ChosenRoom>()
    private val waiting = mutableListOf<ChosenRoom>()
    private val levels = mutableMapOf<String, Int>()
    private val calls = LinkedHashMap<String, List<ChosenRoom>>()
    private val drop = mutableSetOf<String>()
    private var onlyId: String? = null

    /** The rooms that play the cast, in the order they joined. */
    val playing: List<ChosenRoom> get() = playingRooms.toList()

    /** The rooms asked for that have not answered, other than those to stop when they do. */
    val joining: List<ChosenRoom>
        get() = (waiting + calls.values.flatten()).filter { it.id !in drop && !plays(it.id) }.distinctBy { it.id }

    /** What core's answer to a call means for the cast. */
    data class Answer(
        /** The rooms that now play it. */
        val joined: List<ChosenRoom>,
        /** The rooms asked for that did not play. */
        val failed: List<ChosenRoom>,
        /** The IPs to stop now: rooms that should not play, and the others after "only this room". */
        val stops: List<String>,
        /** No room plays and none is joining: the cast cannot go on. */
        val over: Boolean,
    )

    /**
     * Asks for [rooms], each at its level in [startLevels] (by player UUID) if it has one; a
     * room that plays or is joining already is not asked twice. Sent with the next call.
     */
    fun add(rooms: List<ChosenRoom>, startLevels: Map<String, Int> = emptyMap()) {
        for (room in rooms) {
            drop.remove(room.id)
            if (plays(room.id) || room.id in asked()) continue
            waiting += room
            startLevels[room.id]?.let { levels[room.id] = it }
        }
    }

    /** The rooms to ask for in the next call, and their start levels; none are waiting after. */
    fun takeWaiting(): Pair<List<ChosenRoom>, Map<String, Int>> {
        val rooms = waiting.toList()
        val start = rooms.mapNotNull { room -> levels.remove(room.id)?.let { room.id to it } }.toMap()
        waiting.clear()
        return rooms to start
    }

    /** Call [callId] asked for [rooms]. */
    fun call(callId: String, rooms: List<ChosenRoom>) {
        if (rooms.isNotEmpty()) calls[callId] = rooms
    }

    /**
     * Removes [room]. @return its IP when it plays and a stop must be sent now; null when it is
     * the last room playing (refused), joining (it is stopped once it answers), waiting (it is
     * never asked for) or not in the cast.
     */
    fun remove(room: ChosenRoom): String? {
        if (onlyId == room.id) onlyId = null
        if (waiting.removeAll { it.id == room.id }) {
            levels.remove(room.id)
            return null
        }
        val playingRoom = playingRooms.firstOrNull { it.id == room.id }
        if (playingRoom == null) {
            if (room.id in asked()) drop += room.id
            return null
        }
        if (playingRooms.size <= 1) return null
        playingRooms.remove(playingRoom)
        return playingRoom.ip
    }

    /**
     * Plays the cast in [room] only. @return the IPs to stop now: every other room, when [room]
     * plays already; else none, as [room] is asked for and the others stop once it plays. A
     * move it replaces that has not answered yet is stopped when it does.
     */
    fun only(room: ChosenRoom): List<String> {
        val before = onlyId
        if (before != null && before != room.id && !plays(before) && before in asked()) drop += before
        if (plays(room.id)) {
            onlyId = null
            return keepOnly(room.id)
        }
        onlyId = room.id
        add(listOf(room))
        return emptyList()
    }

    /**
     * Takes core's answer to call [callId]: [played] says which IPs play. @return what it means,
     * or null when it answers no call of this cast (or one answered already).
     */
    fun answered(callId: String?, played: (String) -> Boolean): Answer? {
        val rooms = calls.remove(callId ?: return null) ?: return null
        val joined = mutableListOf<ChosenRoom>()
        val failed = mutableListOf<ChosenRoom>()
        val stops = mutableListOf<String>()
        for (room in rooms) {
            val ok = played(room.ip)
            when {
                // Not wanted any more: once it plays, stop it. One that failed needs nothing.
                drop.remove(room.id) -> if (ok) stops += room.ip
                ok -> if (!plays(room.id)) {
                    playingRooms += room
                    joined += room
                }
                else -> {
                    failed += room
                    if (onlyId == room.id) onlyId = null
                }
            }
        }
        val only = onlyId
        if (only != null && joined.any { it.id == only }) {
            onlyId = null
            stops += keepOnly(only)
        }
        return Answer(joined, failed, stops, over = playingRooms.isEmpty() && waiting.isEmpty() && calls.isEmpty())
    }

    /**
     * Core says the room at [ip] stopped playing the cast. @return that room, now out of the
     * cast, or null when it does not play it.
     */
    fun left(ip: String): ChosenRoom? {
        val room = playingRooms.firstOrNull { it.ip == ip } ?: return null
        playingRooms.remove(room)
        if (onlyId == room.id) onlyId = null
        return room
    }

    /** Keeps the room with player UUID [id] only. @return the other rooms' IPs, to stop. */
    private fun keepOnly(id: String): List<String> {
        val others = playingRooms.filter { it.id != id }
        playingRooms.removeAll(others)
        waiting.removeAll { it.id != id }
        for (rooms in calls.values) rooms.filter { it.id != id }.forEach { drop += it.id }
        return others.map { it.ip }
    }

    private fun plays(id: String): Boolean = playingRooms.any { it.id == id }

    /** The player UUIDs of the rooms asked for that have not answered, waiting ones included. */
    private fun asked(): Set<String> = (waiting.map { it.id } + calls.values.flatten().map { it.id }).toSet()
}
