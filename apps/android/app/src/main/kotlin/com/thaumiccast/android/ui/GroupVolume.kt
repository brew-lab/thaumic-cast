package com.thaumiccast.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.InlineTextContent
import androidx.compose.foundation.text.appendInlineContent
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.movableContentOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalInspectionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.Placeholder
import androidx.compose.ui.text.PlaceholderVerticalAlign
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import com.thaumiccast.android.Words
import com.thaumiccast.android.cast.CastLevel
import com.thaumiccast.android.cast.CastLevels
import com.thaumiccast.android.cast.StartLevels
import com.thaumiccast.android.cast.plannedStartLevel
import com.thaumiccast.android.rooms.ChosenRoom
import com.thaumiccast.android.rooms.Room
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.Glyph
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.words

/**
 * "Add a room" and its add list (M-groupvol): the rooms that are neither in the cast nor joining
 * it, chosen as the picker chooses, then added together.
 *
 * @property open the add list shows.
 * @property rooms the rooms that can be added.
 * @property chosen the ids of the rooms chosen to add, in the order chosen.
 * @property line what adding the chosen rooms does ([barLine]); null with none chosen.
 */
data class AddRooms(
    val open: Boolean,
    val rooms: List<Room>,
    val chosen: List<String>,
    val line: String?,
)

/** What the cast's volume group does when touched. */
interface GroupActions {
    /**
     * Sets the level of the room at [ip], or with a null [ip] the whole cast's, to [volume].
     * @return false when it could not, so the slider goes back.
     */
    fun volume(ip: String?, volume: Int): Boolean

    /** Mutes ([muted]) or unmutes the room at [ip], or with a null [ip] the whole cast. */
    fun mute(ip: String?, muted: Boolean)

    /** Takes [room] out of the cast. */
    fun remove(room: ChosenRoom)

    /** Opens or shuts the rooms fold. */
    fun fold(open: Boolean)

    /** Opens or shuts the add list. */
    fun openAdd(open: Boolean)

    /** Chooses [room] to add, or lets it go. */
    fun toggleAdd(room: Room)

    /** Adds the rooms chosen in the add list. */
    fun addChosen()
}

/**
 * The volume of the live cast (DESIGN.md M-groupvol; packages/ui GroupVolume), as the open
 * CastTile shows it. One room: its row (RoomRow `cast`, its name over its volume line, no
 * Remove, as Stop ends the cast), then "Add a room". Two or more, joining ones counted
 * ([GroupShape]): a master volume line named by the playing rooms' names joined with " + "
 * ([CastLevels.cast], the mean of their levels, set as one Sonos group), a Divider, then the
 * "{{count}} rooms" fold, whose summary lists the levels while it is shut, holding the rows, each
 * playing one with Remove while another plays, and "Add a room" last.
 *
 * A room that starts joining is said once, by a polite live region (the extension's Announcer).
 * When the add list shuts after "Add {{count}} rooms", focus goes back to "Add a room", or to
 * the fold when "Add a room" has gone or the fold is shut, as the extension's GroupVolume gives
 * it back. Focus in the group when its shape changes (a room joining just after Add, a Remove
 * that leaves one room) is given back the same way.
 *
 * @param playing the rooms that play the cast, in order.
 * @param joining the rooms joining it, each shown "Joining…" at the level it joins at.
 * @param joinLevels the level each joining room was asked to start at, by player UUID.
 * @param lowDelay the cast has low delay: its bolt follows what names its rooms, the only room's
 *   name or their count.
 * @param limit the level a room starts no louder than, or null.
 * @param rooms the rooms core has found, for a joining room's level.
 * @param levels the cast's levels.
 * @param expanded the rooms fold is open.
 * @param add "Add a room" and its list; null when no room is left to add.
 * @param addFold the add list's fold, which the screen's bar moves with.
 * @param addReady the cast's change has settled: the add list is built, hidden, from then on.
 * @param starts the levels the add list's rooms are set by hand to start at.
 */
