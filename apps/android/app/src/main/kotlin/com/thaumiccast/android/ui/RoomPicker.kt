package com.thaumiccast.android.ui

import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.Placeable
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalLocale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import com.thaumiccast.android.cast.CastVolume
import com.thaumiccast.android.cast.StartLevels
import com.thaumiccast.android.cast.plannedStartLevel
import com.thaumiccast.android.rooms.Room
import com.thaumiccast.android.rooms.SetKind
import com.thaumiccast.android.rooms.SetView
import com.thaumiccast.android.rooms.listOfNames
import com.thaumiccast.android.ui.theme.DsCh
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.Glyph
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.ui.theme.controlSurface
import com.thaumiccast.android.ui.theme.mixOklch
import com.thaumiccast.android.ui.theme.pressFeedback
import com.thaumiccast.android.ui.theme.rememberControlState
import com.thaumiccast.android.words
import kotlin.math.roundToInt

/** What a RoomPicker shows in place of its rows: an EmptyState of [kind] saying [body]. */
class PickerWait(val kind: EmptyKind, val body: String)

/**
 * The sets a RoomPicker offers above its rooms (C-picker): the [views] ([setViews]), which
 * [onSet] chooses, and "Save these rooms as a set" while [canSave], whose form saves the chosen
 * rooms under a name with [onSave] (false when the name is empty).
 */
class PickerSets(
    val views: List<SetView>,
    val canSave: Boolean,
    val onSet: (SetView) -> Unit,
    val onSave: (String) -> Boolean,
)

/** One item of a RoomPicker's list: the EmptyState in place of the rows, a set's row, the Divider, a room's row, or the save offer or its form. */
internal sealed interface PickerItem {
    /** The EmptyState that [wait] names. */
    class Wait(val wait: PickerWait) : PickerItem

    /** The row of the set [view]. */
    class Set(val view: SetView) : PickerItem

    /** The Divider between the sets and the rooms. */
    data object Divider : PickerItem

    /** The row of [room]. */
    class Row(val room: Room) : PickerItem

    /** "Save these rooms as a set", shut. */
    data object SaveOffer : PickerItem

    /** Its form, open. */
    data object SaveForm : PickerItem
}

/**
 * The key a picker's item arrives and leaves by: one for the EmptyState, whatever it says, the
 * set's id for a set, the room's id for a row, and one each for the Divider and the save offer
 * and its form.
 */
internal fun pickerKey(item: PickerItem): Any = when (item) {
    is PickerItem.Wait -> PickerItem.Wait::class
    is PickerItem.Set -> "set" to item.view.id
    is PickerItem.Row -> item.room.id
    else -> item
}

/**
 * The picker's items: the EmptyState [empty] names in place of everything, or the [sets]' rows
 * and the Divider, the [rooms]' rows, then the save offer, or its form while [saving].
 */
internal fun pickerItems(rooms: List<Room>, empty: PickerWait?, sets: PickerSets?, saving: Boolean): List<PickerItem> {
    if (empty != null) return listOf(PickerItem.Wait(empty))
    val views = sets?.views.orEmpty()
    return buildList {
        views.forEach { add(PickerItem.Set(it)) }
        if (views.isNotEmpty()) add(PickerItem.Divider)
        rooms.forEach { add(PickerItem.Row(it)) }
        if (sets?.canSave == true) add(if (saving) PickerItem.SaveForm else PickerItem.SaveOffer)
    }
}

