package com.thaumiccast.android.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.toggleable
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.semantics
import com.thaumiccast.android.Words
import com.thaumiccast.android.ui.theme.ControlState
import com.thaumiccast.android.ui.theme.DsColors
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.Glyph
import com.thaumiccast.android.ui.theme.Joined
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.ui.theme.animateDsColor
import com.thaumiccast.android.ui.theme.controlSurface
import com.thaumiccast.android.ui.theme.dsSpring
import com.thaumiccast.android.ui.theme.mixOklch
import com.thaumiccast.android.ui.theme.pressFeedback
import com.thaumiccast.android.ui.theme.rememberControlState
import com.thaumiccast.android.words

/** How wide the bolt is, which Cast leaves beside it. */
internal val LowDelayWidth = DsSize.controlMd + DsSpace.s3

/** What the bolt paints with: what Cast does while it is [on] or not [enabled], and tonal while it is off. */
internal fun lowDelayPaint(on: Boolean, enabled: Boolean, c: DsColors): ButtonPaint =
    if (on || !enabled) {
        buttonPaint(ButtonKind.FILLED, danger = false, ButtonStatus.IDLE, enabled, c)
    } else {
        ButtonPaint(c.containerHigh, c.onSurfaceVariant, c.onSurfaceVariant, Color.Transparent)
    }

/** What low delay [on] or off is for: the hint's second line, and what TalkBack hears of the bolt. */
internal fun lowDelayHint(on: Boolean, words: Words): String = if (on) words.lowDelayOnHint else words.lowDelayOffHint

/**
 * The bolt joined to the end of Cast (DESIGN.md C-castbar, §11 call 117): whether the next cast has
 * low delay. [on], it has Cast's own fill and its bolt is solid; off, it is tonal and hollow. Not
 * [enabled], with no room chosen, it is as grey as Cast and keeps its bolt; [held], while a cast
 * starts, it keeps its look and ignores a press. It is as tall as the box it is in, which is Cast's.
 *
 * TalkBack hears the name, on or off, and what that is for, which is what [hint] shows.
 */
@Composable
internal fun LowDelayButton(on: Boolean, onChoose: (Boolean) -> Unit, enabled: Boolean, held: Boolean, hint: HintState) {
    val c = LocalDsColors.current
    val words = words()
    val source = remember { MutableInteractionSource() }
    val live = rememberControlState(source, ignorePress = held)
    val state = if (enabled) live else ControlState.Rest
    val paint = lowDelayPaint(on, enabled, c)
    val fill = animateDsColor(paint.fill)
    val ink by animateDsColor(paint.ink)
    val solid = animateFloatAsState(if (on) 1f else 0f, dsSpring(DsMotion.SPRING_EFFECTS), label = "solid")
    Box(
        Modifier
            .width(LowDelayWidth)
            .fillMaxHeight()
            .controlSurface(
                state,
                DsShape.radiusControl,
                DsShape.shapeBevel,
                { mixOklch(paint.ink, state.layer, fill.value) },
                c.surface,
                c.focus,
                joined = Joined.START,
            )
            .then(if (enabled && !held) Modifier.showsHint(hint) else Modifier)
            .pressFeedback(live, enabled)
            .toggleable(on, source, indication = null, enabled = enabled, role = Role.Switch) { if (!held) onChoose(it) }
            .semantics {
                contentDescription = "${words.lowDelay}, ${lowDelayHint(on, words)}"
                if (held) disabled()
            },
        contentAlignment = Alignment.Center,
    ) {
        // Clear ink fades the bolt as a whole, or a solid one would show its edge twice.
        Box(Modifier.graphicsLayer { alpha = ink.alpha }) {
            val full = ink.copy(alpha = 1f)
            Glyph(DsGlyphs.zap, full, DsSize.iconMd)
            Glyph(DsGlyphs.zap, full, DsSize.iconMd, Modifier.graphicsLayer { alpha = solid.value }, filled = true)
        }
    }
}
