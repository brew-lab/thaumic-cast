package com.thaumiccast.android.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsPropertyReceiver
import androidx.compose.ui.semantics.collapse
import androidx.compose.ui.semantics.expand
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.Glyph
import com.thaumiccast.android.ui.theme.LocalDsColors
import androidx.compose.ui.layout.layout
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import com.thaumiccast.android.ui.theme.MorphShape
import com.thaumiccast.android.ui.theme.animateDsColor
import com.thaumiccast.android.ui.theme.animateShape
import com.thaumiccast.android.ui.theme.controlSurface
import com.thaumiccast.android.ui.theme.mixOklch
import com.thaumiccast.android.ui.theme.rememberControlState

/** Expand or collapse, as the state of a disclosure trigger that is [open]: TalkBack says which. */
internal fun SemanticsPropertyReceiver.disclosure(open: Boolean, onOpen: (Boolean) -> Unit) {
    if (open) {
        collapse { onOpen(false).let { true } }
    } else {
        expand { onOpen(true).let { true } }
    }
}

/**
 * Disclosure md (M-disclosure): a quiet trigger, `--control-md` tall, holding a chevron that
 * turns, the [label] in 600 and the [summary], which truncates first, at the desktop density
 * (the chevron at `--icon-md`, the summary at `--text-3`); open, the [content] shows
 * `--space-3` below it, fading and growing over `--dur-change`.
 */
@Composable
fun DsDisclosure(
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
                .bleedInline(DsSpace.s3)
                .fillMaxWidth()
                .heightIn(min = DsSize.controlMd)
                .controlSurface(MorphShape(DsShape.radiusControl, DsShape.shapeBevel, t), fill, state.focused, c.surface, c.focus)
                .clickable(source, indication = null, role = Role.Button) { onOpen(!open) }
                .semantics { disclosure(open, onOpen) }
                .padding(horizontal = DsSpace.s3),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(DsSpace.s2),
        ) {
            Glyph(DsGlyphs.chevronDown, c.onSurfaceVariant, DsSize.iconMd, Modifier.rotate(turn))
            // The label and the smaller summary share a baseline. Centring each box apart puts
            // them on one line only in fonts whose metrics happen to agree: on a Pixel's system
            // font the summary rode above the label's line.
            Row(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(DsSpace.s2)) {
                BasicText(
                    label,
                    Modifier.alignByBaseline(),
                    style = body(DsType.text4Fixed, c.onSurface, strong = true),
                    maxLines = 1,
                )
                BasicText(
                    summary,
                    Modifier.weight(1f).alignByBaseline(),
                    style = body(DsType.text3, c.onSurfaceVariant, tabular = true),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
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

/**
 * `margin-inline: calc(-1 * [by])`: measured [by] wider on each side and placed [by] before its
 * slot, so the trigger's padding bleeds out and its chevron starts on the text edge above it.
 */
private fun Modifier.bleedInline(by: Dp): Modifier = layout { measurable, constraints ->
    val px = by.roundToPx()
    val wider = if (constraints.hasBoundedWidth) constraints.maxWidth + 2 * px else Constraints.Infinity
    val placeable = measurable.measure(constraints.copy(minWidth = constraints.minWidth + 2 * px, maxWidth = wider))
    layout((placeable.width - 2 * px).coerceAtLeast(constraints.minWidth), placeable.height) { placeable.placeRelative(-px, 0) }
}
