package com.thaumiccast.android.ui.theme

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationVector1D
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.interaction.FocusInteraction
import androidx.compose.foundation.interaction.HoverInteraction
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.withFrameMillis
import androidx.compose.ui.Modifier
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.colorspace.ColorSpaces
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.platform.LocalInspectionMode
import androidx.compose.ui.platform.LocalViewConfiguration
import androidx.compose.ui.platform.ViewConfiguration
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import com.thaumiccast.android.R
import com.thaumiccast.android.ui.DsAnnouncerHost
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.PI
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.sin
import kotlin.math.sqrt

/** The colour roles of the current theme, set by [DsTheme]. */
val LocalDsColors = staticCompositionLocalOf { LightDsColors }

/** Geist 600, the heading and Badge face (DESIGN.md T-type), from packages/ui's woff2 as TTF. */
val Geist = FontFamily(Font(R.font.geist_semibold, FontWeight.SemiBold))

/**
 * Light or dark from the system setting, both always (DESIGN.md §1). Under touch a control's hit
 * area reaches `--hit-min` (44) while its box stays drawn at its size (F-size): Compose widens
 * a small control's touch bounds to the view configuration's minimum touch target, which this
 * sets to `--hit-min` in place of Android's 48. It holds the app's announcers
 * (DsAnnouncerHost), which say the messages that arrive.
 */
@Composable
fun DsTheme(content: @Composable () -> Unit) {
    val colors = if (isSystemInDarkTheme()) DarkDsColors else LightDsColors
    val platform = LocalViewConfiguration.current
    val touch = remember(platform) { DsViewConfiguration(platform) }
    CompositionLocalProvider(
        LocalDsColors provides colors,
        LocalViewConfiguration provides touch,
    ) {
        DsAnnouncerHost(content)
    }
}

/** The platform's view configuration with `--hit-min` as the minimum touch target. */
private class DsViewConfiguration(platform: ViewConfiguration) : ViewConfiguration by platform {
    override val minimumTouchTargetSize: DpSize = DpSize(DsSize.hitMin, DsSize.hitMin)
}

/**
 * `color-mix(in oklch, ink pct, base)` (T-state's layer). A transparent [base] gives [ink] at
 * [pct] alpha, as the browser's premultiplied mix does; otherwise both are mixed in OKLCH,
 * hue the shorter way round.
 */
fun mixOklch(ink: Color, pct: Float, base: Color): Color {
    if (base.alpha == 0f) return ink.copy(alpha = ink.alpha * pct)
    val a = ink.convert(ColorSpaces.Oklab)
    val b = base.convert(ColorSpaces.Oklab)
    val ca = hypot(a.green, a.blue)
    val cb = hypot(b.green, b.blue)
    val ha = atan2(a.blue, a.green)
    var hb = atan2(b.blue, b.green)
    if (hb - ha > PI) hb -= (2 * PI).toFloat() else if (ha - hb > PI) hb += (2 * PI).toFloat()
    val l = lerp(b.red, a.red, pct)
    val c = lerp(cb, ca, pct)
    // An achromatic end takes the other's hue (its hue is "none" in CSS).
    val h = when {
        ca < 1e-4f -> hb
        cb < 1e-4f -> ha
        else -> lerp(hb, ha, pct)
    }
    return Color(l, c * cos(h), c * sin(h), lerp(base.alpha, ink.alpha, pct), ColorSpaces.Oklab)
        .convert(ColorSpaces.Srgb)
}

/**
 * The control shape at [t] of its morph: 0 is the rest corner (`--radius-control`, round), 1 the
 * bevel (`corner-shape: bevel` at `--shape-bevel`). In between the corner grows and its curve
 * flattens to the straight cut, as the CSS corner morph does. [spread] grows it outward for the
 * focus ring, which traces the current shape as a box-shadow spread does.
 */
