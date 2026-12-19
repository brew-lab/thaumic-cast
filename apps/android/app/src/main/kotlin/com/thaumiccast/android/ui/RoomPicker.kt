package com.thaumiccast.android.ui

import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalInspectionMode
import androidx.compose.ui.platform.LocalLocale
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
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
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.ui.theme.MorphShape
import com.thaumiccast.android.ui.theme.animateDsColor
import com.thaumiccast.android.ui.theme.controlSurface
import com.thaumiccast.android.ui.theme.mixOklch
import com.thaumiccast.android.ui.theme.pressFeedback
import com.thaumiccast.android.ui.theme.rememberControlState
import com.thaumiccast.android.words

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
 * room starts louder than [limit]. [onToggle] is called with the room a row chooses or lets go;
 * while not [enabled] (a cast starting with these rooms) the rows look as they are but take no
 * touch, and TalkBack hears them as disabled.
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
        // Rows --space-1 apart; the Divider and the save offer keep the fieldset's --space-2.
        PresentColumn(DsSpace.s1) {
            Presences(pickerItems(rooms, empty, sets, saving), ::pickerKey, ROOM_ROWS) { item ->
                when (item) {
                    is PickerItem.Wait -> DsEmptyState(item.wait.body, kind = item.wait.kind, stacked = stacked)
                    is PickerItem.Set -> SetRow(item.view, enabled) { sets?.onSet?.invoke(item.view) }
                    PickerItem.Divider -> Box(Modifier.padding(vertical = DsSpace.s1)) { DsDivider() }
                    is PickerItem.Row -> PickRow(item.room, item.room.id in chosen, limit, enabled) { onToggle(item.room) }
                    PickerItem.SaveOffer -> Box(Modifier.padding(start = DsSpace.s3, top = DsSpace.s1)) {
                        DsButton(words.saveSet, { saving = true }, kind = ButtonKind.QUIET, enabled = enabled, flush = true)
                    }
                    PickerItem.SaveForm -> SaveForm(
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
 * RoomRow `pick` (M-roomrow): the box, then the room's lines (the name, and a sub line of
 * "Grouped with …", a Badge and "at 32 now") and the level it starts at ("30", "…", "Fixed").
 * The row is the target, a checkbox; it takes the layer, and the bevel on focus and press. It is
 * its own hit area, at least `--control-md` (44, `--hit-min`) tall, so rows `--space-1` apart
 * (C-picker) never share one (T-target).
 */
@Composable
private fun PickRow(room: Room, selected: Boolean, limit: Int?, enabled: Boolean, onToggle: () -> Unit) {
    val c = LocalDsColors.current
    val words = words()
    val start = startWords(room, limit)
    val grouped = room.groupedWith.takeIf { it.isNotEmpty() }
        ?.let { words.roomGroupedWith(names = listOfNames(it, LocalLocale.current.platformLocale)) }
    val badge = if (room.playing) words.speakerAvailabilityInUse else null
    val sub = start.sub
    val hasSub = grouped != null || badge != null || sub != null
    val spoken = listOfNotNull(room.name, grouped, badge, sub).joinToString(", ") + start.spoken

    val source = remember { MutableInteractionSource() }
    val state = rememberControlState(source)
    val rowMin = if (hasSub) DsSize.controlMd + DsSpace.s3 else DsSize.controlMd
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = rowMin)
            .controlSurface(state, DsShape.radiusControl, DsShape.shapeBevel, { mixOklch(c.onSurface, state.layer, Color.Transparent) }, c.surface, c.focus)
            .pressFeedback(state, enabled)
            .toggleable(selected, source, indication = null, enabled = enabled, role = Role.Checkbox) { onToggle() }
            .clearAndSetSemantics {
                contentDescription = spoken
                role = Role.Checkbox
                toggleableState = ToggleableState(selected)
                if (!enabled) disabled()
            }
            .padding(horizontal = DsSpace.s3, vertical = DsSpace.s1),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DsSpace.s3_5),
    ) {
        DsCheckbox(selected, state.hovered, state::morph)
        Row(
            Modifier.weight(1f),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(DsSpace.s2),
        ) {
            Column(Modifier.weight(1f)) {
                BasicText(
                    room.name,
                    style = body(DsType.text3, c.onSurface, strong = true),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (hasSub) {
                    FlowRow(
                        horizontalArrangement = Arrangement.spacedBy(DsSpace.s2),
                        verticalArrangement = Arrangement.spacedBy(DsSpace.s1),
                        itemVerticalAlignment = Alignment.CenterVertically,
                    ) {
                        val phrase = body(DsType.text2, c.onSurfaceVariant, tabular = true)
                        // The level reads apart from what comes before it ("In use · at 32 now").
                        // The dot ends that item rather than starting the level, so a level that
                        // wraps at 360 dp does not open its line with it.
                        val dotAfter = @Composable { content: @Composable RowScope.() -> Unit ->
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(DsSpace.s2),
                            ) {
                                content()
                                BasicText("·", style = phrase)
                            }
                        }
                        grouped?.let {
                            val text = @Composable { m: Modifier -> BasicText(it, m, style = phrase) }
                            if (sub != null && badge == null) dotAfter { text(Modifier.weight(1f, fill = false)) } else text(Modifier)
                        }
                        badge?.let {
                            if (sub != null) dotAfter { DsBadge(it, BadgeTone.WARNING) } else DsBadge(it, BadgeTone.WARNING)
                        }
                        sub?.let { BasicText(it, style = phrase) }
                    }
                }
            }
            val trail = body(DsType.text3, c.onSurface, tabular = true)
            BasicText(
                start.text,
                Modifier.widthIn(min = chWidth(DsCh.CH_VOLUME, trail)),
                style = trail.copy(textAlign = TextAlign.End),
            )
        }
    }
}

