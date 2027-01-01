package com.thaumiccast.android.ui.theme

import android.hardware.display.DisplayManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.LruCache
import android.view.View
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationResult
import androidx.compose.animation.core.AnimationVector
import androidx.compose.animation.core.AnimationVector1D
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.SpringSpec
import androidx.compose.animation.core.TwoWayConverter
import androidx.compose.animation.core.VectorizedFiniteAnimationSpec
import androidx.compose.animation.core.spring
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.interaction.FocusInteraction
import androidx.compose.foundation.interaction.HoverInteraction
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.DisposableEffectResult
import androidx.compose.runtime.DisposableEffectScope
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.ImageBitmapConfig
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.colorspace.ColorSpaces
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.isOutOfBounds
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.platform.LocalView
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
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import java.util.WeakHashMap
import kotlin.coroutines.coroutineContext
import kotlin.math.PI
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

/** The colour roles of the current theme, set by [DsTheme]. */
val LocalDsColors = staticCompositionLocalOf { LightDsColors }

/** Geist 600, the heading face (DESIGN.md T-type), from packages/ui's woff2 as TTF. */
val Geist = FontFamily(Font(R.font.geist_semibold, FontWeight.SemiBold))

/**
 * Light or dark from the system setting, both always (DESIGN.md §1). Under touch a control's hit
 * area reaches `--hit-min` (44) while its box stays drawn at its size (F-size): Compose widens
 * a small control's touch bounds to the view configuration's minimum touch target, which this
 * sets to `--hit-min` in place of Android's 48. It holds the app's announcers
 * (DsAnnouncerHost), which say the messages that arrive. It notes the display's frame period,
 * for the springs ([springTo]).
 */
@Composable
fun DsTheme(content: @Composable () -> Unit) {
    val colors = if (isSystemInDarkTheme()) DarkDsColors else LightDsColors
    val platform = LocalViewConfiguration.current
    val touch = remember(platform) { DsViewConfiguration(platform) }
    val view = LocalView.current
    DisposableEffect(view) { noteFramePeriod(view) }
    CompositionLocalProvider(
        LocalDsColors provides colors,
        LocalViewConfiguration provides touch,
    ) {
        DsAnnouncerHost(content)
    }
}

/**
 * Keeps [framePeriodNanos] at [view]'s display's refresh rate, now and as it changes: a display
 * that moves between rates (60 and 120 Hz) would otherwise have a spring from rest start the
 * period it was read at in, two frames' motion on its first. From Android 16 the rate's changes
 * come only to a listener that asks for them.
 */
private fun DisposableEffectScope.noteFramePeriod(view: View): DisposableEffectResult {
    fun note() = view.display?.refreshRate?.takeIf { it > 0f }?.let { framePeriodNanos = (1e9f / it).toLong() }
    val displays = view.context.getSystemService(DisplayManager::class.java)
    val listener = object : DisplayManager.DisplayListener {
        override fun onDisplayChanged(displayId: Int) {
            if (displayId == view.display?.displayId) note()
        }

        override fun onDisplayAdded(displayId: Int) = Unit

        override fun onDisplayRemoved(displayId: Int) = Unit
    }
    note()
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.BAKLAVA) {
        displays.registerDisplayListener(
            view.context.mainExecutor,
            DisplayManager.EVENT_TYPE_DISPLAY_CHANGED or DisplayManager.EVENT_TYPE_DISPLAY_REFRESH_RATE,
            listener,
        )
    } else {
        displays.registerDisplayListener(listener, Handler(Looper.getMainLooper()))
    }
    return onDispose { displays.unregisterDisplayListener(listener) }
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
 * focus ring, which traces the current shape as a box-shadow spread does. At an end where it is
 * [joined] to another control, its rest corners are tight.
 */
