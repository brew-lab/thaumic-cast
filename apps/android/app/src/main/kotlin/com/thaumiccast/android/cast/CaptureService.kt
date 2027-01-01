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
import android.media.session.MediaSession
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
import com.thaumiccast.android.core.InSight
import com.thaumiccast.android.core.TAG
import com.thaumiccast.android.rooms.ChosenRoom
import com.thaumiccast.android.rooms.Room
import com.thaumiccast.android.rooms.RoomChoice
import com.thaumiccast.android.rooms.RoomSetStore
import com.thaumiccast.android.rooms.Rooms
import com.thaumiccast.android.settings.Settings
import com.thaumiccast.android.rooms.chosenOf
import com.thaumiccast.android.rooms.decode
import com.thaumiccast.android.rooms.encode
import com.thaumiccast.android.rooms.listOfNames
import com.thaumiccast.android.rooms.named
import com.thaumiccast.android.ui.openMainScreen
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import java.util.concurrent.Executors

/**
 * The cast: a foreground service that captures the whole phone's playback and sends it to the
 * embedded core, which plays it in the chosen rooms.
 *
 * [ConsentActivity] starts it with the system's capture consent. It holds [CoreHost] for the
 * cast, captures with `AudioPlaybackCapture` (media, game and unknown usages from every app that
 * allows capture, never this app's own), and hands 20 ms frames to a [StreamSender]. A partial
 * wake lock keeps the phone serving the stream with the screen off. Its one notification is the
 * cast's media card ([CastMediaSession]), which also takes the volume keys; the rooms' levels
 * go to [CastVolume]. Rooms join the cast from the screen or the output switcher ([addIntent])
 * and leave it ([removeIntent]); the switcher can also play it in one room only ([moveIntent]).
 * Each change of the rooms asked for is kept as the [RoomChoice], so the tile casts to them next
 * time, and, once a room plays, as Last cast ([RoomSetStore]). It ends
 * from the card, the tile, the screen or the switcher ([stopIntent]), when the system revokes
 * the projection, or when the sender says it cannot go on: its last room stopped, or no room
 * played. Every method runs on the main thread except the capture loop and the blocking work
 * of a start or stop, which runs on [CONTROL] after the screen is told ([CastSteps]).
 */
class CaptureService : Service() {
    private val main = Handler(Looper.getMainLooper())
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val mute by lazy { PhoneMute.of(this) }
    private val steps = CastSteps({ main.post(it) }, CONTROL)
    private var roomWatch: Job? = null
    private var live = false

    // Only on the control thread: the capture, from a start's work to a stop's teardown.
    private var projection: MediaProjection? = null
    private var record: AudioRecord? = null
    private var reader: Thread? = null
    private var wakeLock: PowerManager.WakeLock? = null

    /** The newest start Android gave this service. */
    private var lastStart = 0

    /** The rooms asked for before core is ready, which the sender starts with. */
    private var chosen: List<ChosenRoom> = emptyList()

    /** The level each of them starts at, by player UUID, when one was given (a level set by hand). */
    private var startLevels: Map<String, Int> = emptyMap()

    /** Whether the cast has low delay: what was chosen as it started, whatever the setting is since. */
    private var lowDelay = false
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

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        lastStart = startId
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

    /**
     * Starts the cast with the consent in [intent]. The screen hears it is starting at once; the
     * capture is set up on the control thread, and only then does the cast hold core.
     */
    private fun start(intent: Intent) {
        val rooms = intent.rooms()
        val consent = intent.consent()?.takeIf { rooms.isNotEmpty() }
        val code = intent.getIntExtra(EXTRA_RESULT_CODE, 0)
        media?.release() // A start that had no consent left its session behind.
        val token = CastMediaSession(this) { stop("stopped from the media card", null) }.also { media = it }.token
        if (consent != null) {
            live = true
            lowDelay = Settings.flow(this).value.nextLowDelay == true
            take(rooms, intent.levels())
        }
        steps.start { gen ->
            // Android 14 and up need the foreground service before getMediaProjection.
            // The rooms may have changed while this waited behind a teardown.
            startForeground(
                NOTIFICATION_ID,
                notification(CastState.flow.value.shown.ifEmpty { rooms }, token),
                ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION,
            )
            if (consent == null) return@start { stop("no room or consent", null) }
            capture(code, consent, gen) ?: {
                watchScreen()
                watchRooms()
                connect()
            }
        }
    }

