package com.thaumiccast.android.ui

import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.VisibilityThreshold
import androidx.compose.animation.core.spring
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitHorizontalTouchSlopOrCancellation
import androidx.compose.foundation.gestures.horizontalDrag
import androidx.compose.foundation.hoverable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.changedToUpIgnoreConsumed
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.ui.theme.animateDsColor
import com.thaumiccast.android.ui.theme.mixOklch
import kotlin.math.roundToInt

/**
 * A-slider, drawn natively: the range control for a volume or a setting.
 *
 * The hit box is `--control-md` tall across the whole track. The track is `--size-track` of
 * `--track` with the filled part in `--primary` and a `--space-1` dot near its end; the handle
 * is a `--size-handle-w` × `--size-handle-h` bar in `--primary` with `--space-2` gaps painted in
 * the Card's `--ring-gap` (`--surface`). Hover rings the gaps with `--primary` at
 * `--layer-press`, focus with the `--focus` ring, and a press narrows the handle to
 * `--line-bold` on `SPRING_FAST`. [readout] shows the value after the track in a box that many
 * `ch` wide, "…" while unknown, hidden from TalkBack as the value is read already.
 *
 * A tap anywhere on the track sets the value, so no drag is needed (WCAG 2.5.7); a drag starts
 * once the finger moves sideways past the touch slop, so the screen still scrolls. Unlike the
 * extension's range, which jumps on pointer-down, a tap sets the value when the finger lifts:
 * on a touch screen in a scrolling card a down may still become a scroll, and a scroll that
 * starts on the track must not change the room's level. The arrow
 * keys move a [step], Page Up and Page Down ten steps, Home and End to the ends. TalkBack hears
 * [label], then any [description] (the web's `aria-describedby`), the value through [valueText]
 * (or [unknownText] while it is not known) and can set it.
 *
 * @param label the name, e.g. "Kitchen volume".
 * @param description what the setting does, where no switch above it has said so.
 * @param value the value, or null while it is not known: no handle and no fill, and inert. When
 *   it arrives, the fill and the handle fade in on `SPRING_EFFECTS`.
 * @param onChange called with each new value, on every step of a drag, a tap or a key.
 * @param valueText the words read for a value; null reads its number, in the locale's digits.
 * @param unknownText read while the value is not known ("Not known yet").
 * @param enabled false draws it disabled, its inks changing on `SPRING_EFFECTS`, and ignores
 *   input; the value stays readable.
 * @param readout the readout box's width in `ch`, or null for none.
 * @param mark a value that is not the slider's own, ticked on the track (a start level's slider:
 *   the room's level now); null draws none. The handle covers it where the two agree.
 * @param onPointerDown called when a finger goes down on it.
 * @param onPointerUp called when that finger lifts or the gesture is cancelled.
 */
