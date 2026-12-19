package com.thaumiccast.android.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.draw.scale
import androidx.compose.ui.unit.dp
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.Glyph
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.ui.theme.MorphShape
import com.thaumiccast.android.ui.theme.animateDsColor

/**
 * The Checkbox's box (A-check), for a row that is itself the checkbox (RoomRow `pick`): the row
 * takes the target, the role and the name, so the box draws only. A `--line-bold` `--outline`
 * ring at `--radius-pressed`, darker on [hovered]; [checked], a flat `--primary` fill with the
 * check in `--on-primary`, which fades in and grows from .6. It follows its row into the small
 * bevel on focus and press ([t], the row's morph).
 */
@Composable
fun DsCheckbox(checked: Boolean, hovered: Boolean, t: () -> Float) {
    val c = LocalDsColors.current
    val ringTarget = when {
        checked -> c.primary
        hovered -> c.onSurfaceVariant
        else -> c.outline
    }
    val ring = animateDsColor(ringTarget)
    val fill = animateDsColor(if (checked) c.primary else c.primary.copy(alpha = 0f))
    val on by animateFloatAsState(
        if (checked) 1f else 0f,
        tween(DsMotion.DUR_CHANGE, easing = DsMotion.easeEffects),
        label = "check",
    )
    Box(
        Modifier
            .size(DsSize.sizeBox)
            // The morph is read in the draw, so a press redraws the box and recomposes nothing.
            .drawBehind {
                val shape = MorphShape(DsShape.radiusPressed, DsShape.shapeBevelSmall, t())
                drawOutline(shape.createOutline(size, layoutDirection, this), fill.value)
                val w = DsShape.lineBold.toPx()
                val inner = shape.createOutline(Size(size.width - w, size.height - w), layoutDirection, this)
                translate(w / 2, w / 2) { drawOutline(inner, ring.value, style = Stroke(w)) }
            },
        contentAlignment = Alignment.Center,
    ) {
        // An even size, so the check centres in the box: the box less --space-1, rounded down to 2.
        val mark = ((DsSize.sizeBox - DsSpace.s1).value.toInt() / 2 * 2).dp
        Glyph(DsGlyphs.check, c.onPrimary, mark, Modifier.alpha(on).scale(0.6f + 0.4f * on), weight = 1.25f)
    }
}
