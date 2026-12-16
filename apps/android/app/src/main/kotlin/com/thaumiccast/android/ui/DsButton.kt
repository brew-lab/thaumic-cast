package com.thaumiccast.android.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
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
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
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

    /** No fill, `--primary` ink: a lesser action. */
    QUIET,
}

/**
 * A-button at md, with a text [label] only: `--control-md` tall, `2 × --space-3` inline padding,
 * the `--text-4-fixed` label at `--weight-strong`. The state layer mixes the ink into the fill;
 * focus and press take the bevel, as every control does ([rememberControlState]).
 */
@Composable
fun DsButton(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    kind: ButtonKind = ButtonKind.FILLED,
) {
    val c = LocalDsColors.current
    val source = remember { MutableInteractionSource() }
    val state = rememberControlState(source)
    val t by animateShape(state)
    val (bg, fg) = when (kind) {
        ButtonKind.FILLED -> c.primary to c.onPrimary
        ButtonKind.QUIET -> Color.Transparent to c.primary
    }
    val fill by animateDsColor(mixOklch(fg, state.layer, bg))
    Box(
        modifier
            .heightIn(min = DsSize.controlMd)
            .controlSurface(MorphShape(DsShape.radiusControl, DsShape.shapeBevel, t), fill, state.focused, c.surface, c.focus)
            .clickable(source, indication = null, role = Role.Button, onClick = onClick)
            .padding(horizontal = DsSpace.s3 * 2),
        contentAlignment = Alignment.Center,
    ) {
        BasicText(
            label,
            style = TextStyle(
                color = fg,
                fontFamily = FontFamily.Default,
                fontWeight = FontWeight(DsType.WEIGHT_STRONG),
                fontSize = DsType.text4Fixed.size,
                lineHeight = DsType.text4Fixed.lineHeight,
            ),
        )
    }
}
