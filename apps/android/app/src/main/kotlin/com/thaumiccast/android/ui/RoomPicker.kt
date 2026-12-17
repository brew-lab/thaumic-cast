package com.thaumiccast.android.ui

import android.icu.text.ListFormatter
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.scale
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalInspectionMode
import androidx.compose.ui.platform.LocalLocale
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.thaumiccast.android.rooms.Room
import com.thaumiccast.android.ui.theme.DsCh
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsTextStep
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.Geist
import com.thaumiccast.android.ui.theme.Glyph
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.ui.theme.MorphShape
import com.thaumiccast.android.ui.theme.animateDsColor
import com.thaumiccast.android.ui.theme.animateShape
import com.thaumiccast.android.ui.theme.controlSurface
import com.thaumiccast.android.ui.theme.mixOklch
import com.thaumiccast.android.ui.theme.rememberControlState
import com.thaumiccast.android.words
import kotlin.math.min

/** Rows after the sixth arrive with it (`min(var(--row-idx) - 1, 5)`). */
private const val STAGGER_CAP = 5

/**
 * RoomPicker (DESIGN.md C-picker), drawn natively: the [legend] ("Cast to", or "Add to this
 * cast" for the add list) and a RoomRow `pick` per room, each a checkbox, as the extension
 * chooses rooms. [chosen] holds the chosen rooms' ids, and no room starts louder than [limit].
 * [onToggle] is called with the room a row chooses or lets go. With no rooms yet, it says it is
 * looking.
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
    legend: String = words().targetSpeaker,
) {
    val c = LocalDsColors.current
    val words = words()
    // The fieldset's gap, --space-2, is the only space under the legend.
    Column(modifier, verticalArrangement = Arrangement.spacedBy(DsSpace.s2)) {
        BasicText(
            legend,
            Modifier
                .padding(horizontal = DsSpace.s3)
                .semantics { heading() },
            style = body(DsType.text2, c.onSurfaceVariant, strong = true),
        )
        if (rooms.isEmpty()) {
            BasicText(
                words.roomsLooking,
                Modifier.padding(horizontal = DsSpace.s3, vertical = DsSpace.s2),
                style = body(DsType.text3, c.onSurfaceVariant),
            )
            return@Column
        }
        val still = LocalInspectionMode.current
        Column(verticalArrangement = Arrangement.spacedBy(DsSpace.s1)) {
            rooms.forEachIndexed { i, room ->
                key(room.id) {
                    val entrance = remember { Animatable(if (still) 1f else 0f) }
                    LaunchedEffect(Unit) {
                        entrance.animateTo(
                            1f,
                            tween(
                                DsMotion.DUR_EFFECTS,
                                delayMillis = min(i, STAGGER_CAP) * DsMotion.DUR_STAGGER,
                                easing = DsMotion.easeEffects,
                            ),
                        )
                    }
                    PickRow(
                        room,
                        room.id in chosen,
                        limit,
                        Modifier.graphicsLayer {
                            alpha = entrance.value
                            translationY = (1 - entrance.value) * DsSpace.s2.toPx()
                        },
                    ) { onToggle(room) }
                }
            }
        }
    }
}

/**
 * RoomRow `pick` (M-roomrow): the box, then the room's lines (the name, and a sub line of
 * "Grouped with …", a Badge and "at 32 now") and the level it starts at ("30", "…", "Fixed").
 * The row is the target, a checkbox; it takes the layer, and the bevel on focus and press.
 */
