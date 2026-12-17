package com.thaumiccast.android.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import com.thaumiccast.android.ui.theme.ControlState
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

/** A Button's kind (A-button): which tokens it paints with. */
enum class ButtonKind {
    /** `--primary` with `--on-primary`: the screen's one main action. */
    FILLED,

    /** `--secondary-container` with its ink: an action that is not the screen's main one. */
    TONAL,

    /** No fill, `--primary` ink: a lesser action. */
    QUIET,
}

/**
 * A-button at md, with a text [label] and an optional leading [glyph]: `--control-md` tall,
 * `2 × --space-3` inline padding, the `--text-4-fixed` label at `--weight-strong`, the glyph at
 * `--icon-md` `--space-2` before it. At sm ([small]) it is `--control-sm` tall, with `--space-4`
 * inline padding, the `--text-3` label and the glyph at `--icon-sm` (F-size). The state layer mixes the ink into the fill; focus and
 * press take the bevel, as every control does ([rememberControlState]). Disabled ([enabled]
 * false), the fill is `--on-surface` at `--disabled-fill` (none for quiet), the ink `--on-surface`
 * at `--disabled-ink`, and nothing reacts.
 */
@Composable
fun DsButton(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    kind: ButtonKind = ButtonKind.FILLED,
    enabled: Boolean = true,
    glyph: List<String>? = null,
    small: Boolean = false,
) {
    val c = LocalDsColors.current
    val source = remember { MutableInteractionSource() }
    val live = rememberControlState(source)
    val state = if (enabled) live else ControlState(0f, shaped = false, focused = false)
    val t by animateShape(state)
    val disabledInk = mixOklch(c.onSurface, DsMotion.DISABLED_INK, Color.Transparent)
    val (bg, fg) = when {
        !enabled && kind != ButtonKind.QUIET -> mixOklch(c.onSurface, DsMotion.DISABLED_FILL, Color.Transparent) to disabledInk
        !enabled -> Color.Transparent to disabledInk
        kind == ButtonKind.FILLED -> c.primary to c.onPrimary
        kind == ButtonKind.TONAL -> c.secondaryContainer to c.onSecondaryContainer
        else -> Color.Transparent to c.primary
    }
    val fill by animateDsColor(mixOklch(fg, state.layer, bg))
    Row(
        modifier
            .heightIn(min = if (small) DsSize.controlSm else DsSize.controlMd)
            .controlSurface(MorphShape(DsShape.radiusControl, DsShape.shapeBevel, t), fill, state.focused, c.surface, c.focus)
            .clickable(source, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = if (small) DsSpace.s4 else DsSpace.s3 * 2),
        horizontalArrangement = Arrangement.spacedBy(DsSpace.s2, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        glyph?.let { Glyph(it, fg, if (small) DsSize.iconSm else DsSize.iconMd) }
        BasicText(
            label,
            style = TextStyle(
                color = fg,
                fontFamily = FontFamily.Default,
                fontWeight = FontWeight(DsType.WEIGHT_STRONG),
                fontSize = (if (small) DsType.text3 else DsType.text4Fixed).size,
                lineHeight = (if (small) DsType.text3 else DsType.text4Fixed).lineHeight,
            ),
        )
    }
}
