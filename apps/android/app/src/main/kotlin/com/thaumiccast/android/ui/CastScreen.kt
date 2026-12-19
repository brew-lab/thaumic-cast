package com.thaumiccast.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.platform.LocalLocale
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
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
import com.thaumiccast.android.motion.MotionTrace
import com.thaumiccast.android.rooms.Room
import com.thaumiccast.android.rooms.leavingRooms
import com.thaumiccast.android.rooms.listOfNames
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.Glyph
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.words
import java.util.Locale
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.job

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

    /** Clears the Toast that a room was removed (its X). */
    fun dismiss()

    /** Clears the line about a room of the live cast (its X). */
    fun dismissNote(note: CastNote)

    /** Clears what the screen says about how the last cast ended (its X). */
    fun dismissEnded()

    /** Puts "No reply from the speakers" away (its X). */
    fun dismissNoReply()

    /** Asks for the Local network permission. */
    fun allowNetwork()

    /** Opens the settings. */
    fun openSettings()
}

/**
 * The app's main screen, built as the extension's popup is: under its title and Settings,
 * the one Notice that says why the speakers cannot be used ([Banner]), then a Card, then the bar
 * at the end (L-bar), which holds the Toast and the CastBar, so Cast never scrolls away. The
 * title says what the screen is doing: "Cast to" over the picker (whose own legend it replaces),
 * and "Casting" in the live gradient once a room plays ([castView]). The launcher, the
 * notification and Settings carry the app's name; TalkBack still names the screen by it, so a
 * cast starting changes the title's words without announcing a new screen.
 *
 * Before a cast the Card holds the room picker, or its EmptyState while it searches, found
 * nothing, or cannot reach the speakers ([PickerState]). The bar holds why the last cast failed
 * (a danger NoticeLine) or the Toast saying why one ended, the line about Sonos groups (or that
 * no room is chosen), and Cast, which reads "Cast to {{count}} rooms" and is disabled until it
 * can start a cast (C-castbar). While a cast starts, all of that stays and Cast is busy, reading
 * "Starting…" with the Clacks, so nothing on the screen moves until a room plays (F-shift); the
 * picker, whose rooms the cast has taken, takes no touch, and the rooms joining are said. As in
 * the popup, Stop arrives with the live card; until then the media card and the tile can stop it.
 *
 * Once a room plays the Card holds Stop (tonal danger with the
 * square, named "Stop casting {{title}}", P-stop), the NoticeLine about what became of a room,
 * right under Stop so it is seen above the open room lines, and the cast's [GroupVolume],
 * `--space-2` below Stop, as the extension's open CastTile puts its GroupVolume after the head
 * row that holds Stop. The bar holds the Toast after a removal, with Undo (M-toast), and, while
 * the add list is open, the CastBar's add mode: Cancel and "Add {{count}} rooms".
 *
 * @param rooms the rooms core has found.
 * @param chosen the chosen rooms' ids, in the order chosen.
 * @param cast the cast now.
 * @param levels the cast's levels and mutes ([com.thaumiccast.android.cast.CastVolume]).
 * @param networkAllowed whether the app may reach the LAN.
 * @param problem why the speakers cannot be used, or null.
 * @param noReplyDismissed "No reply from the speakers" was put away.
 * @param limit the level a room starts no louder than, or null.
 * @param expanded the cast's rooms fold is open.
 * @param add "Add a room" and its list, or null when no room is left to add.
 * @param arrival takes focus to Settings when the screen comes back from it ([Page]).
 */