@Stable
class MorphShape(
    private val rest: Dp,
    private val bevel: Dp,
    private val t: Float,
    private val spread: Dp = 0.dp,
    val joined: Joined? = null,
) : Shape {
    /** The same shape grown by [by] on every side. */
    fun spread(by: Dp): MorphShape = MorphShape(rest, bevel, t, spread + by, joined)

    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline {
        val s = with(density) { spread.toPx() }
        // A round corner's radius grows by the spread; a 45° cut by (2 - √2) of it.
        val grow = lerp(1f, 2f - sqrt(2f), t)
        fun corner(tight: Boolean): Float {
            val round = if (tight) rest * JOINED_CORNER else rest
            return (with(density) { lerp(round.toPx(), bevel.toPx(), t) } + s * grow)
                .coerceAtMost(minOf(size.width, size.height) / 2)
        }
        val start = corner(joined == Joined.START)
        val end = corner(joined == Joined.END)
        // The corners on the left, and those on the right.
        val (l, r) = if (layoutDirection == LayoutDirection.Ltr) start to end else end to start
        val k = KAPPA * (1 - t)
        val w = size.width
        val h = size.height
        val path = Path().apply {
            moveTo(l, 0f)
            lineTo(w - r, 0f)
            cubicTo(w - r + k * r, 0f, w, r - k * r, w, r)
            lineTo(w, h - r)
            cubicTo(w, h - r + k * r, w - r + k * r, h, w - r, h)
            lineTo(l, h)
            cubicTo(l - k * l, h, 0f, h - l + k * l, 0f, h - l)
            lineTo(0f, l)
            cubicTo(0f, l - k * l, l - k * l, 0f, l, 0f)
            close()
        }
        return Outline.Generic(path)
    }

    private companion object {
        /** A cubic's handle length for a quarter circle, as a fraction of the radius. */
        const val KAPPA = 0.5523f

        /** A tight corner's radius, as a fraction of the control's (packages/ui `--castbar-in`). */
        const val JOINED_CORNER = 3 / 8f
    }
}

/** The end of a control that meets another one, `--space-1` away, the two making one block (C-castbar). */
enum class Joined {
    /** Its start: the bolt, after Cast. */
    START,

    /** Its end: Cast, before the bolt. */
    END,
}

/** How near its end a spring's progress counts as there: a step too small to see on a card. */
const val PROGRESS_THRESHOLD = 0.004f

/** A critically damped spring of [stiffness] (one of DsMotion's `SPRING_*`) for a progress, 0 to 1. */
fun dsSpring(stiffness: Float): SpringSpec<Float> = spring(DsMotion.DAMPING, stiffness, PROGRESS_THRESHOLD)

/**
 * The display's frame period, kept by [DsTheme] as its refresh rate changes: how far in a spring
 * from rest starts ([springTo]).
 */
internal var framePeriodNanos = 16_666_667L

/**
 * Runs this spring to [target] on [spec], as [Animatable.animateTo] does, but with its first
 * frame showing motion. Compose plays a run from rest from its first frame, at time 0: that
 * frame shows where it already is, so what a tap starts would first move a frame late. From
 * rest, this one's first frame is where the spring is a frame period on, at [initialVelocity];
 * cutting into a run still going, it runs on from that run's last frame, as animateTo does, so
 * nothing jumps and the velocity carries. A run cut into before it drew a frame has no last
 * frame, so the run that cuts in starts a frame in, as from rest. With Android's animations
 * removed it ends on its first frame, as animateTo does.
 */
suspend fun Animatable<Float, AnimationVector1D>.springTo(
    target: Float,
    spec: FiniteAnimationSpec<Float>,
    initialVelocity: Float = velocity,
    block: (Animatable<Float, AnimationVector1D>.() -> Unit)? = null,
): AnimationResult<Float, AnimationVector1D> {
    val scale = coroutineContext[MotionDurationScale]?.scaleFactor ?: 1f
    // A run that has not drawn a frame yet leaves Compose no last frame to go on from: the run
    // that cuts into it starts at time 0, as one from rest does.
    val fromRest = !isRunning || this in undrawn
    val ahead = if (!fromRest || scale <= 0f) spec else OneFrameIn(spec, (framePeriodNanos / scale).toLong())
    val run = Any()
    undrawn[this] = run
    var drawn = false
    try {
        return animateTo(target, ahead, initialVelocity) {
            if (!drawn) {
                drawn = true
                if (undrawn[this] === run) undrawn -= this
            }
            block?.invoke(this)
        }
    } finally {
        if (undrawn[this] === run) undrawn -= this
    }
}

/**
 * The springs whose latest [springTo] run has not drawn a frame, each to that run's token: a run
 * that cuts into it replaces the token first, so the run it cancels leaves the entry be.
 */
private val undrawn = WeakHashMap<Animatable<*, *>, Any>()

