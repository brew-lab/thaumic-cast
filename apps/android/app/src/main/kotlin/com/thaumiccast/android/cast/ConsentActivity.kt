package com.thaumiccast.android.cast

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.media.projection.MediaProjectionConfig
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Bundle
import android.util.Log
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.result.contract.ActivityResultContracts
import com.thaumiccast.android.Words
import com.thaumiccast.android.core.LocalNetwork
import com.thaumiccast.android.core.TAG
import com.thaumiccast.android.motion.MotionTrace
import com.thaumiccast.android.rooms.RoomChoice

/**
 * An invisible trampoline, from the screen or the tile, that starts a cast to the chosen rooms.
 *
 * It asks for the runtime permissions a cast needs, shows the system's capture consent, and
 * hands the consent to [CaptureService]. The service must start while this activity is in the
 * foreground: Android 14 and up refuse a media projection service started from the background.
 */
class ConsentActivity : ComponentActivity() {
    private val permissions = registerForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions(),
    ) { permitted() }

    private val consent = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult(),
    ) { result ->
        val rooms = RoomChoice.get(this)
        val data = result.data
        if (result.resultCode == RESULT_OK && data != null && rooms.isNotEmpty()) {
            Log.i(TAG, "consent: given for ${rooms.joinToString { it.name }}")
            // Debug and benchmark builds time "Starting…" and the cast's start from here (MotionTrace).
            MotionTrace.anchor("consent")
            startForegroundService(CaptureService.startIntent(this, rooms, result.resultCode, data))
        } else {
            Log.i(TAG, "consent: not given for ${rooms.joinToString { it.name }}")
        }
        finish()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Recreated with a request in flight: its result comes to this instance.
        if (savedInstanceState != null) return
        if (RoomChoice.get(this).isEmpty()) {
            say(Words(resources).errorNoSpeakersSelected)
            finish()
            return
        }
        val missing = needed().filter { checkSelfPermission(it) != PackageManager.PERMISSION_GRANTED }
        if (missing.isEmpty()) askForConsent() else permissions.launch(missing.toTypedArray())
    }

    /** The permissions answered: carry on if the cast can work, else say why it cannot. */
    private fun permitted() {
        val words = Words(resources)
        when {
            checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED -> {
                say(words.audioPermissionNeeded)
                finish()
            }
            !LocalNetwork.allowed(this) -> {
                say(words.localNetworkNeeded)
                finish()
            }
            // Notifications are optional: without them the cast runs and its notice is hidden.
            else -> askForConsent()
        }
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

    private fun say(text: String) = Toast.makeText(this, text, Toast.LENGTH_LONG).show()

    /** The runtime permissions a cast asks for on this version of Android. */
    private fun needed(): List<String> = buildList {
        add(Manifest.permission.RECORD_AUDIO)
        if (Build.VERSION.SDK_INT >= 33) add(Manifest.permission.POST_NOTIFICATIONS)
        LocalNetwork.permission?.let(::add)
    }

    companion object {
        /** Starts a cast to the chosen rooms from [context] (an activity, or a new task). */
        fun intent(context: Context): Intent = Intent(context, ConsentActivity::class.java)
    }
}
