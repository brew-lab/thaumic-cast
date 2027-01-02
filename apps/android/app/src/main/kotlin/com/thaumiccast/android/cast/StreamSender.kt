package com.thaumiccast.android.cast

import android.os.SystemClock
import android.util.Log
import com.thaumiccast.android.core.CoreAddress
import com.thaumiccast.android.core.HEARTBEAT
import com.thaumiccast.android.core.HEARTBEAT_MS
import com.thaumiccast.android.core.TAG
import com.thaumiccast.android.core.loopbackClient
import com.thaumiccast.android.rooms.ChosenRoom
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okio.ByteString.Companion.toByteString
import org.json.JSONArray
import org.json.JSONObject
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit

/**
 * Sends captured PCM to core over `/ws`, as the extension's PCM worker does: a `HANDSHAKE` with
 * the encoder config, which asks for low delay if [lowDelay] ([handshakePayload]), then one
 * binary message per 20 ms frame of interleaved little-endian 16-bit samples, and a `HEARTBEAT`
 * every [HEARTBEAT_MS].
 *
 * Once core has the first frame (`STREAM_READY`) it plays the stream in [rooms] with one
 * `START_PLAYBACK` naming them as the extension does ([startPlaybackPayload]), each at its level
 * in [startLevels] (by player UUID) if it has one, else no louder than [startLimit]. Core plays
 * the rooms as one Sonos group of their own, out of any group they were in, and puts each back
 * when it leaves the cast. [add] asks for more rooms the same way, as the extension's ADD_ROOMS
 * does, and [remove] stops one, as its Remove does; [only] adds a room and, once it plays, stops
 * every other (the switcher's move). Which rooms play, which are joining and which did not join
 * is kept by a [RoomSet], from each call's own answer.
 * Moving the cast off the room that leads it is not gapless: core hands the cast to another
 * room, which starts the stream afresh and buffers before it plays.
 *
 * [setVolume] and [setMute] set a room's own level and mute, or with `group` the whole cast's,
 * merged by a [VolumeQueue]. [events] hears the rooms that play and join, the rooms that did not
 * join or that left a cast that carries on, a room core could not stop, each own level and mute
 * core reports, and when the cast cannot go on, which includes core saying its last room stopped
 * playing the stream or the stream ended ([castEndOf]). A room of the cast whose Sonos transport
 * stays `Stopped` leaves it the same way, or ends it as its last room, as in the extension
 * ([transportStopOf]): core ends no room's session for that. It is called on OkHttp's threads,
 * the heartbeat's and the caller's, and for the rooms under the sender's lock, so each snapshot
 * it hears is newer than the one before.
 */