@Composable
fun CastScreen(
    rooms: List<Room>,
    chosen: List<String>,
    cast: CastState,
    levels: CastLevels,
    networkAllowed: Boolean,
    problem: ConnectionProblem?,
    noReplyDismissed: Boolean,
    limit: Int?,
    expanded: Boolean,
    add: AddRooms?,
    actions: CastActions,
    arrival: FocusRequester? = null,
) {
    val words = words()
    val present = rooms.filter { it.id in chosen }
    val picker = pickerState(networkAllowed, problem, rooms.size)
    val locale = LocalLocale.current.platformLocale
    val named = listOfNames((cast.rooms + cast.joining).map { it.name }, locale)
    val ended = cast.problem.takeIf { !cast.live }
    val removed = (cast.note as? CastNote.Removed)?.takeIf { cast.phase == CastPhase.PLAYING }
    val toast: (@Composable () -> Unit)? = when {
        removed != null -> {
            { DsToast(words.roomLeftCast(name = removed.room.name), actions::dismiss, action = NoticeAction(words.undo) { actions.undo(removed) }) }
        }
        // As the popup says an auto-stop: "Cast to Kitchen ended. Kitchen stopped answering."
        ended != null && endsInToast(ended) -> {
            { DsToast("${words.castEnded(name = named)}. ${endedText(ended, named, words)}", actions::dismissEnded) }
        }
        else -> null
    }
    val view = castView(cast.phase)
    val bar: (@Composable () -> Unit)? = when {
        view != CastView.LIVE -> {
            {
                val ready = castReady(picker, present.size)
                val starting = view == CastView.STARTING
                // The rooms joining are said as the cast starts, as the live card says those still to join.
                if (starting) SayOnArrival(cast.joining.joinToString(" ") { words.roomJoining(name = it.name) })
                CastBar(
                    label = when {
                        // The popup's busyLabel: the shared "Starting…".
                        starting -> words.starting
                        ready -> words.castToNRooms(count = present.size)
                        else -> words.startCasting
                    },
                    onCast = actions::cast,
                    enabled = ready || starting,
                    busy = starting,
                    line = when {
                        picker != PickerState.READY -> null
                        present.isEmpty() -> words.errorNoSpeakersSelected
                        else -> leavingLine(present.map { it.id }, rooms, words, locale)
                    },
                    failure = ended?.takeUnless(::endsInToast),
                    onDismiss = actions::dismissEnded,
                )
            }
        }
        add?.open == true -> {
            { AddBar(add, actions) }
        }
        else -> null
    }
    val playing = view == CastView.LIVE
    // Debug and benchmark builds count the screen's compositions, and time the change to and
    // from the live card.
    MotionTrace.count("screen")
    val traced = remember { booleanArrayOf(playing) }
    LaunchedEffect(playing) {
        if (MotionTrace.ENABLED && playing != traced[0]) {
            traced[0] = playing
            traceChange(playing)
        }
    }
    Page(
        if (playing) words.casting else words.targetSpeaker,
        pane = stringResource(R.string.app_name),
        live = playing,
        onSettings = actions::openSettings,
        arrival = arrival,
        toast = toast,
        bar = bar,
    ) {
        bannerOf(networkAllowed, problem, noReplyDismissed)?.let { BannerNotice(it, words, actions) }
        DsCard {
            if (playing) {
                LiveCast(cast, named, levels, limit, rooms, expanded, add, actions)
            } else {
                // The cast starting has taken its rooms, so the picker holds still until it plays.
                RoomPicker(rooms, chosen, limit, actions::toggle, enabled = view == CastView.PICKER, wait = waitOf(picker, problem, words))
            }
        }
    }
}

/** The name debug and benchmark builds time the Cast button's change of words under (MotionTrace). */
internal const val CAST_WORDS = "cast-words"

/**
 * Debug and benchmark builds time the change to the live card ([playing]) or back
 * (MotionTrace) for [TRACE_WINDOW_MS], or until a change back cuts it short: a start from the
 * consent given, a stop from the tap on Stop.
 */
private suspend fun traceChange(playing: Boolean) {
    val trace = if (playing) "cast-start" else "cast-stop"
    val id = MotionTrace.begin(trace, anchor = if (playing) "consent" else "tap", maxAgeMs = if (playing) CONSENT_ANCHOR_MS else 3_000L)
    currentCoroutineContext().job.invokeOnCompletion { MotionTrace.end(trace, if (it == null) "done" else "cut", id) }
    delay(TRACE_WINDOW_MS)
}

/**
 * The Card once a room plays: one group
 * `--space-2` apart, as the open CastTile spaces its head row and its GroupVolume inside the
 * card's `--space-4` rhythm: Stop, the line about a room (only while there is one, as an empty
 * slot would add a gap) and the [GroupVolume]. [named] names the cast's rooms for Stop.
 */
@Composable
private fun LiveCast(
    cast: CastState,
    named: String,
    levels: CastLevels,
    limit: Int?,
    rooms: List<Room>,
    expanded: Boolean,
    add: AddRooms?,
    actions: CastActions,
) {
    val words = words()
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(DsSpace.s2)) {
        val stopName = words.stopCastNamed(title = named)
        DsButton(
            words.stopCast,
            actions::stop,
            Modifier.fillMaxWidth().semantics { contentDescription = stopName },
            kind = ButtonKind.TONAL,
            danger = true,
            glyph = DsGlyphs.stop,
            filledGlyph = true,
        )
        cast.note?.takeIf { it !is CastNote.Removed }?.let { RoomLine(it, words, actions) }
        GroupVolume(cast.rooms, cast.joining, cast.joinLevels, limit, rooms, levels, expanded, add, actions)
    }
}

