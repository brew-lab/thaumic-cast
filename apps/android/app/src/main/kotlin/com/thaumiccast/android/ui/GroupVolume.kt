package com.thaumiccast.android.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsPropertyReceiver
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.collapse
import androidx.compose.ui.semantics.expand
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import com.thaumiccast.android.Words
import com.thaumiccast.android.cast.CastLevel
import com.thaumiccast.android.cast.CastLevels
import com.thaumiccast.android.rooms.ChosenRoom
import com.thaumiccast.android.rooms.Room
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.Glyph
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.ui.theme.MorphShape
import com.thaumiccast.android.ui.theme.animateDsColor
import com.thaumiccast.android.ui.theme.animateShape
import com.thaumiccast.android.ui.theme.controlSurface
import com.thaumiccast.android.ui.theme.mixOklch
import com.thaumiccast.android.ui.theme.rememberControlState
import com.thaumiccast.android.words

/**
 * "Add a room" and its add list (M-groupvol): the rooms that are neither in the cast nor joining
 * it, chosen as the picker chooses, then added together.
 *
 * @property open the add list shows.
 * @property rooms the rooms that can be added.
 * @property chosen the ids of the rooms chosen to add, in the order chosen.
 * @property leaving the line saying which chosen rooms leave their Sonos groups, if any.
 */