internal class StreamSender(
    private val core: CoreAddress,
    rooms: List<ChosenRoom>,
    startLevels: Map<String, Int>,
    private val roomAt: (ip: String) -> ChosenRoom?,
    private val startLimit: () -> Int?,
    private val lowDelay: Boolean,
    private val events: Events,
) : LevelSender {
    /** What the capture service hears from the sender. */
    interface Events {
        /**
         * The cast's rooms are now [now]; [failed] were asked to play it and did not, and it
         * goes on in the others. Called under the sender's lock: it must not block.
         */
        fun rooms(now: RoomSet.Rooms, failed: List<ChosenRoom>)

        /** [room] stopped playing the cast, for [reason]; it goes on in the others. */
        fun roomLeft(room: ChosenRoom, reason: LeftReason)

        /** Core could not stop [room], which was taken out of the cast: it plays it still. */
        fun stopFailed(room: ChosenRoom)

        /** Core moved the cast off UPnP, which was switched off: it goes on, after a short skip. */
        fun moved()

        /**
         * The cast cannot go on, because of [problem]. [rooms] are the rooms that stopped playing
         * it, for the screen to name, or empty when no room is to blame.
         */
        fun failed(problem: CastProblem, rooms: List<ChosenRoom>)

        /**
         * Core reported [ip]'s own level: the answer to a volume command, or a change made on
         * the Sonos side (the Sonos app, the speaker's buttons). [fixed] is null when it did not
         * say whether the output is fixed.
         */
        fun levelHeard(ip: String, volume: Int, fixed: Boolean?)

        /** Core reported whether [ip] itself is muted: an answer, or a change on the Sonos side. */
        fun muteHeard(ip: String, muted: Boolean)
    }

    private val heartbeat = Executors.newSingleThreadScheduledExecutor { Thread(it, "cast-heartbeat") }
    private val frameBytes = ByteBuffer.allocate(FRAME_SAMPLES * CHANNELS * 2).order(ByteOrder.LITTLE_ENDIAN)
    @Volatile private var socket: WebSocket? = null
    @Volatile private var ready = false

    private val lock = Any()
    private var stopped = false // Under lock, as are all below.
    private var streamId = ""
    private var streamReady = false
    private val set = RoomSet().apply { add(rooms, startLevels) }
    private var calls = 0
    private val volumes = VolumeQueue()
    private val resyncs = mutableMapOf<VolumeCommand, ScheduledFuture<*>>()
    private val transports = TransportWaits(SystemClock::elapsedRealtime) { delayMs, task ->
        runCatching { heartbeat.schedule(task, delayMs, TimeUnit.MILLISECONDS) }
            .getOrNull()
            ?.let { future -> { future.cancel(false) } } // Refused only once stopped.
    }

    /** Opens the connection and sends the handshake. Returns at once; frames before the ack are dropped. */
    fun start() {
        socket = loopbackClient.newWebSocket(core.wsRequest(), Listener())
        heartbeat.scheduleWithFixedDelay(
            { socket?.send(HEARTBEAT) },
            HEARTBEAT_MS,
            HEARTBEAT_MS,
            TimeUnit.MILLISECONDS,
        )
    }

    /**
     * Sends one frame of [FRAME_SAMPLES] interleaved stereo samples. Called on the capture thread.
     *
     * OkHttp queues sends and refuses past 16 MiB; this drops frames well before that, so a
     * stalled link costs a gap rather than minutes of stale audio.
     */
    fun send(samples: ShortArray) {
        val ws = socket
        if (!ready || ws == null || ws.queueSize() > MAX_QUEUE_BYTES) return
        frameBytes.clear()
        frameBytes.asShortBuffer().put(samples, 0, FRAME_SAMPLES * CHANNELS)
        ws.send(frameBytes.array().toByteString())
    }

    /**
     * Adds [rooms] to the cast, each at its level in [startLevels] (by player UUID) if it has one
     * and else no louder than [startLimit]: at once if the stream is ready, else when it is.
     */
    fun add(rooms: List<ChosenRoom>, startLevels: Map<String, Int> = emptyMap()) {
        change {
            set.add(rooms, startLevels)
            emptyList()
        }
    }

    /**
     * Takes [room] out of the cast, unless it is the last room playing.
     * @return whether it was taken out (false: refused, not in the cast, or the cast is over).
     */
    fun remove(room: ChosenRoom): Boolean = change { set.remove(room) }

    /** Plays the cast in [room] only: it joins, and once it plays every other room stops. */
    fun only(room: ChosenRoom) {
        change { set.only(room) }
    }

    /**
     * Makes [what] to the room set, under the lock: then stops the IPs it returns, asks for any
     * room waiting if the stream is ready, and tells [events] the rooms now. A null from [what]
     * changed nothing. @return false when nothing changed.
     */
    private fun change(what: () -> List<String>?): Boolean = synchronized(lock) {
        if (stopped) return false
        val stops = what() ?: return false
        stopRooms(stops)
        if (streamReady) call()
        events.rooms(set.now(), emptyList())
        true
    }

    /**
     * Sets [ip]'s own Sonos level to [volume] (0-100) with `SET_VOLUME`, as the extension sets a
     * room's level, or with [group] the level of the whole cast [ip] plays in, as its master
     * does; merged with the changes before it. Once changes stop for [CastVolume.ECHO_MS] it asks
     * for the level of [ip], or of every room after a group set, as levels heard meanwhile were
     * taken as echoes and a set may have failed.
     *
     * @return false when the connection has gone, so nothing will be sent.
     */
    override fun setVolume(ip: String, volume: Int, group: Boolean): Boolean = synchronized(lock) {
        if (!volumeCommand(VolumeCommand(if (group) castIp(ip) else ip, volume, group = group))) return false
        val ips = if (group) set.playing.map { it.ip } else listOf(ip)
        ips.forEach { askLater(VolumeCommand(it, null)) }
        true
    }

    /**
     * Mutes ([muted]) or unmutes [ip] with `SET_MUTE`, or with [group] the whole cast, as the
     * extension does. Then, as for [setVolume], it asks once mute changes stop for
     * [CastVolume.ECHO_MS].
     *
     * @return false when the connection has gone, so nothing will be sent.
     */
    override fun setMute(ip: String, muted: Boolean, group: Boolean): Boolean = synchronized(lock) {
        if (!volumeCommand(VolumeCommand.mute(if (group) castIp(ip) else ip, muted, group))) return false
        val ips = if (group) set.playing.map { it.ip } else listOf(ip)
        ips.forEach { askLater(VolumeCommand.mute(it, null)) }
        true
    }

    /**
     * The IP a group set goes to: [ip] while it plays the cast, else the first room that does,
     * as the screen may not yet know [ip] has left. Under lock.
     */
    private fun castIp(ip: String): String {
        val playing = set.playing
        return if (playing.any { it.ip == ip }) ip else playing.firstOrNull()?.ip ?: ip
    }

    /** Sends [ask] after [CastVolume.ECHO_MS], in place of the same ask waiting. Under lock. */
    private fun askLater(ask: VolumeCommand) {
        resyncs.remove(ask)?.cancel(false)
        runCatching {
            heartbeat.schedule(
                { synchronized(lock) { volumeCommand(ask) } },
                CastVolume.ECHO_MS,
                TimeUnit.MILLISECONDS,
            )
        }.getOrNull()?.let { resyncs[ask] = it } // Rejected only once stopped.
    }

    /** Closes the connection; core ends the stream, and the rooms stop, when it goes. */
    fun stop() {
        synchronized(lock) {
            stopped = true
            volumes.clear()
            transports.clear()
        }
        ready = false
        heartbeat.shutdownNow()
        socket?.close(NORMAL_CLOSURE, "cast stopped")
        socket = null
    }

    /** Sends `START_PLAYBACK` for the rooms waiting, if any, as a new call. Under lock. */
    private fun call() {
        val (rooms, levels) = set.takeWaiting()
        if (rooms.isEmpty()) return
        val callId = (++calls).toString()
        set.call(callId, rooms)
        val limit = startLimit()
        send("START_PLAYBACK", startPlaybackPayload(rooms, callId, limit, levels))
        val louder = limit?.let { "no louder than $it" } ?: "with no limit"
        Log.i(TAG, "cast: START_PLAYBACK #$callId in ${rooms.joinToString { it.name }}, $louder")
    }

    /**
     * Stops each room at [ips], which the cast no longer plays in, in order, and forgets the
     * volume commands and asks waiting for them: a group set waiting moves to a room that plays.
     * Under lock.
     */
    private fun stopRooms(ips: List<String>) {
        if (ips.isEmpty()) return
        for (ip in ips) {
            Log.i(TAG, "cast: stopping $ip")
            send("STOP_PLAYBACK_SPEAKER", JSONObject().put("streamId", streamId).put("ip", ip).put("reason", "user_removed"))
        }
        ips.forEach(transports::forget)
        val gone = ips.toSet()
        volumes.forget(gone, set.playing.firstOrNull()?.ip)
        resyncs.keys.filter { it.ip in gone }.forEach { resyncs.remove(it)?.cancel(false) }
    }

    /**
     * Takes core's answer to call [callId]: [played] says whether each room's IP plays, [why]
     * gives core's reason for a room that did not, and [gone] that core no longer has the stream.
     * Answers to no call of this cast are ignored. The rooms that did not play are failed joins;
     * the cast ends only when no room plays and none is joining.
     */
    private fun answered(
        callId: String?,
        played: (String) -> Boolean,
        gone: Boolean = false,
        why: (String) -> String? = { null },
    ) {
        val (problem, rooms) = synchronized(lock) {
            if (stopped) return
            // Core no longer has the stream, so no room can play it: its `ended` was missed.
            if (gone) {
                Log.w(TAG, "cast: core no longer has the stream; the cast cannot go on")
                stopped = true
                return@synchronized CastProblem.ROOM_STOPPED to set.playing
            }
            val answer = set.answered(callId, played) ?: return
            answer.failed.forEach { room ->
                val reason = why(room.ip)?.let { ": $it" }.orEmpty()
                Log.w(TAG, "cast: ${room.name} did not start playing$reason")
            }
            stopRooms(answer.stops)
            if (answer.over) {
                stopped = true
                val silent = answer.failed.firstOrNull { why(it.ip) == NOT_ANSWERING }
                val problem = if (silent != null) CastProblem.ROOM_NOT_ANSWERING else CastProblem.PLAYBACK_FAILED
                return@synchronized problem to listOfNotNull(silent)
            }
            answer.joined.forEach(::roomPlays)
            events.rooms(set.now(), answer.failed)
            return
        }
        ready = false
        events.failed(problem, rooms)
    }

    /** [room] plays the cast from now on. Under lock. */
    private fun roomPlays(room: ChosenRoom) {
        transports.joined(room.ip)
        // The volume line waits for the room's level, which core may have just lowered to the
        // start limit: ask for it, and whether the room is muted.
        volumeCommand(VolumeCommand(room.ip, null))
        volumeCommand(VolumeCommand.mute(room.ip, null))
    }

    /**
     * Queues [command] and sends it, or the next one, if none is in flight. Under lock.
     *
     * @return false when the cast has stopped or the connection has gone.
     */
    private fun volumeCommand(command: VolumeCommand): Boolean {
        if (stopped || socket == null) return false
        volumes.offer(command)?.let(::sendVolume)
        return true
    }

    /** Core answered the volume command in flight: sends the next, if any. Under lock. */
    private fun volumeAnswered() {
        volumes.answered()?.let(::sendVolume)
    }

    /** Sends [command]; if it cannot go, forgets every waiting one. Under lock. */
    private fun sendVolume(command: VolumeCommand) {
        val (type, payload) = volumeMessageOf(command)
        if (!send(type, payload)) volumes.clear()
    }

    /** Sends one `{type, payload}` control message. @return false when it cannot be sent. */
    private fun send(type: String, payload: JSONObject): Boolean =
        socket?.send(JSONObject().put("type", type).put("payload", payload).toString()) == true

    /**
     * Passes on a room's own level or mute in [report] (not the answer to a group set, see
     * [ownOf]), then, if it is an answer, sends the next command.
     */
    private fun volumeReported(report: VolumeReport) {
        val own = synchronized(lock) {
            ownOf(report, volumes.inFlight).also { if (report.answers) volumeAnswered() }
        }
        if (own.ip.isEmpty()) return
        own.volume?.let { events.levelHeard(own.ip, it, own.fixed) }
        own.muted?.let { events.muteHeard(own.ip, it) }
    }

    /**
     * Core reported that a stream plays in a room ([message], `playbackStarted`). A room of this
     * cast that this sender is not asking for was added to its group in the Sonos app, or joined
     * after core said it did not. It is one of the cast's rooms from now on.
     */
    private fun streamStarted(message: JSONObject) {
        val ip = message.optString("speakerIp")
        synchronized(lock) {
            if (stopped || streamId.isEmpty() || message.optString("streamId") != streamId) return
            // The rooms asked for may play before core's list has any room.
            if (set.knows(ip)) return
            val room = roomAt(ip)
            if (room == null) {
                Log.w(TAG, "cast: core says $ip plays the cast, but no room is known there")
                return
            }
            if (!set.joined(room)) return
            roomPlays(room)
            Log.i(TAG, "cast: ${room.name} ($ip) was added on the Sonos side, or joined late; it is in the cast")
            events.rooms(set.now(), emptyList())
        }
    }

    /**
     * Core reported that a stream stopped playing in a room, or ended. If it is this cast in its
     * last room, or the stream ended, the cast cannot go on; another room of it leaves, and the
     * cast carries on. Rooms this sender stopped itself, and other casts' streams, are only
     * logged.
     */
    private fun streamStopped(message: JSONObject) {
        val type = message.optString("type")
        val where = message.optString("speakerIp").takeIf { it.isNotEmpty() }?.let { " in $it" }.orEmpty()
        val reason = message.optString("reason").takeIf { it.isNotEmpty() }?.let { " ($it)" }.orEmpty()
        val (stop, rooms) = synchronized(lock) {
            if (stopped) return
            if (streamId.isEmpty() || message.optString("streamId") != streamId) return
            val playing = set.playing
            when (val stop = castEndOf(message, streamId, playing.map { it.ip }.toSet())) {
                is StreamStop.Ended -> {
                    stopped = true
                    // `ended` stops every room; a last room's stop, that room.
                    stop to if (type == "ended") playing else playing.filter { it.ip == stop.ip }
                }
                is StreamStop.Left -> {
                    Log.i(TAG, "cast: core says $type$where$reason: the cast carries on without it")
                    val room = set.left(stop.ip)
                    // A room stopped with others (core's user_removed) leaves without a word.
                    if (room != null && stop.reason != null) events.roomLeft(room, stop.reason)
                    events.rooms(set.now(), emptyList())
                    return
                }
                null -> {
                    // A room this sender stopped, now confirmed, or one the cast does not play in.
                    if (type == "playbackStopped") set.left(message.optString("speakerIp"))
                    Log.i(TAG, "cast: core says $type$where$reason, not a room the cast plays in")
                    return
                }
            }
        }
        Log.w(TAG, "cast: core says $type$where$reason: the cast cannot go on")
        ready = false
        events.failed(stop.problem, rooms)
    }

    /**
     * Core could not stop a room ([message], `playbackStopFailed`). If it is one this sender
     * stopped and core still plays the cast there, the room goes back into the cast, with a line
     * saying so; else it is only logged.
     */
    private fun stopFailed(message: JSONObject) {
        val ip = message.optString("speakerIp")
        val error = message.optString("error")
        synchronized(lock) {
            if (stopped || streamId.isEmpty() || message.optString("streamId") != streamId) return
            Log.w(TAG, "cast: core could not stop $ip: $error")
            val room = set.stopFailed(ip, sessionGone = error == SESSION_NOT_FOUND) ?: return
            Log.i(TAG, "cast: ${room.name} plays the cast still; it is back in it")
            events.stopFailed(room)
            events.rooms(set.now(), emptyList())
        }
    }

    /** Core moved a cast off UPnP ([message], `castMoved`): said if it is this one ([movedBy]). */
    private fun castMoved(message: JSONObject) {
        synchronized(lock) {
            if (stopped || !movedBy(message, streamId)) return
            Log.i(TAG, "cast: Sonos UPnP was switched off; core moved the cast off it")
            events.moved()
        }
    }

    /**
     * Core reported a room's Sonos transport state ([message]). As the extension does, it counts
     * only once it has held for [TRANSPORT_SETTLE_MS], so a room passing through `Stopped` on its
     * way to playing is not taken for one that stopped; then [transportSettled] decides. A report
     * from a room not yet playing the cast never counts ([TransportWaits]).
     */
    private fun transportHeard(message: JSONObject) {
        val (ip, state) = transportOf(message) ?: return
        synchronized(lock) {
            if (stopped) return
            val room = set.playing.firstOrNull { it.ip == ip }
            val delayMs = transports.heard(ip, state, inCast = room != null) { heard -> transportSettled(ip, heard) }
            if (room != null && state == TRANSPORT_STOPPED) {
                Log.i(TAG, "cast: ${room.name} ($ip) reports $state; it leaves unless that changes in $delayMs ms")
            }
        }
    }

    /**
     * The room at [ip] has held the transport state of report [heard] for its whole wait:
     * a room of the cast that stays `Stopped` leaves it, or ends it if it was the last
     * ([transportStopOf]). A room of the cast that is paused stays in it: the extension pauses
     * its tab then, but the phone's audio belongs to other apps and cannot be paused from here,
     * so the cast goes on as it is and the room plays again when Sonos resumes.
     */
    private fun transportSettled(ip: String, heard: Long) {
        val (problem, room) = synchronized(lock) {
            if (stopped) return
            // A newer report for the room is waiting its turn, or this one does not count.
            val state = transports.settled(ip, heard) ?: return
            val playing = set.playing
            val room = playing.firstOrNull { it.ip == ip } ?: return
            if (state == TRANSPORT_PAUSED) {
                Log.i(TAG, "cast: ${room.name} ($ip) is paused on the Sonos side; the cast goes on")
            }
            when (val stop = transportStopOf(ip, state, playing.map { it.ip }.toSet())) {
                null -> return
                is StreamStop.Left -> {
                    Log.w(TAG, "cast: ${room.name} ($ip) stayed $state: the cast carries on without it")
                    set.left(ip)
                    stop.reason?.let { events.roomLeft(room, it) }
                    events.rooms(set.now(), emptyList())
                    return
                }
                is StreamStop.Ended -> {
                    Log.w(TAG, "cast: ${room.name} ($ip), its last room, stayed $state: the cast cannot go on")
                    stopped = true
                    stop.problem to room
                }
            }
        }
        ready = false
        events.failed(problem, listOf(room))
    }

    /** The connection went: unless the cast was stopped, it cannot go on. */
    private fun lost(why: String) {
        ready = false
        val wasStopped = synchronized(lock) { stopped.also { stopped = true } }
        if (wasStopped) return
        Log.w(TAG, "cast: the connection to core went: $why")
        events.failed(CastProblem.CAST_FAILED, emptyList())
    }

    private inner class Listener : WebSocketListener() {
        override fun onOpen(webSocket: WebSocket, response: Response) {
            webSocket.send(JSONObject().put("type", "HANDSHAKE").put("payload", handshakePayload(lowDelay)).toString())
        }

        override fun onMessage(webSocket: WebSocket, text: String) {
            val message = runCatching { JSONObject(text) }.getOrNull() ?: return
            val payload = message.optJSONObject("payload")
            when (message.optString("type")) {
                "HANDSHAKE_ACK" -> {
                    synchronized(lock) { streamId = payload?.optString("streamId").orEmpty() }
                    ready = true
                }
                "STREAM_READY" -> synchronized(lock) {
                    streamReady = true
                    if (!stopped) call()
                }
                "PLAYBACK_RESULTS" -> {
                    val results = resultsOf(payload?.optJSONArray("results"))
                    val id = synchronized(lock) { streamId }
                    answered(
                        payload?.optString("callId"),
                        { ip -> results[ip]?.first == true },
                        gone = results.values.any { (ok, error) -> !ok && streamGone(error, id) },
                        why = { ip -> results[ip]?.second },
                    )
                }
                "PLAYBACK_ERROR" -> {
                    Log.w(TAG, "cast: PLAYBACK_ERROR ${payload?.optString("message")}")
                    answered(payload?.optString("callId"), { false })
                }
                "VOLUME_STATE", "MUTE_STATE", "groupVolume", "groupMute" ->
                    volumeReportOf(message)?.let(::volumeReported)
                "playbackStarted" -> if (message.optString("category") == "stream") streamStarted(message)
                // Core tells every connection when a stream stops playing in a room or ends.
                "playbackStopped", "ended" -> if (message.optString("category") == "stream") {
                    streamStopped(message)
                }
                "playbackStopFailed" -> if (message.optString("category") == "stream") stopFailed(message)
                "castMoved" -> castMoved(message)
                // Core tells every connection each room's Sonos transport state; it ends no
                // session on a stop, as the clients act on it (the extension's handleTransportState).
                "transportState" -> transportHeard(message)
                // ERROR names no command; if a volume command is in flight, it is its answer.
                // Core sends ERROR for this sender's other commands only when its 32-command
                // queue is full or its worker has gone; with one volume command in flight and
                // a START_PLAYBACK and a few STOP_PLAYBACK_SPEAKER beside it, neither happens
                // while the connection lives.
                "ERROR" -> {
                    Log.w(TAG, "cast: ERROR ${payload?.optString("message")}")
                    volumeReportOf(message)?.let(::volumeReported)
                }
            }
        }

        override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
            webSocket.close(NORMAL_CLOSURE, null)
            lost("closed ($code $reason)")
        }

        override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) =
            lost("${t.javaClass.simpleName}: ${t.message}")
    }

    companion object {
        /** The capture's sample rate, in Hz. */
        const val SAMPLE_RATE = 48_000

        /** Stereo. */
        const val CHANNELS = 2

        /**
         * Samples per channel in one frame: 20 ms. Android hands the capture over 1024 samples at a
         * time (21.3 ms), so the extension's default of 10 ms would mostly send two frames at once.
         */
        const val FRAME_SAMPLES = 960

        /** About 10 s of 48 kHz stereo 16-bit: past this, frames are dropped. */
        private const val MAX_QUEUE_BYTES = 2L * 1024 * 1024

        private const val NORMAL_CLOSURE = 1000

        /** Core's `playbackStopFailed` error when it had no session for the room. */
        private const val SESSION_NOT_FOUND = "Session not found"

        /** Core's word (`SPEAKER_NOT_ANSWERING`) for a room whose speaker did not answer. */
        private const val NOT_ANSWERING = "not_answering"
    }
}

