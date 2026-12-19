package com.thaumiccast.android.cast

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.media.AudioManager
import android.media.AudioPlaybackConfiguration
import android.media.MediaMetadata
import android.media.VolumeProvider
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import androidx.annotation.RequiresApi
import com.thaumiccast.android.R
import com.thaumiccast.android.Words
import com.thaumiccast.android.routes.RoomScan
import com.thaumiccast.android.routes.SessionId
import com.thaumiccast.android.ui.MainActivity
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch

/**
 * The live cast's place in the system's media controls, from its start to its stop.
 *
 * A remote media session: its token on the cast's notification makes that notification the
 * cast's media card, naming the rooms, with a Stop button. Its volume is the cast's level
 * ([CastVolume]): the only room's own Sonos level, or with several rooms the master, which sets
 * them as one Sonos group. So the volume keys (a [CastVolume.STEP] a press) and the volume
 * panel's slider move the cast whenever Android gives them to the session: home and lock screen,
 * screen off, and apps that do not claim the keys. A key or the panel's mute mutes the cast, and
 * a level change while muted unmutes it, as in the app. Until the level is known, or the output
 * is fixed, the volume is fixed and the keys fall to the phone, as a step from a guess could make
 * the room jump. On Android 11 and up its volume control id is the [SessionId], which pairs the
 * card with the route provider's session, so the card's output chip names the rooms and opens a
 * switcher listing the others; a [RoomScan] keeps the provider bound meanwhile.
 *
 * A music app takes the volume keys back each time it starts playing. When another player
 * starts, the session moves from paused to playing to take them back again (playing to playing
 * does not), which kept the keys with the cast on a Pixel even with a music app in front.
 *
 * Call everything on the main thread, and [release] once when the cast stops.
 *
 * @param stop stops the cast, from the card's Stop.
 */
internal class CastMediaSession(private val context: Context, private val stop: () -> Unit) {
    private val main = Handler(Looper.getMainLooper())
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val session = MediaSession(context, SESSION_TAG)
    private val audio = context.getSystemService(AudioManager::class.java)
    private val scan: AutoCloseable? = if (Build.VERSION.SDK_INT >= 30) RoomScan(context) else null
    private var knob: Knob? = null
    private var title: String? = null
    private var players = 0

    private val reclaim = Runnable {
        session.setPlaybackState(state(PlaybackState.STATE_PAUSED))
        session.setPlaybackState(state(PlaybackState.STATE_PLAYING))
    }

    private val playersChanged = object : AudioManager.AudioPlaybackCallback() {
        override fun onPlaybackConfigChanged(configs: List<AudioPlaybackConfiguration>) {
            if (configs.size > players) {
                // Late enough that the other app's own move to playing has landed first.
                main.removeCallbacks(reclaim)
                main.postDelayed(reclaim, RECLAIM_DELAY_MS)
            }
            players = configs.size
        }
    }

    /** The token for the cast notification's media style. */
    val token: MediaSession.Token get() = session.sessionToken

    init {
        session.setCallback(
            object : MediaSession.Callback() {
                override fun onStop() = stop()

                override fun onCustomAction(action: String, extras: Bundle?) {
                    if (action == ACTION_STOP) stop()
                }
            },
            main,
        )
        session.setSessionActivity(
            PendingIntent.getActivity(
                context,
                0,
                Intent(context, MainActivity::class.java),
                PendingIntent.FLAG_IMMUTABLE,
            ),
        )
        session.setPlaybackState(state(PlaybackState.STATE_PLAYING))
        show(CastState.flow.value, CastVolume.flow.value, SessionId.flow.value)
        session.isActive = true
        scope.launch {
            combine(CastState.flow, CastVolume.flow, SessionId.flow, ::Triple)
                // Once the cast has ended, the card keeps its words until the service releases it.
                .collect { (cast, level, id) -> if (cast.live) show(cast, level, id) }
        }
        players = audio.activePlaybackConfigurations.size
        audio.registerAudioPlaybackCallback(playersChanged, main)
    }

    /** Ends the session and its card. */
    fun release() {
        scope.cancel()
        audio.unregisterAudioPlaybackCallback(playersChanged)
        main.removeCallbacks(reclaim)
        scan?.close()
        session.setPlaybackState(state(PlaybackState.STATE_STOPPED))
        session.isActive = false
        session.release()
    }

    /**
     * Shows the cast's rooms as the card's title, and the cast's level as the session's volume,
     * paired with the routing session [id].
     */
    private fun show(cast: CastState, levels: CastLevels, id: String) {
        val level = levels.cast
        val name = CaptureService.namesOf(context, cast.rooms.ifEmpty { cast.joining })
        if (name != title) {
            title = name
            session.setMetadata(
                MediaMetadata.Builder()
                    .putString(MediaMetadata.METADATA_KEY_TITLE, name)
                    .putString(MediaMetadata.METADATA_KEY_ARTIST, Words(context.resources).castingPhoneAudio)
                    .build(),
            )
        }
        val type = if (level.adjustable) VolumeProvider.VOLUME_CONTROL_ABSOLUTE else VolumeProvider.VOLUME_CONTROL_FIXED
        val volume = level.volume ?: 0
        val now = knob
        if (now == null || now.volumeControl != type || (Build.VERSION.SDK_INT >= 30 && now.volumeControlId != id)) {
            knob = (if (Build.VERSION.SDK_INT >= 30) Knob(type, volume, id) else Knob(type, volume))
                .also(session::setPlaybackToRemote)
        } else if (now.currentVolume != volume) {
            now.currentVolume = volume
        }
    }

    private fun state(state: Int): PlaybackState = PlaybackState.Builder()
        .setState(state, PlaybackState.PLAYBACK_POSITION_UNKNOWN, 1f)
        .setActions(PlaybackState.ACTION_STOP)
        // The card shows custom actions as buttons (Android 13 and up); ACTION_STOP has none.
        .addCustomAction(
            PlaybackState.CustomAction.Builder(ACTION_STOP, Words(context.resources).stopCast, R.drawable.ic_stop)
                .build(),
        )
        .build()

    /** The session's volume: each change goes to the cast through [CastVolume]. */
    private inner class Knob : VolumeProvider {
        constructor(type: Int, volume: Int) : super(type, CastVolume.MAX, volume)

        @RequiresApi(30)
        constructor(type: Int, volume: Int, id: String) : super(type, CastVolume.MAX, volume, id)

        override fun onSetVolumeTo(volume: Int) {
            // Refused (no level yet, or no connection): the slider goes back.
            if (!CastVolume.set(volume, "the volume panel or media card")) {
                currentVolume = CastVolume.flow.value.cast.volume ?: 0
            }
        }

        override fun onAdjustVolume(direction: Int) {
            when (direction) {
                AudioManager.ADJUST_RAISE -> CastVolume.step(raise = true, KEY)
                AudioManager.ADJUST_LOWER -> CastVolume.step(raise = false, KEY)
                AudioManager.ADJUST_MUTE -> CastVolume.setMuted(true, KEY)
                AudioManager.ADJUST_UNMUTE -> CastVolume.setMuted(false, KEY)
                AudioManager.ADJUST_TOGGLE_MUTE -> CastVolume.toggleMuted(KEY)
                // ADJUST_SAME opens the panel.
            }
        }
    }

    private companion object {
        const val SESSION_TAG = "thaumic-cast"
        const val ACTION_STOP = "stop"
        const val RECLAIM_DELAY_MS = 1_000L

        /** The volume keys, or the panel's mute; Android does not say which. */
        const val KEY = "a volume key"
    }
}