/** [spec] started [shiftNanos] in: its time 0 is the spec's [shiftNanos]. */
private class OneFrameIn<T>(private val spec: FiniteAnimationSpec<T>, private val shiftNanos: Long) : FiniteAnimationSpec<T> {
    override fun <V : AnimationVector> vectorize(converter: TwoWayConverter<T, V>): VectorizedFiniteAnimationSpec<V> {
        val inner = spec.vectorize(converter)
        return object : VectorizedFiniteAnimationSpec<V> {
            override fun getValueFromNanos(playTimeNanos: Long, initialValue: V, targetValue: V, initialVelocity: V): V =
                inner.getValueFromNanos(playTimeNanos + shiftNanos, initialValue, targetValue, initialVelocity)

            override fun getVelocityFromNanos(playTimeNanos: Long, initialValue: V, targetValue: V, initialVelocity: V): V =
                inner.getVelocityFromNanos(playTimeNanos + shiftNanos, initialValue, targetValue, initialVelocity)

            override fun getDurationNanos(initialValue: V, targetValue: V, initialVelocity: V): Long =
                (inner.getDurationNanos(initialValue, targetValue, initialVelocity) - shiftNanos).coerceAtLeast(0L)

            override fun getEndVelocity(initialValue: V, targetValue: V, initialVelocity: V): V =
                inner.getEndVelocity(initialValue, targetValue, initialVelocity)
        }
    }
}

/** How far the bevel morph has come when a press let go early lets it go (DESIGN.md T-state). */
internal const val HOLD_END = 0.95f

/**
 * What a pressable control is showing, as springs read in the draw, so a frame of a press
 * recomposes nothing: the state [layer] (hover, focus or press, T-state) on `SPRING_PRESS`, and
 * the bevel [morph] (focus-visible or the press hold) on `SPRING_FAST`.
 *
 * A press shows from the finger's down ([pressFeedback]), not from the scroll's tap timeout, and
 * lets go when the finger moves into a scroll. A press let go early holds the bevel until the
 * morph has come [HOLD_END] of the way, so a quick tap plays the whole morph (DESIGN.md T-state,
 * the press hold, here ended by value). Keys and TalkBack press through the control's
 * [InteractionSource] as before.
 */
@Stable
class ControlState internal constructor() {
    private val layerSpring = Animatable(0f)
    private val morphSpring = Animatable(0f)
    private var holding by mutableStateOf(false)
    private var touchDown = false
    private var keyDown = false
    internal var hoveredNow by mutableStateOf(false)
    internal var focusedNow by mutableStateOf(false)

    /** A busy Button: it takes no new press, and the hold of the one that made it busy plays out. */
    internal var ignoring = false

    /** The state layer now, 0 at rest. Read it in the draw. */
    val layer: Float get() = layerSpring.value

    /** The bevel morph now: 0 the rest corner, 1 the bevel. Read it in the draw. */
    val morph: Float get() = morphSpring.value

    /** Focus-visible: the ring is drawn. */
    val focused: Boolean get() = focusedNow

    /** A pointer is over it, whatever else it shows (a Checkbox's ring darkens). */
    val hovered: Boolean get() = hoveredNow

    /** Pressed, or still holding the bevel of a press let go. */
    val pressed: Boolean get() = holding

    internal fun press(touch: Boolean) {
        if (ignoring) return
        if (touch) touchDown = true else keyDown = true
        holding = true
    }

    /** The touch or key press let go, or [cancelled] (a touch that became a scroll). */
    internal fun release(touch: Boolean, cancelled: Boolean, scope: CoroutineScope) {
        if (touch) touchDown = false else keyDown = false
        if (touchDown || keyDown || !holding) return
        if (cancelled) {
            holding = false
            return
        }
        scope.launch {
            snapshotFlow { morphSpring.value >= HOLD_END }.first { it }
            if (!touchDown && !keyDown) holding = false
        }
    }

    internal suspend fun drive() = coroutineScope {
        launch {
            snapshotFlow { if (holding || focusedNow) 1f else 0f }
                .collect { launch { morphSpring.springTo(it, spring(DsMotion.DAMPING, DsMotion.SPRING_FAST)) } }
        }
        snapshotFlow {
            when {
                holding -> DsMotion.LAYER_PRESS
                focusedNow -> DsMotion.LAYER_FOCUS
                hoveredNow -> DsMotion.LAYER_HOVER
                else -> 0f
            }
        }.collect { launch { layerSpring.springTo(it, spring(DsMotion.DAMPING, DsMotion.SPRING_PRESS)) } }
    }