/** What core's stream event means for a cast that goes on in other rooms or ends. */
internal sealed interface StreamStop {
    /** The cast cannot go on, because of [problem]; [ip] is the room that stopped, if one did. */
    data class Ended(val problem: CastProblem, val ip: String?) : StreamStop

    /**
     * The room at [ip] stopped playing the cast, for [reason]; the cast carries on in the others.
     * A null [reason] (core's `user_removed`: it was stopped with a room this phone removed) is
     * not shown, as the extension shows none.
     */
    data class Left(val ip: String, val reason: LeftReason?) : StreamStop
}

/**
 * What core's stream event [message] means for the cast of stream [streamId] playing in the
 * rooms at [playing]: null when it goes on as it was.
 *
 * `playbackStopped` for its last room ends it, with a problem by its `reason`; for one of
 * several, that room leaves and the cast carries on. `ended` ends it whatever room it names.
 * Events for other streams (which core names by an alias) or other rooms, such as a room the
 * sender stopped itself or one still joining, and any event before the stream has an id, do
 * not count.
 */
internal fun castEndOf(message: JSONObject, streamId: String, playing: Set<String>): StreamStop? {
    if (message.optString("category") != "stream") return null
    if (streamId.isEmpty() || message.optString("streamId") != streamId) return null
    val ip = message.optString("speakerIp")
    return when (message.optString("type")) {
        "ended" -> StreamStop.Ended(CastProblem.ROOM_STOPPED, ip.takeIf { it in playing })
        "playbackStopped" -> roomStopOf(ip, message.optString("reason"), playing)
        else -> null
    }
}

