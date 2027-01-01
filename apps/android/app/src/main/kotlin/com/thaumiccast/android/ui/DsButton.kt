package com.thaumiccast.android.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.layout
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.zIndex
import com.thaumiccast.android.ui.theme.ControlState
import com.thaumiccast.android.ui.theme.DsColors
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.Glyph
import com.thaumiccast.android.ui.theme.Joined
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.ui.theme.MorphShape
import com.thaumiccast.android.ui.theme.animateDsColor
import com.thaumiccast.android.ui.theme.controlSurface
import com.thaumiccast.android.ui.theme.mixOklch
import com.thaumiccast.android.ui.theme.pressFeedback
import com.thaumiccast.android.ui.theme.rememberControlState

/** A Button's kind (A-button): which tokens it paints with. */
enum class ButtonKind {
    /** `--primary` with `--on-primary`: the screen's one main action. */
    FILLED,

    /** `--secondary-container` with its ink: an action that is not the screen's main one. */
    TONAL,

    /** No fill, `--primary` ink and an `--outline` edge: a notice's action. */
    OUTLINE,

    /** No fill, `--primary` ink: a lesser action. */
    QUIET,
}

/** Where a Button's action is (A-button). Done is left out: no Button on the phone holds a result. */
enum class ButtonStatus {
    /** At rest: its own words and glyph. */
    IDLE,

    /** The action runs: the Clacks in the glyph slot, the colours kept, a press does nothing. */
    BUSY,

    /** The action failed: the danger container and the danger glyph, with words such as "Try again". */
    FAILED,
}

/**
 * What a Button paints with.
 *
 * @property fill the surface under the words, before the state layer.
 * @property ink the words, and the layer mixed into the fill.
 * @property lead the glyph in the start slot (`--btn-lead`).
 * @property edge the `--line-hair` edge: transparent for every kind but outline.
 */
data class ButtonPaint(val fill: Color, val ink: Color, val lead: Color, val edge: Color)

/**
 * The colours of a Button, as Button.module.css sets its `--btn-*` tokens. Disabled wins, then
 * failed, then the kind. [danger] holds for filled (the danger ink with `--on-danger`) and tonal
 * (the danger container, its glyph in the tone's glyph colour) only. Busy keeps the idle colours.
 * [onInk] re-points an outline or quiet Button's ink and edge to what it sits on, as a notice
 * re-points `--btn-fg` and `--btn-edge`.
 */
fun buttonPaint(
    kind: ButtonKind,
    danger: Boolean,
    status: ButtonStatus,
    enabled: Boolean,
    c: DsColors,
    onInk: Color? = null,
): ButtonPaint {
    val none = Color.Transparent
    if (!enabled) {
        val ink = mixOklch(c.onSurface, DsMotion.DISABLED_INK, none)
        val faint = mixOklch(c.onSurface, DsMotion.DISABLED_FILL, none)
        return when (kind) {
            ButtonKind.QUIET -> ButtonPaint(none, ink, ink, none)
            ButtonKind.OUTLINE -> ButtonPaint(none, ink, ink, faint)
            ButtonKind.FILLED, ButtonKind.TONAL -> ButtonPaint(faint, ink, ink, none)
        }
    }
    val tone = toneColors(Tone.DANGER, c)
    if (status == ButtonStatus.FAILED) return ButtonPaint(tone.container, tone.onContainer, tone.glyph, none)
    return when (kind) {
        ButtonKind.FILLED ->
            if (danger) ButtonPaint(tone.ink, c.onDanger, c.onDanger, none) else ButtonPaint(c.primary, c.onPrimary, c.onPrimary, none)
        ButtonKind.TONAL -> if (danger) {
            ButtonPaint(tone.container, tone.onContainer, tone.glyph, none)
        } else {
            ButtonPaint(c.secondaryContainer, c.onSecondaryContainer, c.onSecondaryContainer, none)
        }
        ButtonKind.OUTLINE -> (onInk ?: c.primary).let { ButtonPaint(none, it, it, onInk ?: c.outline) }
        ButtonKind.QUIET -> (onInk ?: c.primary).let { ButtonPaint(none, it, it, none) }
    }
}

/**
 * A-button with a text [label] and an optional leading [glyph]. At md, as at the desktop
 * density, it is `--control-md` tall, with `--space-4 + --space-3` inline padding, the
 * `--text-4-fixed` label at `--weight-strong` and the glyph at `--icon-md` `--space-2` before
 * it. At sm ([small]) it is `--control-sm` tall, with
 * `--space-4` inline padding, the `--text-3` label and the glyph at `--icon-sm` (F-size). The
 * state layer mixes the ink into the fill; focus and press take the bevel, as every control does
 * ([rememberControlState]). Disabled ([enabled] false), the fill is `--on-surface` at
 * `--disabled-fill` (none for quiet and outline), the ink `--on-surface` at `--disabled-ink`,
 * and nothing reacts. The colours are [buttonPaint]'s. A change of words, glyph or status takes
 * turns and eases the Button's width ([Turns], A-button "Changing state"); a full-width Button
 * keeps its width, and the line it sits on never moves.
 *
 * @param filledGlyph draws a [glyph] packages/ui fills, such as Stop's square.
 * @param danger tonal danger is Stop (with [DsGlyphs.stop]); filled danger is Stop all.
 * @param status busy shows the Clacks in the glyph slot and keeps the colours and the focus,
 *   but a press does nothing and TalkBack hears it disabled (`aria-busy`, `aria-disabled`);
 *   failed shows the danger glyph on the danger container. The words for each are the caller's.
 * @param expanded set for a disclosure trigger ("Add a room"): a trailing chevron, the end
 *   padding drawn in for it, and TalkBack's expand or collapse.
 * @param opened how far open the fold it triggers is, 0 to 1, read in the draw: its chevron
 *   turns with it ([Fold]). Without it, the chevron shows [expanded] as it is.
 * @param flush pulls a quiet Button back by its start padding, so its glyph (or first letter)
 *   lines up with the text column above it.
 * @param onInk re-points an outline or quiet Button's ink to what it sits on (a notice's).
 * @param ringGap what it sits on, which the gap of its focus ring shows.
 * @param joined the end at which it meets another control, if it does (Cast, before its bolt).
 * @param trace the name debug and benchmark builds time its change of words under, if not
 *   "button-words" (MotionTrace): two Buttons changing at once under one name cut each other.
 */
