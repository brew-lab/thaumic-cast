package com.thaumiccast.android.cast

import android.content.Context
import android.content.Intent
import android.media.projection.MediaProjectionConfig
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Bundle
import android.util.Log
import androidx.activity.ComponentActivity
import androidx.activity.result.contract.ActivityResultContracts
import com.thaumiccast.android.core.CoreHost
import com.thaumiccast.android.core.InSight
import com.thaumiccast.android.core.LocalNetwork
import com.thaumiccast.android.core.Microphone
import com.thaumiccast.android.core.TAG
import com.thaumiccast.android.motion.MotionTrace
import com.thaumiccast.android.rooms.RoomChoice
import com.thaumiccast.android.ui.MainActivity

/**
 * An invisible trampoline, from the screen or the tile, that starts a cast to the chosen rooms,
 * each at its level set by hand on the screen, if it has one ([StartLevels.next]), and with low
 * delay or without as it was last chosen there.
 *
 * It shows the system's capture consent and hands the consent to [CaptureService]. The service
 * must start while this activity is in the foreground: Android 14 and up refuse a media
 * projection service started from the background. The runtime permissions are the screen's to
 * ask for, after its words that say why; with one missing (or no room chosen) this opens the
 * screen instead, so no system dialog ever comes without them.
 */
class ConsentActivity : ComponentActivity() {
    private val consent = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult(),
    ) { result ->
        val rooms = RoomChoice.get(this)
        val data = result.data
        if (result.resultCode == RESULT_OK && data != null && rooms.isNotEmpty()) {
            Log.i(TAG, "consent: given for ${rooms.joinToString { it.name }}")
            // Debug and benchmark builds time "Starting…" and the cast's start from here (MotionTrace).
            MotionTrace.anchor("consent")
            val levels = StartLevels.next.levelsFor(rooms.map { it.id })
            startForegroundService(CaptureService.startIntent(this, rooms, levels, result.resultCode, data))
        } else {
            Log.i(TAG, "consent: not given for ${rooms.joinToString { it.name }}")
            // Said on the screen, now or when it next opens, as a cancel from the tile has no screen.
            CastState.calledOff()
        }
        finish()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Recreated with a request in flight: its result comes to this instance.
        if (savedInstanceState != null) return
        if (!canStart(this)) {
            // Revoked since the screen or the tile looked: the screen says what is missing. Into
            // the app's own task, onto the screen already there, as this one may be the tile's.
            Log.i(TAG, "consent: a room or a permission is missing, opening the screen")
            startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP))
            finish()
            return
        }
        askForConsent()
    }

    // In sight while it asks, so the screen's hold on core lasts and no room-left notice posts.
    override fun onStart() {
        super.onStart()
        InSight.started()
    }

    override fun onStop() {
        InSight.stopped()
        CoreHost.screenHidden()
        super.onStop()
    }

    private fun askForConsent() {
        Log.i(TAG, "consent: asking for ${RoomChoice.get(this).joinToString { it.name }}")
        val projections = getSystemService(MediaProjectionManager::class.java)
        // Ask for the whole screen. Android 14's "Share one app" grants the same audio-only
        // projection but adds a step and relaunches the app picked, so the cast skips it; the
        // picker does not exist before 14. Nothing is drawn: the projection only feeds audio.
        val intent = if (Build.VERSION.SDK_INT >= 34) {
            projections.createScreenCaptureIntent(MediaProjectionConfig.createConfigForDefaultDisplay())
        } else {
            projections.createScreenCaptureIntent()
        }
        consent.launch(intent)
    }

    companion object {
        /** Starts a cast to the chosen rooms from [context] (an activity, or a new task). */
        fun intent(context: Context): Intent = Intent(context, ConsentActivity::class.java)

        /**
         * Whether a cast can start without the screen: a room is chosen, and the permissions a
         * cast cannot do without are granted, the microphone and Local network where Android has
         * it.
         */
        fun canStart(context: Context): Boolean =
            RoomChoice.get(context).isNotEmpty() && Microphone.allowed(context) && LocalNetwork.allowed(context)
    }
}
