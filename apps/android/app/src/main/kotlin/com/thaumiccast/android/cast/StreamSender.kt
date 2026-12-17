package com.thaumiccast.android.cast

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
 * The level a room starts no louder than: the extension's default (`START_CEILING_DEFAULT`).
 * A room already quieter starts at its own level.
 */
const val START_LIMIT = 30

/**
 * Sends captured PCM to core over `/ws`, as the extension's PCM worker does: a `HANDSHAKE` with
 * the encoder config, then one binary message per 20 ms frame of interleaved little-endian
 * 16-bit samples, and a `HEARTBEAT` every [HEARTBEAT_MS].
 *
 * Once core has the first frame (`STREAM_READY`) it plays the stream in [room] with
 * `START_PLAYBACK`, naming the room as the extension does ([startPlaybackPayload]), no louder
 * than [START_LIMIT]. Core plays the room alone, out of any Sonos group it was in, and puts it
 * back when it leaves the cast. [moveTo] has another room join the cast and then stops the one
 * before, so one room plays at a time; a move that does not play leaves the cast where it was.
 * A move is not gapless: stopping the room that leads the cast stops the new room following
 * it, and core then starts the stream afresh in the new room, which buffers before it plays. If
 * that fresh start fails, core stops the new room too, and the cast ends. [setVolume] and
 * [setMute] set the playing room's own level and mute, merged by a [VolumeQueue]. [events]
 * hears when a room plays, when a move fails, each own level and mute core reports and when the
 * cast cannot go on, which includes core saying the room stopped playing the stream or the
 * stream ended ([castEndOf]); it is called on OkHttp's threads.
 */