/**
 * RoomPicker (DESIGN.md C-picker), drawn natively: the [legend] ("Add to this cast" for the add
 * list, or none where the page's title already says "Cast to") and a RoomRow `pick` per room,
 * each a checkbox, as the extension chooses rooms. [chosen] holds the chosen rooms' ids, and no
 * room starts louder than [limit], but for a level set by hand in its slider, which [starts]
 * keeps. [onToggle] is called with the room a row chooses or lets go; while not [enabled] (a cast
 * starting with these rooms) the rows look as they are but take no touch, and TalkBack hears them
 * as disabled.
 * In place of the rows it shows the EmptyState [wait] names (searching, empty or offline, as the
 * web's RoomPicker `state` does), or with no rooms yet the searching one; [stacked] stacks and
 * centres it, in a Card that fills the page ([DsEmptyState]).
 *
 * With [sets], the sets come first, as quiet start-aligned Buttons that stay down while the
 * choice is the set ([DsSetButton]: Last cast, the saved sets, Everywhere from 3 rooms), then a
 * Divider, then the rooms; and while two or more rooms are chosen that equal no set, "Save these
 * rooms as a set", which opens an inline form in its place: the name, then Cancel and Save. An
 * empty name is an error, said under the field (P-forms). [saveOpen] opens the form at first
 * (previews).
 *
 * Rows found later arrive, and a room that goes leaves, each opening or closing its own room
 * so the rows around it glide (T-motion, D4): a batch arrives together, with no stagger. Sets,
 * the Divider and the save offer and its form arrive and leave the same way. The
 * EmptyState gives way to the rows, and back, the same way, in step with the Card's fill
 * ([PageFill]). Those already shown never arrive again.
 */
@Composable
fun RoomPicker(
    rooms: List<Room>,
    chosen: Collection<String>,
    limit: Int?,
    starts: StartLevels,
    onToggle: (Room) -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    legend: String? = null,
    wait: PickerWait? = null,
    stacked: Boolean = false,
    sets: PickerSets? = null,
    saveOpen: Boolean = false,
) {
    val c = LocalDsColors.current
    val words = words()
    // The fieldset's gap, --space-2, is the only space under the legend.
    Column(modifier, verticalArrangement = Arrangement.spacedBy(DsSpace.s2)) {
        legend?.let {
            // On the cast rows' text edge, as GroupVolume's add list legend sits (padding 0),
            // not C-picker's own inset one, which the page's title replaces here.
            BasicText(
                it,
                Modifier.semantics { heading() },
                style = body(DsType.text2, c.onSurfaceVariant, strong = true),
            )
        }
        val empty = wait ?: PickerWait(EmptyKind.SEARCHING, words.roomsLooking).takeIf { rooms.isEmpty() }
        var saving by rememberSaveable { mutableStateOf(saveOpen) }
        // The offer goes once the choice equals a set or is one room, and its form with it.
        val canSave = sets?.canSave == true
        LaunchedEffect(canSave) { if (!canSave) saving = false }
        val places = rememberNowPlaces()
        // Rows --space-1 apart; the Divider and the save offer keep the fieldset's --space-2.
        PresentColumn(DsSpace.s1) {
            Presences(pickerItems(rooms, empty, sets, saving), ::pickerKey, ROOM_ROWS) { item ->
                when (item) {
                    is PickerItem.Wait -> DsEmptyState(item.wait.body, Modifier.testTag(ROOMS_WAIT_TAG), kind = item.wait.kind, stacked = stacked)
                    is PickerItem.Set -> SetRow(item.view, enabled) { sets?.onSet?.invoke(item.view) }
                    PickerItem.Divider -> Box(Modifier.padding(vertical = DsSpace.s1)) { DsDivider() }
                    is PickerItem.Row -> PickRow(item.room, item.room.id in chosen, limit, enabled, starts, places, onToggle)
                    PickerItem.SaveOffer -> Box(Modifier.padding(start = DsSpace.s3, top = DsSpace.s1)) {
                        DsButton(words.saveSet, { saving = true }, kind = ButtonKind.QUIET, enabled = enabled, flush = true)
                    }
                    PickerItem.SaveForm -> NameForm(
                        "",
                        onSave = { name -> sets?.onSave?.invoke(name) == true },
                        onClose = { saving = false },
                        Modifier.padding(horizontal = DsSpace.s3).padding(top = DsSpace.s1),
                    )
                }
            }
        }
    }
}