@Stable
class MorphShape(
    private val rest: Dp,
    private val bevel: Dp,
    private val t: Float,
    private val spread: Dp = 0.dp,
) : Shape {
    /** The same shape grown by [by] on every side. */
    fun spread(by: Dp): MorphShape = MorphShape(rest, bevel, t, spread + by)

    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline {
        val s = with(density) { spread.toPx() }
        // A round corner's radius grows by the spread; a 45° cut by (2 - √2) of it.
        val grow = lerp(1f, 2f - sqrt(2f), t)
        val r = (with(density) { lerp(rest.toPx(), bevel.toPx(), t) } + s * grow)
            .coerceAtMost(minOf(size.width, size.height) / 2)
        val k = KAPPA * (1 - t)
        val w = size.width
        val h = size.height
        val path = Path().apply {
            moveTo(r, 0f)
            lineTo(w - r, 0f)
            cubicTo(w - r + k * r, 0f, w, r - k * r, w, r)
            lineTo(w, h - r)
            cubicTo(w, h - r + k * r, w - r + k * r, h, w - r, h)
            lineTo(r, h)
            cubicTo(r - k * r, h, 0f, h - r + k * r, 0f, h - r)
            lineTo(0f, r)
            cubicTo(0f, r - k * r, r - k * r, 0f, r, 0f)
            close()
        }
        return Outline.Generic(path)
    }

    private companion object {
        /** A cubic's handle length for a quarter circle, as a fraction of the radius. */
        const val KAPPA = 0.5523f
    }
}

/**
 * What a pressable control is showing.
 *
 * @property layer the state layer: hover, focus or press (T-state), or 0.
 * @property shaped focus-visible or the press hold: the control takes the bevel.
 * @property focused focus-visible: the ring is drawn.
 * @property hovered a pointer is over it, whatever else it shows (a Checkbox's ring darkens).
 */
class ControlState(val layer: Float, val shaped: Boolean, val focused: Boolean, val hovered: Boolean = false)

/**
 * Follows [source] as F-grammar does: hover is colour only; focus (Compose focuses a control
 * only from a keyboard or D-pad, never from a touch, so this is focus-visible) and press take
 * the bevel. A press holds the bevel until the later of its release and the end of the morph
 * (`--dur-shape` from the first frame drawn with it, then one finished frame), so a quick tap
 * plays the whole morph (DESIGN.md T-state, the press hold). A cancelled press (a touch that
 * became a scroll) drops it. The hold follows the system's animation scale, so with animations
 * off it ends with the release.
 *
 * [ignorePress] (a busy Button) takes no new press, so it stays as it was under the finger; the
 * hold of the press that made it busy plays out (A-button, §11 call 78).
 */
@Composable
fun rememberControlState(source: InteractionSource, ignorePress: Boolean = false): ControlState {
    val ignoring by rememberUpdatedState(ignorePress)
    var hovered by remember { mutableStateOf(false) }
    var focused by remember { mutableStateOf(false) }
    var holding by remember { mutableStateOf(false) }
    LaunchedEffect(source) {
        var down = false
        var morphed = false
        source.interactions.collect { i ->
            when (i) {
                is HoverInteraction.Enter -> hovered = true
                is HoverInteraction.Exit -> hovered = false
                is FocusInteraction.Focus -> focused = true
                is FocusInteraction.Unfocus -> focused = false
                is PressInteraction.Press -> if (!ignoring) {
                    down = true
                    morphed = false
                    holding = true
                    launch {
                        val scale = coroutineContext[MotionDurationScale]?.scaleFactor ?: 1f
                        withFrame()
                        delay((DsMotion.DUR_SHAPE * scale).toLong())
                        withFrame()
                        morphed = true
                        if (!down) holding = false
                    }
                }
                is PressInteraction.Release -> {
                    down = false
                    if (morphed) holding = false
                }
                is PressInteraction.Cancel -> {
                    down = false
                    holding = false
                }
            }
        }
    }
    val layer = when {
        holding -> DsMotion.LAYER_PRESS
        focused -> DsMotion.LAYER_FOCUS
        hovered -> DsMotion.LAYER_HOVER
        else -> 0f
    }
    return ControlState(layer, holding || focused, focused, hovered)
}

