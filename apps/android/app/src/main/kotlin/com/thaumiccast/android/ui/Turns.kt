package com.thaumiccast.android.ui

import android.animation.ValueAnimator
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.util.lerp
import com.thaumiccast.android.motion.MotionTrace
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsSpace
import kotlin.math.roundToInt
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.job

/** The share of `--dur-change` over which the words being left fade out (packages/ui morph.ts `OUT_END`). */
internal const val TURN_OUT_END = 0.4f

/** The share of `--dur-change` at which the new words start to fade in (morph.ts `IN_START`). */
internal const val TURN_IN_START = 0.5f

/**
 * How far the words being left are through their fade at [t] of the change (0 to 1): over the
 * first [TURN_OUT_END] of it, on `--ease-effects`. Their opacity is 1 less this; they rise by
 * this share of `--space-1`.
 */
internal fun turnOut(t: Float): Float = DsMotion.easeEffects.transform((t / TURN_OUT_END).coerceIn(0f, 1f))

/**
 * How far the new words are through their fade at [t] of the change: nothing before
 * [TURN_IN_START], then to 1 at the end, on `--ease-effects`. Their opacity is this; they come
 * up from this share short of `--space-1` below.
 */
internal fun turnIn(t: Float): Float =
    DsMotion.easeEffects.transform(((t - TURN_IN_START) / (1 - TURN_IN_START)).coerceIn(0f, 1f))

/** The box's inline size at [t] of the change, eased from [from] to [to] on `--ease-effects`. */
internal fun turnWidth(from: Int, to: Int, t: Float): Int = lerp(from, to, DsMotion.easeEffects.transform(t.coerceIn(0f, 1f)))

/** The point of a change at which the leaving words are [step] of the way through their fade ([turnOut]). */
internal fun turnOutAt(step: Float): Float {
    var lo = 0f
    var hi = TURN_OUT_END
    repeat(20) {
        val mid = (lo + hi) / 2
        if (turnOut(mid) < step) lo = mid else hi = mid
    }
    return (lo + hi) / 2
}

/**
 * Where the clock of a new change starts when it comes at [t] of the last ([turning] while that
 * runs): at 0 from rest. Cutting in, the words that were arriving become the ones leaving, so it
 * starts where they leave from the opacity they have reached ([turnOutAt]); or null while they
 * have not begun to show, when the words already leaving go on leaving and the clock runs on.
 */
internal fun turnRestart(t: Float, turning: Boolean): Float? = when {
    !turning -> 0f
    t <= TURN_IN_START -> null
    else -> turnOutAt(1 - turnIn(t))
}

/** A still frame of a change, for previews: from [from] to the words shown, at [at] of it. */
internal class TurnStill(val from: Any, val at: Float)

/** Holds every [Turns] whose words are of [TurnStill.from]'s class at that frame (previews only). */
internal val LocalTurnStill = staticCompositionLocalOf<TurnStill?> { null }

/**
 * Words that take turns when they change (DESIGN.md A-button "Changing state", §11 call 75):
 * over `--dur-change` the words being left fade out with a `--space-1` rise by [TURN_OUT_END]
 * of it, held where they were at [alignment], out of the flow and the accessibility tree; the
 * new ones fade in from `--space-1` below from [TURN_IN_START], so the two never show at once.
 * The box eases its inline size from the old words to the new ([turnWidth]); its block size is
 * the new words', so the line it sits on never moves. A change that cuts into another starts from
 * the live width and opacity ([turnRestart]). Neither is clipped to the box: a Button clips them
 * at its own edge. With Android's animations removed the change is instant. [content] draws
 * [words]. Debug and benchmark builds time a change under [trace] ([traceTurn]).
 */