/**
 * RoomRow `pick` (M-roomrow): the box, then the room's name, whole, on as many as three lines,
 * over one line of what the room is doing now ([RoomNow]). What changes by itself (a level, a
 * use) has its place on the row whether it is there or not, so only the name, the width and the
 * text size decide a row's height, and no row moves another (F-shift).
 *
 * The row is the target, a checkbox, at least `--control-md` tall (44, `--hit-min`), so rows
 * `--space-1` apart (C-picker) never share one (T-target); it takes the layer, and the bevel on
 * focus and press. Two lines nearly fill that height, so `--space-3` over and under them keeps
 * each room apart from the next.
 *
 * A chosen room whose output is not fixed has a control of its own at the end: the arrow, which
 * opens the [StartSlider] under the name. Its place is kept on every row, so choosing a room
 * moves nothing, and while it is there the checkbox ends before it, so a touch beside the arrow
 * never lets the room go.
 *
 * TalkBack hears the row as one checkbox: the name, the level now, where the cast starts it if
 * that is another level, "In use", and the Sonos group it is in, which is not drawn.
 */
@Composable
private fun PickRow(
    room: Room,
    selected: Boolean,
    limit: Int?,
    enabled: Boolean,
    starts: StartLevels,
    places: NowPlaces,
    onToggle: (Room) -> Unit,
) {
    val c = LocalDsColors.current
    val words = words()
    val locale = LocalLocale.current.platformLocale
    // Of all the levels set and sliders open, this row is composed again only for its own.
    val set by remember(starts, room.id) { derivedStateOf { starts[room.id] } }
    val wanted by remember(starts, room.id) { derivedStateOf { starts.isOpen(room.id) } }
    val planned = plannedStartLevel(room.volume, limit, set)
    val settable = selected && !room.fixed
    // Said only when the cast starts the room at another level than it has.
    val start = planned.takeIf { settable && it != room.volume }
    val open = settable && wanted
    val fold = rememberFold(open, START_FOLD, LocalArrivalsHeld.current)

    val level = when {
        room.fixed -> words.volumeFixedHint
        room.volume != null -> words.roomLevelNow(level = room.volume)
        selected && planned == null && limit != null -> words.startLevelUnknown(limit = limit)
        else -> words.volumeNotKnown
    }
    val spoken = listOfNotNull(
        room.name,
        level,
        start?.let { words.startLevelStartsAt(start = it) },
        words.speakerAvailabilityInUse.takeIf { room.playing },
        room.groupedWith.takeIf { it.isNotEmpty() }?.let { words.roomGroupedWith(names = listOfNames(it, locale)) },
    ).joinToString(", ")

    val source = remember { MutableInteractionSource() }
    val state = rememberControlState(source)
    Column {
        // The checkbox's surface is the whole row's: it runs under the arrow.
        Box(Modifier.controlSurface(state, DsShape.radiusControl, DsShape.shapeBevel, { mixOklch(c.onSurface, state.layer, Color.Transparent) }, c.surface, c.focus)) {
            val arrow = DsSize.controlMd
            Row(
                Modifier
                    .padding(end = if (settable) arrow else 0.dp)
                    .testTag(ROOM_TAG)
                    .fillMaxWidth()
                    .heightIn(min = DsSize.controlMd)
                    .pressFeedback(state, enabled)
                    .toggleable(selected, source, indication = null, enabled = enabled, role = Role.Checkbox) { onToggle(room) }
                    .clearAndSetSemantics {
                        contentDescription = spoken
                        role = Role.Checkbox
                        toggleableState = ToggleableState(selected)
                        if (!enabled) disabled()
                    }
                    .padding(start = DsSpace.s3, end = if (settable) 0.dp else arrow, top = DsSpace.s3, bottom = DsSpace.s3),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(DsSpace.s3_5),
            ) {
                DsCheckbox(selected, state.hovered, state::morph)
                Column(Modifier.weight(1f)) {
                    BasicText(room.name, style = body(DsType.text3, c.onSurface, strong = true), maxLines = 3, overflow = TextOverflow.Ellipsis)
                    RoomNow(room, start, places)
                }
            }
            if (settable) {
                Box(Modifier.align(Alignment.CenterEnd).size(arrow).seenOnly(enabled) { 1f }, contentAlignment = Alignment.Center) {
                    DsIconButton(
                        DsGlyphs.chevronDown,
                        words.startLevelSpeaker(name = room.name),
                        { starts.toggle(room.id) },
                        expanded = open,
                        opened = fold::p,
                    )
                }
            }
        }
        // Built as it opens, and gone once it has shut: a list holds no slider nobody asked for.
        val showing by remember(fold) { derivedStateOf { fold.p() > 0f } }
        if (open || showing) {
            StartSlider(room, set, limit, planned, { starts[room.id] = it }, Modifier.folded(fold, open).seenOnly(enabled) { 1f })
        }
    }
}