private suspend fun withFrame() {
    withFrameMillis { }
}

private fun lerp(from: Float, to: Float, t: Float): Float = from + (to - from) * t

/** The bevel morph's progress for [state], animated over `--dur-shape` with `--ease-effects`. */
@Composable
fun animateShape(state: ControlState): State<Float> = animateFloatAsState(
    targetValue = if (state.shaped) 1f else 0f,
    animationSpec = tween(DsMotion.DUR_SHAPE, easing = DsMotion.easeEffects),
    label = "shape",
)

/**
 * An arrival's progress, 0 to 1 (F-shift, T-motion): what arrives in flow fades in and rises
 * `--space-2` over `--dur-effects`, after [delayMillis], moving nothing around it ([arrival]).
 * A preview draws it arrived.
 */
@Composable
fun rememberArrival(delayMillis: Int = 0): Animatable<Float, AnimationVector1D> {
    val still = LocalInspectionMode.current
    val entrance = remember { Animatable(if (still) 1f else 0f) }
    LaunchedEffect(Unit) {
        entrance.animateTo(1f, tween(DsMotion.DUR_EFFECTS, delayMillis = delayMillis, easing = DsMotion.easeEffects))
    }
    return entrance
}

/** Draws [progress] of an arrival ([rememberArrival]): opacity and a rise only, so layout holds. */
fun Modifier.arrival(progress: Animatable<Float, AnimationVector1D>): Modifier = graphicsLayer {
    alpha = progress.value
    translationY = (1 - progress.value) * DsSpace.s2.toPx()
}

/** [target] eased over `--dur-effects` (a layer or a change of state's colour). */
@Composable
fun animateDsColor(target: Color): State<Color> = animateColorAsState(
    targetValue = target,
    animationSpec = tween(DsMotion.DUR_EFFECTS, easing = DsMotion.easeEffects),
    label = "colour",
)

/**
 * Paints a control's fill in [shape], and on focus the ring (T-focus): a `--line-bold` gap of
 * [ringGap] and then `--line-bold` of `--focus`, outside the control, tracing its shape.
 */
fun Modifier.controlSurface(
    shape: MorphShape,
    fill: Color,
    focused: Boolean,
    ringGap: Color,
    focus: Color,
): Modifier = drawBehind {
    drawOutline(shape.createOutline(size, layoutDirection, this), fill)
    if (!focused) return@drawBehind
    val bold = DsShape.lineBold
    for ((at, color) in listOf(bold / 2 to ringGap, bold * 1.5f to focus)) {
        val s = at.toPx()
        val ring = shape.spread(at).createOutline(Size(size.width + 2 * s, size.height + 2 * s), layoutDirection, this)
        translate(-s, -s) { drawOutline(ring, color, style = Stroke(bold.toPx())) }
    }
}

/**
 * A packages/ui glyph ([DsGlyphs]) stroked in [color] at `--icon-stroke` times [weight], or, for
 * a glyph packages/ui fills (its KDoc says so), [filled] with it.
 */
@Composable
fun Glyph(
    paths: List<String>,
    color: Color,
    size: Dp,
    modifier: Modifier = Modifier,
    weight: Float = 1f,
    filled: Boolean = false,
) {
    val parsed = remember(paths) { paths.map { PathParser().parsePathString(it).toPath() } }
    Canvas(modifier.size(size)) {
        val k = this.size.minDimension / 24f
        val style = if (filled) Fill else Stroke(DsMotion.ICON_STROKE * weight, cap = StrokeCap.Round, join = StrokeJoin.Round)
        scale(k, k, pivot = Offset.Zero) {
            parsed.forEach { drawPath(it, color, style = style) }
        }
    }
}