    /**
     * Sets up and starts the capture for the cast [gen] with the consent [data], on the control
     * thread. Returns null once it runs, else the stop for why it could not, for the main thread.
     */
    private fun capture(code: Int, data: Intent, gen: Int): (() -> Unit)? {
        val proj = getSystemService(MediaProjectionManager::class.java).getMediaProjection(code, data)
            ?: return { stop("no capture granted", null) }
        projection = proj
        proj.registerCallback(projectionStopped, main)
        val rec = try {
            buildRecord(proj)
        } catch (e: Exception) { // UnsupportedOperationException or IllegalArgumentException.
            return { stop("AudioRecord failed: ${e.message}", CastProblem.CAST_FAILED) }
        }
        record = rec
        wakeLock = getSystemService(PowerManager::class.java)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "thaumic:cast")
            .apply { acquire(WAKE_LOCK_MAX_MS) }
        capturing = true
        rec.startRecording()
        reader = Thread({ readLoop(rec, gen) }, "capture").apply { start() }
        requestTileUpdate()
        return null
    }

    /**
     * Holds core for the cast and, once it listens, starts a [StreamSender] to the rooms chosen
     * by then, which a change while core starts may have changed.
     */
    private fun connect() {
        val gen = steps.generation
        holdsCore = true
        CoreHost.acquire(this, CORE_HOLDER)
        CoreHost.whenReady { core ->
            main.post {
                if (gen != steps.generation) return@post // This cast has already ended.
                if (core == null) {
                    stop("core did not start", CastProblem.CAST_FAILED)
                    return@post
                }
                if (!live) return@post
                val settings = Settings.flow(this)
                val headStartMs = settings.value.headStartMs
                CoreHost.headStart(headStartMs)
                val next = StreamSender(
                    core,
                    chosen,
                    startLevels,
                    ::roomAt,
                    { settings.value.limit },
                    lowDelay,
                    senderEvents(gen),
                ).also { it.start() }
                sender = next
                CastState.headStart(headStartMs)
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
                if (gen != steps.generation) return@post
                // By the names the rooms have now, not those the sender started with.
                val found = Rooms.list.value
                CastState.rooms(named(now.playing, found), named(now.joining, found), now.joinLevels)
                if (failed.isNotEmpty()) CastState.note(CastNote.JoinFailed(failed))
                // The tile casts to what the user asked for, less the rooms that did not join;
                // once a room plays, Last cast follows it, so it ends as the rooms the cast ended with.
                RoomChoice.set(this@CaptureService, now.choice)
                if (now.playing.isNotEmpty()) RoomSetStore.recordLastCast(this@CaptureService, now.choice)
                trackLevels()
            }
        }

        override fun roomLeft(room: ChosenRoom, reason: LeftReason) {
            main.post {
                if (gen != steps.generation) return@post
                CastState.note(CastNote.Left(room, reason))
                RoomLeftNotice.post(this@CaptureService, room, reason)
            }
        }

        override fun stopFailed(room: ChosenRoom) {
            main.post { if (gen == steps.generation) CastState.note(CastNote.StillPlaying(room)) }
        }

        override fun moved() {
            main.post {
                if (gen != steps.generation) return@post
                CastState.note(CastNote.Moved)
                main.postDelayed({ if (gen == steps.generation) CastState.dismissNote(CastNote.Moved) }, MOVED_NOTE_MS)
            }
        }

        override fun levelHeard(ip: String, volume: Int, fixed: Boolean?) {
            main.post { if (gen == steps.generation) CastVolume.heard(ip, volume, fixed) }
        }

        override fun muteHeard(ip: String, muted: Boolean) {
            main.post { if (gen == steps.generation) CastVolume.heardMute(ip, muted) }
        }

        override fun failed(problem: CastProblem, rooms: List<ChosenRoom>) {
            main.post { if (gen == steps.generation) stop("sender failed", problem, rooms) }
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
            choose(chosen + rooms, startLevels + intent.levels())
            return
        }
        Log.i(TAG, "cast: add ${asked.joinToString { it.name }} from the ${intent.from()}")
        // The sender's answer brings the rooms, and the rooms chosen, to the screen and tile.
        now.add(asked, intent.levels())
    }

    /**
     * Takes the room in [intent] out of the live cast, if it is in it and is not the last room
     * playing (Stop ends the cast). With the app in sight the screen shows it left, with Undo, at
     * its level now; removed from the switcher over another app, no such line waits for the user.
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
        if (InSight.shown) CastState.note(CastNote.Removed(room, level)) else CastState.dismissRemoved()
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
            choose(listOf(room), startLevels)
        } else {
            now.only(room)
        }
    }

    /** Before core is ready: the cast will start in [rooms] instead, each at its level in [levels]. */
    private fun choose(rooms: List<ChosenRoom>, levels: Map<String, Int>) {
        if (rooms.isEmpty()) return
        take(rooms, levels)
        updateNotification()
    }

    /** The cast starts in [rooms], each at its level in [levels] if it has one; no other's is kept. */
    private fun take(rooms: List<ChosenRoom>, levels: Map<String, Int>) {
        chosen = rooms
        startLevels = levels.filterKeys { id -> rooms.any { it.id == id } }
        CastState.starting(rooms, startLevels, lowDelay)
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

    /** Reads the capture and hands it on in whole 20 ms frames, until the cast [gen] stops. */
    private fun readLoop(rec: AudioRecord, gen: Int) {
        Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
        val buffer = ShortArray(StreamSender.FRAME_SAMPLES * StreamSender.CHANNELS)
        // read() can return less than asked; core expects whole frames.
        val frame = ShortArray(buffer.size)
        var filled = 0
        var heard = false
        while (capturing) {
            val n = rec.read(buffer, 0, buffer.size)
            if (n < 0) {
                // After a stop, read() fails as the record stops: that is no problem.
                if (capturing) {
                    main.post { if (gen == steps.generation) stop("capture read error $n", CastProblem.CAST_FAILED) }
                }
                return
            }
            val out = sender ?: continue
            if (!heard && (0 until n).any { buffer[it] != 0.toShort() }) {
                heard = true
                main.post { if (gen == steps.generation) CastState.heard() }
            }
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
     * While the cast lives: names the cast's rooms in the notification and the tile as they change
     * (the media card and the routing session follow [CastState] themselves); takes each new room
     * list's names for them ([CastState.renamed]); and takes its word on whether the playing rooms'
     * outputs are fixed ([trackLevels]): for a room that led a Sonos group, the list knows only
     * once the room has left the group for the cast, after it began playing. From the first room
     * that plays, the phone is muted if the setting says so, and follows the setting.
     */
    private fun watchRooms() {
        roomWatch?.cancel()
        roomWatch = scope.launch {
            launch {
                CastState.flow.map { cast -> cast.shown.map { it.name } }.distinctUntilChanged().collect {
                    updateNotification()
                    requestTileUpdate()
                }
            }
            launch {
                combine(CastState.flow, Settings.flow(this@CaptureService)) { cast, settings ->
                    cast.phase == CastPhase.PLAYING && settings.mutePhone
                }.distinctUntilChanged().collect { if (it) mute.mute() else mute.putBack() }
            }
            launch { PhoneMute.follow(this@CaptureService, mute) }
            Rooms.list.collect { list ->
                CastState.renamed(list)
                if (CastState.flow.value.phase == CastPhase.PLAYING) trackLevels()
            }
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
     * that stopped playing the cast. The screen hears it at once; the capture is released on the
     * control thread, after any start still setting up, and the service ends after that.
     */
    private fun stop(why: String, problem: CastProblem?, named: List<ChosenRoom> = emptyList()) {
        val wasLive = live
        if (wasLive || problem != null) {
            Log.i(TAG, "cast: stopping ($why)" + (problem?.let { ", $it" } ?: ""))
        }
        live = false
        chosen = emptyList()
        startLevels = emptyMap()
        // A stop with no cast (a repeat, or a start that never began) leaves the state alone.
        if (wasLive || problem != null) CastState.ended(problem, named)
        capturing = false
        screenWatch?.let { unregisterReceiver(it) }
        screenWatch = null
        roomWatch?.cancel()
        roomWatch = null
        // While the service is still in the foreground: Android 17 ignores an unmute after that.
        mute.putBack()
        CastVolume.ended()
        val out = sender
        sender = null
        val heldCore = holdsCore
        holdsCore = false
        val session = media
        media = null
        var awake: PowerManager.WakeLock? = null
        steps.stop(
            teardown = {
                // Set again here, for a start whose work ran after the stop was asked.
                capturing = false
                // Stop first so a blocked read() returns, then wait for the reader before releasing.
                runCatching { record?.stop() }
                reader?.join(READER_JOIN_MS)
                reader = null
                out?.stop()
                if (heldCore) CoreHost.release(CORE_HOLDER)
                record?.release()
                record = null
                projection?.let {
                    it.unregisterCallback(projectionStopped)
                    it.stop()
                }
                projection = null
                awake = wakeLock
                wakeLock = null
                requestTileUpdate()
            },
            finish = { latest ->
                session?.release()
                leave(awake, if (latest) steps.generation else null)
            },
        )
    }

    /**
     * Lets the phone sleep ([awake]) and ends the service, unless a cast has started since the stop
     * [gen] (null if one has already), which keeps it. That waits for core to stop, which hears the
     * speakers out and then tells them so: Android takes the app off the network 2 s after the
     * service leaves the foreground. A speaker that does not answer holds it up for
     * [LEAVE_LIMIT_MS] at most.
     */
    private fun leave(awake: PowerManager.WakeLock?, gen: Int?) {
        val leave = Runnable {
            awake?.let { if (it.isHeld) it.release() }
            if (gen != steps.generation) return@Runnable
            stopForeground(STOP_FOREGROUND_REMOVE)
            // Not if Android has a newer start on its way here.
            stopSelf(lastStart)
        }
        CoreHost.whenReady { main.post(leave) }
        main.postDelayed(leave, LEAVE_LIMIT_MS)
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
        getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, notification(CastState.flow.value.shown))
    }

    /**
     * The cast's ongoing notification: what it does, the [rooms] by name, and a Stop action.
     * With the media session's token it is also the cast's media card, which shows the session's
     * own Stop.
     */
    private fun notification(rooms: List<ChosenRoom>, token: MediaSession.Token? = media?.token): Notification {
        val words = Words(resources)
        getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(CHANNEL_ID, words.notificationChannelCast, NotificationManager.IMPORTANCE_LOW),
        )
        val stop = PendingIntent.getService(this, 0, stopIntent(this, "notification"), PendingIntent.FLAG_IMMUTABLE)
        return Notification.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_mark)
            .setContentTitle(words.castingPhoneAudio)
            .setContentText(namesOf(this, rooms))
            .setContentIntent(openMainScreen(this))
            .setOngoing(true)
            .setCategory(Notification.CATEGORY_SERVICE)
            // Android 10 to 12 draw an action's icon in the media card's compact view, so Stop needs
            // one (the media session's square); the small icon is the white mark, as status bar
            // icons are alpha only.
            .addAction(Notification.Action.Builder(Icon.createWithResource(this, R.drawable.ic_stop), words.stopCast, stop).build())
            .apply {
                token?.let { setStyle(Notification.MediaStyle().setMediaSession(it).setShowActionsInCompactView(0)) }
            }
            .build()
    }

    companion object {
        /** How long a cast that moved off UPnP says so, as the popup's notice does. */
        private const val MOVED_NOTE_MS = 10 * 60 * 1000L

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

        /**
         * How long the service waits for core to stop before it leaves the foreground: as long as
         * core may take to stop the rooms. Android leaves it on the network for 2 s after that.
         */
        private const val LEAVE_LIMIT_MS = 4_000L

        /** A bound on the wake lock, should a stop ever be missed: longer than any cast. */
        private const val WAKE_LOCK_MAX_MS = 12 * 60 * 60 * 1000L

        /** The cast's name among [CoreHost]'s holders. */
        private const val CORE_HOLDER = "cast"

        /**
         * Runs the blocking work of every start and stop in order, off the main thread, for the
         * life of the process: a stop's teardown ends before the next cast's start begins.
         */
        private val CONTROL = Executors.newSingleThreadExecutor { Thread(it, "capture-control") }

        /**
         * Starts a cast to [rooms], each at its level in [levels] (by player UUID) if it has one
         * set by hand, with the consent dialog's [resultCode] and [consent].
         */
        fun startIntent(context: Context, rooms: List<ChosenRoom>, levels: Map<String, Int>, resultCode: Int, consent: Intent): Intent =
            Intent(context, CaptureService::class.java)
                .setAction(ACTION_START)
                .putExtra(EXTRA_ROOMS, encode(rooms))
                .putLevels(levels)
                .putExtra(EXTRA_RESULT_CODE, resultCode)
                .putExtra(EXTRA_CONSENT, consent)

        /**
         * Adds [rooms] to the live cast, asked [from] the place named (for the log), each at its
         * level in [levels] (by player UUID) if it has one, set by hand or as Undo gives it back;
         * nothing if no cast is live.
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
                .putLevels(levels)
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

        /** Puts the start [levels] of a cast's rooms, by player UUID, in this intent ([levels]). */
        private fun Intent.putLevels(levels: Map<String, Int>): Intent = putExtra(EXTRA_LEVELS, encodeLevels(levels))

        /** The start levels in this intent ([putLevels]); empty when it has none. */
        private fun Intent.levels(): Map<String, Int> = decodeLevels(getStringExtra(EXTRA_LEVELS))

        private fun Intent.consent(): Intent? = if (Build.VERSION.SDK_INT >= 33) {
            getParcelableExtra(EXTRA_CONSENT, Intent::class.java)
        } else {
            @Suppress("DEPRECATION") // The typed overload arrived in API 33.
            getParcelableExtra(EXTRA_CONSENT)
        }
    }
}
