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
import com.thaumiccast.android.ui.theme.ControlState
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.Glyph
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.ui.theme.MorphShape
import com.thaumiccast.android.ui.theme.animateDsColor
import com.thaumiccast.android.ui.theme.animateShape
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
 * TalkBack hears one name, [label], and the toggle's state carries on or off (`aria-pressed`).
 *
 * @param glyph the glyph at rest ([com.thaumiccast.android.ui.theme.DsGlyphs]).
 * @param pressedGlyph the glyph while [pressed].
 * @param label the name, the same in both states ("Mute Kitchen").
 * @param pressed whether it is down.
 * @param onPress called on a tap.
 * @param enabled false draws it disabled and ignores taps.
 */
@Composable
fun DsToggleIconButton(
    glyph: List<String>,
    pressedGlyph: List<String>,
    label: String,
    pressed: Boolean,
    onPress: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    val c = LocalDsColors.current
    val source = remember { MutableInteractionSource() }
    val live = rememberControlState(source)
    val state = if (enabled) live else ControlState(0f, shaped = false, focused = false)
    val t by animateShape(state)
    val ink = if (enabled) c.onSurfaceVariant else mixOklch(c.onSurface, DsMotion.DISABLED_INK, Color.Transparent)
    val fill by animateDsColor(mixOklch(ink, state.layer, Color.Transparent))
    Box(
        modifier
            .size(DsSize.controlSm)
            .controlSurface(MorphShape(DsShape.radiusControl, DsShape.shapeBevel, t), fill, state.focused, c.surface, c.focus)
            .toggleable(pressed, source, indication = null, enabled = enabled, role = Role.Button) { onPress() }
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) {
        Glyph(if (pressed) pressedGlyph else glyph, ink, DsSize.iconMd)
    }
}

/**
 * A-iconbtn, quiet kind at md, as a plain action (Remove): a `--control-sm` box with the
 * [glyph] at `--icon-md` in `--on-surface-variant` and no fill; [filled] draws a glyph packages/ui
 * fills. The state layer mixes the ink into the box; focus and press take the bevel. Its hit
 * area reaches `--hit-min` under touch (DsTheme). TalkBack hears [label] as a button.
 * [ringGap] is what it sits on, which the gap of its focus ring shows.
 */
@Composable
fun DsIconButton(
    glyph: List<String>,
    label: String,
    onPress: () -> Unit,
    modifier: Modifier = Modifier,
    filled: Boolean = false,
    ringGap: Color = LocalDsColors.current.surface,
) {
    val c = LocalDsColors.current
    val source = remember { MutableInteractionSource() }
    val state = rememberControlState(source)
    val t by animateShape(state)
    val fill by animateDsColor(mixOklch(c.onSurfaceVariant, state.layer, Color.Transparent))
    Box(
        modifier
            .size(DsSize.controlSm)
            .controlSurface(MorphShape(DsShape.radiusControl, DsShape.shapeBevel, t), fill, state.focused, ringGap, c.focus)
            .clickable(source, indication = null, role = Role.Button, onClick = onPress)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) {
        Glyph(glyph, c.onSurfaceVariant, DsSize.iconMd, filled = filled)
    }
}
