package com.thaumiccast.android.ui

import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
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
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import com.thaumiccast.android.rooms.Room
import com.thaumiccast.android.rooms.listOfNames
import com.thaumiccast.android.ui.theme.DsCh
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.ui.theme.MorphShape
import com.thaumiccast.android.ui.theme.animateDsColor
import com.thaumiccast.android.ui.theme.pressFeedback
import com.thaumiccast.android.ui.theme.arrival
import com.thaumiccast.android.ui.theme.controlSurface
import com.thaumiccast.android.ui.theme.mixOklch
import com.thaumiccast.android.ui.theme.rememberArrival
import com.thaumiccast.android.ui.theme.rememberControlState
import com.thaumiccast.android.words
import kotlin.math.min

/** What a RoomPicker shows in place of its rows: an EmptyState of [kind] saying [body]. */
class PickerWait(val kind: EmptyKind, val body: String)

/** Rows after the sixth arrive with it (`min(var(--row-idx) - 1, 5)`). */
private const val STAGGER_CAP = 5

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
 * The rows arrive as the web's do (M-roomrow, T-motion): each fades in and rises `--space-2`
 * over `--dur-effects`, staggered by `--dur-stagger` and capped at the sixth.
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
        if (empty != null) {
            DsEmptyState(empty.body, kind = empty.kind, stacked = stacked)
            return@Column
        }
        Column(verticalArrangement = Arrangement.spacedBy(DsSpace.s1)) {
            rooms.forEachIndexed { i, room ->
                key(room.id) {
                    val entrance = rememberArrival(min(i, STAGGER_CAP) * DsMotion.DUR_STAGGER)
                    PickRow(room, room.id in chosen, limit, enabled, Modifier.arrival(entrance)) { onToggle(room) }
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
private fun PickRow(room: Room, selected: Boolean, limit: Int?, enabled: Boolean, modifier: Modifier, onToggle: () -> Unit) {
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
        modifier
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