/**
 * Whether core's broadcast [message] says the cast of [streamId] moved off UPnP (`stream`
 * `castMoved`). Core sends it only to the cast's own connection; another stream's never counts.
 */
internal fun movedBy(message: JSONObject, streamId: String): Boolean =
    message.optString("category") == "stream" &&
        message.optString("type") == "castMoved" &&
        streamId.isNotEmpty() &&
        message.optString("streamId") == streamId

/**
 * What the room at [ip] stopping the cast for core's `playbackStopped` [reason] means while it
 * plays in the rooms at [playing]: null for a room it does not play in; for its last room the
 * cast cannot go on, with a problem by [reason]; for one of several, that room leaves.
 */
private fun roomStopOf(ip: String, reason: String, playing: Set<String>): StreamStop? = when {
    ip !in playing -> null
    playing.size > 1 -> StreamStop.Left(ip, leftReasonOf(reason))
    else -> StreamStop.Ended(
        when (reason) {
            "source_changed" -> CastProblem.ROOM_SOURCE_CHANGED
            "speaker_taken_over" -> CastProblem.ROOM_TAKEN_OVER
            "speaker_lost" -> CastProblem.ROOM_LOST
            "move_failed" -> CastProblem.ROOM_MOVE_FAILED
            "network_lost" -> CastProblem.NETWORK_LOST
            else -> CastProblem.ROOM_STOPPED
        },
        ip,
    )
}

