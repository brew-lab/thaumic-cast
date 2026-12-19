package com.thaumiccast.android.ui

import android.animation.ValueAnimator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameMillis
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.colorspace.ColorSpaces
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalInspectionMode
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.mixOklch
import kotlin.math.cos
import kotlin.math.sin

/**
 * How many sRGB stops stand in for the OKLCH ramp: Compose blends between stops in sRGB, and
 * five (the web's fallback count) leave 12.5° of hue between neighbours, too little to show.
 */
private const val LIVE_STOPS = 5

/**
 * The live gradient's stops (DESIGN.md T-colour) with its hue turned [shift] degrees: [from] to
 * [to] in OKLCH, the hue the shorter way, as the web's `linear-gradient(90deg in oklch, …)` of
 * `oklch(from … calc(h + var(--live-shift)))` draws it.
 */
internal fun liveStops(from: Color, to: Color, shift: Float): List<Color> {
    val start = turnHue(from, shift)
    val end = turnHue(to, shift)
    return List(LIVE_STOPS) { mixOklch(end, it / (LIVE_STOPS - 1f), start) }
}

/** [color] with its OKLCH hue turned by [degrees]: a rotation of OKLab's a and b. */
private fun turnHue(color: Color, degrees: Float): Color {
    val c = color.convert(ColorSpaces.Oklab)
    val r = Math.toRadians(degrees.toDouble())
    val cos = cos(r).toFloat()
    val sin = sin(r).toFloat()
    return Color(c.red, c.green * cos - c.blue * sin, c.green * sin + c.blue * cos, c.alpha, ColorSpaces.Oklab)
}

/**
 * The drift's hue turn [elapsed] ms in (motion.css `drift`): `--live-drift-from` to 0 over
 * `--dur-drift`, eased by `--ease-effects`, then back, forever. As CSS's `alternate` does, the
 * way back eases the reversed progress, so it retraces the way out.
 */
internal fun driftShift(elapsed: Long): Float {
    val leg = elapsed / DsMotion.DUR_DRIFT
    val t = (elapsed % DsMotion.DUR_DRIFT).toFloat() / DsMotion.DUR_DRIFT
    val progress = if (leg % 2 == 0L) t else 1 - t
    return DsMotion.LIVE_DRIFT_FROM * (1 - DsMotion.easeEffects.transform(progress))
}

/**
 * The live gradient's hue drift, as a State only a draw should read, so a frame redraws the
 * gradient without recomposing anything. It runs only while the app is started and its screen
 * is not covered ([LocalCovered]), and resumes where it paused. With Android's animations
 * removed it holds at 0, as the web's drift holds under `prefers-reduced-motion`; that is
 * checked each time the app starts, since the setting is changed outside it. Previews hold the
 * same still frame.
 */
@Composable
internal fun rememberDrift(): State<Float> {
    val still = LocalInspectionMode.current || !ValueAnimator.areAnimatorsEnabled()
    val shift = remember { mutableFloatStateOf(if (still) 0f else driftShift(0)) }
    if (!LocalInspectionMode.current) {
        val lifecycle = LocalLifecycleOwner.current.lifecycle
        val covered = LocalCovered.current
        val elapsed = remember { longArrayOf(0L) }
        LaunchedEffect(lifecycle, covered) {
            if (covered) return@LaunchedEffect
            lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
                if (!ValueAnimator.areAnimatorsEnabled()) {
                    shift.floatValue = 0f
                    return@repeatOnLifecycle
                }
                var last = withFrameMillis { it }
                while (true) {
                    withFrameMillis { now ->
                        elapsed[0] += now - last
                        last = now
                        shift.floatValue = driftShift(elapsed[0])
                    }
                }
            }
        }
    }
    return shift
}

/**
 * Draws the content (text) in the live gradient from [from] to [to], turned by [shift] degrees,
 * across the content's width: the content is drawn, then the gradient over it keeping only
 * where the content is (the web's `background-clip: text`). [shift] is read in the draw only.
 */
internal fun Modifier.liveGradient(from: Color, to: Color, shift: State<Float>): Modifier = this
    .graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen)
    .drawWithContent {
        drawContent()
        drawRect(Brush.horizontalGradient(liveStops(from, to, shift.value)), blendMode = BlendMode.SrcIn)
    }
