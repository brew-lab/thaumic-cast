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
 * room and, once it plays, removes every room the cast had when it was asked; a room added
 * after it stays.
 *
 * A room asked for that should not play once it answers (removed while joining, or the room of
 * a move that a newer move replaced) is stopped when it does, as nothing else would stop it: it
 * would play on with the cast until Stop. Each room stopped is kept until core says it stopped
 * ([left]); if core says the stop failed ([stopFailed]), the room still plays the cast, so it
 * goes back into [playing].
 *
 * [choice] is what the user asked for, which the tile casts to next: the rooms added, less those
 * removed, those that did not join and those a move left. A room that stops playing by itself
 * stays in it, and one that did not join is back in it if it plays after all. While a move is
 * pending it is the move's room and those added since; the rooms from before are back in it if the
 * move fails. A room added to the cast's group in the Sonos app plays the cast too ([joined]).
 */
internal class RoomSet {
    private val playingRooms = mutableListOf<ChosenRoom>()
    private val waiting = mutableListOf<ChosenRoom>()
    private val levels = mutableMapOf<String, Int>()
    private val calls = LinkedHashMap<String, List<ChosenRoom>>()
    private val drop = mutableSetOf<String>()
    private val stopping = LinkedHashMap<String, ChosenRoom>()
    private var onlyId: String? = null

    private var chosen: List<ChosenRoom> = emptyList()

    /** What [chosen] was before the pending move, kept in case the move fails. */
    private var chosenBefore: List<ChosenRoom> = emptyList()

    /** The player UUIDs of the rooms added in the Sonos app, not asked for here ([joined]). */
    private val unasked = mutableSetOf<String>()

    /**
     * The player UUIDs of the rooms asked for that did not join: core reports one that plays
     * after all as it does a room added in the Sonos app, and only this tells them apart.
     */
    private val refused = mutableSetOf<String>()

    /** The player UUIDs of the rooms the pending move stops once its room plays. */
    private var onlyOthers: Set<String> = emptySet()

    /** The rooms that play the cast, in the order they joined. */
    val playing: List<ChosenRoom> get() = playingRooms.toList()

    /** The rooms asked for that have not answered, other than those to stop when they do. */
    val joining: List<ChosenRoom>
        get() = (waiting + calls.values.flatten()).filter { it.id !in drop && !plays(it.id) }.distinctBy { it.id }

    /**
     * The rooms the user asked for, in order: what the tile casts to next. When there are none
     * (only rooms added in the Sonos app are left), the rooms the cast has.
     */
    val choice: List<ChosenRoom>
        get() = chosen.ifEmpty { (playingRooms + joining).distinctBy { it.id } }

    /** The rooms as the screen shows them now. */
    fun now(): Rooms {
        val joiningNow = joining
        return Rooms(playing, joiningNow, levels.filterKeys { id -> joiningNow.any { it.id == id } }, choice)
    }

