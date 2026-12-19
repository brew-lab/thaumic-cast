package com.thaumiccast.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.layout.layout
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.thaumiccast.android.rooms.SavedSet
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.words

/** One item of a SetList: the EmptyState, or a saved set's row. */
private sealed interface SetListItem {
    data object Empty : SetListItem

    class Row(val set: SavedSet) : SetListItem
}

/**
 * The saved sets (DESIGN.md C-setlist), for Settings › Saved sets: a row per set, oldest first
 * (its name, which wraps and is never cut off, "{{count}} rooms", then Rename and Remove as quiet
 * sm Buttons, which go under the words when the row is too narrow for both), the rows divided by
 * the hairline; with none, an EmptyState saying where sets come from. Last cast and Everywhere
 * are not listed. Rename opens the name field in place ([NameForm]), the name selected, and the
 * row's height glides to the form's; Cancel and Save give focus back to Rename. One set is
 * renamed at a time. Remove takes effect at once, with no confirm: the page's Toast offers Undo,
 * and focus moves to the next row's Rename, else the one before's.
 * Rows that come and go, and the EmptyState, arrive and leave on Presence.
 *
 * @param sets the saved sets.
 * @param onRename renames a set; false when the name is empty, and the form says so.
 * @param onRemove removes a set at once.
 * @param onEdit called as a rename opens, which ends the Toast (the next action, M-toast).
 */
@Composable
fun SetList(sets: List<SavedSet>, onRename: (String, String) -> Boolean, onRemove: (SavedSet) -> Unit, onEdit: () -> Unit) {
    val words = words()
    var editing by rememberSaveable { mutableStateOf<String?>(null) }
    val items = if (sets.isEmpty()) listOf(SetListItem.Empty) else sets.map(SetListItem::Row)
    val first = sets.firstOrNull()?.id
    // Each row's Rename, by set, for focus after a Remove (WCAG 2.4.3, the web's focus keeper).
    val renameFocus = remember { mutableMapOf<String, FocusRequester>() }
    // Each row keeps `--space-3` above and below it, inside the dividers; the list's own ends
    // take that back, so the first and last rows sit on the Card's rhythm.
    PresentColumn(0.dp, Modifier.fillMaxWidth().trimBlock(DsSpace.s3)) {
        Presences(items, { if (it is SetListItem.Row) it.set.id else SetListItem.Empty }) { item ->
            when (item) {
                SetListItem.Empty ->
                    DsEmptyState(words.savedSetsEmptyBody, Modifier.padding(vertical = DsSpace.s3), title = words.setsEmptyTitle)
                is SetListItem.Row -> SetRow(
                    item.set,
                    renameFocus,
                    divided = item.set.id != first,
                    editing = editing == item.set.id,
                    onEdit = {
                        onEdit()
                        editing = item.set.id
                    },
                    onClose = { editing = null },
                    onRename = { onRename(item.set.id, it) },
                    onRemove = {
                        val at = sets.indexOf(item.set)
                        val neighbour = sets.getOrNull(at + 1) ?: sets.getOrNull(at - 1)
                        neighbour?.let { n -> runCatching { renameFocus[n.id]?.requestFocus() } }
                        onRemove(item.set)
                    },
                )
            }
        }
    }
}

/**
 * One saved set's row, under a hairline when [divided]: its words and its actions, or the
 * rename form while [editing], the row's height gliding between them.
 */
@Composable
private fun SetRow(
    set: SavedSet,
    renameFocuses: MutableMap<String, FocusRequester>,
    divided: Boolean,
    editing: Boolean,
    onEdit: () -> Unit,
    onClose: () -> Unit,
    onRename: (String) -> Boolean,
    onRemove: () -> Unit,
) {
    val c = LocalDsColors.current
    val words = words()
    val renameFocus = remember { FocusRequester() }
    DisposableEffect(set.id) {
        renameFocuses[set.id] = renameFocus
        onDispose { renameFocuses.remove(set.id, renameFocus) }
    }
    // A rename that shuts gives focus back to Rename (WCAG 2.4.3, P-forms).
    val wasEditing = remember { booleanArrayOf(editing) }
    LaunchedEffect(editing) {
        if (wasEditing[0] && !editing) runCatching { renameFocus.requestFocus() }
        wasEditing[0] = editing
    }
    val glide = rememberHeightGlide(editing)
    val rule = c.divider
    Box(
        Modifier
            .fillMaxWidth()
            .drawBehind { if (divided) drawRect(rule, size = Size(size.width, DsShape.lineHair.toPx())) }
            .padding(vertical = DsSpace.s3)
            .glides(glide),
    ) {
        if (editing) {
            NameForm(set.name, onRename, onClose)
            return@Box
        }
        FlowRow(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(DsSpace.s4),
            verticalArrangement = Arrangement.spacedBy(DsSpace.s2),
            itemVerticalAlignment = Alignment.CenterVertically,
        ) {
            // The words take the row; only a row narrower than 12rem of words and the actions
            // puts the actions under them, as on most phones, where Rename starts on the words'
            // edge (flush). Beside the words the pull only narrows the gap the words leave.
            Column(Modifier.widthIn(min = WORDS_MIN).weight(1f), verticalArrangement = Arrangement.spacedBy(DsSpace.s1)) {
                BasicText(set.name, style = body(DsType.text4Fixed, c.onSurface, strong = true))
                BasicText(words.roomsCount(set.rooms.size), style = body(DsType.text3, c.onSurfaceVariant))
            }
            Row(horizontalArrangement = Arrangement.spacedBy(gapTarget)) {
                val renameNamed = words.setRenameNamed(name = set.name)
                val removeNamed = words.setRemoveNamed(name = set.name)
                DsButton(
                    words.setRename,
                    onEdit,
                    Modifier.focusRequester(renameFocus).semantics { contentDescription = renameNamed },
                    kind = ButtonKind.QUIET,
                    small = true,
                    flush = true,
                )
                DsButton(words.setRemove, onRemove, Modifier.semantics { contentDescription = removeNamed }, kind = ButtonKind.QUIET, small = true)
            }
        }
    }
}

/** The least width of a set row's words beside its actions: 12rem (SetList.module.css `.text`). */
private val WORDS_MIN = 192.dp

/** Lays the content out [trim] shorter at each end of the block axis, drawn where it was. */
private fun Modifier.trimBlock(trim: Dp): Modifier = layout { measurable, constraints ->
    val t = trim.roundToPx()
    val placeable = measurable.measure(constraints.copy(minHeight = 0, maxHeight = Constraints.Infinity))
    layout(placeable.width, (placeable.height - 2 * t).coerceAtLeast(0)) { placeable.place(0, -t) }
}