/** Sonos's transport state for a room that has stopped (core's `TransportState::Stopped`). */
internal const val TRANSPORT_STOPPED = "Stopped"

/** Sonos's transport state for a room that is paused (core's `TransportState::Paused`). */
internal const val TRANSPORT_PAUSED = "PAUSED_PLAYBACK"

/**
 * How long a room's transport state must hold before it counts, in ms: packages/protocol's
 * `TRANSPORT_SETTLE_MS`. Each new state for the room starts the wait again.
 */
internal const val TRANSPORT_SETTLE_MS = 500L

/**
 * How long after a room joins the cast its `Stopped` does not count yet, in ms: the extension's
 * `START_GRACE_MS`. A room can report `Stopped` until its first audio, which core holds back for
 * up to `MAX_JITTER_BUFFER_MS` plus `MAX_PCM_CONNECT_BURST_MS` (3 s in all).
 * A `Playing` does not end the wait early, as it may be a late report about what played before.
 */
internal const val START_GRACE_MS = 5000L

/**
 * The room and transport state that core's broadcast [message] reports (`sonos` `transportState`
 * `{speakerIp, state}`), or null when it is not one or names no room or state.
 */
internal fun transportOf(message: JSONObject): Pair<String, String>? {
    if (message.optString("category") != "sonos" || message.optString("type") != "transportState") return null
    val ip = message.optString("speakerIp").takeIf { it.isNotEmpty() } ?: return null
    val state = message.optString("state").takeIf { it.isNotEmpty() } ?: return null
    return ip to state
}