@Composable
fun DsSlider(
    label: String,
    value: Int?,
    onChange: (Int) -> Unit,
    modifier: Modifier = Modifier,
    min: Int = 0,
    max: Int = 100,
    step: Int = 1,
    valueText: ((Int) -> String)? = null,
    unknownText: String = "…",
    enabled: Boolean = true,
    readout: Int? = null,
    onPointerDown: () -> Unit = {},
    onPointerUp: () -> Unit = {},
    description: String? = null,
    mark: Int? = null,
) {
    val c = LocalDsColors.current
    val known = value != null
    val live = enabled && known
    val shown = value ?: min
    val number = shown.shown()
    val source = remember { MutableInteractionSource() }
    val focused by source.collectIsFocusedAsState()
    val hovered by source.collectIsHoveredAsState()
    var pressed by remember { mutableStateOf(false) }
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    val change by rememberUpdatedState { next: Int -> if (next != value) onChange(next) }
    val down by rememberUpdatedState(onPointerDown)
    val up by rememberUpdatedState(onPointerUp)

    val handleW by animateDpAsState(
        if (pressed && live) DsShape.lineBold else DsSize.sizeHandleW,
        spring(DsMotion.DAMPING, DsMotion.SPRING_FAST, Dp.VisibilityThreshold),
        label = "handle",
    )
    val disabledInk = mixOklch(c.onSurface, DsMotion.DISABLED_INK, Color.Transparent)
    // A level that arrives late, or turns out fixed, fades in rather than snapping.
    val fillInk by animateDsColor(if (live || !known) c.primary else disabledInk)
    val trackInk by animateDsColor(if (live || !known) c.track else mixOklch(c.onSurface, DsMotion.DISABLED_FILL, Color.Transparent))
    val arrived = rememberSpringTo(if (known) 1f else 0f, DsMotion.SPRING_EFFECTS)
    val halo by animateDsColor(
        when {
            !live -> c.primary.copy(alpha = 0f)
            focused -> c.focus
            hovered -> mixOklch(c.primary, DsMotion.LAYER_PRESS, Color.Transparent)
            else -> c.primary.copy(alpha = 0f)
        },
    )
    val haloSpread = if (focused) DsSpace.s2 + DsShape.lineBold else DsSpace.s3

    Row(
        modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DsSpace.s3),
    ) {
        Box(
            Modifier
                .weight(1f)
                .height(DsSize.controlMd)
                .semantics {
                    contentDescription = description?.let { "$label, $it" } ?: label
                    if (known) {
                        progressBarRangeInfo = ProgressBarRangeInfo(
                            shown.toFloat(),
                            min.toFloat()..max.toFloat(),
                            steps = ((max - min) / step - 1).coerceAtLeast(0),
                        )
                        stateDescription = valueText?.invoke(shown) ?: number
                    } else {
                        stateDescription = unknownText
                    }
                    if (live) {
                        setProgress { target ->
                            change(((target - min) / step).roundToInt() * step + min)
                            true
                        }
                    } else {
                        disabled()
                    }
                }
                .hoverable(source, enabled = live)
                .focusable(enabled = live, interactionSource = source)
                .onKeyEvent { event ->
                    if (!live || event.type != KeyEventType.KeyDown) return@onKeyEvent false
                    val forward = if (rtl) Key.DirectionLeft else Key.DirectionRight
                    val back = if (rtl) Key.DirectionRight else Key.DirectionLeft
                    val next = when (event.key) {
                        forward, Key.DirectionUp -> SliderGeometry.keyStep(shown, step, true, min, max)
                        back, Key.DirectionDown -> SliderGeometry.keyStep(shown, step, false, min, max)
                        Key.PageUp -> SliderGeometry.pageStep(shown, step, true, min, max)
                        Key.PageDown -> SliderGeometry.pageStep(shown, step, false, min, max)
                        Key.MoveHome -> min
                        Key.MoveEnd -> max
                        else -> return@onKeyEvent false
                    }
                    change(next)
                    true
                }
                .pointerInput(live, min, max, step, rtl) {
                    if (!live) return@pointerInput
                    val handle = DsSize.sizeHandleW.toPx()
                    fun at(x: Float): Int {
                        val along = if (rtl) size.width - x else x
                        return SliderGeometry.valueAt(along, size.width.toFloat(), handle, min, max, step)
                    }
                    awaitEachGesture {
                        val first = awaitFirstDown()
                        pressed = true
                        down()
                        // Ended however it ends, cancellation included (a key of this block
                        // changing mid-press restarts it), or the line would wait on it forever.
                        try {
                            var x = first.position.x
                            val drag = awaitHorizontalTouchSlopOrCancellation(first.id) { move, _ ->
                                move.consume()
                                x = move.position.x
                            }
                            if (drag != null) {
                                change(at(x))
                                horizontalDrag(drag.id) { move ->
                                    move.consume()
                                    change(at(move.position.x))
                                }
                            } else {
                                // A tap: the finger lifted before it moved, and nothing else took it.
                                val last = currentEvent.changes.firstOrNull { it.id == first.id }
                                if (last != null && last.changedToUpIgnoreConsumed() && !last.isConsumed) {
                                    change(at(first.position.x))
                                }
                            }
                        } finally {
                            pressed = false
                            up()
                        }
                    }
                }
                .drawBehind {
                    val draw: DrawScope.() -> Unit = {
                        drawSlider(
                            fraction = if (known) SliderGeometry.fractionOf(shown, min, max) else null,
                            shownBy = arrived.value,
                            mark = mark?.let { SliderGeometry.fractionOf(it, min, max) },
                            markInk = c.outline,
                            handleW = handleW,
                            fillInk = fillInk,
                            trackInk = trackInk,
                            gap = c.surface,
                            halo = halo,
                            haloSpread = haloSpread,
                        )
                    }
                    if (rtl) scale(-1f, 1f) { draw() } else draw()
                },
        )
        if (readout != null) {
            val style = body(DsType.text4Fixed, c.onSurface, tabular = true)
            BasicText(
                if (known) number else "…",
                Modifier
                    .widthIn(min = chWidth(readout, style))
                    .clearAndSetSemantics { },
                style = style.copy(textAlign = TextAlign.End),
            )
        }
    }
}

/**
 * Paints the track, its fill, the tick at [mark] and the dot, and the handle with its gaps and
 * halo, left to right. [fraction] null hides the fill and the handle; [shownBy] fades them, as a
 * level arrives.
 */
private fun DrawScope.drawSlider(
    fraction: Float?,
    shownBy: Float,
    mark: Float?,
    markInk: Color,
    handleW: Dp,
    fillInk: Color,
    trackInk: Color,
    gap: Color,
    halo: Color,
    haloSpread: Dp,
) {
    val w = size.width
    val cy = size.height / 2
    val trackH = DsSize.sizeTrack.toPx()
    val trackTop = cy - trackH / 2
    val corner = CornerRadius(DsShape.radiusPressed.toPx())
    val restW = DsSize.sizeHandleW.toPx()
    drawRoundRect(trackInk, Offset(0f, trackTop), Size(w, trackH), corner)
    val end = fraction?.let { SliderGeometry.centreAt(it, w, restW) }
    if (end != null) {
        clipRect(right = end) { drawRoundRect(fillInk, Offset(0f, trackTop), Size(w, trackH), corner, alpha = shownBy) }
    }
    if (mark != null) {
        // As the web's: two hairlines wide, the track's height.
        val hair = DsShape.lineHair.toPx()
        drawRect(markInk, Offset(SliderGeometry.centreAt(mark, w, restW) - hair, trackTop), Size(2 * hair, trackH))
    }
    drawCircle(fillInk, DsSpace.s1.toPx(), Offset(w - DsSpace.s3.toPx(), cy))
    if (end == null) return
    val hw = handleW.toPx()
    val hh = DsSize.sizeHandleH.toPx()
    fun bar(color: Color, spread: Float) {
        if (color.alpha == 0f) return
        drawRoundRect(
            color,
            Offset(end - hw / 2 - spread, cy - hh / 2 - spread),
            Size(hw + 2 * spread, hh + 2 * spread),
            CornerRadius(hw / 2 + spread),
            alpha = shownBy,
        )
    }
    bar(halo, haloSpread.toPx())
    bar(gap, DsSpace.s2.toPx())
    bar(fillInk, 0f)
}
