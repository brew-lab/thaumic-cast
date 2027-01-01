package com.thaumiccast.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalLocale
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.thaumiccast.android.R
import com.thaumiccast.android.Words
import com.thaumiccast.android.cast.CastLevels
import com.thaumiccast.android.cast.CastNote
import com.thaumiccast.android.cast.CastPhase
import com.thaumiccast.android.cast.CastProblem
import com.thaumiccast.android.cast.CastState
import com.thaumiccast.android.cast.StartLevels
import com.thaumiccast.android.cast.leftText
import com.thaumiccast.android.core.ConnectionProblem
import com.thaumiccast.android.motion.MotionTrace
import com.thaumiccast.android.rooms.BarSays
import com.thaumiccast.android.rooms.Room
import com.thaumiccast.android.rooms.RoomSets
import com.thaumiccast.android.rooms.SetView
import com.thaumiccast.android.rooms.canSaveSet
import com.thaumiccast.android.rooms.castBarLines
import com.thaumiccast.android.rooms.planCast
import com.thaumiccast.android.rooms.setViews
import com.thaumiccast.android.rooms.listOfNames
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.Glyph
import com.thaumiccast.android.ui.theme.Joined
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.words
import java.util.Locale
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** What the screen does when touched, beyond the live cast's volume group. */
interface CastActions : GroupActions {
    /** Chooses [room] for the next cast, or lets it go. */
    fun toggle(room: Room)

    /** Chooses the rooms of [set] that are here for the next cast, in place of the choice. */
    fun chooseSet(set: SetView)

    /** Saves the chosen rooms as a set named [name]; false when the name is empty. */
    fun saveSet(name: String): Boolean

    /** Chooses whether the next cast has low delay, which is kept for those after it. */
    fun chooseLowDelay(on: Boolean)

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

    /** Opens the app's page in Android's settings, for a permission refused for good. */
    fun openAppInfo()

    /** Opens the settings. */
    fun openSettings()

    /** Asks Android to add the Quick Settings tile, which ends its offer. */
    fun addTile()

    /** Puts the tile's offer away for good (its X). */
    fun dismissTileOffer()

