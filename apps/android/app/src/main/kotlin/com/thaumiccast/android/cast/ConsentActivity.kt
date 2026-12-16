package com.thaumiccast.android.cast

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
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
import com.thaumiccast.android.rooms.ChosenRoom
import com.thaumiccast.android.rooms.RoomChoice

/**
 * An invisible trampoline, from the screen, the tile or the output switcher, that starts a cast
 * to the chosen room, or to the room it was given.
 *
 * It asks for the runtime permissions a cast needs, shows the system's capture consent, and
 * hands the consent to [CaptureService]. The service must start while this activity is in the
 * foreground: Android 14 and up refuse a media projection service started from the background.
 * A room it was given becomes the chosen room only once the cast starts, so a cancel changes
 * nothing. Started for a waiting request, it tells [ConsentEvents] when it opens and how it
 * ended, exactly once each, naming that request.
 */
class ConsentActivity : ComponentActivity() {
    private var answered = false

    private val permissions = registerForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions(),
    ) { permitted() }

    private val consent = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult(),
    ) { result ->
        val room = room()
        val data = result.data
        if (result.resultCode == RESULT_OK && data != null && room != null) {
            RoomChoice.set(this, room)
            startForegroundService(CaptureService.startIntent(this, room, result.resultCode, data))
            end(started = true)
        } else {
            end(started = false)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Recreated with a request in flight: its result comes to this instance.
        if (savedInstanceState != null) {
            answered = savedInstanceState.getBoolean(ANSWERED)
            return
        }
        request()?.let(ConsentEvents::opened)
        if (room() == null) {
            say(Words(resources).errorNoSpeakersSelected)
            end(false)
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
                end(false)
            }
            !LocalNetwork.allowed(this) -> {
                say(words.localNetworkNeeded)
                end(false)
            }
            // Notifications are optional: without them the cast runs and its notice is hidden.
            else -> askForConsent()
        }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putBoolean(ANSWERED, answered)
    }

    override fun onDestroy() {
        // Closed some other way (the task removed, say): the flow ended with no cast.
        if (isFinishing) end(false)
        super.onDestroy()
    }

    /** Says how the flow ended, once, and closes. */
    private fun end(started: Boolean) {
        if (!answered) {
            answered = true
            Log.i(TAG, "consent: " + (if (started) "given" else "not given") + " for ${room()?.name}${from()}")
            request()?.let { ConsentEvents.answered(it, started) }
        }
        if (!isFinishing) finish()
    }

    /** The room this cast plays in: the one it was given, else the chosen room. */
    private fun room(): ChosenRoom? {
        val id = intent.getStringExtra(EXTRA_ROOM_ID) ?: return RoomChoice.get(this)
        val name = intent.getStringExtra(EXTRA_ROOM_NAME).orEmpty()
        return ChosenRoom(id, name, intent.getStringExtra(EXTRA_ROOM_IP).orEmpty())
    }

    /** The request this flow was started for, if any. */
    private fun request(): Long? =
        intent.getLongExtra(EXTRA_REQUEST, NO_REQUEST).takeIf { intent.hasExtra(EXTRA_REQUEST) }

    /** Where this flow came from, for the log. */
    private fun from(): String = request()?.let { " (switcher request $it)" } ?: " (app or tile)"

    private fun askForConsent() {
        Log.i(TAG, "consent: asking for ${room()?.name}${from()}")
        consent.launch(getSystemService(MediaProjectionManager::class.java).createScreenCaptureIntent())
    }

    private fun say(text: String) = Toast.makeText(this, text, Toast.LENGTH_LONG).show()

    /** The runtime permissions a cast asks for on this version of Android. */
    private fun needed(): List<String> = buildList {
        add(Manifest.permission.RECORD_AUDIO)
        if (Build.VERSION.SDK_INT >= 33) add(Manifest.permission.POST_NOTIFICATIONS)
        LocalNetwork.permission?.let(::add)
    }

    companion object {
        private const val ANSWERED = "answered"
        private const val EXTRA_ROOM_ID = "roomId"
        private const val EXTRA_ROOM_NAME = "roomName"
        private const val EXTRA_ROOM_IP = "roomIp"
        private const val EXTRA_REQUEST = "request"
        private const val NO_REQUEST = -1L

        /**
         * Starts a cast from [context] (an activity, or a new task) to [room], or with none to
         * the chosen room. A [request], when given, is the one [ConsentEvents] names.
         */
        fun intent(context: Context, room: ChosenRoom? = null, request: Long? = null): Intent {
            val intent = Intent(context, ConsentActivity::class.java)
            request?.let { intent.putExtra(EXTRA_REQUEST, it) }
            if (room == null) return intent
            return intent.putExtra(EXTRA_ROOM_ID, room.id)
                .putExtra(EXTRA_ROOM_NAME, room.name)
                .putExtra(EXTRA_ROOM_IP, room.ip)
        }
    }
}
