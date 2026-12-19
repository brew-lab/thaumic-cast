package com.thaumiccast.android.ui

import android.animation.ValueAnimator
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.VisibilityThreshold
import androidx.compose.animation.core.spring
import androidx.compose.foundation.border
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import com.thaumiccast.android.ui.theme.ControlState
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.ui.theme.MorphShape
import com.thaumiccast.android.ui.theme.animateDsColor
import com.thaumiccast.android.ui.theme.pressFeedback
import com.thaumiccast.android.ui.theme.controlSurface
import com.thaumiccast.android.ui.theme.mixOklch
import com.thaumiccast.android.ui.theme.rememberControlState

/**
 * A-switch, drawn natively with its [SettingRow]: the whole row is the target, and TalkBack hears
 * it as one switch.
 */
@Composable
fun DsSwitch(label: String, description: String, checked: Boolean, onChange: (Boolean) -> Unit) {
    val source = remember { MutableInteractionSource() }
    val state = rememberControlState(source)
    SettingRow(
        label,
        description,
        Modifier.pressFeedback(state).toggleable(checked, source, indication = null, role = Role.Switch, onValueChange = onChange),
    ) { Track(checked, state) }
}

/**
 * The track: an outline while off, `--primary` while on. The thumb slides to the end on a spring
 * that overshoots a little, takes the bevel on focus and press, and stretches by `--space-2`
 * towards the middle while pressed, on `SPRING_FAST`.
 */
@Composable
private fun Track(checked: Boolean, state: ControlState) {
    val c = LocalDsColors.current
    val inset = DsSpace.s2 + DsShape.lineHair
    val rest = DsSize.sizeSwitchH - inset * 2
    val ink = animateDsColor(if (checked) c.onPrimary else c.onSurfaceVariant)
    val edge by animateDsColor(if (checked) c.primary else c.outline)
    val base = animateDsColor(if (checked) c.primary else Color.Transparent)
    val layerInk = if (checked) c.onPrimary else c.onSurfaceVariant
    // With animations off a press only darkens.
    val pressed = state.pressed && ValueAnimator.areAnimatorsEnabled()
    val quick = spring(DsMotion.DAMPING, DsMotion.SPRING_FAST, Dp.VisibilityThreshold)
    val stretch by animateDpAsState(if (pressed) DsSpace.s2 else 0.dp, quick, label = "stretch")
    // At the end the stretch grows back towards the start. Its own value, so a release that also
    // flips the switch does not make the thumb jump.
    val back by animateDpAsState(if (pressed && checked) DsSpace.s2 else 0.dp, quick, label = "back")
    val travel by animateDpAsState(
        if (checked) DsSize.sizeSwitchW - DsSize.sizeSwitchH else 0.dp,
        // The one spring that overshoots, by about 1.5 % of the slide (A-switch).
        spring(DsMotion.DAMPING_THUMB, DsMotion.SPRING_FAST, Dp.VisibilityThreshold),
        label = "travel",
    )
    val shape = MorphShape(DsShape.radiusControl, DsShape.shapeBevel, 0f)
    Box(
        Modifier
            .size(DsSize.sizeSwitchW, DsSize.sizeSwitchH)
            .controlSurface(state, DsShape.radiusControl, DsShape.shapeBevel, { mixOklch(layerInk, state.layer, base.value) }, c.surface, c.focus, morphs = false)
            .border(DsShape.lineHair, edge, shape),
        contentAlignment = Alignment.CenterStart,
    ) {
        Box(
            Modifier
                .offset { IntOffset((inset + travel - back).roundToPx(), 0) }
                .size(rest + stretch, rest)
                .drawBehind {
                    drawOutline(MorphShape(DsShape.radiusThumb, DsSize.shapeBevelThumb, state.morph).createOutline(size, layoutDirection, this), ink.value)
                },
        )
    }
}