    /** Notes that the tile's offer has shown, so it is not made again once this cast ends. */
    fun tileOfferSeen()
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
 * Before a cast the Card holds the room picker, its sets (Last cast, the saved sets and
 * Everywhere) above its rooms, or its EmptyState while it searches, found
 * nothing, or cannot reach the speakers ([PickerState]); then the Card reaches down to the bar,
 * the EmptyState stacked and centred in it, and eases back to the rooms' height as they arrive
 * ([PageFill], §11 call 109). The bar holds one NoticeLine ([castLineOf]): while the microphone
 * is missing, what Android is about to ask and why, or that it was refused; else why the last
 * cast failed, or that the capture consent was called off. Or it holds the Toast saying why a
 * cast ended. Then the line that says what the cast does to its rooms, or where it plays
 * ([barLine]), or that no room is chosen, and Cast, which reads
 * "Cast to {{count}} rooms" ("Allow and cast" while the microphone is missing, [castLabelOf])
 * and is disabled until it can start a cast (C-castbar). While low delay is offered, its bolt is
 * joined to Cast ([LowDelayButton]), and a touch on that shows its hint over the bar. While a
 * cast starts, all of that stays and Cast is busy, reading "Starting…" with the Clacks, so
 * nothing on the screen moves until a room plays (F-shift); the picker, whose rooms the cast has taken, takes no touch and shows them
 * as they were when Cast was pressed, and the rooms joining are said. As in the popup, Stop arrives with the live card; until then the media card
 * and the tile can stop it.
 *
 * Once a room plays the Card holds Stop (tonal danger with the
 * square, named "Stop casting {{title}}", P-stop), the NoticeLine about what became of a room,
 * right under Stop so it is seen above the open room lines, and the cast's [GroupVolume],
 * `--space-2` below Stop, as the extension's open CastTile puts its GroupVolume after the head
 * row that holds Stop. The bar holds the Toast after a removal, with Undo (M-toast), and, while
 * the add list is open, the CastBar's add mode: its line, Cancel and "Add {{count}} rooms", which slides in
 * and out with the list. The rooms added show once the list has shut, so the list and the bar
 * slide away as they were and the card then changes shape once ([liveWhileAddShuts]). Once the
 * first cast that plays has settled, and while the [tileOffer] stands, the Toast offers the Quick
 * Settings tile, with Add the tile, for that cast only; a Toast that pushes it aside before it
 * shows leaves it for the next cast.
 *
 * @param rooms the rooms core has found.
 * @param chosen the chosen rooms' ids, in the order chosen.
 * @param cast the cast now.
 * @param levels the cast's levels and mutes ([com.thaumiccast.android.cast.CastVolume]).
 * @param network where the Local network permission stands: the banner before it is granted.
 * @param microphone where the microphone permission stands: the CastBar's line and Cast's words
 *   before it is granted.
 * @param problem why the speakers cannot be used, or null.
 * @param noReplyDismissed "No reply from the speakers" was put away.
 * @param limit the level a room starts no louder than, or null.
 * @param expanded the cast's rooms fold is open.
 * @param add "Add a room" and its list, or null when no room is left to add.
 * @param arrival takes focus to Settings when the screen comes back from it ([Page]).
 * @param roomSets Last cast and the saved sets, which the picker offers above its rooms.
 * @param tileOffer the Quick Settings tile is still to be offered ([offersTile]).
 * @param starts the levels rooms are set by hand to start at, in the picker and the add list.
 * @param lowDelay whether the next cast is to have low delay, or null while that is not offered.
 */
@Composable
fun CastScreen(
    rooms: List<Room>,
    chosen: List<String>,
    cast: CastState,
    levels: CastLevels,
    network: Permit,
    microphone: Permit,
    problem: ConnectionProblem?,
    noReplyDismissed: Boolean,
    limit: Int?,
    expanded: Boolean,
    add: AddRooms?,
    actions: CastActions,
    arrival: FocusRequester? = null,
    roomSets: RoomSets = RoomSets(),
    tileOffer: Boolean = false,
    starts: StartLevels = remember { StartLevels() },
    lowDelay: Boolean? = null,
) {
    val words = words()
    val picker = pickerState(network == Permit.ALLOWED, problem, rooms.size)
    val locale = LocalLocale.current.platformLocale
    val view = castView(cast.phase)
    val playing = view == CastView.LIVE
    val change = rememberCastChange(playing)
    // The picker's EmptyState fills the room down to the bar; rooms, or the live card, fit.
    val fill = rememberPageFill(!playing && picker != PickerState.READY)
    // The face and bar that leave keep what they showed: the live card its cast after it ends,
    // and the CastBar "Starting…" as it slides away under the live card.
    // A screen that opens on a live cast had the CastBar busy before it.
    val held = remember { HeldFaces(LiveInputs(cast, levels, expanded, add), if (playing) CastView.STARTING else view) }
    // The add list and its bar open and shut together, on one progress: on the live card's
    // add list, which is the cast's while there is one and stays as it was once the cast ends.
    val addFold = rememberFold(if (cast.live) add?.open == true else held.live.add?.open == true, ADD_FOLD)
    // While the live card's add list shuts, the card keeps the rooms it showed (liveWhileAddShuts).
    val addSeen by remember { derivedStateOf { addFold.p() > 0f } }
    val addShutting = playing && add?.open != true && addSeen
    if (cast.live) held.live = liveWhileAddShuts(held.live, LiveInputs(cast, levels, expanded, add), addShutting)
    if (!playing) held.barView = view
    // From the press on, the picker and the line above Cast stay as pressed (C-castbar): the
    // cast changes its rooms' levels and what they play, which is no news about them.
    if (view == CastView.PICKER) held.rooms = rooms
    val offered = held.rooms ?: rooms
    // Put away as a cast starts, as its bolt can no longer be changed.
    val hint = remember(view == CastView.PICKER) { HintState() }
    val hinting = rememberPresent(lowDelay?.takeIf { hint.shown }, HINT)
    val present = offered.filter { it.id in chosen }
    val presentIds = present.map { it.id }
    val views = remember(roomSets, offered, presentIds) { setViews(roomSets, offered, presentIds) }
    val shown = held.live
    // The rooms the live card names, and those the ended cast's Toast names.
    val liveNamed = listOfNames((shown.cast.rooms + shown.cast.joining).map { it.name }, locale)
    val named = listOfNames((cast.rooms + cast.joining).map { it.name }, locale)
    val begun by remember { derivedStateOf { change.p() > 0f } }
    // The live card is composed while "Starting…" shows, once its words have turned, so neither
    // the frame that turns them nor the frame a room plays has to build it (a cast that plays
    // within about 320 ms builds it then).
    val liveComposed = produceState(false, view) {
        value = false
        if (view != CastView.STARTING) return@produceState
        delay(LIVE_COMPOSED_AFTER_MS)
        value = true
    }
    // Read through derivedStateOf, so the screen hears only when the answer changes, not when
    // the producer resets as the view leaves "Starting…".
    val playingNow by rememberUpdatedState(playing)
    val liveWanted by remember { derivedStateOf { playingNow || begun || liveComposed.value } }
    val settledLive by remember { derivedStateOf { change.p() >= 1f } }
    val ended = cast.problem.takeIf { !cast.live }
    val removed = (cast.note as? CastNote.Removed)?.takeIf { cast.phase == CastPhase.PLAYING }
    // The CastBar's side of the change: until the live card has fully arrived.
    val idleSide = !playing || !settledLive
    val otherToast = when {
        removed != null && !idleSide ->
            ToastSays(words.roomLeftCast(name = removed.room.name), actions::dismiss, NoticeAction(words.undo) { actions.undo(removed) })
        // As the popup says an auto-stop: "Cast to Kitchen ended. Kitchen stopped answering."
        ended != null && endsInToast(ended) -> ToastSays(words.castEndedWhy(name = named, why = endedText(ended, named, words)), actions::dismissEnded)
        else -> null
    }
    // The tile's offer, while no other Toast stands; once it has shown, it is not made again
    // after this cast.
    val offering = otherToast == null && tileOffer && !idleSide
    LaunchedEffect(offering) { if (offering) actions.tileOfferSeen() }
    val toastNow = otherToast ?: if (offering) ToastSays(words.tileOffer, actions::dismissTileOffer, NoticeAction(words.tileOfferAdd, actions::addTile)) else null
    // The Toast rises in as it opens its room, and stays shown while it leaves; one that comes
    // or goes with the cast change rides with the bar.
    val toastHeld = rememberPresent(toastNow, TOAST) { change.p() != if (change.live) 1f else 0f }
    val toasting = toastHeld.value != null
    val toast: (@Composable () -> Unit)? = toastHeld.value?.let { t ->
        { Slot(toastHeld, rise = true) { DsToast(t.text, t.onDismiss, action = t.action) } }
    }
    val barView = held.barView
    // The add list's bar goes with the list the live card shows, so it slides away as that shuts.
    val liveAdd = shown.add
    val bar: (@Composable () -> Unit)? = when {
        idleSide -> {
            {
                val ready = castReady(picker, present.size)
                val starting = barView == CastView.STARTING
                // The rooms joining are said as the cast starts, as the live card says those still to join.
                if (starting && !playing) SayOnArrival(cast.joining.joinToString(" ") { words.roomJoining(name = it.name) })
                val line = { withDelay: Boolean ->
                    if (picker == PickerState.READY) barLine(presentIds, offered, words, locale, withDelay) ?: words.errorNoSpeakersSelected else null
                }
                val said = line(false)
                CastBar(
                    label = when (castLabelOf(starting, microphone, ready)) {
                        // The popup's busyLabel: the shared "Starting…".
                        CastLabel.STARTING -> words.starting
                        CastLabel.ALLOW -> words.castAllow
                        CastLabel.CAST_TO -> words.castToNRooms(count = present.size)
                        CastLabel.CAST -> words.startCasting
                    },
                    onCast = actions::cast,
                    enabled = ready || starting,
                    busy = starting,
                    line = if (lowDelay == true) line(true) else said,
                    said = said,
                    lowDelay = lowDelay,
                    hint = hint,
                    notice = castLineOf(microphone, ended)?.let { it to named },
                    actions = actions,
                )
            }
        }
        // Built hidden while rooms can be added, so opening the add list builds nothing: it
        // slides in on the add list's progress. A Toast keeps its place, so beside one (or one
        // still leaving) the bar shows only while the add list is open.
        liveAdd != null && (liveAdd.open || !toasting) -> {
            { AddBar(liveAdd, actions, Modifier.seenOnly(liveAdd.open, addFold::p)) }
        }
        else -> null
    }
    // Debug and benchmark builds count the screen's compositions, and time the change to and
    // from the live card.
    MotionTrace.count("screen")
    val traced = remember { booleanArrayOf(playing) }
    val announcements = LocalAnnouncements.current
    val stopFocus = remember { FocusRequester() }
    val onScreen by rememberUpdatedState(LocalOnScreen.current)
    // An auto-stop's Toast says the cast ended, with why, so the change says nothing more.
    val toastSays by rememberUpdatedState(ended?.let(::endsInToast) == true)
    LaunchedEffect(playing) {
        if (playing == traced[0]) return@LaunchedEffect
        traced[0] = playing
        if (MotionTrace.ENABLED) launch { traceChange(playing, change) }
        // Once the change has all but arrived: focus to Stop, and the change said once, on a
        // screen that is on screen.
        snapshotFlow { change.nearlyThere() }.first { it }
        if (!onScreen) return@LaunchedEffect
        if (playing) {
            runCatching { stopFocus.requestFocus() }
            announcements.say(words.castingNamed(names = liveNamed), urgent = false)
        } else if (!toastSays) {
            announcements.say(words.castEnded(name = liveNamed), urgent = false)
        }
    }
    Page(
        words.targetSpeaker,
        Modifier.endsHint(hint),
        pane = stringResource(R.string.app_name),
        onSettings = actions::openSettings,
        arrival = arrival,
        toast = toast,
        bar = bar,
        barShown = when {
            idleSide -> ({ 1 - change.p() })
            liveAdd != null && !toasting -> addFold::p
            else -> null
        },
        hint = hinting.value?.let { on ->
            { DsHint(if (on) words.lowDelayOn else words.lowDelayOff, lowDelayHint(on, words), hinting.fold) }
        },
        heading = { CastTitle(change, words.targetSpeaker, words.casting, live = playing || begun, it) },
    ) {
        Present(bannerOf(network, problem, noReplyDismissed), BANNER) { BannerNotice(it, words, actions) }
        DsCard(fill = fill) {
            CardFaces(
                change,
                // The cast starting has taken its rooms, so the picker holds still until it plays.
                idle = {
                    RoomPicker(
                        offered,
                        chosen,
                        limit,
                        starts,
                        actions::toggle,
                        enabled = view == CastView.PICKER,
                        wait = waitOf(picker, problem, words),
                        stacked = true,
                        sets = PickerSets(views, canSaveSet(presentIds, views), actions::chooseSet, actions::saveSet),
                    )
                },
                // Composed during "Starting…", so the frame a room plays only starts the change.
                live = if (liveWanted) {
                    { LiveCast(shown.cast, liveNamed, shown.levels, limit, rooms, shown.expanded, shown.add, addFold, settledLive, starts, actions, stopFocus) }
                } else {
                    null
                },
            )
        }
    }
}

/** What the Toast says: its [text], what its X does, and its [action], if any. */
private class ToastSays(val text: String, val onDismiss: () -> Unit, val action: NoticeAction? = null)

/**
 * The live card's inputs, the CastBar's view and the picker's rooms as they last were on their
 * side of the change; no rooms until the picker has shown, on a screen opened during a cast.
 */
private class HeldFaces(var live: LiveInputs, var barView: CastView, var rooms: List<Room>? = null)

/**
 * The main screen's title (DESIGN.md P-cast-change): [idle] ("Cast to") over the picker, and
 * [liveWords] ("Casting") in the live gradient once a room plays, each in its window of the cast [change],
 * so they take turns with the card: the idle words rise away as they fade and the live ones come
 * up from `--space-1` below, and back down the same way as the cast stops. The live words are
 * composed only while they may show ([live]), so the gradient's drift runs only then.
 */
@Composable
private fun CastTitle(change: CastChange, idle: String, liveWords: String, live: Boolean, modifier: Modifier) {
    val gone = Modifier.clearAndSetSemantics { }
    Box(modifier) {
        Heading(
            idle,
            DsType.text6,
            (if (change.live) gone else Modifier).graphicsLayer {
                val a = change.idle()
                alpha = a
                translationY = -(1 - a) * DsSpace.s1.toPx()
            },
        )
        if (live) {
            Heading(
                liveWords,
                DsType.text6,
                (if (change.live) Modifier else gone).graphicsLayer {
                    val a = change.live()
                    alpha = a
                    translationY = (1 - a) * DsSpace.s1.toPx()
                },
                live = true,
            )
        }
    }
}

/** The name debug and benchmark builds time the Cast button's change of words under (MotionTrace). */
internal const val CAST_WORDS = "cast-words"

/**
 * Debug and benchmark builds time the change to the live card ([playing]) or back
 * (MotionTrace) until its [change] comes to rest, marking `p95` where it has all but arrived,
 * or until a change back cuts it short, from the input it answers ([changeAnchor]); the title
 * ([CastTitle]) turns on the same progress, logged by name too. A change still moving after
 * [TRACE_CAP_MS] ends there, marked `cap`.
 */
private suspend fun traceChange(playing: Boolean, change: CastChange) {
    val (anchor, maxAgeMs) = changeAnchor(playing)
    val runs = listOf(
        "title" to MotionTrace.begin("title", if (playing) "live" else "idle", anchor, maxAgeMs),
        (if (playing) "cast-start" else "cast-stop").let { it to MotionTrace.begin(it, anchor = anchor, maxAgeMs = maxAgeMs) },
    )
    currentCoroutineContext().job.invokeOnCompletion { e ->
        runs.forEach { (name, id) -> MotionTrace.end(name, if (e == null) "done" else "cut", id) }
    }
    val end = if (playing) 1f else 0f
    val mark = { label: String -> runs.forEach { MotionTrace.mark(it.first, label) } }
    withTimeoutOrNull(TRACE_CAP_MS) {
        snapshotFlow { change.nearlyThere() }.first { it }
        mark("p95")
        snapshotFlow { change.p() == end }.first { it }
    } ?: mark("cap")
}

/** The longest debug and benchmark builds time a change that comes to rest by itself (MotionTrace). */
private const val TRACE_CAP_MS = 1_500L

/** How long after "Starting…" shows the live card is composed: its words' turn has settled (A-button). */
private const val LIVE_COMPOSED_AFTER_MS = 320L

/**
 * The input the cast change ([playing]) answers, and how old it may be: a start, and its
 * "Casting" title, answer the consent given, so the time the rooms take to start is not read as
 * the screen's; a stop answers the tap on Stop.
 */
internal fun changeAnchor(playing: Boolean): Pair<String, Long> =
    if (playing) "consent" to CONSENT_ANCHOR_MS else "tap" to 3_000L

/**
 * The Card once a room plays: one group
 * `--space-2` apart, as the open CastTile spaces its head row and its GroupVolume inside the
 * card's `--space-4` rhythm: Stop, the line about a room (only while there is one, as an empty
 * slot would add a gap) and the [GroupVolume], with its add list's [addFold], built once the
 * change has settled ([settled]) and starting its rooms at [starts]. [named] names the cast's rooms for Stop.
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
    addFold: Fold,
    settled: Boolean,
    starts: StartLevels,
    actions: CastActions,
    stopFocus: FocusRequester,
) {
    val words = words()
    PresentColumn(DsSpace.s2, Modifier.fillMaxWidth()) {
        val stopName = words.stopCastNamed(title = named)
        DsButton(
            words.stopCast,
            actions::stop,
            Modifier.fillMaxWidth().focusRequester(stopFocus).semantics { contentDescription = stopName },
            kind = ButtonKind.TONAL,
            danger = true,
            glyph = DsGlyphs.stop,
            filledGlyph = true,
        )
        Present(cast.note?.takeIf { it !is CastNote.Removed }) { RoomLine(it, words, actions) }
        Present(Unit.takeIf { showsNoSound(cast) }) { DsNoticeLine(Tone.INFO, words.noSoundLead, text = words.noSoundText) }
        GroupVolume(cast.rooms, cast.joining, cast.joinLevels, cast.lowDelay, limit, rooms, levels, expanded, add, addFold, settled, starts, actions)
    }
}

/**
 * The NoticeLine about the live cast or a room of it ([noteTone]), with its X, as the popup's tile
 * note and row lines: its lead names the room and what became of it, and the text after a room
 * left, or the cast moved, says why, as the tile note with Details open. A failure is said at once.
 */
@Composable
private fun RoomLine(note: CastNote, words: Words, actions: CastActions) {
    val tone = noteTone(note)
    val text = when (note) {
        is CastNote.Left -> leftText(note.reason, words)
        CastNote.Moved -> words.castMovedText
        else -> null
    }
    DsNoticeLine(tone, noteLead(note, words, LocalLocale.current.platformLocale), text = text, onDismiss = { actions.dismissNote(note) }, urgent = tone == Tone.DANGER)
}

/** The lead of the line about [note]: "Kitchen did not join", "Kitchen is still playing", "Kitchen left this cast", or that the cast moved. */
private fun noteLead(note: CastNote, words: Words, locale: Locale): String = when (note) {
    is CastNote.JoinFailed -> words.roomJoinFailed(name = listOfNames(note.rooms.map { it.name }, locale))
    is CastNote.StillPlaying -> words.roomStillPlaying(name = note.room.name)
    is CastNote.Left -> words.roomLeftCast(name = note.room.name)
    is CastNote.Removed -> words.roomLeftCast(name = note.room.name)
    CastNote.Moved -> words.castLeadMoved
}

/**
 * The CastBar (C-castbar): its [notice] line ([CastBarNotice]), the polite [line] ([BarWords])
 * while there are rooms to choose from, then Cast, `--space-3` apart, so each line is read just
 * before the Cast it is about. Cast is as wide as the bar, or up to the bolt joined to its end
 * while [lowDelay] is offered. When the line changes it is said once as [said], which leaves low
 * delay out, as the bolt says that itself. [busy] while a cast starts: Cast keeps its place and
 * size and shows the Clacks, and a press does nothing (A-button busy, not said), on the bolt too.
 */
@Composable
private fun CastBar(
    label: String,
    onCast: () -> Unit,
    enabled: Boolean,
    busy: Boolean,
    line: String?,
    said: String?,
    lowDelay: Boolean?,
    hint: HintState,
    notice: Pair<CastLine, String>?,
    actions: CastActions,
) {
    Box {
        DsAnnouncer(said.orEmpty())
        PresentColumn(DsSpace.s3) {
            Present(notice) { (line, named) -> CastBarNotice(line, named, actions) }
            BarWords(line)
            // Cast alone sets the height, and the bolt is measured after it, as tall, however many
            // rows its words take. A Row asks for the height ahead (IntrinsicSize), while words that
            // change are still as narrow as the last ones and wrap, so the bar jumped.
            Box {
                DsButton(
                    label,
                    onCast,
                    Modifier.fillMaxWidth().padding(end = if (lowDelay == null) 0.dp else LowDelayWidth + DsSpace.s1),
                    enabled = enabled,
                    status = if (busy) ButtonStatus.BUSY else ButtonStatus.IDLE,
                    joined = if (lowDelay == null) null else Joined.END,
                    trace = CAST_WORDS,
                )
                lowDelay?.let {
                    Box(Modifier.matchParentSize(), Alignment.CenterEnd) {
                        LowDelayButton(it, actions::chooseLowDelay, enabled, held = busy, hint)
                    }
                }
            }
        }
    }
}

/**
 * The CastBar's add mode: the line that says what adding the chosen rooms does, then Cancel (an
 * outlined X, which shuts the add list) and "Add {{count}} rooms" (filled, the plus glyph), which
 * is "Add a room" and disabled until a room is chosen.
 */
@Composable
private fun AddBar(add: AddRooms, actions: CastActions, modifier: Modifier) {
    val words = words()
    Box(modifier) {
        DsAnnouncer(add.line.orEmpty())
        PresentColumn(DsSpace.s3) {
            BarWords(add.line)
            Row(horizontalArrangement = Arrangement.spacedBy(DsSpace.s3), verticalAlignment = Alignment.CenterVertically) {
                DsIconButton(DsGlyphs.x, words.cancel, { actions.openAdd(false) }, kind = IconButtonKind.OUTLINE)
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

/**
 * The CastBar's NoticeLine for [line], about the room [named] if it is about one. A refused
 * microphone, or a cast that did not start, is a danger line said at once, with no X while the
 * microphone is missing, as Cast cannot work without it (P-x); Cast asks again, and once Android will not, Open App info is the way back.
 * What Android is about to ask is an info line with no X, as it is what Cast's press agrees to;
 * a cast called off is an info line with an X, as putting it away changes nothing.
 */
@Composable
private fun CastBarNotice(line: CastLine, named: String, actions: CastActions) {
    val words = words()
    when (line) {
        CastLine.MICROPHONE_REFUSED, CastLine.MICROPHONE_FOR_GOOD -> DsNoticeLine(
            Tone.DANGER,
            words.castLeadMicrophone,
            text = words.audioPermissionNeeded,
            action = if (line == CastLine.MICROPHONE_FOR_GOOD) NoticeAction(words.openAppInfo, actions::openAppInfo) else null,
            urgent = true,
        )
        CastLine.ASKS -> DsNoticeLine(Tone.INFO, words.castAsksLead, text = words.castAsksText)
        CastLine.CAST_FAILED, CastLine.PLAYBACK_FAILED, CastLine.ROOM_NOT_ANSWERING -> {
            val (lead, text) = when (line) {
                CastLine.CAST_FAILED -> words.castbarLeadCastFailed to words.errorCastFailed
                CastLine.ROOM_NOT_ANSWERING -> words.speakerLeadNotAnswering(name = named) to words.errorNotAnswering
                else -> words.castbarLeadPlaybackFailed to words.errorPlaybackFailed
            }
            DsNoticeLine(Tone.DANGER, lead, text = text, onDismiss = actions::dismissEnded, urgent = true)
        }
        CastLine.CALLED_OFF -> DsNoticeLine(Tone.INFO, words.castLeadCalledOff, text = words.castCalledOff, onDismiss = actions::dismissEnded)
    }
}

/**
 * The [line] above Cast and Add, while there is one ([Present]). It says what other people do, so
 * it changes by itself, and how many rows it takes moves nothing: the bar keeps room for its last,
 * and the others rise over the page ([risingWords]).
 */
@Composable
private fun BarWords(line: String?) {
    val held = rememberPresent(line)
    held.value?.let { Slot(held) { QuietLine(it, Modifier.risingWords(held.fold::p)) } }
}

/** A quiet line, `--text-2` in `--on-surface-variant`: the CastBar's polite line, a Card's subtitle, a tour step's note. */
@Composable
internal fun QuietLine(text: String, modifier: Modifier = Modifier) {
    BasicText(text, modifier, style = body(DsType.text2, LocalDsColors.current.onSurfaceVariant))
}

/**
 * The [Banner] (M-notice): its tone, lead and text, Allow for the permission (Open App info once
 * refused for good, though it asks first), and an X only for "no reply". Before Local network is
 * asked for, it says what Android is about to ask, politely; a danger banner is said at once.
 */
@Composable
private fun BannerNotice(banner: Banner, words: Words, actions: CastActions) {
    val (lead, text) = when (banner) {
        Banner.LOCAL_NETWORK_ASK -> words.noticeLeadLocalNetwork to words.localNetworkAsk
        Banner.LOCAL_NETWORK, Banner.LOCAL_NETWORK_FOR_GOOD -> words.noticeLeadLocalNetwork to words.localNetworkNeeded
        Banner.NO_WIFI -> words.noticeLeadUnreachable to words.connectionNoWifi
        Banner.UNREACHABLE -> words.noticeLeadUnreachable to words.connectionUnreachable
        Banner.UPNP_OFF -> words.noticeLeadUpnpDisabled to words.networkSpeakersUpnpDisabled
        Banner.NO_REPLY -> words.noticeLeadNoReply to words.networkSpeakersNotResponding
    }
    DsNotice(
        banner.tone,
        lead,
        text = text,
        action = when (banner) {
            Banner.LOCAL_NETWORK_ASK, Banner.LOCAL_NETWORK, Banner.LOCAL_NETWORK_FOR_GOOD ->
                permitAction(banner == Banner.LOCAL_NETWORK_FOR_GOOD, words, actions::allowNetwork)
            else -> null
        },
        onDismiss = if (banner.dismissible) actions::dismissNoReply else null,
        urgent = banner.tone == Tone.DANGER,
    )
}

/**
 * A missing permission's action, [onAllow], which asks for it: Allow, or Open App info once it is
 * refused [forGood], though it still asks first, and Android opens App info only if it will not.
 */
internal fun permitAction(forGood: Boolean, words: Words, onAllow: () -> Unit): NoticeAction =
    NoticeAction(if (forGood) words.openAppInfo else words.localNetworkAllow, onAllow)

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
 * A room's own reason (a source change, another cast, no answer, UPnP off, the Wi-Fi) ends a cast only in
 * its last room, so [named] is one room there, as the popup names the one speaker; only
 * [CastProblem.ROOM_STOPPED] (core ending the stream) names several, and its words fit both.
 */
private fun endedText(problem: CastProblem, named: String, words: Words): String = when (problem) {
    CastProblem.ROOM_SOURCE_CHANGED -> words.autoStopSourceChanged(name = named)
    CastProblem.ROOM_TAKEN_OVER -> words.autoStopSpeakerTakenOver(name = named)
    CastProblem.ROOM_LOST -> words.autoStopSpeakerLost(name = named)
    CastProblem.ROOM_MOVE_FAILED -> words.autoStopMoveFailed(name = named)
    CastProblem.NETWORK_LOST -> words.castNetworkLost(name = named)
    CastProblem.ROOM_STOPPED, CastProblem.CAST_FAILED, CastProblem.PLAYBACK_FAILED, CastProblem.ROOM_NOT_ANSWERING, CastProblem.CALLED_OFF -> words.castRoomStopped(name = named)
}

/**
 * The line above Cast, or above Add, for the rooms with ids [chosen]: what the cast does to its
 * rooms and their Sonos groups, or where it plays when it does nothing to any ([castBarLines]);
 * null with no room chosen. Where it plays says whether it is to have [lowDelay].
 */
internal fun barLine(chosen: List<String>, rooms: List<Room>, words: Words, locale: Locale, lowDelay: Boolean = false): String? =
    castBarLines(planCast(chosen, rooms), rooms).map { line ->
        val names = listOfNames(line.names, locale)
        when (line.says) {
            BarSays.STOPS -> words.hintReplaceSource(count = line.names.size, names = names)
            BarSays.LEAVES -> words.castLeavesGroup(count = line.names.size, name = line.names.first(), names = names)
            BarSays.RESTARTS -> words.castMusicRestarts(names = names)
            BarSays.PLAYS_IN -> if (lowDelay) words.castPlaysInLowDelay(names = names) else words.castPlaysIn(names = names)
            BarSays.PLAYS_EVERYWHERE -> if (lowDelay) words.castPlaysEverywhereLowDelay else words.castPlaysEverywhere
        }
    }.joinToString(" ").ifEmpty { null }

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