    companion object {
        /** A disabled control: at rest, and never moves. */
        val Rest = ControlState()
    }
}

/**
 * Follows [source] (hover, focus, and presses by key or TalkBack) and drives the springs of the
 * returned [ControlState]; touches come through [pressFeedback]. Compose focuses a control only
 * from a keyboard or D-pad, never from a touch, so its focus is focus-visible. [ignorePress] (a
 * busy Button) takes no new press (A-button, §11 call 78).
 */
@Composable
fun rememberControlState(source: InteractionSource, ignorePress: Boolean = false): ControlState {
    val state = remember { ControlState() }
    state.ignoring = ignorePress
    LaunchedEffect(state) { state.drive() }
    LaunchedEffect(source) {
        val presses = mutableListOf<PressInteraction.Press>()
        source.interactions.collect { i ->
            when (i) {
                is HoverInteraction.Enter -> state.hoveredNow = true
                is HoverInteraction.Exit -> state.hoveredNow = false
                is FocusInteraction.Focus -> state.focusedNow = true
                is FocusInteraction.Unfocus -> state.focusedNow = false
                is PressInteraction.Press -> {
                    presses += i
                    state.press(touch = false)
                }
                is PressInteraction.Release -> if (presses.remove(i.press)) state.release(touch = false, cancelled = false, this)
                is PressInteraction.Cancel -> if (presses.remove(i.press)) state.release(touch = false, cancelled = true, this)
            }
        }
    }
    return state
}

/**
 * Shows a touch on [state] from the finger's down, without waiting for the scroll around to
 * rule out a scroll (Compose holds a clickable's press back 100 ms inside one): it looks on the
 * Initial pass and consumes nothing, so the click, the scroll and TalkBack act as before. The
 * press lets go when the finger lifts, and is cancelled when it leaves the control or a parent
 * takes its movement (the scroll, past its slop). Off while not [enabled].
 */
fun Modifier.pressFeedback(state: ControlState, enabled: Boolean = true): Modifier =
    if (!enabled) this else pointerInput(state) {
        coroutineScope {
            val scope = this
            awaitEachGesture {
                val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                state.press(touch = true)
                var cancelled = true
                try {
                    while (true) {
                        val change = awaitPointerEvent(PointerEventPass.Final).changes.firstOrNull { it.id == down.id } ?: break
                        if (!change.pressed) {
                            cancelled = false
                            break
                        }
                        if ((change.isConsumed && change.positionChanged()) || change.isOutOfBounds(size, extendedTouchPadding)) break
                    }
                } finally {
                    state.release(touch = true, cancelled = cancelled, scope)
                }
            }
        }
    }

private fun lerp(from: Float, to: Float, t: Float): Float = from + (to - from) * t

/** [target] on `SPRING_EFFECTS` (a change of state's colour). */
@Composable
fun animateDsColor(target: Color): State<Color> = animateColorAsState(
    targetValue = target,
    animationSpec = spring(DsMotion.DAMPING, DsMotion.SPRING_EFFECTS),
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
): Modifier = drawBehind { drawControl(shape, fill, focused, ringGap, focus) }

/**
 * A pressable control's surface ([controlSurface]) from its [state], read in the draw: its shape
 * between [rest] and [bevel] at the morph, its [fill] (which may mix in the layer), the ring on
 * focus, and an [edge] of `--line-hair` inside it when not transparent (an outline Button's).
 * A control that keeps its shape ([morphs] false: the Switch's track) stays at [rest]. One that is
 * [joined] to another has its ring drawn over that one, and a gap past it to part the two.
 */
fun Modifier.controlSurface(
    state: ControlState,
    rest: Dp,
    bevel: Dp,
    fill: () -> Color,
    ringGap: Color,
    focus: Color,
    edge: Color = Color.Transparent,
    morphs: Boolean = true,
    joined: Joined? = null,
): Modifier = drawBehind {
    val shape = MorphShape(rest, bevel, if (morphs) state.morph else 0f, joined = joined)
    drawControl(shape, fill(), state.focused, ringGap, focus)
    if (edge.alpha == 0f) return@drawBehind
    val w = DsShape.lineHair.toPx()
    val inner = shape.createOutline(Size(size.width - w, size.height - w), layoutDirection, this)
    translate(w / 2, w / 2) { drawOutline(inner, edge, style = Stroke(w)) }
}

