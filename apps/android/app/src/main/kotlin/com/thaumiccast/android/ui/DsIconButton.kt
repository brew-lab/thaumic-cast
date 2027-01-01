package com.thaumiccast.android.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.Dp
import com.thaumiccast.android.ui.theme.ControlState
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.Glyph
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.ui.theme.MorphShape
import com.thaumiccast.android.ui.theme.animateDsColor
import com.thaumiccast.android.ui.theme.pressFeedback
import com.thaumiccast.android.ui.theme.controlSurface
import com.thaumiccast.android.ui.theme.mixOklch
import com.thaumiccast.android.ui.theme.rememberControlState

/**
 * A-iconbtn, quiet kind at md, as a toggle that stays down (mute): a `--control-sm` box with
 * the [glyph] at `--icon-md` in `--on-surface-variant` and no fill. [pressed] swaps the glyph
 * for [pressedGlyph], never a fill. The state layer mixes the ink into the box; focus and press
 * take the bevel. Disabled, the glyph is `--on-surface` at `--disabled-ink` and nothing reacts.
 * Its hit area reaches `--hit-min` under touch (DsTheme).
 *
 * TalkBack hears one name, [label], then [stateText], the words for where it is now ("Muted"):
 * Compose gives a toggle with a Button role no words of its own, so TalkBack would say
 * "checked", where the web's `aria-pressed` says "pressed".
 *
 * @param glyph the glyph at rest ([com.thaumiccast.android.ui.theme.DsGlyphs]).
 * @param pressedGlyph the glyph while [pressed].
 * @param label the name, the same in both states ("Mute Kitchen").
 * @param pressed whether it is down.
 * @param stateText what TalkBack says of it now, down or not ("Muted", "Not muted").
 * @param onPress called on a tap.
 * @param enabled false draws it disabled and ignores taps.
 */
@Composable
fun DsToggleIconButton(
    glyph: List<String>,
    pressedGlyph: List<String>,
    label: String,
    pressed: Boolean,
    stateText: String,
    onPress: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    val c = LocalDsColors.current
    val source = remember { MutableInteractionSource() }
    val live = rememberControlState(source)
    val state = if (enabled) live else ControlState.Rest
    val ink = if (enabled) c.onSurfaceVariant else mixOklch(c.onSurface, DsMotion.DISABLED_INK, Color.Transparent)
    Box(
        modifier
            .size(DsSize.controlSm)
            .controlSurface(state, DsShape.radiusControl, DsShape.shapeBevel, { mixOklch(ink, state.layer, Color.Transparent) }, c.surface, c.focus)
            .pressFeedback(live, enabled)
            .toggleable(pressed, source, indication = null, enabled = enabled, role = Role.Button) { onPress() }
            .semantics {
                contentDescription = label
                stateDescription = stateText
            },
        contentAlignment = Alignment.Center,
    ) {
        Glyph(if (pressed) pressedGlyph else glyph, ink, DsSize.iconMd)
    }
}

/** An IconButton's kind (A-iconbtn). There is no filled kind. */
enum class IconButtonKind {
    /** No fill: Dismiss, mute, Remove, Back. */
    QUIET,

    /** `--container-high` fill: Settings. */
    TONAL,

    /** No fill, an outline Button's ink and edge, and as tall as one: Cancel, before Add. */
    OUTLINE,
}

/**
 * `--gap-target`: how far apart two controls sit so their hit areas, which reach `--hit-min`
 * past a small box, never overlap (F-size): `max(--space-3, --hit-min - --control-xs)`.
 */
internal val gapTarget: Dp = maxOf(DsSpace.s3, DsSize.hitMin - DsSize.controlXs)

/**
 * A-iconbtn as a plain action (Remove, Settings): at md a `--control-sm` box with the [glyph] at
 * `--icon-md`; at sm ([small], a notice's or the Toast's X) a `--control-xs` box with it at
 * `--icon-sm` and the shorter bevel. In the page header ([header]: Back, Settings) it takes the
 * md size the spec gives a page header's actions, `--control-md` with the glyph at `--icon-lg`,
 * so it stands level with the title and the main action rather than shrinking beside them.
 * Quiet has no fill and tonal ([kind]) `--container-high`;
 * the ink is `--on-surface-variant`, or [onInk] where it sits on a notice or the Toast. Outline
 * has an outline Button's colours and height, as it stands beside a Button. [filled]
 * draws a glyph packages/ui fills. The state layer mixes the ink into the box; focus and press
 * take the bevel. Its hit area reaches `--hit-min` under touch (DsTheme). TalkBack hears [label]
 * as a button. [ringGap] is what it sits on, which the gap of its focus ring shows.
 *
 * With [expanded] it is a disclosure trigger, as a Button is ("Add a room"): TalkBack hears it
 * expanded or collapsed, and its glyph, a chevron, turns with the fold it opens, [opened] of the
 * way, read in the draw ([Fold]); without that it shows [expanded] as it is.
 */
@Composable
fun DsIconButton(
    glyph: List<String>,
    label: String,
    onPress: () -> Unit,
    modifier: Modifier = Modifier,
    filled: Boolean = false,
    kind: IconButtonKind = IconButtonKind.QUIET,
    small: Boolean = false,
    header: Boolean = false,
    expanded: Boolean? = null,
    opened: (() -> Float)? = null,
    onInk: Color? = null,
    ringGap: Color = LocalDsColors.current.surface,
) {
    val c = LocalDsColors.current
    val source = remember { MutableInteractionSource() }
    val state = rememberControlState(source)
    val outline = kind == IconButtonKind.OUTLINE
    val ink = onInk ?: if (outline) c.primary else c.onSurfaceVariant
    val bg = if (kind == IconButtonKind.TONAL) c.containerHigh else Color.Transparent
    val bevel = if (small) DsShape.shapeBevelShort else DsShape.shapeBevel
    Box(
        modifier
            .size(if (header || outline) DsSize.controlMd else if (small) DsSize.controlXs else DsSize.controlSm)
            .controlSurface(
                state,
                DsShape.radiusControl,
                bevel,
                { mixOklch(ink, state.layer, bg) },
                ringGap,
                c.focus,
                edge = if (outline) c.outline else Color.Transparent,
            )
            .pressFeedback(state)
            .clickable(source, indication = null, role = Role.Button, onClick = onPress)
            .semantics {
                contentDescription = label
                expanded?.let { disclosure(it) { onPress() } }
            },
        contentAlignment = Alignment.Center,
    ) {
        val turn = if (expanded == null) Modifier else Modifier.chevronTurned(expanded, opened)
        Glyph(glyph, ink, if (header) DsSize.iconLg else if (small) DsSize.iconSm else DsSize.iconMd, turn, filled = filled)
    }
}
