package com.thaumiccast.android.ui

import android.icu.text.ListFormatter
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import com.thaumiccast.android.R
import com.thaumiccast.android.Words
import com.thaumiccast.android.cast.CastLevels
import com.thaumiccast.android.cast.CastNote
import com.thaumiccast.android.cast.CastPhase
import com.thaumiccast.android.cast.CastProblem
import com.thaumiccast.android.cast.CastState
import com.thaumiccast.android.cast.LeftReason
import com.thaumiccast.android.core.ConnectionProblem
import com.thaumiccast.android.rooms.Room
import com.thaumiccast.android.rooms.leavingRooms
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.Glyph
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.words

/** What the screen does when touched, beyond the live cast's volume group. */
interface CastActions : GroupActions {
    /** Chooses [room] for the next cast, or lets it go. */
    fun toggle(room: Room)

    /** Starts a cast to the chosen rooms. */
    fun cast()

    /** Stops the cast. */
    fun stop()

    /** Adds back the room [removed] took out, at its level then. */
    fun undo(removed: CastNote.Removed)

    /** Clears the line that a room was removed (its Dismiss). */
    fun dismiss()

    /** Asks for the Local network permission. */
    fun allowNetwork()

    /** Opens the settings. */
    fun openSettings()
}

/**
 * The app's main screen: a Card under the app's name and Settings. Before a cast it holds the
 * room picker, a line saying why the last cast ended (or that no room is chosen), the line saying
 * which chosen rooms leave their Sonos groups, and Cast, which reads "Cast to {{count}} rooms" once rooms are
 * chosen, as the extension's cast bar does. During a cast it holds "Starting…" until a room
 * plays, Stop, and the cast's [GroupVolume], --space-2 below Stop, as the extension's open
 * CastTile puts its GroupVolume after the head row that holds Stop (DESIGN.md C-casttile,
 * M-groupvol). Between them, right under Stop, comes the line about what became of a room, so
 * it is seen above the open room lines. After a removal the line is instead the extension's
 * Toast, with Undo and Dismiss, which goes on the next action (M-toast): it follows the
 * GroupVolume, as the tile's notes do, so the room rows do not move under the finger that
 * removed one. A line on top says why the speakers cannot be used. Without the Local network
 * permission the picker gives way to a note and a button that asks for it.
 *
 * @param rooms the rooms core has found.
 * @param chosen the chosen rooms' ids, in the order chosen.
 * @param cast the cast now.
 * @param levels the cast's levels and mutes ([com.thaumiccast.android.cast.CastVolume]).
 * @param networkAllowed whether the app may reach the LAN.
 * @param problem why the speakers cannot be used, or null.
 * @param limit the level a room starts no louder than, or null.
 * @param noRoomYet Cast was pressed with no room chosen.
 * @param expanded the cast's rooms fold is open.
 * @param add "Add a room" and its list, or null when no room is left to add.
 */
@Composable
fun CastScreen(
    rooms: List<Room>,
    chosen: List<String>,
    cast: CastState,
    levels: CastLevels,
    networkAllowed: Boolean,
    problem: ConnectionProblem?,
    limit: Int?,
    noRoomYet: Boolean,
    expanded: Boolean,
    add: AddRooms?,
    actions: CastActions,
) {
    val words = words()
    val present = rooms.filter { it.id in chosen }
    Page(stringResource(R.string.app_name), onSettings = actions::openSettings) {
        DsCard {
            if (!networkAllowed) {
                Note(words.localNetworkNeeded, warning = false)
                DsButton(words.localNetworkAllow, actions::allowNetwork, kind = ButtonKind.QUIET)
            } else {
                // Not in a box of its own like the lines below: on top, an empty one would leave a gap.
                problem?.let {
                    Note(problemText(it, words), warning = true, Modifier.semantics { liveRegion = LiveRegionMode.Polite })
                }
                // With no rooms the picker only says it is looking, and the problem says more.
                if (!cast.live && (rooms.isNotEmpty() || problem == null)) RoomPicker(rooms, chosen, limit, actions::toggle)
            }
            val named = ListFormatter.getInstance().format(cast.rooms.map { it.name })
            val note = cast.note.takeIf { cast.phase == CastPhase.PLAYING }
            val status = when {
                cast.phase == CastPhase.STARTING -> words.starting
                cast.problem == CastProblem.CAST_FAILED -> words.errorCastFailed
                cast.problem == CastProblem.PLAYBACK_FAILED -> words.errorPlaybackFailed
                cast.problem == CastProblem.ROOM_SOURCE_CHANGED -> words.autoStopSourceChanged(name = named)
                cast.problem == CastProblem.ROOM_TAKEN_OVER -> words.autoStopSpeakerTakenOver(name = named)
                cast.problem == CastProblem.ROOM_LOST -> words.autoStopSpeakerLost(name = named)
                cast.problem == CastProblem.NETWORK_LOST -> words.castNetworkLost(name = named)
                cast.problem == CastProblem.ROOM_STOPPED -> words.castRoomStopped(name = named)
                noRoomYet && present.isEmpty() -> words.errorNoSpeakersSelected
                else -> null
            }
            val polite = Modifier.semantics { liveRegion = LiveRegionMode.Polite }
            Box(polite) { status?.let { Note(it, cast.problem != null || noRoomYet, busy = cast.phase == CastPhase.STARTING) } }
            if (cast.live) {
                // One group, --space-2 apart, as the open CastTile spaces its head row and its
                // GroupVolume, inside the card's --space-4 rhythm. The line about a room goes
                // right under Stop, so it is seen and Stop never moves; only while there is one,
                // as an empty slot would add a gap.
                val removed = note as? CastNote.Removed
                Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(DsSpace.s2)) {
                    DsButton(words.stopCast, actions::stop, Modifier.fillMaxWidth())
                    if (note != null && removed == null) NoteLine(note, words, actions, polite)
                    GroupVolume(cast.rooms, cast.joining, cast.joinLevels, limit, rooms, levels, expanded, add, actions)
                }
                Box(polite) { removed?.let { NoteLine(it, words, actions) } }
            } else {
                if (networkAllowed) leavingLine(present.map { it.id }, rooms, words)?.let { Note(it, warning = false) }
                val label = if (present.isEmpty()) words.startCasting else words.castToNRooms(count = present.size)
                DsButton(label, actions::cast, Modifier.fillMaxWidth())
            }
        }
    }
}