/**
 * The NoticeLine about a room of the live cast ([noteTone]), with its X, as the popup's tile note
 * and row lines: its lead names the room and what became of it, and the text after a room left
 * says why, as the tile note with Details open. A failure is said at once.
 */
@Composable
private fun RoomLine(note: CastNote, words: Words, actions: CastActions) {
    val tone = noteTone(note)
    val text = (note as? CastNote.Left)?.let { leftText(it.reason, words) }
    DsNoticeLine(tone, noteLead(note, words, LocalLocale.current.platformLocale), text = text, onDismiss = { actions.dismissNote(note) }, urgent = tone == Tone.DANGER)
}

/** The lead of the line about [note]: "Kitchen did not join", "Kitchen is still playing", "Kitchen left this cast". */
private fun noteLead(note: CastNote, words: Words, locale: Locale): String = when (note) {
    is CastNote.JoinFailed -> words.roomJoinFailed(name = listOfNames(note.rooms.map { it.name }, locale))
    is CastNote.StillPlaying -> words.roomStillPlaying(name = note.room.name)
    is CastNote.Left -> words.roomLeftCast(name = note.room.name)
    is CastNote.Removed -> words.roomLeftCast(name = note.room.name)
}

/**
 * Why a room left, under the lead that names it: the extension's `speaker_removed_<reason>` less
 * the room's name and "The cast carries on without it", which the lead already says. Null for
 * [LeftReason.OTHER], whose extension words name the extension.
 */
private fun leftText(reason: LeftReason, words: Words): String? = when (reason) {
    LeftReason.SOURCE_CHANGED -> words.roomLeftSourceChanged
    LeftReason.SPEAKER_STOPPED -> words.roomLeftSpeakerStopped
    LeftReason.TAKEN_OVER -> words.roomLeftSpeakerTakenOver
    LeftReason.CONTINUATION_FAILED -> words.roomLeftContinuationFailed
    LeftReason.LOST -> words.roomLeftSpeakerLost
    LeftReason.OTHER -> null
}

/**
 * The CastBar (C-castbar): a failure line (a danger NoticeLine with its X, said at once) when the
 * last cast did not start, the polite [line] while it has something to say, said once when it
 * changes, then Cast, full width, `--space-3` apart. [busy] while a cast starts: Cast keeps its
 * place and size and shows the Clacks, and a press does nothing (A-button busy, not said).
 */
@Composable
private fun CastBar(
    label: String,
    onCast: () -> Unit,
    enabled: Boolean,
    busy: Boolean,
    line: String?,
    failure: CastProblem?,
    onDismiss: () -> Unit,
) {
    val words = words()
    Box {
        DsAnnouncer(line.orEmpty())
        Column(verticalArrangement = Arrangement.spacedBy(DsSpace.s3)) {
            failure?.let {
                val failed = it == CastProblem.CAST_FAILED
                DsNoticeLine(
                    Tone.DANGER,
                    if (failed) words.castbarLeadCastFailed else words.castbarLeadPlaybackFailed,
                    text = if (failed) words.errorCastFailed else words.errorPlaybackFailed,
                    onDismiss = onDismiss,
                    urgent = true,
                )
            }
            line?.let { BarLine(it) }
            DsButton(
                label,
                onCast,
                Modifier.fillMaxWidth(),
                enabled = enabled,
                status = if (busy) ButtonStatus.BUSY else ButtonStatus.IDLE,
                trace = CAST_WORDS,
            )
        }
    }
}

/**
 * The CastBar's add mode: the line about Sonos groups the rooms to add leave, then Cancel
 * (outline, which shuts the add list) and "Add {{count}} rooms" (filled, the plus glyph), which
 * is "Add a room" and disabled until a room is chosen.
 */
@Composable
private fun AddBar(add: AddRooms, actions: CastActions) {
    val words = words()
    Box {
        DsAnnouncer(add.leaving.orEmpty())
        Column(verticalArrangement = Arrangement.spacedBy(DsSpace.s3)) {
            add.leaving?.let { BarLine(it) }
            Row(horizontalArrangement = Arrangement.spacedBy(DsSpace.s3)) {
                DsButton(words.cancel, { actions.openAdd(false) }, kind = ButtonKind.OUTLINE)
                val n = add.chosen.size
                DsButton(
                    if (n > 0) words.addNRooms(count = n) else words.addRoom,
                    actions::addChosen,
                    Modifier.weight(1f),
                    enabled = n > 0,
                    glyph = DsGlyphs.plus,
                )
            }
        }
    }
}

