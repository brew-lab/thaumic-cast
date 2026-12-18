package com.thaumiccast.android.cast

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.media.AudioFormat
import android.media.AudioPlaybackCaptureConfiguration
import android.media.AudioRecord
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.Process
import android.service.quicksettings.TileService
import android.util.Log
import com.thaumiccast.android.R
import com.thaumiccast.android.Words
import com.thaumiccast.android.core.CoreHost
import com.thaumiccast.android.core.TAG
import com.thaumiccast.android.rooms.ChosenRoom
import com.thaumiccast.android.rooms.Room
import com.thaumiccast.android.rooms.RoomChoice
import com.thaumiccast.android.rooms.Rooms
import com.thaumiccast.android.settings.Settings
import com.thaumiccast.android.rooms.chosenOf
import com.thaumiccast.android.rooms.decode
import com.thaumiccast.android.rooms.encode
import com.thaumiccast.android.rooms.listOfNames
import com.thaumiccast.android.ui.MainActivity
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import org.json.JSONObject

/**
 * The cast: a foreground service that captures the whole phone's playback and sends it to the
 * embedded core, which plays it in the chosen rooms.
 *
 * [ConsentActivity] starts it with the system's capture consent. It holds [CoreHost] for the
 * cast, captures with `AudioPlaybackCapture` (media, game and unknown usages from every app that
 * allows capture, never this app's own), and hands 20 ms frames to a [StreamSender]. A partial
 * wake lock keeps the phone serving the stream with the screen off. Its one notification is the
 * cast's media card ([CastMediaSession]), which also takes the volume keys; the rooms' levels
 * go to [CastVolume]. Rooms join the cast from the screen ([addIntent]) and leave it
 * ([removeIntent]); the output switcher plays it in one room only ([moveIntent]). Each change of
 * the rooms asked for is kept as the [RoomChoice], so the tile casts to them next time. It ends
 * from the card, the tile, the screen or the switcher ([stopIntent]), when the system revokes
 * the projection, or when the sender says it cannot go on: its last room stopped, or no room
 * played. Every method runs on the main thread except the capture loop.
 */
class CaptureService : Service() {
    private val main = Handler(Looper.getMainLooper())
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var roomWatch: Job? = null
    private var projection: MediaProjection? = null
    private var record: AudioRecord? = null
    private var reader: Thread? = null
    private var wakeLock: PowerManager.WakeLock? = null
    private var live = false

    /** The rooms asked for before core is ready, which the sender starts with. */
    private var chosen: List<ChosenRoom> = emptyList()
    private var holdsCore = false
    private var media: CastMediaSession? = null

    /** Logs the screen going off and on during a cast, to tell a screen-off cast in the log. */
    private var screenWatch: BroadcastReceiver? = null

    /** The user revoked capture from the status bar chip, or another app took it. */
    private val projectionStopped = object : MediaProjection.Callback() {
        override fun onStop() = stop("capture ended by Android", null)
    }
    @Volatile private var capturing = false

    /** Read on the capture thread; set on the main thread. */
    @Volatile private var sender: StreamSender? = null