private fun DrawScope.drawControl(shape: MorphShape, fill: Color, focused: Boolean, ringGap: Color, focus: Color) {
    drawOutline(shape.createOutline(size, layoutDirection, this), fill)
    if (!focused) return
    val bold = DsShape.lineBold
    val bands = if (shape.joined == null) listOf(ringGap, focus) else listOf(ringGap, focus, ringGap)
    bands.forEachIndexed { i, color ->
        val at = bold * (i + 0.5f)
        val s = at.toPx()
        val ring = shape.spread(at).createOutline(Size(size.width + 2 * s, size.height + 2 * s), layoutDirection, this)
        translate(-s, -s) { drawOutline(ring, color, style = Stroke(bold.toPx())) }
    }
}

/**
 * A packages/ui glyph ([DsGlyphs]) stroked in [color] at `--icon-stroke` times [weight], or, for
 * a glyph packages/ui fills (its KDoc says so), [filled] with it.
 *
 * It draws as a bitmap ([glyphMask]), never as a path: the GPU draws a small path through
 * Skia's path atlas, and the first one a run draws stalls a frame by some 30 ms while the atlas
 * is set up, the frame the rooms first appear in. Its [size] must not animate: each new size
 * rasterises and uploads a new mask, so scale it with a graphicsLayer instead. A glyph in
 * [MIRRORED] turns in a right-to-left layout.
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
    val flip = remember(paths) { paths in MIRRORED }
    // Read at draw time, so an animated colour redraws without looking the mask up again.
    val ink by rememberUpdatedState(color)
    Spacer(
        modifier.size(size).drawWithCache {
            val mask = glyphMask(paths, this.size, weight, filled)
            var tinted = Color.Unspecified
            var tint: ColorFilter? = null
            onDrawBehind {
                if (mask == null) return@onDrawBehind
                if (ink != tinted) {
                    tinted = ink
                    tint = ColorFilter.tint(ink)
                }
                scale(if (flip && layoutDirection == LayoutDirection.Rtl) -1f else 1f, 1f) {
                    drawImage(mask, colorFilter = tint)
                }
            }
        },
    )
}

/**
 * The glyphs that point along the line (the volume's sound waves), and so turn in a right-to-left
 * layout.
 */
private val MIRRORED = setOf(DsGlyphs.volume, DsGlyphs.volumeOff)

/** What decides a glyph's mask: the glyph, its size in device pixels, and how it is drawn. */
private data class GlyphKey(val paths: List<String>, val width: Int, val height: Int, val weight: Float, val filled: Boolean)

/** The glyph masks drawn so far: a few dozen glyph and size pairs make the whole app. */
private val glyphMasks = LruCache<GlyphKey, ImageBitmap>(64)

/**
 * The glyph [paths] at [size] as an alpha mask, rasterised on the CPU into a bitmap of the
 * glyph's own pixels and kept, for [Glyph] to draw tinted: the pixels a path drawn there would
 * cover, at the same antialiasing, caps and joins. Null at no size.
 */
private fun glyphMask(paths: List<String>, size: Size, weight: Float, filled: Boolean): ImageBitmap? {
    val key = GlyphKey(paths, size.width.roundToInt(), size.height.roundToInt(), weight, filled)
    if (key.width <= 0 || key.height <= 0) return null
    glyphMasks[key]?.let { return it }
    val mask = ImageBitmap(key.width, key.height, ImageBitmapConfig.Alpha8)
    val k = minOf(key.width, key.height) / 24f
    val style = if (filled) Fill else Stroke(DsMotion.ICON_STROKE * weight, cap = StrokeCap.Round, join = StrokeJoin.Round)
    CanvasDrawScope().draw(Density(1f), LayoutDirection.Ltr, Canvas(mask), Size(key.width.toFloat(), key.height.toFloat())) {
        scale(k, k, pivot = Offset.Zero) {
            paths.forEach { drawPath(PathParser().parsePathString(it).toPath(), Color.White, style = style) }
        }
    }
    glyphMasks.put(key, mask)
    return mask
}