/**
 * The line about a room of the live cast: after a removal, the extension's Toast (M-toast), its
 * words with Undo (A-button quiet sm) and Dismiss (IconButton sm, the x glyph); else the words.
 */
@Composable
private fun NoteLine(note: CastNote, words: Words, actions: CastActions, modifier: Modifier = Modifier) {
    Row(
        modifier,
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DsSpace.s2),
    ) {
        Note(noteText(note, words), noteWarning(note), Modifier.weight(1f))
        if (note is CastNote.Removed) {
            // --gap-target apart (F-size), so their hit areas never overlap.
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(gapTarget),
            ) {
                DsButton(words.undo, { actions.undo(note) }, kind = ButtonKind.QUIET, small = true)
                DsIconButton(DsGlyphs.x, words.dismiss, actions::dismiss)
            }
        }
    }
}

/** What the screen says about [problem]. */
private fun problemText(problem: ConnectionProblem, words: Words): String = when (problem) {
    ConnectionProblem.NO_WIFI -> words.connectionNoWifi
    ConnectionProblem.UNREACHABLE -> words.connectionUnreachable
    ConnectionProblem.NOT_RESPONDING -> words.networkSpeakersNotResponding
    ConnectionProblem.UPNP_OFF -> words.networkSpeakersUpnpDisabled
}

/**
 * Whether [note] takes the warning glyph: a failed join, a room still playing, or a room that
 * went without anyone asking (it stopped, or stopped answering); any other room that left is news.
 */
internal fun noteWarning(note: CastNote): Boolean = when (note) {
    is CastNote.JoinFailed, is CastNote.StillPlaying -> true
    is CastNote.Left -> note.reason == LeftReason.LOST || note.reason == LeftReason.SPEAKER_STOPPED
    is CastNote.Removed -> false
}

/** What the screen says about [note]. */
private fun noteText(note: CastNote, words: Words): String = when (note) {
    is CastNote.JoinFailed -> words.roomJoinFailed(name = ListFormatter.getInstance().format(note.rooms.map { it.name }))
    is CastNote.Removed -> words.roomLeftCast(name = note.room.name)
    is CastNote.StillPlaying -> words.roomStillPlaying(name = note.room.name)
    is CastNote.Left -> when (note.reason) {
        LeftReason.SOURCE_CHANGED -> words.speakerRemovedSourceChanged(name = note.room.name)
        LeftReason.SPEAKER_STOPPED -> words.speakerRemovedSpeakerStopped(name = note.room.name)
        LeftReason.TAKEN_OVER -> words.speakerRemovedSpeakerTakenOver(name = note.room.name)
        LeftReason.CONTINUATION_FAILED -> words.speakerRemovedContinuationFailed(name = note.room.name)
        LeftReason.LOST -> words.speakerRemovedSpeakerLost(name = note.room.name)
        LeftReason.OTHER -> words.roomLeftCast(name = note.room.name)
    }
}

/**
 * The extension's cast bar line about Sonos groups (lib/cast-plan `castBarLines`
 * `cast_leaves_group`): which of the rooms with ids [chosen] leave a Sonos group they share with
 * rooms not chosen, until the cast stops; null when none do.
 */
internal fun leavingLine(chosen: List<String>, rooms: List<Room>, words: Words): String? {
    val leaving = leavingRooms(chosen, rooms)
    if (leaving.isEmpty()) return null
    val names = ListFormatter.getInstance().format(leaving.map { it.name })
    return words.castLeavesGroup(count = leaving.size, name = leaving.first().name, names = names)
}

/**
 * A line of text in the card, with the warning glyph when it says something went wrong, or the
 * Clacks in the glyph's slot while [busy] ("Starting…"), as busy words always carry it. [inset]
 * puts it on the room rows' text edge.
 */
@Composable
internal fun Note(text: String, warning: Boolean, modifier: Modifier = Modifier, inset: Dp = DsSpace.s3, busy: Boolean = false) {
    val c = LocalDsColors.current
    Row(
        modifier.padding(horizontal = inset),
        verticalAlignment = Alignment.Top,
        horizontalArrangement = Arrangement.spacedBy(DsSpace.s2),
    ) {
        if (warning) Glyph(DsGlyphs.warning, c.dangerGlyph, DsSize.iconSm)
        if (busy) Box(Modifier.size(DsSize.iconSm), contentAlignment = Alignment.Center) { Clacks(small = true, c.onSurfaceVariant) }
        BasicText(text, style = body(DsType.text3, if (warning) c.onSurface else c.onSurfaceVariant))
    }
}
