package com.thaumiccast.android.ui

import android.content.Intent
import android.media.MediaRouter2
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.RequiresApi
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import com.thaumiccast.android.cast.CaptureService
import com.thaumiccast.android.cast.CastState
import com.thaumiccast.android.cast.ConsentActivity
import com.thaumiccast.android.core.CoreHost
import com.thaumiccast.android.core.LocalNetwork
import com.thaumiccast.android.rooms.RoomChoice
import com.thaumiccast.android.rooms.Rooms
import com.thaumiccast.android.routes.RoomScan
import com.thaumiccast.android.ui.theme.DsTheme

/**
 * The app's screen ([CastScreen]): choose a room, then cast the phone's audio to it or stop.
 *
 * While it shows, it holds the embedded core ([CoreHost]), so rooms are found before a cast.
 * That needs the Local network permission, which it asks for on its first start; once refused
 * for good, its button opens the app's settings instead. While it shows it also asks for rooms
 * as media routes ([RoomScan]), so the output switcher it opens (Android 14 and up) lists them,
 * and counts as a showing screen ([Screens]), so a room chosen there can ask for consent.
 */
class MainActivity : ComponentActivity() {
    private var holdsCore = false
    private var scan: AutoCloseable? = null
    private var networkAllowed by mutableStateOf(false)
    private var askedForNetwork = false
    private var refusedForGood = false

    private val askForNetwork = registerForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        networkAllowed = granted
        if (granted) {
            holdCore()
        } else {
            // No rationale after a refusal means Android will not ask again.
            refusedForGood = LocalNetwork.permission?.let { !shouldShowRequestPermissionRationale(it) } ?: false
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        askedForNetwork = savedInstanceState?.getBoolean(ASKED_FOR_NETWORK) ?: false
        setContent {
            DsTheme {
                val rooms by Rooms.list.collectAsState()
                val cast by CastState.flow.collectAsState()
                var chosen by rememberSaveable { mutableStateOf(RoomChoice.get(this)?.id) }
                var noRoomYet by rememberSaveable { mutableStateOf(false) }
                LaunchedEffect(rooms) { RoomChoice.refresh(this@MainActivity, rooms) }
                // The picker follows each change to the cast, so a failed move shows the room
                // that still plays.
                LaunchedEffect(cast) { cast.room?.let { chosen = it.id } }
                CastScreen(
                    rooms = rooms,
                    chosen = chosen,
                    cast = cast,
                    networkAllowed = networkAllowed,
                    noRoomYet = noRoomYet,
                    onPick = { room ->
                        chosen = room.id
                        val next = RoomChoice.set(this, room)
                        if (cast.live) startService(CaptureService.moveIntent(this, next))
                    },
                    onCast = {
                        noRoomYet = chosen == null
                        if (chosen != null) startActivity(ConsentActivity.intent(this))
                    },
                    onStop = { startService(CaptureService.stopIntent(this, "app")) },
                    onAllowNetwork = ::allowNetwork,
                    onOpenSwitcher = if (Build.VERSION.SDK_INT >= 34) ::openSwitcher else null,
                )
            }
        }
    }

    override fun onStart() {
        super.onStart()
        Screens.shown()
        if (Build.VERSION.SDK_INT >= 30) scan = RoomScan(this)
        networkAllowed = LocalNetwork.allowed(this)
        if (networkAllowed) {
            holdCore()
        } else if (!askedForNetwork) {
            askedForNetwork = true
            LocalNetwork.permission?.let(askForNetwork::launch)
        }
    }

    override fun onStop() {
        scan?.close()
        scan = null
        Screens.hidden()
        if (holdsCore) {
            holdsCore = false
            CoreHost.screenHidden(SCREEN)
        }
        super.onStop()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putBoolean(ASKED_FOR_NETWORK, askedForNetwork)
    }

    /** Holds core for this screen, once: a second hold would outlive [onStop]. */
    private fun holdCore() {
        if (!holdsCore) holdsCore = CoreHost.screenShown(this, SCREEN)
    }

    /** Opens Android's output switcher for the app, where the rooms show as routes. */
    @RequiresApi(34)
    private fun openSwitcher() {
        MediaRouter2.getInstance(this).showSystemOutputSwitcher()
    }

    /** Asks for the Local network permission, or opens the app's settings once asking is over. */
    private fun allowNetwork() {
        val permission = LocalNetwork.permission ?: return
        if (refusedForGood) {
            startActivity(
                Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)),
            )
        } else {
            askForNetwork.launch(permission)
        }
    }

    private companion object {
        /** This screen's name among core's holders. */
        const val SCREEN = "screen"
        const val ASKED_FOR_NETWORK = "askedForNetwork"
    }
}