    /** Bumped by every stop, so a core that is ready only after its cast ended is not used. */
    private var generation = 0

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_START -> if (!live) start(intent) else Log.i(TAG, "cast: already running")
            ACTION_ADD -> add(intent)
            ACTION_REMOVE -> remove(intent)
            ACTION_MOVE -> move(intent)
            ACTION_STOP -> stop("stopped from the " + intent.from(), null)
        }
        // Without its consent a restarted service could not capture: never restart.
        return START_NOT_STICKY
    }

    /** Starts the cast with the consent in [intent]. */
    private fun start(intent: Intent) {
        val rooms = intent.rooms()
        media = CastMediaSession(this) { stop("stopped from the media card", null) }
        // Android 14 and up need the foreground service before getMediaProjection.
        startForeground(
            NOTIFICATION_ID,
            notification(rooms),
            ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION,
        )
        val data = intent.consent()
        if (rooms.isEmpty() || data == null) {
            stop("no room or consent", null)
            return
        }
        val proj = getSystemService(MediaProjectionManager::class.java)
            .getMediaProjection(intent.getIntExtra(EXTRA_RESULT_CODE, 0), data)
        if (proj == null) {
            stop("no capture granted", null)
            return
        }
        projection = proj
        proj.registerCallback(projectionStopped, main)
        val rec = try {
            buildRecord(proj)
        } catch (e: Exception) { // UnsupportedOperationException or IllegalArgumentException.
            stop("AudioRecord failed: ${e.message}", CastProblem.CAST_FAILED)
            return
        }
        record = rec
        live = true
        chosen = rooms
        wakeLock = getSystemService(PowerManager::class.java)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "thaumic:cast")
            .apply { acquire(WAKE_LOCK_MAX_MS) }
        CastState.starting(rooms)
        watchScreen()
        watchRooms()
        connect()
        capturing = true
        rec.startRecording()
        reader = Thread({ readLoop(rec) }, "capture").apply { start() }
        requestTileUpdate()
    }

    /**
     * Holds core for the cast and, once it listens, starts a [StreamSender] to the rooms chosen
     * by then, which a change while core starts may have changed.
     */
    private fun connect() {
        val gen = generation
        holdsCore = true
        CoreHost.acquire(this, CORE_HOLDER)
        CoreHost.whenReady { core ->
            main.post {
                if (gen != generation) return@post // This cast has already ended.
                if (core == null) {
                    stop("core did not start", CastProblem.CAST_FAILED)
                    return@post
                }
                if (!live) return@post
                val next = StreamSender(core, chosen, ::roomAt, { Settings.flow(this).value.limit }, senderEvents(gen)).also { it.start() }
                sender = next
                CastVolume.attach(next)
            }
        }
    }

    /** The room core's list has at [ip]. Called on the sender's threads. */
    private fun roomAt(ip: String): ChosenRoom? = Rooms.list.value.firstOrNull { it.ip == ip }?.let(::chosenOf)

    /** The sender's events, for the cast numbered [gen], brought to the main thread. */
    private fun senderEvents(gen: Int) = object : StreamSender.Events {
        override fun rooms(now: RoomSet.Rooms, failed: List<ChosenRoom>) {
            main.post {
                if (gen != generation) return@post
                CastState.rooms(now.playing, now.joining, now.joinLevels)
                if (failed.isNotEmpty()) CastState.note(CastNote.JoinFailed(failed))
                // The tile casts to what the user asked for, less the rooms that did not join.
                RoomChoice.set(this@CaptureService, now.choice)
                trackLevels()
                updateNotification()
            }
        }

        override fun roomLeft(room: ChosenRoom, reason: LeftReason) {
            main.post { if (gen == generation) CastState.note(CastNote.Left(room, reason)) }
        }

        override fun stopFailed(room: ChosenRoom) {
            main.post { if (gen == generation) CastState.note(CastNote.StillPlaying(room)) }
        }

        override fun levelHeard(ip: String, volume: Int, fixed: Boolean?) {
            main.post { if (gen == generation) CastVolume.heard(ip, volume, fixed) }
        }

        override fun muteHeard(ip: String, muted: Boolean) {
            main.post { if (gen == generation) CastVolume.heardMute(ip, muted) }
        }

        override fun failed(problem: CastProblem, rooms: List<ChosenRoom>) {
            main.post { if (gen == generation) stop("sender failed", problem, rooms) }
        }
    }

    /**
     * Adds the rooms in [intent] to the live cast, each at its level in the intent if any. As
     * the next action, it clears the line that a room was removed (DESIGN.md M-toast).
     */
    private fun add(intent: Intent) {
        val asked = intent.rooms()
        if (!live || asked.isEmpty()) return
        CastState.dismissRemoved()
        // Before core is ready there is no sender: connect() starts it with these rooms.
        val now = sender
        if (now == null) {
            val rooms = asked.filter { a -> chosen.none { it.id == a.id } }
            if (rooms.isEmpty()) return
            Log.i(TAG, "cast: add ${rooms.joinToString { it.name }} from the ${intent.from()}")
            RoomChoice.set(this, chosen + rooms)
            choose(chosen + rooms)
            return
        }
        Log.i(TAG, "cast: add ${asked.joinToString { it.name }} from the ${intent.from()}")
        // The sender's answer brings the rooms, and the rooms chosen, to the screen and tile.
        now.add(asked, intent.levels())
    }

    /**
     * Takes the room in [intent] out of the live cast, if it is in it and is not the last room
     * playing (Stop ends the cast). The screen shows it left, with Undo, at its level now.
     */
    private fun remove(intent: Intent) {
        val room = intent.rooms().firstOrNull() ?: return
        val now = sender
        if (!live || now == null) return
        val level = CastVolume.flow.value.of(room.ip)?.volume
        if (!now.remove(room)) {
            Log.i(TAG, "cast: ${room.name} is not removed, from the ${intent.from()}: the last room, or not in the cast")
            return
        }
        Log.i(TAG, "cast: removed ${room.name} from the ${intent.from()}")
        CastState.note(CastNote.Removed(room, level))
    }

    /**
     * Plays the live cast in the room in [intent] only: it joins, then the others stop. As the
     * next action, it clears the line that a room was removed.
     */
    private fun move(intent: Intent) {
        val room = intent.rooms().firstOrNull() ?: return
        if (!live) return
        Log.i(TAG, "cast: play in ${room.name} only, from the ${intent.from()}")
        CastState.dismissRemoved()
        val now = sender
        if (now == null) {
            RoomChoice.set(this, listOf(room))
            choose(listOf(room))
        } else {
            now.only(room)
        }
    }

    /** Before core is ready: the cast will start in [rooms]. */
    private fun choose(rooms: List<ChosenRoom>) {
        if (rooms.isEmpty()) return
        chosen = rooms
        CastState.starting(rooms)
        updateNotification()
    }

    @SuppressLint("MissingPermission") // ConsentActivity has RECORD_AUDIO before this starts.
    private fun buildRecord(proj: MediaProjection): AudioRecord {
        // Whole-phone capture: exclude only this app. With no usage rules this matches media,
        // game and unknown usages, which is what a cast wants (not calls, not alarms).
        val config = AudioPlaybackCaptureConfiguration.Builder(proj)
            .excludeUid(Process.myUid())
            .build()
        val format = AudioFormat.Builder()
            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
            .setSampleRate(StreamSender.SAMPLE_RATE)
            .setChannelMask(AudioFormat.CHANNEL_IN_STEREO)
            .build()
        val minBuffer = AudioRecord.getMinBufferSize(
            StreamSender.SAMPLE_RATE,
            AudioFormat.CHANNEL_IN_STEREO,
            AudioFormat.ENCODING_PCM_16BIT,
        )
        return AudioRecord.Builder()
            .setAudioFormat(format)
            .setBufferSizeInBytes(maxOf(minBuffer, FRAME_BYTES * 4))
            .setAudioPlaybackCaptureConfig(config)
            .build()
    }

    /** Reads the capture and hands it on in whole 20 ms frames, until the cast stops. */
    private fun readLoop(rec: AudioRecord) {
        Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
        val buffer = ShortArray(StreamSender.FRAME_SAMPLES * StreamSender.CHANNELS)
        // read() can return less than asked; core expects whole frames.
        val frame = ShortArray(buffer.size)
        var filled = 0
        while (capturing) {
            val n = rec.read(buffer, 0, buffer.size)
            if (n < 0) {
                // After a stop, read() fails as the record stops: that is no problem.
                if (capturing) {
                    main.post { if (capturing) stop("capture read error $n", CastProblem.CAST_FAILED) }
                }
                return
            }
            val out = sender ?: continue
            var i = 0
            while (i < n) {
                val take = minOf(n - i, frame.size - filled)
                System.arraycopy(buffer, i, frame, filled, take)
                filled += take
                i += take
                if (filled == frame.size) {
                    out.send(frame)
                    filled = 0
                }
            }
        }
    }

    /**
     * While the cast lives, takes each new room list's word on whether the playing rooms' outputs
     * are fixed ([trackLevels]): for a room that led a Sonos group, the list knows only once the
     * room has left the group for the cast, after it began playing.
     */
    private fun watchRooms() {
        roomWatch?.cancel()
        roomWatch = scope.launch {
            Rooms.list.collect { if (CastState.flow.value.phase == CastPhase.PLAYING) trackLevels() }
        }
    }

    /** Tells [CastVolume] the rooms that play the cast now, and whether each output is fixed. */
    private fun trackLevels() {
        val list = Rooms.list.value
        CastVolume.track(CastState.flow.value.rooms.map { it.ip }) { ip -> fixedIn(list, ip) }
    }

    /** Whether [rooms] say the room at [ip]'s output is fixed; false when they do not know it. */
    private fun fixedIn(rooms: List<Room>, ip: String): Boolean = rooms.firstOrNull { it.ip == ip }?.fixed == true

    private fun watchScreen() {
        val watch = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                val on = intent.action == Intent.ACTION_SCREEN_ON
                Log.i(TAG, "cast: screen " + if (on) "on" else "off")
            }
        }
        val actions = IntentFilter(Intent.ACTION_SCREEN_OFF).apply { addAction(Intent.ACTION_SCREEN_ON) }
        registerReceiver(watch, actions)
        screenWatch = watch
    }

    /**
     * Ends the cast, because of [problem] or (null) because it was asked to, and the service.
     * [why] goes to the log only. [named] are the rooms the screen names with the problem: those
     * that stopped playing the cast.
     */
    private fun stop(why: String, problem: CastProblem?, named: List<ChosenRoom> = emptyList()) {
        val wasLive = live
        if (wasLive || problem != null) {
            Log.i(TAG, "cast: stopping ($why)" + (problem?.let { ", $it" } ?: ""))
        }
        screenWatch?.let { unregisterReceiver(it) }
        screenWatch = null
        roomWatch?.cancel()
        roomWatch = null
        generation++
        capturing = false
        // Stop first so a blocked read() returns, then wait for the reader before releasing.
        runCatching { record?.stop() }
        reader?.join(READER_JOIN_MS)
        reader = null
        CastVolume.ended()
        sender?.stop()
        sender = null
        if (holdsCore) {
            holdsCore = false
            CoreHost.release(CORE_HOLDER)
        }
        record?.release()
        record = null
        projection?.let {
            it.unregisterCallback(projectionStopped)
            it.stop()
        }
        projection = null
        wakeLock?.let { if (it.isHeld) it.release() }
        wakeLock = null
        live = false
        chosen = emptyList()
        media?.release()
        media = null
        // A stop with no cast (a repeat, or a start that never began) leaves the state alone.
        if (wasLive || problem != null) CastState.ended(problem, named)
        requestTileUpdate()
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onDestroy() {
        if (live) stop("service destroyed", null)
        scope.cancel()
        super.onDestroy()
    }

    private fun requestTileUpdate() =
        TileService.requestListeningState(this, ComponentName(this, CastTileService::class.java))

    /** Names the cast's rooms now in its notification. */
    private fun updateNotification() {
        val cast = CastState.flow.value
        getSystemService(NotificationManager::class.java)
            .notify(NOTIFICATION_ID, notification(cast.rooms.ifEmpty { cast.joining }))
    }

    /**
     * The cast's ongoing notification: what it does, the [rooms] by name, and a Stop action.
     * With the media session's token it is also the cast's media card, which shows the session's
     * own Stop.
     */
    private fun notification(rooms: List<ChosenRoom>): Notification {
        val words = Words(resources)
        getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(CHANNEL_ID, words.notificationChannelCast, NotificationManager.IMPORTANCE_LOW),
        )
        val stop = PendingIntent.getService(this, 0, stopIntent(this, "notification"), PendingIntent.FLAG_IMMUTABLE)
        val open = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE,
        )
        return Notification.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_mark)
            .setContentTitle(words.castingPhoneAudio)
            .setContentText(namesOf(this, rooms))
            .setContentIntent(open)
            .setOngoing(true)
            .setCategory(Notification.CATEGORY_SERVICE)
            // Android 10 to 12 draw an action's icon in the media card's compact view, so Stop needs
            // one (the media session's square); the small icon is the white mark, as status bar
            // icons are alpha only.
            .addAction(Notification.Action.Builder(Icon.createWithResource(this, R.drawable.ic_stop), words.stopCast, stop).build())
            .apply {
                media?.let {
                    setStyle(Notification.MediaStyle().setMediaSession(it.token).setShowActionsInCompactView(0))
                }
            }
            .build()
    }

    companion object {
        private const val ACTION_START = "com.thaumiccast.android.cast.START"
        private const val ACTION_ADD = "com.thaumiccast.android.cast.ADD"
        private const val ACTION_REMOVE = "com.thaumiccast.android.cast.REMOVE"
        private const val ACTION_MOVE = "com.thaumiccast.android.cast.MOVE"
        private const val ACTION_STOP = "com.thaumiccast.android.cast.STOP"
        private const val EXTRA_FROM = "com.thaumiccast.android.cast.FROM"
        private const val EXTRA_RESULT_CODE = "resultCode"
        private const val EXTRA_CONSENT = "consent"
        private const val EXTRA_ROOMS = "rooms"
        private const val EXTRA_LEVELS = "levels"
        private const val CHANNEL_ID = "cast"
        private const val NOTIFICATION_ID = 1
        private const val FRAME_BYTES = StreamSender.FRAME_SAMPLES * StreamSender.CHANNELS * 2
        private const val READER_JOIN_MS = 500L

        /** A bound on the wake lock, should a stop ever be missed: longer than any cast. */
        private const val WAKE_LOCK_MAX_MS = 12 * 60 * 60 * 1000L

        /** The cast's name among [CoreHost]'s holders. */
        private const val CORE_HOLDER = "cast"

        /** Starts a cast to [rooms] with the consent dialog's [resultCode] and [consent]. */
        fun startIntent(context: Context, rooms: List<ChosenRoom>, resultCode: Int, consent: Intent): Intent =
            Intent(context, CaptureService::class.java)
                .setAction(ACTION_START)
                .putExtra(EXTRA_ROOMS, encode(rooms))
                .putExtra(EXTRA_RESULT_CODE, resultCode)
                .putExtra(EXTRA_CONSENT, consent)

        /**
         * Adds [rooms] to the live cast, asked [from] the place named (for the log), each at its
         * level in [levels] (by player UUID) if it has one, as Undo does; nothing if no cast is
         * live.
         */
        fun addIntent(
            context: Context,
            rooms: List<ChosenRoom>,
            from: String,
            levels: Map<String, Int> = emptyMap(),
        ): Intent =
            Intent(context, CaptureService::class.java)
                .setAction(ACTION_ADD)
                .putExtra(EXTRA_ROOMS, encode(rooms))
                .putExtra(EXTRA_LEVELS, JSONObject(levels.toMap()).toString())
                .putExtra(EXTRA_FROM, from)

        /** Takes [room] out of the live cast, asked [from] the place named; never its last room. */
        fun removeIntent(context: Context, room: ChosenRoom, from: String): Intent =
            Intent(context, CaptureService::class.java)
                .setAction(ACTION_REMOVE)
                .putExtra(EXTRA_ROOMS, encode(listOf(room)))
                .putExtra(EXTRA_FROM, from)

        /** Plays the live cast in [room] only, asked [from] the place named; nothing if no cast is live. */
        fun moveIntent(context: Context, room: ChosenRoom, from: String): Intent =
            Intent(context, CaptureService::class.java)
                .setAction(ACTION_MOVE)
                .putExtra(EXTRA_ROOMS, encode(listOf(room)))
                .putExtra(EXTRA_FROM, from)

        /** Stops the cast, asked to [from] the place named (for the log): app, tile, switcher. */
        fun stopIntent(context: Context, from: String): Intent =
            Intent(context, CaptureService::class.java).setAction(ACTION_STOP).putExtra(EXTRA_FROM, from)

        /** [rooms]' names as a list in [context]'s language: "Kitchen and Study". */
        fun namesOf(context: Context, rooms: List<ChosenRoom>): String =
            listOfNames(rooms.map { it.name }, context.resources.configuration.locales[0])

        private fun Intent.rooms(): List<ChosenRoom> = decode(getStringExtra(EXTRA_ROOMS))

        private fun Intent.from(): String = getStringExtra(EXTRA_FROM) ?: "app"

        private fun Intent.levels(): Map<String, Int> {
            val o = runCatching { JSONObject(getStringExtra(EXTRA_LEVELS) ?: "{}") }.getOrNull() ?: return emptyMap()
            return o.keys().asSequence().associateWith { o.optInt(it, -1) }.filterValues { it in 0..CastVolume.MAX }
        }

        private fun Intent.consent(): Intent? = if (Build.VERSION.SDK_INT >= 33) {
            getParcelableExtra(EXTRA_CONSENT, Intent::class.java)
        } else {
            @Suppress("DEPRECATION") // The typed overload arrived in API 33.
            getParcelableExtra(EXTRA_CONSENT)
        }
    }
}