@Composable
internal fun <T : Any> Turns(
    words: T,
    modifier: Modifier = Modifier,
    alignment: Alignment = Alignment.CenterStart,
    trace: String? = null,
    content: @Composable (T) -> Unit,
) {
    var shown by remember { mutableStateOf(words) }
    var leaving by remember { mutableStateOf<T?>(null) }
    val clock = remember { Animatable(1f) }
    // The width the box was last laid out at, and the width and point the change eases from.
    val laidOut = remember { intArrayOf(0) }
    var startWidth by remember { mutableIntStateOf(0) }
    var startAt by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(words) {
        if (!ValueAnimator.areAnimatorsEnabled()) {
            shown = words
            leaving = null
            clock.snapTo(1f)
            return@LaunchedEffect
        }
        if (words != shown) {
            if (MotionTrace.ENABLED) traceTurn(words, trace)
            val restart = turnRestart(clock.value, leaving != null)
            startWidth = laidOut[0]
            startAt = restart ?: clock.value
            if (restart != null) {
                // The clock first, so no frame shows the words now leaving at the end of the change.
                clock.snapTo(restart)
                leaving = shown
            }
            shown = words
        }
        // A change cut short whose words came back to those shown runs on to its end.
        clock.animateTo(1f, tween(((1 - clock.value) * DsMotion.DUR_CHANGE).roundToInt(), easing = LinearEasing))
        leaving = null
    }
    val still = LocalTurnStill.current?.takeIf { it.from::class == words::class }
    @Suppress("UNCHECKED_CAST")
    val from = still?.from as T? ?: leaving
    val now = if (still != null) words else shown
    // Read in layout and draw only, so a frame of the change recomposes nothing.
    val t = { if (from == null) 1f else still?.at ?: clock.value }
    Layout(
        content = {
            Box(
                Modifier.graphicsLayer {
                    val step = turnIn(t())
                    alpha = step
                    translationY = (1 - step) * DsSpace.s1.toPx()
                },
            ) { content(now) }
            from?.let {
                Box(
                    Modifier
                        .clearAndSetSemantics { }
                        .graphicsLayer {
                            val step = turnOut(t())
                            alpha = 1 - step
                            translationY = -step * DsSpace.s1.toPx()
                        },
                ) { content(it) }
            }
        },
        modifier = modifier,
    ) { measurables, constraints ->
        MotionTrace.count("turn")
        val loose = constraints.copy(minWidth = 0, minHeight = 0)
        val arriving = measurables[0].measure(loose)
        val left = measurables.getOrNull(1)?.measure(loose)
        val width = when {
            left == null -> arriving.width
            still != null -> turnWidth(left.width, arriving.width, still.at)
            else -> turnWidth(startWidth, arriving.width, (t() - startAt) / (1 - startAt))
        }.coerceIn(constraints.minWidth, constraints.maxWidth)
        laidOut[0] = width
        val height = arriving.height.coerceIn(constraints.minHeight, constraints.maxHeight)
        val box = IntSize(width, height)
        layout(width, height) {
            arriving.place(alignment.align(IntSize(arriving.width, arriving.height), box, layoutDirection))
            left?.place(alignment.align(IntSize(left.width, left.height), box, layoutDirection))
        }
    }
}

/**
 * Debug and benchmark builds time a change to [words] (MotionTrace) until its effect ends,
 * from the input it answers ([turnAnchor]): under [trace], or by default the title and button
 * words by kind; and what they turn to.
 */
private suspend fun traceTurn(words: Any, trace: String?) {
    val (kind, detail) = when (words) {
        is PageTitle -> "title" to if (words.live) "live" else "idle"
        is ButtonFace -> "button-words" to words.status.name.lowercase(java.util.Locale.ROOT)
        else -> "words" to null
    }
    val name = trace ?: kind
    val (anchor, maxAgeMs) = turnAnchor(words, name)
    val id = MotionTrace.begin(name, detail, anchor, maxAgeMs)
    currentCoroutineContext().job.invokeOnCompletion { MotionTrace.end(name, if (it == null) "done" else "cut", id) }
}

/**
 * The input a change to [words] timed as [trace] answers, and how old it may be: the Cast
 * button's "Starting…" ([CAST_WORDS]) and the "Casting" title answer the consent given, as the
 * cast's start does (CastScreen), so the time the rooms take to start is not read as the
 * screen's; the rest, such as another Button turning busy, answer a tap.
 */
internal fun turnAnchor(words: Any, trace: String): Pair<String, Long> =
    if (trace == CAST_WORDS && words is ButtonFace && words.status == ButtonStatus.BUSY || words is PageTitle && words.live) {
        "consent" to CONSENT_ANCHOR_MS
    } else {
        "tap" to 3_000L
    }
