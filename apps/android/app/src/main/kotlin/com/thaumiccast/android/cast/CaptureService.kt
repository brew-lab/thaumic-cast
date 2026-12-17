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
import com.thaumiccast.android.ui.MainActivity
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

/**
 * The cast: a foreground service that captures the whole phone's playback and sends it to the
 * embedded core, which plays it in the chosen room.
 *
 * [ConsentActivity] starts it with the system's capture consent. It holds [CoreHost] for the
 * cast, captures with `AudioPlaybackCapture` (media, game and unknown usages from every app that
 * allows capture, never this app's own), and hands 20 ms frames to a [StreamSender]. A partial
 * wake lock keeps the phone serving the stream with the screen off. Its one notification is the
 * cast's media card ([CastMediaSession]), which also takes the volume keys; the room's level
 * goes to [CastVolume]. The cast moves to another room from the screen or the output switcher
 * ([moveIntent]). It ends from the card, the tile, the screen or the switcher ([stopIntent]),
 * when the system revokes the projection, or when the sender says it cannot go on. Every method
 * runs on the main thread except the capture loop.
 */
class CaptureService : Service() {
    private val main = Handler(Looper.getMainLooper())
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var roomWatch: Job? = null
    private var projection: MediaProjection? = null
    private var record: AudioRecord? = null
    private var reader: Thread? = null
    private var wakeLock: PowerManager.WakeLock? = null
    private var room: ChosenRoom? = null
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
            ACTION_START -> if (room == null) start(intent) else Log.i(TAG, "cast: already running")
            ACTION_MOVE -> move(intent)
            ACTION_STOP -> stop("stopped from the " + (intent.getStringExtra(EXTRA_FROM) ?: "app"), null)
        }
        // Without its consent a restarted service could not capture: never restart.
        return START_NOT_STICKY
    }

    /** Starts the cast with the consent in [intent]. */
    private fun start(intent: Intent) {
        val chosen = intent.room()
        media = CastMediaSession(this) { stop("stopped from the media card", null) }
        // Android 14 and up need the foreground service before getMediaProjection.
        startForeground(
            NOTIFICATION_ID,
            notification(chosen?.name.orEmpty()),
            ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION,
        )
        val data = intent.consent()
        if (chosen == null || data == null) {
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
        room = chosen
        wakeLock = getSystemService(PowerManager::class.java)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "thaumic:cast")
            .apply { acquire(WAKE_LOCK_MAX_MS) }
        CastState.starting(chosen)
        watchScreen()
        watchRooms()
        connect()
        capturing = true
        rec.startRecording()
        reader = Thread({ readLoop(rec) }, "capture").apply { start() }
        requestTileUpdate()
    }

    /**
     * Holds core for the cast and, once it listens, starts a [StreamSender] to the room chosen
     * by then, which a [move] while core starts may have changed.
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
                val target = room ?: return@post
                val next = StreamSender(core, target, senderEvents(gen)).also { it.start() }
                sender = next
                CastVolume.attach(next)
            }
        }
    }

    /** The sender's events, for the cast numbered [gen], brought to the main thread. */
    private fun senderEvents(gen: Int) = object : StreamSender.Events {
        override fun playing(room: ChosenRoom) {
            main.post {
                if (gen != generation) return@post
                CastState.playing(room)
                CastVolume.track(room.ip, fixed = fixedIn(Rooms.list.value, room))
            }
        }

        override fun levelHeard(ip: String, volume: Int, fixed: Boolean?) {
            main.post { if (gen == generation) CastVolume.heard(ip, volume, fixed) }
        }

        override fun muteHeard(ip: String, muted: Boolean) {
            main.post { if (gen == generation) CastVolume.heardMute(ip, muted) }
        }

        override fun failed(problem: CastProblem, room: ChosenRoom?) {
            main.post { if (gen == generation) stop("sender failed", problem, room) }
        }

        override fun moveFailed(room: ChosenRoom, failed: ChosenRoom) {
            main.post { if (gen == generation) stayIn(room, failed) }
        }
    }

    /** The move to [failed] did not play, and the cast stays in [playing]: choose that room again. */
    private fun stayIn(playing: ChosenRoom, failed: ChosenRoom) {
        room = playing
        RoomChoice.set(this, playing)
        updateNotification(playing)
        CastState.moveFailed(playing, failed)
    }

    /** Plays the live cast in the room in [intent] instead. */
    private fun move(intent: Intent) {
        val next = intent.room() ?: return
        if (room == null || next.id == room?.id) return
        room = next
        updateNotification(next)
        // Before core is ready there is no sender: connect() starts it with this room.
        sender?.moveTo(next)
        if (CastState.flow.value.phase == CastPhase.STARTING) CastState.starting(next)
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
     * While the cast lives, takes each new room list's word on whether the playing room's output
     * is fixed ([CastVolume.track]): for a room that led a Sonos group, the list knows only once
     * the room has left the group for the cast, after it began playing.
     */
    private fun watchRooms() {
        roomWatch?.cancel()
        roomWatch = scope.launch {
            Rooms.list.collect { rooms ->
                val cast = CastState.flow.value
                val playing = cast.room?.takeIf { cast.phase == CastPhase.PLAYING } ?: return@collect
                if (CastVolume.flow.value.ip == playing.ip) CastVolume.track(playing.ip, fixedIn(rooms, playing))
            }
        }
    }

    /** Whether [rooms] say [room]'s output is fixed; false when they do not know it. */
    private fun fixedIn(rooms: List<Room>, room: ChosenRoom): Boolean =
        rooms.firstOrNull { it.id == room.id }?.fixed == true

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
     * [why] goes to the log only. [named] is the room the screen names with the problem: the one
     * that stopped playing the cast, which is not [room] while a move is pending.
     */
    private fun stop(why: String, problem: CastProblem?, named: ChosenRoom? = null) {
        val wasLive = room != null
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
        room = null
        media?.release()
        media = null
        // A stop with no cast (a repeat, or a start that never began) leaves the state alone.
        if (wasLive || problem != null) CastState.ended(problem, named)
        requestTileUpdate()
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onDestroy() {
        if (room != null) stop("service destroyed", null)
        scope.cancel()
        super.onDestroy()
    }

    private fun requestTileUpdate() =
        TileService.requestListeningState(this, ComponentName(this, CastTileService::class.java))

    private fun updateNotification(room: ChosenRoom) =
        getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, notification(room.name))

    /**
     * The cast's ongoing notification: what it does, the room, and a Stop action. With the media
     * session's token it is also the cast's media card, which shows the session's own Stop.
     */
    private fun notification(roomName: String): Notification {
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
            .setContentText(roomName)
            .setContentIntent(open)
            .setOngoing(true)
            .setCategory(Notification.CATEGORY_SERVICE)
            .addAction(Notification.Action.Builder(null, words.stopCast, stop).build())
            .apply {
                media?.let {
                    setStyle(Notification.MediaStyle().setMediaSession(it.token).setShowActionsInCompactView(0))
                }
            }
            .build()
    }

    companion object {
        private const val ACTION_START = "com.thaumiccast.android.cast.START"
        private const val ACTION_MOVE = "com.thaumiccast.android.cast.MOVE"
        private const val ACTION_STOP = "com.thaumiccast.android.cast.STOP"
        private const val EXTRA_FROM = "com.thaumiccast.android.cast.FROM"
        private const val EXTRA_RESULT_CODE = "resultCode"
        private const val EXTRA_CONSENT = "consent"
        private const val EXTRA_ROOM_ID = "roomId"
        private const val EXTRA_ROOM_NAME = "roomName"
        private const val EXTRA_ROOM_IP = "roomIp"
        private const val CHANNEL_ID = "cast"
        private const val NOTIFICATION_ID = 1
        private const val FRAME_BYTES = StreamSender.FRAME_SAMPLES * StreamSender.CHANNELS * 2
        private const val READER_JOIN_MS = 500L

        /** A bound on the wake lock, should a stop ever be missed: longer than any cast. */
        private const val WAKE_LOCK_MAX_MS = 12 * 60 * 60 * 1000L

        /** The cast's name among [CoreHost]'s holders. */
        private const val CORE_HOLDER = "cast"

        /** Starts a cast to [room] with the consent dialog's [resultCode] and [consent]. */
        fun startIntent(context: Context, room: ChosenRoom, resultCode: Int, consent: Intent): Intent =
            Intent(context, CaptureService::class.java)
                .setAction(ACTION_START)
                .putRoom(room)
                .putExtra(EXTRA_RESULT_CODE, resultCode)
                .putExtra(EXTRA_CONSENT, consent)

        /** Plays the live cast in [room] instead; nothing if no cast is live. */
        fun moveIntent(context: Context, room: ChosenRoom): Intent =
            Intent(context, CaptureService::class.java).setAction(ACTION_MOVE).putRoom(room)

        /** Stops the cast, asked to [from] the place named (for the log): app, tile, switcher. */
        fun stopIntent(context: Context, from: String): Intent =
            Intent(context, CaptureService::class.java).setAction(ACTION_STOP).putExtra(EXTRA_FROM, from)

        private fun Intent.putRoom(room: ChosenRoom): Intent = putExtra(EXTRA_ROOM_ID, room.id)
            .putExtra(EXTRA_ROOM_NAME, room.name)
            .putExtra(EXTRA_ROOM_IP, room.ip)

        private fun Intent.room(): ChosenRoom? {
            val id = getStringExtra(EXTRA_ROOM_ID) ?: return null
            val ip = getStringExtra(EXTRA_ROOM_IP) ?: return null
            return ChosenRoom(id, getStringExtra(EXTRA_ROOM_NAME).orEmpty(), ip)
        }

        private fun Intent.consent(): Intent? = if (Build.VERSION.SDK_INT >= 33) {
            getParcelableExtra(EXTRA_CONSENT, Intent::class.java)
        } else {
            @Suppress("DEPRECATION") // The typed overload arrived in API 33.
            getParcelableExtra(EXTRA_CONSENT)
        }
    }
}