    /**
     * The rooms of the cast at one moment.
     *
     * @property playing the rooms that play it, in the order they joined.
     * @property joining the rooms asked for that have not answered.
     * @property joinLevels the level each joining room was asked to start at, by player UUID,
     *   when one was given (Undo, or a hand-set start).
     * @property choice the rooms the user asked for ([RoomSet.choice]).
     */
    data class Rooms(
        val playing: List<ChosenRoom> = emptyList(),
        val joining: List<ChosenRoom> = emptyList(),
        val joinLevels: Map<String, Int> = emptyMap(),
        val choice: List<ChosenRoom> = emptyList(),
    )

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
            onlyOthers = onlyOthers - room.id
            choose(room)
            unasked.remove(room.id)
            refused.remove(room.id)
            if (plays(room.id) || room.id in asked()) continue
            waiting += room
            startLevels[room.id]?.let { levels[room.id] = it }
        }
    }

    /**
     * The rooms to ask for in the next call, and their start levels; none are waiting after.
     * The levels stay known ([now]) until the call is answered.
     */
    fun takeWaiting(): Pair<List<ChosenRoom>, Map<String, Int>> {
        val rooms = waiting.toList()
        val start = rooms.mapNotNull { room -> levels[room.id]?.let { room.id to it } }.toMap()
        waiting.clear()
        return rooms to start
    }

    /** Call [callId] asked for [rooms]. */
    fun call(callId: String, rooms: List<ChosenRoom>) {
        if (rooms.isNotEmpty()) calls[callId] = rooms
    }

    /**
     * Removes [room]. @return null when it is not taken out: it is the last room playing, or
     * not in the cast. Else the IPs to stop now: its own when it plays; none when it is joining
     * (it is stopped once it answers) or waiting (it is never asked for).
     */
    fun remove(room: ChosenRoom): List<String>? {
        refused.remove(room.id)
        val playingRoom = playingRooms.firstOrNull { it.id == room.id }
        val stops = when {
            waiting.any { it.id == room.id } -> {
                waiting.removeAll { it.id == room.id }
                levels.remove(room.id)
                emptyList()
            }
            playingRoom == null -> {
                if (room.id !in asked() || room.id in drop) return null
                drop += room.id
                emptyList()
            }
            playingRooms.size <= 1 -> return null
            else -> {
                playingRooms.remove(playingRoom)
                stopping[playingRoom.ip] = playingRoom
                listOf(playingRoom.ip)
            }
        }
        unchoose(room.id)
        if (onlyId == room.id) endMove()
        return stops
    }

    /**
     * Plays the cast in [room] only. @return the IPs to stop now: every other room, when [room]
     * plays already; else none, as [room] is asked for and the rooms the cast has now stop once
     * it plays. A move it replaces that has not answered yet is stopped when it does.
     */
    fun only(room: ChosenRoom): List<String> {
        val before = onlyId
        if (before != null && !plays(before)) {
            // That move alone chose its room, unless [chosenBefore] has it too.
            chosen = chosen.filter { it.id != before }
            if (before != room.id && before in asked()) drop += before
        }
        endMove()
        // With those that did not join: one may play after all before [room] does.
        onlyOthers = playingRooms.map { it.id }.toSet() + asked() + refused - room.id
        chosenBefore = chosen
        chosen = listOf(room)
        if (plays(room.id)) return keepOnly(room.id)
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
            levels.remove(room.id)
            if (!ok) unchoose(room.id)
            when {
                // Not wanted any more: once it plays, stop it.
                drop.remove(room.id) -> if (ok) {
                    stopping[room.ip] = room
                    stops += room.ip
                }
                ok -> if (!plays(room.id)) {
                    playingRooms += room
                    joined += room
                }
                else -> {
                    failed += room
                    refused += room.id
                }
            }
        }
        val only = onlyId
        if (only != null && joined.any { it.id == only }) {
            stops += keepOnly(only)
        } else if (only != null && failed.any { it.id == only }) {
            endMove()
        }
        return Answer(joined, failed, stops, over = playingRooms.isEmpty() && waiting.isEmpty() && calls.isEmpty())
    }

    /** Whether the room at [ip] plays, was asked for and has not answered, or is being stopped. */
    fun knows(ip: String): Boolean =
        ip in stopping || (playingRooms + waiting + calls.values.flatten()).any { it.ip == ip }

    /**
     * Core says [room] plays the cast. @return whether that is news: a room that plays already,
     * was asked for (its answer says so too) or is being stopped is not. It plays from now on. One
     * that was asked for and did not join at first is back in the [choice]; any other was added to
     * the cast's group in the Sonos app, and is not part of it.
     */
    fun joined(room: ChosenRoom): Boolean {
        if (knows(room.ip)) return false
        playingRooms += room
        if (refused.remove(room.id)) choose(room) else unasked += room.id
        return true
    }

    /**
     * Core says the room at [ip] stopped playing the cast. @return that room, now out of the
     * cast, or null when it does not play it (a stop this set sent is only confirmed).
     */
    fun left(ip: String): ChosenRoom? {
        stopping.remove(ip)
        val room = playingRooms.firstOrNull { it.ip == ip } ?: return null
        playingRooms.remove(room)
        if (onlyId == room.id) endMove()
        return room
    }

    /**
     * Core says it could not stop the room at [ip]; [sessionGone] that it had no session there,
     * so the room does not play the cast. @return the room, back among those that play it and
     * in the [choice] if it was asked for, or null when this set did not stop it or it does not play.
     */
    fun stopFailed(ip: String, sessionGone: Boolean): ChosenRoom? {
        val room = stopping.remove(ip) ?: return null
        if (sessionGone || plays(room.id)) return null
        playingRooms += room
        if (room.id !in unasked) choose(room)
        return room
    }

    /**
     * Keeps the room with player UUID [id] and drops the rooms the move named ([onlyOthers]).
     * @return the IPs of those that play, to stop: the room leading the cast (the first to
     * play) last, so that core, which hands the lead of a group to one of the rooms that follow
     * it, never hands it to a room the next stop removes.
     */
    private fun keepOnly(id: String): List<String> {
        val leaving = onlyOthers
        chosenBefore = emptyList()
        endMove()
        refused -= leaving
        val leader = playingRooms.firstOrNull()
        val others = playingRooms.filter { it.id != id && it.id in leaving }.sortedBy { it == leader }
        playingRooms.removeAll(others)
        others.forEach { stopping[it.ip] = it }
        waiting.removeAll { it.id != id && it.id in leaving }
        for (rooms in calls.values) rooms.filter { it.id != id && it.id in leaving }.forEach { drop += it.id }
        return others.map { it.ip }
    }

    /** No move is pending any more: the rooms chosen before it are chosen again, ahead of any since. */
    private fun endMove() {
        onlyId = null
        onlyOthers = emptySet()
        chosen = (chosenBefore + chosen).distinctBy { it.id }
        chosenBefore = emptyList()
    }

    /** Puts [room] in the [choice], once: if the pending move leaves it, only should the move fail. */
    private fun choose(room: ChosenRoom) {
        when {
            room.id in onlyOthers -> chosenBefore += room
            chosen.none { it.id == room.id } -> chosen += room
        }
    }

    /** Takes the room with player UUID [id] out of the [choice], whether or not a pending move fails. */
    private fun unchoose(id: String) {
        chosen = chosen.filter { it.id != id }
        chosenBefore = chosenBefore.filter { it.id != id }
    }

    private fun plays(id: String): Boolean = playingRooms.any { it.id == id }

    /** The player UUIDs of the rooms asked for that have not answered, waiting ones included. */
    private fun asked(): Set<String> = (waiting.map { it.id } + calls.values.flatten().map { it.id }).toSet()
}