/**
 * What the room at [ip] holding transport state [state] for [TRANSPORT_SETTLE_MS] means for a
 * cast playing in the rooms at [playing], by the extension's rule (its `handleTransportState`):
 * a room of the cast that stays `Stopped` stopped playing it, as core's `playbackStopped` with
 * `speaker_stopped` would say. So it leaves and the cast carries on
 * ([LeftReason.SPEAKER_STOPPED]), or it was the last room and the cast cannot go on
 * ([CastProblem.ROOM_STOPPED]). Any other state, or a room the cast does not play in (one
 * joining, or one the sender is stopping), means nothing here: null.
 */
internal fun transportStopOf(ip: String, state: String, playing: Set<String>): StreamStop? =
    if (state == TRANSPORT_STOPPED) roomStopOf(ip, "speaker_stopped", playing) else null

/** The [LeftReason] for core's `playbackStopped` [reason]; null for `user_removed`, said by none. */
internal fun leftReasonOf(reason: String): LeftReason? = when (reason) {
    "source_changed" -> LeftReason.SOURCE_CHANGED
    "speaker_stopped" -> LeftReason.SPEAKER_STOPPED
    "speaker_taken_over" -> LeftReason.TAKEN_OVER
    "continuation_failed" -> LeftReason.CONTINUATION_FAILED
    "speaker_lost" -> LeftReason.LOST
    "move_failed" -> LeftReason.MOVE_FAILED
    "user_removed" -> null
    else -> LeftReason.OTHER
}