/**
 * The slider that sets the level a cast starts [room] at (M-startlevel, P-start), lined up with
 * its name: from where the cast would start it ([planned]; the [limit] while that is not known;
 * neither, "…"), with its value beside it and a tick at the level now. It says no more: the row
 * over it says both levels. Nothing is sent to the speaker before the cast.
 */
@Composable
private fun StartSlider(room: Room, set: Int?, limit: Int?, planned: Int?, onSet: (Int) -> Unit, modifier: Modifier) {
    val words = words()
    val locale = LocalLocale.current.platformLocale
    val now = room.volume?.takeIf { it != planned }?.shown(locale)
    DsSlider(
        words.startLevelSpeaker(name = room.name),
        planned ?: limit,
        onSet,
        modifier.padding(start = DsSpace.s3 + DsSize.sizeBox + DsSpace.s3_5, end = DsSpace.s3, bottom = DsSpace.s2),
        valueText = { value ->
            // "30, capped from 72", or "24, now 41" once set by hand. At the limit for want of a
            // level, "not known yet; starts no louder than 30", as the row says.
            val why = now?.let { if (set == null) words.startLevelCappedFrom(now = it) else words.startLevelNowShort(now = it) }
            if (planned == null) words.startLevelUnknown(limit = value) else listOfNotNull(value.shown(locale), why).joinToString(", ")
        },
        unknownText = words.volumeNotKnown,
        readout = DsCh.CH_VOLUME,
        mark = room.volume,
    )
}

/**
 * Where the parts of a row's line go, in pixels: how wide the [level] and "In use" ([use]) are at
 * their widest, how tall a [line] of their words is, and where its [baseline] runs. A list
 * measures them once ([rememberNowPlaces]) and every row keeps its places by them, not by what it
 * happens to say: the arrow comes from a font of other metrics, so a line that holds it is a
 * pixel or two taller and its words sit lower, and choosing a room would move the rows under it.
 */
private data class NowPlaces(val level: Int, val use: Int, val line: Int, val baseline: Int)

/** Measures the [NowPlaces] in this language and text size. */
@Composable
private fun rememberNowPlaces(): NowPlaces {
    val measurer = rememberTextMeasurer()
    val style = body(DsType.text2, Color.Unspecified, tabular = true)
    val widest = CastVolume.MAX.shown().let { levelText(it, it, Color.Unspecified, LocalLayoutDirection.current) }
    val inUse = words().speakerAvailabilityInUse
    return remember(measurer, widest, inUse) {
        val use = measurer.measure(inUse, style)
        NowPlaces(measurer.measure(widest, style).size.width, use.size.width, use.size.height, use.firstBaseline.roundToInt())
    }
}

/** A room's level as its row shows it: [now], then where a cast starts it, [start], if that is another level ("41 → 30"). */
private fun levelText(now: String, start: String?, ink: Color, direction: LayoutDirection): AnnotatedString = buildAnnotatedString {
    append(now)
    if (start == null) return@buildAnnotatedString
    // The arrow is no mirrored character, so it is turned here to point the way the line reads.
    append(if (direction == LayoutDirection.Rtl) " ← " else " → ")
    withStyle(SpanStyle(color = ink, fontWeight = FontWeight(DsType.WEIGHT_STRONG))) { append(start) }
}