@Composable
fun GroupVolume(
    playing: List<ChosenRoom>,
    joining: List<ChosenRoom>,
    joinLevels: Map<String, Int>,
    lowDelay: Boolean,
    limit: Int?,
    rooms: List<Room>,
    levels: CastLevels,
    expanded: Boolean,
    add: AddRooms?,
    addFold: Fold,
    addReady: Boolean,
    starts: StartLevels,
    actions: GroupActions,
) {
    val words = words()
    val shape = groupShape(playing.size, joining.size)
    val count = shape.count
    val several = shape.several
    // Shut, the rows are hidden but composed (DsDisclosure): they hold the levels they had when
    // it shut, so a drag of the master line, which moves every room, recomposes none of them.
    val hidden = several && !expanded
    val held = remember(hidden) { levels }
    val rowLevels = if (hidden) held else levels
    // The rows and "Add a room" move between the one-room shape and the fold when the shape
    // changes (once the add list has shut, or when a late join or a Remove changes the count):
    // movable, they keep their state (the built list, the Sliders) and nodes rather than being
    // built again in the frame of the move.
    val moveRows = remember { movableContentOf { it: @Composable () -> Unit -> it() } }
    val moveAdd = remember { movableContentOf { it: @Composable () -> Unit -> it() } }
    val rows = @Composable {
        moveRows {
            Column(verticalArrangement = Arrangement.spacedBy(DsSpace.s2_5)) {
                for (room in playing) {
                    key(room.id) {
                        val level = rowLevels.of(room.ip) ?: CastLevel()
                        CastRow(room.name, level, aligned = several, joining = false, lowDelay && !several, actions, remove = room.takeIf { shape.removable })
                    }
                }
                for (room in joining) {
                    key(room.id) {
                        val level = joinLevelOf(room, joinLevels, limit, rooms)
                        CastRow(room.name, CastLevel(volume = level), aligned = several, joining = true, lowDelay && !several, actions, remove = null)
                    }
                }
            }
        }
    }
    val addFocus = remember { FocusRequester() }
    val foldFocus = remember { FocusRequester() }
    var wasOpen by remember { mutableStateOf(false) }
    val open = add?.open == true
    val giveBack = { runCatching { (if (add != null && !hidden) addFocus else foldFocus).requestFocus() } }
    LaunchedEffect(open) {
        // The add list shut: give focus back to what opened it, or to the fold if it has gone or
        // is hidden in the shut fold.
        if (wasOpen && !open) giveBack()
        wasOpen = open
    }
    // Whether focus is in the group, kept off the snapshot so focus moving recomposes nothing.
    // The shape changing moves the focused part (a room joining just after Add) or drops it (a
    // Remove that leaves one room): focus held here before the change is given back after it.
    val focusIn = remember { BooleanArray(1) }
    val hadFocus = focusIn[0]
    LaunchedEffect(several) { if (hadFocus) giveBack() }
    // Over the group, so it takes no room of its own.
    Box(Modifier.fillMaxWidth().onFocusChanged { focusIn[0] = it.hasFocus }) {
        DsAnnouncer(joining.joinToString(" ") { words.roomJoining(name = it.name) })
        val addPart = @Composable { it: AddRooms -> moveAdd { AddPart(it, limit, starts, actions, addFocus, addFold, addReady) } }
        // A room joining or leaving changes the group's shape, often after the live card has
        // arrived (a second room's answer lands late): its height glides to the new one. A room
        // that has joined changes none, as it was counted while it joined.
        val glide = rememberHeightGlide(count, GROUP_SHAPE)
        Parts(playing, joining, lowDelay, levels, several, count, expanded, add, actions, rows, addPart, foldFocus, Modifier.glides(glide))
    }
}

/** The name debug and benchmark builds time the live cast's group changing shape under (MotionTrace). */
internal const val GROUP_SHAPE = "group-shape"

/**
 * The shape of the live cast's group (M-groupvol): [count] rooms, playing or joining; [several]
 * from two, the master line and the "{{count}} rooms" fold, whose rows keep the Remove slot so
 * every Slider starts and ends at one place; [removable] while two or more play, as the last
 * room playing has no Remove (Stop ends the cast) and a joining room has none.
 *
 * A joining room counts, so adding a room to a one-room cast changes the group's shape once, as
 * the room starts joining, and its row never shows in the one-room shape beside the playing
 * room's, which would narrow that room's line by the slot, and change shape again on joining.
 */
internal data class GroupShape(val count: Int, val removable: Boolean) {
    /** Two or more rooms: the master line and the rooms fold. */
    val several: Boolean get() = count > 1
}

/** The [GroupShape] of a cast with [playing] rooms playing and [joining] joining. */
internal fun groupShape(playing: Int, joining: Int): GroupShape = GroupShape(playing + joining, removable = playing > 1)