/** What a room's start level shows and says (packages/ui StartLevel `startShown`/`startWords`). */
private class StartWords(val text: String, val spoken: String, val sub: String?)

@Composable
private fun startWords(room: Room, limit: Int?): StartWords {
    val now = room.volume
    val words = words()
    return when {
        room.fixed -> StartWords(words.volumeFixed, ", " + words.volumeFixedHint, null)
        now == null -> StartWords(
            "…",
            ", " + (limit?.let { words.startLevelUnknown(limit = it.toString()) } ?: words.volumeNotKnown),
            null,
        )
        limit != null && now > limit -> StartWords(
            limit.toString(),
            ", " + words.startLevelStartsAt(start = limit.toString()),
            words.roomLevelNow(level = now.toString()),
        )
        else -> StartWords(now.toString(), ", " + words.startLevelStartsAt(start = now.toString()), null)
    }
}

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

/**
 * "Save these rooms as a set", open: the name field, which takes focus as the form opens, the
 * error under it after a save with no name until the name is valid again (P-forms), then Cancel
 * and Save, `--gap-target` apart at the end. Save, or the keyboard's Done, saves the chosen rooms
 * under the name and shuts the form ([onSave], false when the name is empty); Cancel shuts it
 * ([onClose]).
 */
@Composable
private fun SaveForm(onSave: (String) -> Boolean, onClose: () -> Unit, modifier: Modifier) {
    val words = words()
    val name = rememberTextFieldState()
    var refused by rememberSaveable { mutableStateOf(false) }
    val focus = remember { FocusRequester() }
    // Not in a preview, which has no keyboard to open.
    val preview = LocalInspectionMode.current
    LaunchedEffect(Unit) { if (!preview) runCatching { focus.requestFocus() } }
    // The error clears as soon as the name is valid.
    LaunchedEffect(name) { snapshotFlow { name.text.isNotBlank() }.collect { if (it) refused = false } }
    val save = {
        if (onSave(name.text.toString())) onClose() else refused = true
    }
    val error = words.setNameRequired.takeIf { refused }
    Column(modifier, verticalArrangement = Arrangement.spacedBy(DsSpace.s3)) {
        DsTextField(
            words.nameSet,
            name,
            error,
            KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
            save,
            Modifier.focusRequester(focus),
        )
        Present(error) { Note(it, warning = true, inset = 0.dp) }
        Row(Modifier.align(Alignment.End), horizontalArrangement = Arrangement.spacedBy(gapTarget)) {
            DsButton(words.cancel, onClose, kind = ButtonKind.QUIET)
            DsButton(words.save, save, kind = ButtonKind.TONAL)
        }
    }
}
