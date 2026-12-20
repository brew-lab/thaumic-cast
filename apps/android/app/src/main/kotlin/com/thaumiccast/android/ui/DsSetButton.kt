package com.thaumiccast.android.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import com.thaumiccast.android.ui.theme.ControlState
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.Glyph
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.ui.theme.animateDsColor
import com.thaumiccast.android.ui.theme.controlSurface
import com.thaumiccast.android.ui.theme.dsSpring
import com.thaumiccast.android.ui.theme.mixOklch
import com.thaumiccast.android.ui.theme.pressFeedback
import com.thaumiccast.android.ui.theme.rememberControlState

/**
 * A set's row in the picker (C-picker): a quiet md Button aligned to the start, full width, that
 * stays down while the choice is the set ([pressed], A-button `pressed`, `trail`). Its [glyph],
 * its [label] in the body ink (wrapping, never cut off) over an optional [description] (a set
 * with a room not answering), then its [trail] (the room count) in `--on-surface-variant` at the
 * row's end, then the check slot, kept always, whose `--primary` check fades in while pressed.
 * Pressed it is calm: the secondary container and its ink. Focus and press take the bevel, as
 * every control does. TalkBack hears one toggle with all of its words.
 */
@Composable
fun DsSetButton(
    label: String,
    glyph: List<String>,
    trail: String,
    pressed: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    description: String? = null,
    enabled: Boolean = true,
) {
    val c = LocalDsColors.current
    val source = remember { MutableInteractionSource() }
    val live = rememberControlState(source)
    val state = if (enabled) live else ControlState.Rest
    val none = Color.Transparent
    val paint = when {
        !enabled -> buttonPaint(ButtonKind.QUIET, false, ButtonStatus.IDLE, false, c)
        pressed -> ButtonPaint(c.secondaryContainer, c.onSecondaryContainer, c.onSecondaryContainer, none)
        // A set's name reads in the body ink, as a room's does (RoomPicker.module.css `.sets`).
        else -> ButtonPaint(none, c.onSurface, c.onSurface, none)
    }
    val fill = animateDsColor(paint.fill)
    val ink by animateDsColor(paint.ink)
    val trailInk by animateDsColor(if (enabled) c.onSurfaceVariant else paint.ink)
    val check = animateFloatAsState(if (pressed) 1f else 0f, dsSpring(DsMotion.SPRING_EFFECTS), label = "check")
    val spoken = listOfNotNull(label, trail, description).joinToString(", ")
    Row(
        modifier
            .fillMaxWidth()
            .heightIn(min = DsSize.controlMd)
            .controlSurface(state, DsShape.radiusControl, DsShape.shapeBevel, { mixOklch(paint.ink, state.layer, fill.value) }, c.surface, c.focus)
            .pressFeedback(live, enabled)
            .toggleable(pressed, source, indication = null, enabled = enabled, role = Role.Button) { onClick() }
            .clearAndSetSemantics {
                contentDescription = spoken
                role = Role.Button
                toggleableState = ToggleableState(pressed)
                if (!enabled) disabled()
            }
            // The rooms' inset and gap (PickRow), so the glyph sits in the check boxes' column and
            // the name lines up with the rooms' names, as the popup lines them up.
            .padding(horizontal = DsSpace.s3, vertical = DsSpace.s2),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DsSpace.s3_5),
    ) {
        Glyph(glyph, ink, DsSize.sizeBox)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(DsSpace.s1)) {
            BasicText(label, style = body(DsType.text4Fixed, ink, strong = true))
            description?.let { BasicText(it, style = body(DsType.text2, ink)) }
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DsSpace.s2)) {
            BasicText(trail, style = body(DsType.text4Fixed, trailInk, tabular = true))
            // The popup's sm check: the slot is kept, so pressing moves nothing. Read in the draw.
            Glyph(DsGlyphs.check, if (enabled) c.primary else paint.ink, DsSize.iconSm, Modifier.graphicsLayer { alpha = check.value })
        }
    }
}
