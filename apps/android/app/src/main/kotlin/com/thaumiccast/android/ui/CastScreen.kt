package com.thaumiccast.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import com.thaumiccast.android.cast.CastLevel
import com.thaumiccast.android.cast.CastPhase
import com.thaumiccast.android.cast.CastProblem
import com.thaumiccast.android.cast.CastState
import com.thaumiccast.android.rooms.Room
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.Glyph
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.words

/**
 * The app's one screen: a Card on the ground holding the room picker, a line saying what the
 * cast is doing or why it ended, and Cast or Stop. While a cast is live, the playing room's
 * volume line follows Stop, --space-2 below it, as the extension's compact CastTile puts its
 * GroupVolume after the head row that holds Stop (DESIGN.md C-casttile, M-groupvol one room;
 * CastTile.module.css `.tile` gap). Without the Local network
 * permission the picker gives way to a note and a button that asks for it.
 *
 * @param rooms the rooms core has found.
 * @param chosen the chosen room's id, or null.
 * @param cast the cast now.
 * @param level the playing room's level and mute ([CastVolume]).
 * @param networkAllowed whether the app may reach the LAN.
 * @param noRoomYet Cast was pressed with no room chosen.
 */
@Composable
fun CastScreen(
    rooms: List<Room>,
    chosen: String?,
    cast: CastState,
    level: CastLevel,
    networkAllowed: Boolean,
    noRoomYet: Boolean,
    onPick: (Room) -> Unit,
    onCast: () -> Unit,
    onStop: () -> Unit,
    onVolume: (Int) -> Boolean,
    onMute: (Boolean) -> Unit,
    onAllowNetwork: () -> Unit,
) {
    val c = LocalDsColors.current
    val words = words()
    val card = RoundedCornerShape(DsShape.radiusCard)
    Box(
        Modifier
            .fillMaxSize()
            .background(c.ground)
            .verticalScroll(rememberScrollState())
            .safeDrawingPadding()
            .padding(DsSpace.s5),
    ) {
        Column(
            Modifier
                .fillMaxWidth()
                .background(c.surface, card)
                .border(DsShape.lineHair, c.cardEdge, card)
                // The Card's popup padding: --space-4, and --space-1 + --space-3 inline.
                .padding(horizontal = DsSpace.s1 + DsSpace.s3, vertical = DsSpace.s4),
            verticalArrangement = Arrangement.spacedBy(DsSpace.s4),
        ) {
            if (networkAllowed) {
                RoomPicker(rooms, chosen, onPick)
            } else {
                Note(words.localNetworkNeeded, warning = false)
                DsButton(words.localNetworkAllow, onAllowNetwork, kind = ButtonKind.QUIET)
            }
            val status = when {
                cast.phase == CastPhase.STARTING -> words.starting
                cast.problem == CastProblem.CAST_FAILED -> words.errorCastFailed
                cast.problem == CastProblem.PLAYBACK_FAILED -> words.errorPlaybackFailed
                cast.problem == CastProblem.ROOM_SOURCE_CHANGED ->
                    words.autoStopSourceChanged(name = cast.room?.name.orEmpty())
                cast.problem == CastProblem.ROOM_TAKEN_OVER ->
                    words.autoStopSpeakerTakenOver(name = cast.room?.name.orEmpty())
                cast.problem == CastProblem.ROOM_STOPPED -> words.castRoomStopped(name = cast.room?.name.orEmpty())
                noRoomYet && chosen == null -> words.errorNoSpeakersSelected
                else -> null
            }
            Box(Modifier.semantics { liveRegion = LiveRegionMode.Polite }) {
                status?.let { Note(it, warning = cast.problem != null || noRoomYet) }
            }
            if (cast.live) {
                // One group, --space-2 apart, as the compact CastTile spaces its head row and
                // its volume line, inside the card's --space-4 rhythm.
                Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(DsSpace.s2)) {
                    DsButton(words.stopCast, onStop, Modifier.fillMaxWidth())
                    VolumeLine(
                        name = cast.room?.name.orEmpty(),
                        volume = level.volume,
                        muted = level.muted,
                        fixed = level.fixed,
                        onVolume = onVolume,
                        onMute = onMute,
                        disabled = level.ip.isEmpty(),
                    )
                }
            } else {
                DsButton(words.startCasting, onCast, Modifier.fillMaxWidth())
            }
        }
    }
}

/** A line of text in the card, with the warning glyph when it says something went wrong. */
@Composable
private fun Note(text: String, warning: Boolean) {
    val c = LocalDsColors.current
    Row(
        Modifier.padding(horizontal = DsSpace.s3),
        verticalAlignment = Alignment.Top,
        horizontalArrangement = Arrangement.spacedBy(DsSpace.s2),
    ) {
        if (warning) Glyph(DsGlyphs.warning, c.dangerGlyph, DsSize.iconSm)
        BasicText(text, style = body(DsType.text3, if (warning) c.onSurface else c.onSurfaceVariant))
    }
}