data class AddRooms(
    val open: Boolean,
    val rooms: List<Room>,
    val chosen: List<String>,
    val leaving: String?,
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
 * CastTile shows it. One room playing: its row (RoomRow `cast`, its name over its volume line,
 * no Remove, as Stop ends the cast) and any joining rows, then "Add a room". Two or more: a
 * master volume line named by the rooms' names joined with " + " ([CastLevels.cast], the mean of
 * their levels, set as one Sonos group), a Divider, then the "{{count}} rooms" fold, whose
 * summary lists the levels, holding the rows, each with Remove, and "Add a room" last.
 *
 * A room that starts joining is said once, by a polite live region (the extension's Announcer).
 * When the add list shuts after "Add {{count}} rooms", focus goes back to "Add a room", or to
 * the fold when "Add a room" has gone, as the extension's GroupVolume gives it back.
 *
 * @param playing the rooms that play the cast, in order.
 * @param joining the rooms joining it, each shown "Joining…" at the level it joins at.
 * @param joinLevels the level each joining room was asked to start at, by player UUID.
 * @param limit the level a room starts no louder than, or null.
 * @param rooms the rooms core has found, for a joining room's level.
 * @param levels the cast's levels.
 * @param expanded the rooms fold is open.
 * @param add "Add a room" and its list; null when no room is left to add.
 */
@Composable
fun GroupVolume(
    playing: List<ChosenRoom>,
    joining: List<ChosenRoom>,
    joinLevels: Map<String, Int>,
    limit: Int?,
    rooms: List<Room>,
    levels: CastLevels,
    expanded: Boolean,
    add: AddRooms?,
    actions: GroupActions,
) {
    val words = words()
    val count = playing.size + joining.size
    val several = playing.size > 1
    val rows = @Composable {
        Column(verticalArrangement = Arrangement.spacedBy(DsSpace.s2_5)) {
            for (room in playing) {
                key(room.id) {
                    val level = levels.of(room.ip) ?: CastLevel()
                    CastRow(room.name, level, aligned = count > 1, joining = false, actions, remove = room.takeIf { several })
                }
            }
            for (room in joining) {
                key(room.id) {
                    val level = joinLevelOf(room, joinLevels, limit, rooms)
                    CastRow(room.name, CastLevel(volume = level), aligned = count > 1, joining = true, actions, remove = null)
                }
            }
        }
    }
    val addFocus = remember { FocusRequester() }
    val foldFocus = remember { FocusRequester() }
    var wasOpen by remember { mutableStateOf(false) }
    val open = add?.open == true
    LaunchedEffect(open) {
        // The add list shut: give focus back to what opened it, or to the fold if it has gone.
        if (wasOpen && !open) runCatching { (if (add != null) addFocus else foldFocus).requestFocus() }
        wasOpen = open
    }
    // Over the group, so it takes no room of its own.
    Box(Modifier.fillMaxWidth()) {
        Announcer(joining.joinToString(" ") { words.roomJoining(name = it.name) })
        Parts(playing, joining, levels, limit, several, count, expanded, add, actions, rows, addFocus, foldFocus)
    }
}

/** GroupVolume's parts: the rows alone, or the master line, a Divider and the fold of rows. */
@Composable
private fun Parts(
    playing: List<ChosenRoom>,
    joining: List<ChosenRoom>,
    levels: CastLevels,
    limit: Int?,
    several: Boolean,
    count: Int,
    expanded: Boolean,
    add: AddRooms?,
    actions: GroupActions,
    rows: @Composable () -> Unit,
    addFocus: FocusRequester,
    foldFocus: FocusRequester,
) {
    val words = words()
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(DsSpace.s2)) {
        if (!several) {
            rows()
            add?.let { AddPart(it, limit, actions, addFocus) }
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
        Divider()
        Fold(
            words.roomsCount(count = count),
            summaryOf(playing, joining, levels, words),
            expanded,
            actions::fold,
            Modifier.focusRequester(foldFocus),
        ) {
            rows()
            if (add != null) {
                Divider()
                AddPart(add, limit, actions, addFocus)
            }
        }
    }
}

/**
 * The level a joining [room] shows (the extension's `joinLevel`): the level it was asked to start
 * at ([joinLevels], after Undo), else its level now no louder than [limit], else the limit; null
 * when neither is known.
 */
internal fun joinLevelOf(room: ChosenRoom, joinLevels: Map<String, Int>, limit: Int?, rooms: List<Room>): Int? =
    joinLevels[room.id] ?: listOfNotNull(rooms.firstOrNull { it.id == room.id }?.volume, limit).minOrNull()

/**
 * Says [text] when it changes, without showing it: a polite live region the size of a hairline,
 * clipped, in no ink (the extension's Announcer, which is visually hidden). Empty says nothing.
 */
@Composable
internal fun Announcer(text: String) {
    BasicText(
        text,
        Modifier
            .size(DsShape.lineHair)
            .clipToBounds()
            .semantics { liveRegion = LiveRegionMode.Polite },
        style = TextStyle(color = Color.Transparent),
    )
}

/** Expand or collapse, as the state of a disclosure trigger that is [open]: TalkBack says which. */
internal fun SemanticsPropertyReceiver.disclosure(open: Boolean, onOpen: (Boolean) -> Unit) {
    if (open) {
        collapse { onOpen(false).let { true } }
    } else {
        expand { onOpen(true).let { true } }
    }
}

/**
 * The fold's summary (packages/ui GroupVolume `volumeSummary`): each playing room's level
 * ("Kitchen 30", "Study muted", "…" while not known), then each joining room ("Patio is
 * joining…"), joined with " · ".
 */
private fun summaryOf(playing: List<ChosenRoom>, joining: List<ChosenRoom>, levels: CastLevels, words: Words): String {
    val shown = playing.map { room ->
        val level = levels.of(room.ip)
        "${room.name} ${if (level?.muted == true) words.volumeSummaryMuted else level?.volume?.toString() ?: "…"}"
    }
    return (shown + joining.map { words.roomJoining(name = it.name) }).joinToString(" · ")
}

/**
 * RoomRow `cast` (M-roomrow): the room's name over its volume line, with the Remove slot when
 * [aligned] with other rows, holding Remove when [remove] is the room to take out. Joining, the
 * name carries the "Joining…" Badge and the line is inert at [level].
 */
@Composable
private fun CastRow(
    name: String,
    level: CastLevel,
    aligned: Boolean,
    joining: Boolean,
    actions: GroupActions,
    remove: ChosenRoom?,
) {
    val c = LocalDsColors.current
    val words = words()
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(DsSpace.s1)) {
        // The row's name, read with its state: "Kitchen, Joining…" while it joins (aria-busy).
        Row(
            Modifier
                .heightIn(min = DsSize.iconMd)
                .semantics(mergeDescendants = true) { if (joining) stateDescription = words.badgeJoining },
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(DsSpace.s2),
        ) {
            BasicText(
                name,
                Modifier.weight(1f, fill = false),
                style = body(DsType.text3, c.onSurface),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (joining) Box(Modifier.clearAndSetSemantics {}) { RowBadge(words.badgeJoining, warning = false) }
        }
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
 * "Add a room" (A-button quiet md, the plus glyph), which opens the add list: the rooms to add,
 * as the picker's checkbox rows under "Add to this cast", the line about Sonos groups they
 * leave, and "Add {{count}} rooms" (the extension's add bar), which is "Add a room" and disabled
 * until a room is chosen.
 */
@Composable
private fun AddPart(add: AddRooms, limit: Int?, actions: GroupActions, focus: FocusRequester) {
    val words = words()
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(DsSpace.s1)) {
        DsButton(
            words.addRoom,
            { actions.openAdd(!add.open) },
            Modifier
                .focusRequester(focus)
                .semantics { disclosure(add.open, actions::openAdd) },
            kind = ButtonKind.QUIET,
            glyph = DsGlyphs.plus,
        )
        if (add.open) {
            Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(DsSpace.s2)) {
                RoomPicker(add.rooms, add.chosen, limit, actions::toggleAdd, legend = words.addToCast)
                add.leaving?.let { Note(it, warning = false) }
                val n = add.chosen.size
                DsButton(
                    if (n > 0) words.addNRooms(count = n) else words.addRoom,
                    actions::addChosen,
                    Modifier.fillMaxWidth(),
                    enabled = n > 0,
                )
            }
        }
    }
}

/** A Divider (A-divider): `--line-hair` of `--divider`. */
@Composable
internal fun Divider() {
    Box(
        Modifier
            .fillMaxWidth()
            .height(DsShape.lineHair)
            .background(LocalDsColors.current.divider),
    )
}

/**
 * Disclosure md (M-disclosure): a quiet trigger, `--control-md` tall, holding a chevron that
 * turns, the [label] in 600 and the [summary], which truncates first; open, the [content] shows
 * `--space-3` below it, fading and growing over `--dur-change`.
 */
@Composable
private fun Fold(
    label: String,
    summary: String,
    open: Boolean,
    onOpen: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    content: @Composable () -> Unit,
) {
    val c = LocalDsColors.current
    val source = remember { MutableInteractionSource() }
    val state = rememberControlState(source)
    val t by animateShape(state)
    val fill by animateDsColor(mixOklch(c.onSurface, state.layer, Color.Transparent))
    val turn by animateFloatAsState(
        if (open) 180f else 0f,
        tween(DsMotion.DUR_CHANGE, easing = DsMotion.easeEffects),
        label = "chevron",
    )
    Column(Modifier.fillMaxWidth()) {
        Row(
            modifier
                .fillMaxWidth()
                .heightIn(min = DsSize.controlMd)
                .controlSurface(MorphShape(DsShape.radiusControl, DsShape.shapeBevel, t), fill, state.focused, c.surface, c.focus)
                .clickable(source, indication = null, role = Role.Button) { onOpen(!open) }
                .semantics { disclosure(open, onOpen) }
                .padding(horizontal = DsSpace.s3),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(DsSpace.s2),
        ) {
            Glyph(DsGlyphs.chevronDown, c.onSurfaceVariant, DsSize.iconSm, Modifier.rotate(turn))
            BasicText(
                label,
                style = body(DsType.text4Fixed, c.onSurface, strong = true),
                maxLines = 1,
            )
            BasicText(
                summary,
                Modifier.weight(1f),
                style = body(DsType.text2, c.onSurfaceVariant, tabular = true),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        AnimatedVisibility(
            open,
            enter = fadeIn(tween(DsMotion.DUR_CHANGE, easing = DsMotion.easeEffects)) +
                expandVertically(tween(DsMotion.DUR_CHANGE, easing = DsMotion.easeEffects)),
            exit = fadeOut(tween(DsMotion.DUR_CHANGE, easing = DsMotion.easeEffects)) +
                shrinkVertically(tween(DsMotion.DUR_CHANGE, easing = DsMotion.easeEffects)),
        ) {
            Column(
                Modifier
                    .fillMaxWidth()
                    .padding(top = DsSpace.s3),
                verticalArrangement = Arrangement.spacedBy(DsSpace.s3),
            ) { content() }
        }
    }
}