/**
 * The `HANDSHAKE` payload: the encoder config of the captured PCM. With [lowDelay] it asks core to
 * play the cast with as little delay as the speakers allow; without, it says nothing of it, as the
 * extension does.
 */
internal fun handshakePayload(lowDelay: Boolean): JSONObject = JSONObject().put(
    "encoderConfig",
    JSONObject()
        .put("codec", "pcm")
        .put("sampleRate", StreamSender.SAMPLE_RATE)
        .put("channels", StreamSender.CHANNELS)
        .put("bitsPerSample", 16)
        .put("bitrate", 0)
        .put("frameSizeSamples", StreamSender.FRAME_SAMPLES)
        .apply { if (lowDelay) put("lowDelay", true) },
)

/**
 * The `START_PLAYBACK` payload that plays the cast in [rooms], for call [callId], as the
 * extension sends it to a companion that regroups (the core built into the app always does, so
 * nothing is asked of `/health` first): `rooms` names each room by its player UUID, in order,
 * `speakerIps` gives each one's own IP in the same place, and `syncSpeakers` is false (core
 * reads it only without `rooms`). Core plays exactly the named rooms, as one Sonos group: a room
 * in a group with other rooms leaves it for the cast, and goes back when it leaves the cast.
 * Sent while a cast plays, the rooms join it. `startVolume` starts each room at its level in
 * [levels] (by player UUID), as a hand-set start or Undo does, and else no louder than
 * [limit], the setting. With neither, every room starts at its own level and `startVolume` is left
 * out, as the extension leaves it out.
 */
internal fun startPlaybackPayload(rooms: List<ChosenRoom>, callId: String, limit: Int?, levels: Map<String, Int> = emptyMap()): JSONObject {
    val start = JSONObject()
    limit?.let { start.put("limit", it) }
    if (levels.isNotEmpty()) start.put("rooms", JSONObject(levels.toMap()))
    return JSONObject()
        .put("speakerIps", JSONArray(rooms.map { it.ip }))
        .put("rooms", JSONArray(rooms.map { it.id }))
        .put("syncSpeakers", false)
        .put("callId", callId)
        .apply { if (start.length() > 0) put("startVolume", start) }
}