internal class StreamSender(
    private val core: CoreAddress,
    room: ChosenRoom,
    private val events: Events,
) : LevelSender {
    /** What the capture service hears from the sender. */
    interface Events {
        /** [room] now plays the cast. */
        fun playing(room: ChosenRoom)

        /**
         * The cast cannot go on, because of [problem]. [room] is the room that stopped playing
         * it, for the screen to name, or null when no room is to blame.
         */
        fun failed(problem: CastProblem, room: ChosenRoom?)

        /** The move to [failed] did not play; the cast goes on in [room], which still plays. */
        fun moveFailed(room: ChosenRoom, failed: ChosenRoom)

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
    private var target = room
    private var playing: ChosenRoom? = null
    private var calls = 0
    private val volumes = VolumeQueue()
    private var resync: ScheduledFuture<*>? = null
    private var muteResync: ScheduledFuture<*>? = null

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

    /** Plays the cast in [room] instead: at once if the stream is ready, else when it is. */
    fun moveTo(room: ChosenRoom) {
        val now = synchronized(lock) {
            target = room
            streamReady && !stopped
        }
        if (now) play(room)
    }

    /**
     * Sets [ip]'s own Sonos level to [volume] (0-100) with `SET_VOLUME` (not `group`), as the
     * extension sets a room's level, merged with the changes before it. Once changes stop for
     * [CastVolume.ECHO_MS] it asks for the level, as levels heard meanwhile were taken as echoes
     * and a set may have failed.
     *
     * @return false when the connection has gone, so nothing will be sent.
     */
    override fun setVolume(ip: String, volume: Int): Boolean = synchronized(lock) {
        if (!volumeCommand(VolumeCommand(ip, volume))) return false
        resync?.cancel(false)
        resync = askLater(VolumeCommand(ip, null))
        true
    }

    /**
     * Mutes ([muted]) or unmutes [ip] with `SET_MUTE` (not `group`), as the extension does for a
     * room's own mute. Then, as for [setVolume], it asks once mute changes stop for
     * [CastVolume.ECHO_MS].
     *
     * @return false when the connection has gone, so nothing will be sent.
     */
    override fun setMute(ip: String, muted: Boolean): Boolean = synchronized(lock) {
        if (!volumeCommand(VolumeCommand.mute(ip, muted))) return false
        muteResync?.cancel(false)
        muteResync = askLater(VolumeCommand.mute(ip, null))
        true
    }

    /** Sends [ask] after [CastVolume.ECHO_MS]. Under lock. @return its future, or null once stopped. */
    private fun askLater(ask: VolumeCommand): ScheduledFuture<*>? = runCatching {
        heartbeat.schedule(
            { synchronized(lock) { volumeCommand(ask) } },
            CastVolume.ECHO_MS,
            TimeUnit.MILLISECONDS,
        )
    }.getOrNull() // Rejected only once stopped.

    /** Closes the connection; core ends the stream, and the room stops, when it goes. */
    fun stop() {
        synchronized(lock) {
            stopped = true
            volumes.clear()
        }
        ready = false
        heartbeat.shutdownNow()
        socket?.close(NORMAL_CLOSURE, "cast stopped")
        socket = null
    }

    /** Sends `START_PLAYBACK` for [room], as a new call; only the newest call's answer counts. */
    private fun play(room: ChosenRoom) {
        val callId = synchronized(lock) { ++calls }
        send("START_PLAYBACK", startPlaybackPayload(room, callId.toString()))
        Log.i(TAG, "cast: START_PLAYBACK #$callId in ${room.name}")
    }

    /**
     * Takes core's answer to call [callId]: whether [ip] plays. Stale answers are ignored. A
     * failed first call ends the cast; a failed move keeps it in the room that plays.
     */
    private fun answered(callId: String?, ip: String?, ok: Boolean, error: String? = null) {
        val outcome = synchronized(lock) {
            if (stopped || callId != calls.toString()) return
            val before = playing
            when {
                // Core no longer has the stream, so no room can play it: its `ended` was missed.
                !ok && streamGone(error, streamId) -> {
                    Log.w(TAG, "cast: core no longer has the stream; the cast cannot go on")
                    stopped = true
                    Answer.Gone(before ?: target)
                }
                ok && ip == target.ip -> {
                    playing = target
                    Answer.Played(target, before?.ip?.takeIf { it != ip })
                }
                before != null -> {
                    Log.w(TAG, "cast: ${target.name} did not start playing; staying in ${before.name}")
                    val failed = target
                    target = before
                    Answer.MoveFailed(before, failed)
                }
                else -> {
                    Log.w(TAG, "cast: ${target.name} did not start playing")
                    stopped = true
                    Answer.Failed
                }
            }
        }
        val (room, previous) = when (outcome) {
            is Answer.Played -> outcome.room to outcome.previousIp
            is Answer.MoveFailed -> return events.moveFailed(outcome.stillPlaying, outcome.failed)
            Answer.Failed -> return events.failed(CastProblem.PLAYBACK_FAILED, null)
            is Answer.Gone -> {
                ready = false
                return events.failed(CastProblem.ROOM_STOPPED, outcome.room)
            }
        }
        // The room before a move is stopped once the new one has joined the cast. Core then
        // hands the cast to the new room: it stops both and starts the stream again in the new
        // room, so a move has a gap while that room buffers.
        val id = synchronized(lock) { streamId }
        if (previous != null) {
            send(
                "STOP_PLAYBACK_SPEAKER",
                JSONObject().put("streamId", id).put("ip", previous).put("reason", "user_removed"),
            )
        }
        events.playing(room)
        // The volume keys wait for the room's level, which core may have just lowered to the
        // start limit: ask for it, and whether the room is muted.
        synchronized(lock) {
            volumeCommand(VolumeCommand(room.ip, null))
            volumeCommand(VolumeCommand.mute(room.ip, null))
        }
    }

    /**
     * Stops each room that core says played for call [callId], in [results], when that call is
     * no longer the newest and the room is neither the one the cast moves to nor the one it plays
     * in. A move overtaken by another before core answered it still joins its room to the cast,
     * and nothing else would stop that room: it would play on with the cast until Stop, and core
     * could hand the cast to it when the room before is stopped. Sent under the lock, so a move
     * back to that room always reaches core after the stop.
     */
    private fun stopStrays(callId: String?, results: JSONArray?) = synchronized(lock) {
        if (stopped || callId.isNullOrEmpty() || callId == calls.toString()) return@synchronized
        for (ip in strayIps(results, setOfNotNull(target.ip, playing?.ip))) {
            Log.i(TAG, "cast: $ip joined for a move since replaced; stopping it")
            send(
                "STOP_PLAYBACK_SPEAKER",
                JSONObject().put("streamId", streamId).put("ip", ip).put("reason", "user_removed"),
            )
        }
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
     * Passes on the room's own level or mute in [report] (not the answer to a group set, see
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
     * Core reported that a stream stopped playing in a room, or ended. If it is this cast in the
     * room it plays in, the cast cannot go on; the room before a move, which this sender stopped
     * itself, and other casts' streams are only logged.
     */
    private fun streamStopped(message: JSONObject) {
        val (problem, own, room) = synchronized(lock) {
            if (stopped) return
            val own = streamId.isNotEmpty() && message.optString("streamId") == streamId
            val room = playing ?: target
            val problem = castEndOf(message, streamId, room.ip)
            if (problem != null) stopped = true
            Triple(problem, own, room)
        }
        if (!own) return
        val type = message.optString("type")
        val where = message.optString("speakerIp").takeIf { it.isNotEmpty() }?.let { " in $it" }.orEmpty()
        val reason = message.optString("reason").takeIf { it.isNotEmpty() }?.let { " ($it)" }.orEmpty()
        if (problem == null) {
            Log.i(TAG, "cast: core says $type$where$reason, not the room the cast plays in")
            return
        }
        Log.w(TAG, "cast: core says $type$where$reason: the cast cannot go on")
        ready = false
        events.failed(problem, room)
    }

    /** The connection went: unless the cast was stopped, it cannot go on. */
    private fun lost(why: String) {
        ready = false
        val wasStopped = synchronized(lock) { stopped.also { stopped = true } }
        if (wasStopped) return
        Log.w(TAG, "cast: the connection to core went: $why")
        events.failed(CastProblem.CAST_FAILED, null)
    }

    /** What an answer to the newest `START_PLAYBACK` means for the cast. */
    private sealed interface Answer {
        /** [room] plays; [previousIp], if any, is the room before it, to stop. */
        data class Played(val room: ChosenRoom, val previousIp: String?) : Answer

        /** The move to [failed] did not play; [stillPlaying] goes on. */
        data class MoveFailed(val stillPlaying: ChosenRoom, val failed: ChosenRoom) : Answer

        /** The first room did not play: the cast cannot go on. */
        data object Failed : Answer

        /** Core no longer has the stream: the cast, last playing in [room], cannot go on. */
        data class Gone(val room: ChosenRoom) : Answer
    }

    private inner class Listener : WebSocketListener() {
        override fun onOpen(webSocket: WebSocket, response: Response) {
            val config = JSONObject()
                .put("codec", "pcm")
                .put("sampleRate", SAMPLE_RATE)
                .put("channels", CHANNELS)
                .put("bitsPerSample", 16)
                .put("bitrate", 0)
                .put("frameSizeSamples", FRAME_SAMPLES)
            webSocket.send(
                JSONObject()
                    .put("type", "HANDSHAKE")
                    .put("payload", JSONObject().put("encoderConfig", config))
                    .toString(),
            )
        }

        override fun onMessage(webSocket: WebSocket, text: String) {
            val message = runCatching { JSONObject(text) }.getOrNull() ?: return
            val payload = message.optJSONObject("payload")
            when (message.optString("type")) {
                "HANDSHAKE_ACK" -> {
                    synchronized(lock) { streamId = payload?.optString("streamId").orEmpty() }
                    ready = true
                }
                "STREAM_READY" -> {
                    val room = synchronized(lock) {
                        streamReady = true
                        target.takeUnless { stopped }
                    }
                    room?.let(::play)
                }
                "PLAYBACK_RESULTS" -> {
                    val ip = synchronized(lock) { target.ip }
                    val results = payload?.optJSONArray("results")
                    stopStrays(payload?.optString("callId"), results)
                    val result = (0 until (results?.length() ?: 0))
                        .mapNotNull { results?.optJSONObject(it) }
                        .firstOrNull { it.optString("speakerIp") == ip }
                    answered(
                        payload?.optString("callId"),
                        ip,
                        result?.optBoolean("success") == true,
                        result?.optString("error"),
                    )
                }
                "PLAYBACK_ERROR" -> {
                    Log.w(TAG, "cast: PLAYBACK_ERROR ${payload?.optString("message")}")
                    answered(payload?.optString("callId"), null, false)
                }
                "VOLUME_STATE", "MUTE_STATE", "groupVolume", "groupMute" ->
                    volumeReportOf(message)?.let(::volumeReported)
                // Core tells every connection when a stream stops playing in a room or ends.
                "playbackStopped", "ended" -> if (message.optString("category") == "stream") {
                    streamStopped(message)
                }
                // ERROR names no command; if a volume command is in flight, it is its answer.
                // Core sends ERROR for this sender's other commands only when its 32-command
                // queue is full or its worker has gone; with one volume command in flight and
                // at most a START_PLAYBACK and a STOP_PLAYBACK_SPEAKER beside it, neither
                // happens while the connection lives.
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

        /** Samples per channel in one frame: 20 ms, the extension's default PCM frame. */
        const val FRAME_SAMPLES = 960

        /** About 10 s of 48 kHz stereo 16-bit: past this, frames are dropped. */
        private const val MAX_QUEUE_BYTES = 2L * 1024 * 1024

        private const val NORMAL_CLOSURE = 1000
    }
}

/**
 * What core's stream event [message] means for the cast of stream [streamId] in the room at
 * [roomIp] (the room it plays in, or, before the first room plays, the one it starts in): the
 * problem that ends it, or null when it goes on.
 *
 * `playbackStopped` for that room ends it, with a problem by its `reason`; `ended` ends it
 * whatever room it names. Events for other streams (which core names by an alias) or other
 * rooms, such as the room before a move, and any event before the stream has an id, do not.
 */
internal fun castEndOf(message: JSONObject, streamId: String, roomIp: String): CastProblem? {
    if (message.optString("category") != "stream") return null
    if (streamId.isEmpty() || message.optString("streamId") != streamId) return null
    return when (message.optString("type")) {
        "ended" -> CastProblem.ROOM_STOPPED
        "playbackStopped" -> if (message.optString("speakerIp") != roomIp) {
            null
        } else {
            when (message.optString("reason")) {
                "source_changed" -> CastProblem.ROOM_SOURCE_CHANGED
                "speaker_taken_over" -> CastProblem.ROOM_TAKEN_OVER
                else -> CastProblem.ROOM_STOPPED
            }
        }
        else -> null
    }
}

/**
 * The `START_PLAYBACK` payload that plays the cast in [room], for call [callId], as the
 * extension sends it to a companion that regroups (the core built into the app always does, so
 * nothing is asked of `/health` first): `rooms` names the room by its player UUID, `speakerIps`
 * gives its own IP in the same place, and `syncSpeakers` is false
 * (core reads it only without `rooms`). Core plays exactly the named room, alone: a room in a
 * Sonos group with other rooms leaves it for the cast, and goes back when it leaves the cast.
 * Sent while a cast plays, the room joins it. `startVolume` starts the room no louder than
 * [START_LIMIT].
 */
internal fun startPlaybackPayload(room: ChosenRoom, callId: String): JSONObject = JSONObject()
    .put("speakerIps", JSONArray().put(room.ip))
    .put("rooms", JSONArray().put(room.id))
    .put("syncSpeakers", false)
    .put("callId", callId)
    .put("startVolume", JSONObject().put("limit", START_LIMIT))

/**
 * The rooms that `PLAYBACK_RESULTS` [results] say now play, other than those in [keep]: by
 * `speakerIp`, in order, each once.
 */
internal fun strayIps(results: JSONArray?, keep: Set<String>): List<String> =
    (0 until (results?.length() ?: 0))
        .mapNotNull { results?.optJSONObject(it) }
        .filter { it.optBoolean("success") }
        .map { it.optString("speakerIp") }
        .filter { it.isNotEmpty() && it !in keep }
        .distinct()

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
 * level of every room a cast plays in (and announces it as the room joins), and stops reporting
 * those rooms' group levels, so a report without `own` is some Sonos group's level, not the
 * cast's.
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
