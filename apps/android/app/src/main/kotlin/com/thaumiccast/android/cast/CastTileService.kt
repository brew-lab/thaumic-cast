package com.thaumiccast.android.cast

import android.annotation.SuppressLint
import android.app.PendingIntent
import android.content.Intent
import android.os.Build
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import com.thaumiccast.android.rooms.RoomChoice
import com.thaumiccast.android.settings.Asks
import com.thaumiccast.android.ui.MainActivity

/**
 * The Quick Settings tile: on while a cast is live, named by the chosen rooms (the last cast's,
 * or the ones chosen on the screen since), joined as a list in the phone's language. Tapping it
 * stops a live cast, or starts one to those rooms through [ConsentActivity], each at its level
 * set by hand on the screen if it has one, as Cast there does. That works even from a killed
 * process. With no room chosen yet it opens the app to choose, and with a permission a cast needs
 * still missing it opens the app too, whose words say why before Android asks. A long press opens
 * the app (the manifest names its screen for the tile), to choose other rooms. Whether it is in
 * the user's tiles is kept ([Asks]), so the app does not offer to add it once it is there.
 */
class CastTileService : TileService() {
    override fun onTileRemoved() {
        noted = false
        Asks.keepTileAdded(this, false)
    }

    override fun onStartListening() {
        // Only a tile in the user's tiles is listened to, as one just added is, or one added
        // before the app kept it. Noted once a process, as the shade opens often.
        if (!noted) {
            noted = true
            Asks.keepTileAdded(this, true)
        }
        qsTile?.apply {
            val cast = CastState.flow.value
            state = if (cast.live) Tile.STATE_ACTIVE else Tile.STATE_INACTIVE
            // A live cast names the rooms it plays in, by their names now (CastState.renamed).
            val rooms = if (cast.live) cast.shown else RoomChoice.get(this@CastTileService)
            subtitle = rooms.takeIf { it.isNotEmpty() }?.let { CaptureService.namesOf(this@CastTileService, it) }
            updateTile()
        }
    }

    override fun onClick() {
        if (CastState.flow.value.live) {
            startService(CaptureService.stopIntent(this, "tile"))
            return
        }
        val target = if (ConsentActivity.canStart(this)) ConsentActivity.intent(this) else Intent(this, MainActivity::class.java)
        open(target.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }

    /** Opens [intent]'s activity and collapses the shade. */
    private fun open(intent: Intent) {
        if (Build.VERSION.SDK_INT >= 34) {
            startActivityAndCollapse(PendingIntent.getActivity(this, 0, intent, PendingIntent.FLAG_IMMUTABLE))
        } else {
            openLegacy(intent)
        }
    }

    // Android 10-13 have no PendingIntent overload; the SDK check above keeps 14 and up off it.
    @SuppressLint("StartActivityAndCollapseDeprecated")
    @Suppress("DEPRECATION")
    private fun openLegacy(intent: Intent) = startActivityAndCollapse(intent)

    private companion object {
        /** Whether this process has kept that the tile is in the user's tiles. */
        @Volatile
        var noted = false
    }
}