/** GroupVolume's parts: the rows alone, or the master line, a Divider and the fold of rows. */
@Composable
private fun Parts(
    playing: List<ChosenRoom>,
    joining: List<ChosenRoom>,
    lowDelay: Boolean,
    levels: CastLevels,
    several: Boolean,
    count: Int,
    expanded: Boolean,
    add: AddRooms?,
    actions: GroupActions,
    rows: @Composable () -> Unit,
    addPart: @Composable (AddRooms) -> Unit,
    foldFocus: FocusRequester,
    modifier: Modifier,
) {
    val words = words()
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(DsSpace.s2)) {
        if (!several) {
            rows()
            add?.let { addPart(it) }
            return@Column
        }
        val cast = levels.cast
        VolumeLine(
            name = playing.joinToString(" + ") { it.name },
            volume = cast.volume,
            muted = cast.muted,
            fixed = cast.fixed,
            onVolume = { actions.volume(null, it) },
            onMute = { actions.mute(null, it) },
        )
        DsDivider()
        // Open, the summary has faded and TalkBack does not hear it (DsDisclosure): it holds the
        // levels it had when it opened, so a drag, which moves them, does not lay it out again.
        val atOpening = remember(expanded) { levels }
        DsDisclosure(
            withLowDelay(words.roomsCount(count = count), lowDelay, words),
            summaryOf(playing, joining, if (expanded) atOpening else levels, words),
            expanded,
            actions::fold,
            Modifier.focusRequester(foldFocus),
            inline = boltInText(),
            trace = ROOMS_FOLD,
        ) {
            rows()
            if (add != null) {
                DsDivider()
                addPart(add)
            }
        }
    }
}

/**
 * What [names] the cast's rooms, and after it, on a cast with [lowDelay], the bolt of Cast's own
 * button ([boltInText]). TalkBack hears its words: "Kitchen, Low delay", "2 rooms, Low delay".
 */
private fun withLowDelay(names: String, lowDelay: Boolean, words: Words): AnnotatedString = buildAnnotatedString {
    append(names)
    if (lowDelay) appendInlineContent(BOLT, ", ${words.lowDelay}")
}

private const val BOLT = "bolt"

/**
 * How [withLowDelay]'s bolt is drawn: solid, as on Cast's button while it is on, in the names' ink.
 * It is one map for as long as the ink and the density hold: BasicText and [DsDisclosure] tell
 * maps apart by instance, so a new one would compose the fold again at every step of a drag.
 */
@Composable
private fun boltInText(): Map<String, InlineTextContent> {
    val ink = LocalDsColors.current.onSurface
    val density = LocalDensity.current
    return remember(ink, density) {
        val box = with(density) { Placeholder((DsSpace.s1 + DsSize.iconSm).toSp(), DsSize.iconSm.toSp(), PlaceholderVerticalAlign.TextCenter) }
        mapOf(BOLT to InlineTextContent(box) { Glyph(DsGlyphs.zap, ink, DsSize.iconSm, Modifier.padding(start = DsSpace.s1), filled = true) })
    }
}

/**
 * The level a joining [room] shows (the extension's `joinLevel`): the level it was asked to start
 * at ([joinLevels]), else its level now no louder than [limit], else the limit; null
 * when neither is known.
 */
internal fun joinLevelOf(room: ChosenRoom, joinLevels: Map<String, Int>, limit: Int?, rooms: List<Room>): Int? =
    plannedStartLevel(rooms.firstOrNull { it.id == room.id }?.volume, limit, joinLevels[room.id]) ?: limit

/**
 * The fold's summary (packages/ui GroupVolume `volumeSummary`): each playing room's level
 * ("Kitchen 30", "Study muted", "…" while not known), then each joining room ("Patio is
 * joining…"), joined with " · ".
 */
@Composable
private fun summaryOf(playing: List<ChosenRoom>, joining: List<ChosenRoom>, levels: CastLevels, words: Words): String {
    val shown = playing.map { room ->
        val level = levels.of(room.ip)
        "${room.name} ${if (level?.muted == true) words.volumeSummaryMuted else level?.volume?.shown() ?: "…"}"
    }
    return (shown + joining.map { words.roomJoining(name = it.name) }).joinToString(" · ")
}

/**
 * RoomRow `cast` (M-roomrow): the room's name and its status ([CastRowHead]) over its volume line,
 * with the Remove slot when [aligned] with other rows, holding Remove when [remove] is the room
 * to take out. [joining], the line is inert at [level]. A cast's only room has the bolt of its [lowDelay].
 */