@Composable
fun DsButton(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    kind: ButtonKind = ButtonKind.FILLED,
    enabled: Boolean = true,
    glyph: List<String>? = null,
    filledGlyph: Boolean = false,
    small: Boolean = false,
    danger: Boolean = false,
    status: ButtonStatus = ButtonStatus.IDLE,
    expanded: Boolean? = null,
    opened: (() -> Float)? = null,
    flush: Boolean = false,
    onInk: Color? = null,
    ringGap: Color = LocalDsColors.current.surface,
    joined: Joined? = null,
    trace: String? = null,
) {
    val c = LocalDsColors.current
    val busy = status == ButtonStatus.BUSY
    val press = { if (!busy) onClick() }
    val source = remember { MutableInteractionSource() }
    val live = rememberControlState(source, ignorePress = busy)
    val state = if (enabled) live else ControlState.Rest
    val paint = buttonPaint(kind, danger, status, enabled, c, onInk)
    val base = animateDsColor(paint.fill)
    val ink by animateDsColor(paint.ink)
    val leadInk by animateDsColor(paint.lead)
    // Read in the layer only, so a change starting or ending recomposes nothing.
    val turning = remember { mutableStateOf(false) }
    val pad = if (small) DsSpace.s4 else DsSpace.s4 + DsSpace.s3
    // --btn-pad-icon: the padding on the side of a trailing chevron, drawn in towards it.
    val padIcon = if (small) DsSpace.s4 - DsSpace.s1 else pad - DsSpace.s2
    val iconSize = if (small) DsSize.iconSm else DsSize.iconMd
    Row(
        modifier
            .then(if (flush) Modifier.pullStart(pad) else Modifier)
            // Its focus ring is drawn over the control it is joined to.
            .then(if (joined != null && state.focused) Modifier.zIndex(1f) else Modifier)
            .heightIn(min = if (small) DsSize.controlSm else DsSize.controlMd)
            .controlSurface(
                state,
                DsShape.radiusControl,
                DsShape.shapeBevel,
                { mixOklch(paint.ink, state.layer, base.value) },
                ringGap,
                c.focus,
                edge = paint.edge,
                joined = joined,
            )
            .pressFeedback(live, enabled)
            .clickable(source, indication = null, enabled = enabled, role = Role.Button, onClick = press)
            .semantics {
                if (busy) disabled()
                expanded?.let { disclosure(it) { press() } }
            }
            // The words that take turns are cut at the Button's own edge, not at their box, while
            // they turn; at rest they fit, and nothing is clipped.
            .graphicsLayer {
                clip = turning.value
                if (clip) shape = MorphShape(DsShape.radiusControl, DsShape.shapeBevel, state.morph, joined = joined)
            }
            .padding(start = pad, end = if (expanded != null) padIcon else pad),
        horizontalArrangement = Arrangement.spacedBy(DsSpace.s2, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Turns(ButtonFace(label, status, glyph), alignment = Alignment.Center, trace = trace, onTurning = { turning.value = it }) { face ->
            Row(horizontalArrangement = Arrangement.spacedBy(DsSpace.s2), verticalAlignment = Alignment.CenterVertically) {
                when (face.status) {
                    ButtonStatus.BUSY -> Box(Modifier.size(iconSize), contentAlignment = Alignment.Center) { Clacks(small = true, leadInk) }
                    ButtonStatus.FAILED -> Glyph(DsGlyphs.danger, leadInk, iconSize)
                    ButtonStatus.IDLE -> face.glyph?.let { Glyph(it, leadInk, iconSize, filled = filledGlyph) }
                }
                BasicText(face.label, style = body(if (small) DsType.text3 else DsType.text4Fixed, ink, strong = true))
            }
        }
        expanded?.let { open ->
            Glyph(DsGlyphs.chevronDown, ink, iconSize, Modifier.chevronTurned(open, opened))
        }
    }
}

/** What a Button shows in its start slot and words: what it takes turns between. */
internal data class ButtonFace(val label: String, val status: ButtonStatus, val glyph: List<String>?)

/**
 * Reaches back by [pull] at the start (`--btn-pull`): measured [pull] wider than its slot and
 * placed [pull] before it, so its margin box, not its drawn box, fits the container.
 */
private fun Modifier.pullStart(pull: Dp): Modifier = layout { measurable, constraints ->
    val px = pull.roundToPx()
    val wider = if (constraints.hasBoundedWidth) constraints.maxWidth + px else Constraints.Infinity
    val placeable = measurable.measure(constraints.copy(maxWidth = wider))
    layout((placeable.width - px).coerceAtLeast(constraints.minWidth), placeable.height) { placeable.placeRelative(-px, 0) }
}