@Composable
private fun PickRow(room: Room, selected: Boolean, limit: Int?, modifier: Modifier, onToggle: () -> Unit) {
    val c = LocalDsColors.current
    val words = words()
    val start = startWords(room, limit)
    val grouped = room.groupedWith.takeIf { it.isNotEmpty() }
        ?.let { words.roomGroupedWith(names = ListFormatter.getInstance().format(it)) }
    val badge = if (room.playing) words.speakerAvailabilityInUse else null
    val sub = start.sub
    val hasSub = grouped != null || badge != null || sub != null
    val spoken = listOfNotNull(room.name, grouped, badge, sub).joinToString(", ") + start.spoken

    val source = remember { MutableInteractionSource() }
    val state = rememberControlState(source)
    val t by animateShape(state)
    val fill by animateDsColor(mixOklch(c.onSurface, state.layer, Color.Transparent))
    val rowMin = if (hasSub) DsSize.controlMd + DsSpace.s3 else DsSize.controlMd
    Row(
        modifier
            .fillMaxWidth()
            .heightIn(min = rowMin)
            .controlSurface(MorphShape(DsShape.radiusControl, DsShape.shapeBevel, t), fill, state.focused, c.surface, c.focus)
            .toggleable(selected, source, indication = null, role = Role.Checkbox) { onToggle() }
            .clearAndSetSemantics {
                contentDescription = spoken
                role = Role.Checkbox
                toggleableState = ToggleableState(selected)
            }
            .padding(horizontal = DsSpace.s3, vertical = DsSpace.s1),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DsSpace.s3_5),
    ) {
        CheckBox(selected, state.hovered, t)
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
                        grouped?.let { BasicText(it, style = phrase) }
                        badge?.let { RowBadge(it, warning = true) }
                        // A phrase after another item reads apart from it: "· at 32 now".
                        sub?.let { BasicText(if (grouped != null || badge != null) "· $it" else it, style = phrase) }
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

/**
 * The Checkbox box (A-check): a `--line-bold` `--outline` ring at `--radius-pressed`, darker on
 * [hovered]; [checked], a flat `--primary` fill with the check in `--on-primary`, which fades in
 * and grows from .6. It follows its row into the small bevel on focus and press ([t]).
 */
@Composable
private fun CheckBox(checked: Boolean, hovered: Boolean, t: Float) {
    val c = LocalDsColors.current
    val ringTarget = when {
        checked -> c.primary
        hovered -> c.onSurfaceVariant
        else -> c.outline
    }
    val ring by animateDsColor(ringTarget)
    val fill by animateDsColor(if (checked) c.primary else c.primary.copy(alpha = 0f))
    val on by animateFloatAsState(
        if (checked) 1f else 0f,
        tween(DsMotion.DUR_CHANGE, easing = DsMotion.easeEffects),
        label = "check",
    )
    val shape = MorphShape(DsShape.radiusPressed, DsShape.shapeBevelSmall, t)
    Box(
        Modifier
            .size(DsSize.sizeBox)
            .background(fill, shape)
            .border(DsShape.lineBold, ring, shape),
        contentAlignment = Alignment.Center,
    ) {
        // An even size, so the check centres in the box: the box less --space-1, rounded down to 2.
        val mark = ((DsSize.sizeBox - DsSpace.s1).value.toInt() / 2 * 2).dp
        Glyph(DsGlyphs.check, c.onPrimary, mark, Modifier.alpha(on).scale(0.6f + 0.4f * on), weight = 1.25f)
    }
}

/**
 * Badge (A-badge): the word in Geist 600 caps at `--text-1`, `--size-badge` tall, fully round.
 * The [warning] tone puts the glyph and the word on the warning container (never colour alone);
 * the plain tone ("Joining…") has a `--line-hair` `--outline` edge and `--on-surface-variant`
 * ink, with no fill. The web's busy tone leads with an animated Clacks glyph, which is not drawn
 * here: the word carries it.
 */
@Composable
internal fun RowBadge(label: String, warning: Boolean) {
    val c = LocalDsColors.current
    val shape = RoundedCornerShape(50)
    Row(
        Modifier
            .height(DsSize.sizeBadge)
            .then(
                if (warning) {
                    Modifier.background(c.warningContainer, shape)
                } else {
                    Modifier.border(DsShape.lineHair, c.outline, shape)
                },
            )
            .padding(horizontal = DsShape.lineHair)
            .padding(start = if (warning) DsSpace.s2 else DsSpace.s3, end = DsSpace.s3),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DsSpace.s2),
    ) {
        if (warning) Glyph(DsGlyphs.warning, c.warningGlyph, DsSize.iconSm * 0.75f)
        BasicText(
            label.uppercase(LocalLocale.current.platformLocale),
            style = TextStyle(
                color = if (warning) c.onWarningContainer else c.onSurfaceVariant,
                fontFamily = Geist,
                fontWeight = FontWeight.SemiBold,
                fontSize = DsType.text1.size,
                lineHeight = DsType.text1.lineHeight,
                letterSpacing = DsType.text1.tracking,
            ),
        )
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

/** The body face (system, as `--font-body`) at a type step, 400 or 600. */
internal fun body(step: DsTextStep, color: Color, strong: Boolean = false, tabular: Boolean = false) = TextStyle(
    color = color,
    fontFamily = FontFamily.Default,
    fontWeight = if (strong) FontWeight(DsType.WEIGHT_STRONG) else FontWeight(DsType.WEIGHT_BODY),
    fontSize = step.size,
    lineHeight = step.lineHeight,
    fontFeatureSettings = if (tabular) "tnum" else null,
)

/** `n ch` in [style]: the width of n zeros (`--ch-volume` is 3ch). */
@Composable
internal fun chWidth(n: Int, style: TextStyle): Dp {
    val measurer = rememberTextMeasurer()
    val px = remember(style) { measurer.measure("0".repeat(n), style).size.width }
    return with(LocalDensity.current) { px.toDp() }
}