@Composable
private fun CastRow(
    name: String,
    level: CastLevel,
    aligned: Boolean,
    joining: Boolean,
    lowDelay: Boolean,
    actions: GroupActions,
    remove: ChosenRoom?,
) {
    val words = words()
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(DsSpace.s1)) {
        CastRowHead(withLowDelay(name, lowDelay, words), joining)
        VolumeLine(
            name = name,
            volume = level.volume,
            muted = level.muted,
            fixed = level.fixed,
            onVolume = { actions.volume(level.ip, it) },
            onMute = { actions.mute(level.ip, it) },
            disabled = joining || level.ip.isEmpty(),
            slot = aligned,
            trailing = remove?.let { room ->
                {
                    DsIconButton(DsGlyphs.stop, words.removeSpeaker(name = room.name), { actions.remove(room) }, filled = true)
                }
            },
        )
    }
}

/**
 * What a cast's row says over its volume line: the room's [name], whole, on as many as three
 * lines, and "Joining…" with the small Clacks while it is [joining]. The status has its place on
 * the row whether it shows or not: beside the name where the two fit on one line, else on a line
 * of its own under it. So it never cuts the name, and a room that starts to play moves nothing.
 */
@Composable
private fun CastRowHead(name: AnnotatedString, joining: Boolean) {
    val c = LocalDsColors.current
    val words = words()
    val ink = if (joining) c.onSurfaceVariant else Color.Transparent
    Layout(
        {
            BasicText(
                name,
                style = body(DsType.text3, c.onSurface, strong = true),
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
                inlineContent = boltInText(),
            )
            Row(
                Modifier.clearAndSetSemantics {},
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(DsSpace.s2_5),
            ) {
                // One frame, unseen, while the room plays: a Clacks there would keep the clock running.
                if (joining) Clacks(small = true, ink) else ClacksFrame(small = true, ink, { 0 }, { false })
                BasicText(words.badgeJoining, style = body(DsType.text2, ink), maxLines = 1)
            }
        },
        // The row's name, read with its state: "Kitchen, Joining…" while it joins (aria-busy).
        Modifier
            .heightIn(min = DsSize.iconMd)
            .semantics(mergeDescendants = true) { if (joining) stateDescription = words.badgeJoining },
    ) { (named, state), constraints ->
        val loose = constraints.copy(minWidth = 0, minHeight = 0)
        val status = state.measure(loose)
        val at = named.maxIntrinsicWidth(Constraints.Infinity) + DsSpace.s2.roundToPx()
        val beside = at + status.width <= constraints.maxWidth
        val text = named.measure(loose)
        val top = if (beside) text[FirstBaseline] - status[FirstBaseline] else text.height
        layout(constraints.maxWidth, maxOf(text.height, top + status.height, constraints.minHeight)) {
            text.placeRelative(0, 0)
            status.placeRelative(if (beside) at else 0, top)
        }
    }
}

/**
 * "Add a room" (A-button quiet md, the plus glyph, `expanded` with its chevron, and `flush`, so
 * its glyph lines up with the room rows' text), which opens the add list: the rooms to add, as
 * the picker's checkbox rows under "Add to this cast". The bar at the end of the screen holds the
 * rest of the add mode (CastScreen's AddBar), as the extension's CastBar does.
 *
 * The list, its chevron and the bar open and shut as one movement on [fold]. The list is built
 * once the cast's change has settled ([ready]), or when first opened before that, and stays
 * built, hidden while shut ([folded]) and kept up to date, so opening it only lays it out and
 * draws it.
 */
@Composable
private fun AddPart(
    add: AddRooms,
    limit: Int?,
    starts: StartLevels,
    actions: GroupActions,
    focus: FocusRequester,
    fold: Fold,
    ready: Boolean,
) {
    val words = words()
    var built by remember { mutableStateOf(false) }
    // After the frame that settles, so building it adds to no frame of the change.
    LaunchedEffect(ready, add.open) { if (ready || add.open) built = true }
    Column(Modifier.fillMaxWidth()) {
        DsButton(
            words.addRoom,
            { actions.openAdd(!add.open) },
            Modifier.focusRequester(focus),
            kind = ButtonKind.QUIET,
            glyph = DsGlyphs.plus,
            expanded = add.open,
            opened = fold::p,
            flush = true,
        )
        if (built || add.open || LocalInspectionMode.current) {
            // Shut, the list is out of sight: a room that comes or goes (one removed from the
            // cast, or added) changes it at once rather than gliding unseen.
            HoldArrivals({ fold.p() == 0f }) {
                RoomPicker(
                    add.rooms,
                    add.chosen,
                    limit,
                    starts,
                    actions::toggleAdd,
                    Modifier.folded(fold, add.open).padding(top = DsSpace.s1),
                    legend = words.addToCast,
                )
            }
        }
    }
}