/**
 * What a [room] is doing now, in one line that is always there: its level ("…" while not known,
 * "Fixed" for a fixed output), with where the cast starts it, [start], if that is another level;
 * then, in a column of its own, "In use" while something else plays there.
 *
 * The column starts after the widest level there can be ([places]), so nothing in the line
 * slides as the level changes. Where the two do not fit side by side (a large text size on a
 * narrow phone) the column is a second line, whose room is kept on every row alike. A fixed
 * output is as lasting as the room's name, so only its own row makes room for a longer "Fixed".
 */
@Composable
private fun RoomNow(room: Room, start: Int?, places: NowPlaces) {
    val c = LocalDsColors.current
    val words = words()
    val style = body(DsType.text2, c.onSurfaceVariant, tabular = true)
    val level = if (room.fixed) {
        AnnotatedString(words.volumeFixed)
    } else {
        levelText(room.volume?.shown() ?: "…", start?.shown(), c.onSurface, LocalLayoutDirection.current)
    }
    Layout({
        // As large as the words beside it, at any text size.
        Glyph(DsGlyphs.volume, c.onSurfaceVariant, with(LocalDensity.current) { DsType.text2.size.toDp() })
        BasicText(level, style = style, maxLines = 1)
        if (room.playing) {
            BasicText(words.speakerAvailabilityInUse, style = style.copy(color = toneColors(Tone.WARNING, c).ink), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }) { measurables, constraints ->
        val loose = constraints.copy(minWidth = 0, minHeight = 0)
        val parts = measurables.map { it.measure(loose) }
        val (glyph, text) = parts
        val line = places.line
        val at = glyph.width + DsSpace.s2.roundToPx()
        val column = at + maxOf(places.level, text.width) + DsSpace.s3.roundToPx()
        val beside = column + places.use <= constraints.maxWidth
        layout(constraints.maxWidth, if (beside) line else 2 * line) {
            val top = { part: Placeable -> places.baseline - part[FirstBaseline] }
            glyph.placeRelative(0, (line - glyph.height) / 2)
            text.placeRelative(at, top(text))
            parts.getOrNull(2)?.let { it.placeRelative(if (beside) column else 0, top(it) + if (beside) 0 else line) }
        }
    }
}

/** A room's row's test tag: the Baseline Profile journey waits for the rooms by it. */
internal const val ROOM_TAG = "room"

/** The test tag of the EmptyState in the rows' place ("Looking for rooms…"), which the journey waits on too. */
internal const val ROOMS_WAIT_TAG = "rooms-wait"

/** The glyph of a set's row: `history` for Last cast, `bookmark` for a saved set, `home` for Everywhere. */
private fun glyphOf(kind: SetKind): List<String> = when (kind) {
    SetKind.LAST -> DsGlyphs.history
    SetKind.SAVED -> DsGlyphs.bookmark
    SetKind.EVERYWHERE -> DsGlyphs.home
}

/**
 * A set's row: its name ("Last cast", "Everywhere" or the saved name), its room count, and, when
 * a room of it is not here, which, and which rooms play: "Garden is not answering, so only
 * Study plays."
 */
@Composable
private fun SetRow(view: SetView, enabled: Boolean, onClick: () -> Unit) {
    val words = words()
    val locale = LocalLocale.current.platformLocale
    val name = when (view.kind) {
        SetKind.LAST -> words.lastCast
        SetKind.EVERYWHERE -> words.everywhere
        SetKind.SAVED -> view.name.orEmpty()
    }
    val partial = view.missing.takeIf { it.isNotEmpty() }?.let { missing ->
        words.setPartial(
            count = view.present.size,
            missing = words.setPartialMissing(count = missing.size, names = listOfNames(missing.map { it.name }, locale)),
            rest = listOfNames(view.present.map { it.name }, locale),
        )
    }
    // Every set's label is its room count (owner), a saved set's too.
    DsSetButton(name, glyphOf(view.kind), words.roomsCount(view.present.size), view.pressed, onClick, description = partial, enabled = enabled)
}