/** The CastBar's polite line: `--text-2` in `--on-surface-variant`. */
@Composable
private fun BarLine(text: String) {
    BasicText(text, style = body(DsType.text2, LocalDsColors.current.onSurfaceVariant))
}

/**
 * The [Banner] (M-notice): its tone, lead and text, Allow for the permission, and an X only for
 * "no reply". A danger banner is said at once.
 */
@Composable
private fun BannerNotice(banner: Banner, words: Words, actions: CastActions) {
    val (lead, text) = when (banner) {
        Banner.LOCAL_NETWORK -> words.noticeLeadLocalNetwork to words.localNetworkNeeded
        Banner.NO_WIFI -> words.noticeLeadUnreachable to words.connectionNoWifi
        Banner.UNREACHABLE -> words.noticeLeadUnreachable to words.connectionUnreachable
        Banner.UPNP_OFF -> words.noticeLeadUpnpDisabled to words.networkSpeakersUpnpDisabled
        Banner.NO_REPLY -> words.noticeLeadNoReply to words.networkSpeakersNotResponding
    }
    DsNotice(
        banner.tone,
        lead,
        text = text,
        action = if (banner == Banner.LOCAL_NETWORK) NoticeAction(words.localNetworkAllow, actions::allowNetwork) else null,
        onDismiss = if (banner.dismissible) actions::dismissNoReply else null,
        urgent = banner.tone == Tone.DANGER,
    )
}

/**
 * What the picker shows in place of its rooms in [picker] state, or null when it shows them:
 * the popup's words for each EmptyState, with the phone's own where the popup's name the
 * companion. UPnP switched off is said as the popup says it, since "no speaker answered" would be
 * wrong when they answered no.
 */
private fun waitOf(picker: PickerState, problem: ConnectionProblem?, words: Words): PickerWait? = when (picker) {
    PickerState.READY -> null
    PickerState.SEARCHING -> PickerWait(EmptyKind.SEARCHING, words.roomsLooking)
    PickerState.EMPTY ->
        PickerWait(EmptyKind.EMPTY, if (problem == ConnectionProblem.UPNP_OFF) words.noticeLeadUpnpDisabled else words.roomsNoneFound)
    PickerState.OFFLINE -> PickerWait(EmptyKind.OFFLINE, words.roomsWaiting)
}

/**
 * Why a cast that played ended ([problem]), naming its rooms, [named]: the Toast's second sentence.
 * A room's own reason (a source change, another cast, no answer, the Wi-Fi) ends a cast only in
 * its last room, so [named] is one room there, as the popup names the one speaker; only
 * [CastProblem.ROOM_STOPPED] (core ending the stream) names several, and its words fit both.
 */
private fun endedText(problem: CastProblem, named: String, words: Words): String = when (problem) {
    CastProblem.ROOM_SOURCE_CHANGED -> words.autoStopSourceChanged(name = named)
    CastProblem.ROOM_TAKEN_OVER -> words.autoStopSpeakerTakenOver(name = named)
    CastProblem.ROOM_LOST -> words.autoStopSpeakerLost(name = named)
    CastProblem.NETWORK_LOST -> words.castNetworkLost(name = named)
    CastProblem.ROOM_STOPPED, CastProblem.CAST_FAILED, CastProblem.PLAYBACK_FAILED -> words.castRoomStopped(name = named)
}

/**
 * The extension's cast bar line about Sonos groups (lib/cast-plan `castBarLines`
 * `cast_leaves_group`): which of the rooms with ids [chosen] leave a Sonos group they share with
 * rooms not chosen, until the cast stops; null when none do.
 */
internal fun leavingLine(chosen: List<String>, rooms: List<Room>, words: Words, locale: Locale): String? {
    val leaving = leavingRooms(chosen, rooms)
    if (leaving.isEmpty()) return null
    val names = listOfNames(leaving.map { it.name }, locale)
    return words.castLeavesGroup(count = leaving.size, name = leaving.first().name, names = names)
}

/**
 * A line of text in the card, with the warning glyph when it says something went wrong. [inset]
 * puts it on the room rows' text edge.
 */
@Composable
internal fun Note(text: String, warning: Boolean, modifier: Modifier = Modifier, inset: Dp = DsSpace.s3) {
    val c = LocalDsColors.current
    Row(
        modifier.padding(horizontal = inset),
        verticalAlignment = Alignment.Top,
        horizontalArrangement = Arrangement.spacedBy(DsSpace.s2),
    ) {
        if (warning) Glyph(DsGlyphs.warning, c.dangerGlyph, DsSize.iconSm)
        BasicText(text, style = body(DsType.text3, if (warning) c.onSurface else c.onSurfaceVariant))
    }
}