/**
 * Each room's result in `PLAYBACK_RESULTS` [results], by `speakerIp`: whether it plays, and the
 * error when it does not. A room named twice keeps its first result.
 */
internal fun resultsOf(results: JSONArray?): Map<String, Pair<Boolean, String?>> {
    val out = LinkedHashMap<String, Pair<Boolean, String?>>()
    for (i in 0 until (results?.length() ?: 0)) {
        val result = results?.optJSONObject(i) ?: continue
        val ip = result.optString("speakerIp").takeIf { it.isNotEmpty() } ?: continue
        if (ip !in out) out[ip] = result.optBoolean("success") to result.optString("error").takeIf { it.isNotEmpty() }
    }
    return out
}

/**
 * The control message that carries [command]: its type and payload. A set with
 * [VolumeCommand.group] carries `group: true`; an ask never does, as core has no group ask.
 */
internal fun volumeMessageOf(command: VolumeCommand): Pair<String, JSONObject> {
    val payload = JSONObject().put("ip", command.ip)
    val value = command.value ?: return when (command.setting) {
        Setting.LEVEL -> "GET_VOLUME" to payload
        Setting.MUTE -> "GET_MUTE" to payload
    }
    if (command.group) payload.put("group", true)
    return when (command.setting) {
        Setting.LEVEL -> "SET_VOLUME" to payload.put("volume", value)
        Setting.MUTE -> "SET_MUTE" to payload.put("mute", value == 1)
    }
}

/**
 * What of [report] is a room's own level or mute, given the command that was in flight when it
 * came ([inFlight]). Core answers a group set with `VOLUME_STATE` or `MUTE_STATE` naming the IP
 * it was sent and the value sent to the whole cast, which is not that room's own: the rooms'
 * own levels follow as `own` events. So that answer keeps only that it answers.
 */
internal fun ownOf(report: VolumeReport, inFlight: VolumeCommand?): VolumeReport =
    if (report.answers && inFlight?.group == true) VolumeReport(answers = true) else report

/**
 * A level or mute core reported, and whether its message answers the volume command in flight.
 *
 * @property ip the speaker it is about; empty when the message names none.
 * @property volume its level, or null when the message carries none (or one below 0).
 * @property fixed whether its output is fixed, or null when the message does not say.
 * @property muted whether it is muted, or null when the message does not say.
 * @property answers the message answers the volume command in flight, so the next can go.
 */
internal data class VolumeReport(
    val ip: String = "",
    val volume: Int? = null,
    val fixed: Boolean? = null,
    val muted: Boolean? = null,
    val answers: Boolean = false,
)

/**
 * What core's [message] says about a room's level or mute, or null when it says nothing.
 *
 * `VOLUME_STATE {ip, volume}` and `MUTE_STATE {ip, mute}` answer `GET_`/`SET_VOLUME` and
 * `GET_`/`SET_MUTE`. `ERROR` names no command, so it answers the one in flight, if any (see the
 * listener for why no other command's). `groupVolume {speakerIp, volume, fixed?, own}` and
 * `groupMute {speakerIp, muted, own}` (category `sonos`) are changes on the Sonos side and answer
 * nothing. Only those marked `own`, a room's own level or mute, count: core follows the own
 * level of every room a cast plays in (and announces it as the room joins, and again when the
 * room could not be stopped), and stops reporting those rooms' group levels, so a report without
 * `own` is some Sonos group's level, not the cast's.
 */
internal fun volumeReportOf(message: JSONObject): VolumeReport? {
    val payload = message.optJSONObject("payload")
    fun JSONObject.level(): Int? = optInt("volume", -1).takeIf { it >= 0 }
    fun JSONObject.flag(key: String): Boolean? = if (has(key)) optBoolean(key) else null
    val sonos = message.optString("category") == "sonos" && message.optBoolean("own")
    return when (message.optString("type")) {
        "VOLUME_STATE" -> VolumeReport(payload?.optString("ip").orEmpty(), payload?.level(), answers = true)
        "MUTE_STATE" ->
            VolumeReport(payload?.optString("ip").orEmpty(), muted = payload?.flag("mute"), answers = true)
        "ERROR" -> VolumeReport(answers = true)
        "groupVolume" -> if (sonos) {
            VolumeReport(message.optString("speakerIp"), message.level(), fixed = message.flag("fixed"))
        } else {
            null
        }
        "groupMute" -> if (sonos) VolumeReport(message.optString("speakerIp"), muted = message.flag("muted")) else null
        else -> null
    }
}

/**
 * Whether [error], a failed `PLAYBACK_RESULTS` entry's message, says core no longer has stream
 * [streamId] (core's `Stream not found: <id>`). Core tells a cast its stream ended with `ended`,
 * but a connection that falls behind core's events misses it and core does not send it again;
 * this is the cast's other way to learn it.
 */
internal fun streamGone(error: String?, streamId: String): Boolean =
    streamId.isNotEmpty() && error == "Stream not found: $streamId"
