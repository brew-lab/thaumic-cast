package com.thaumiccast.android.ui

import android.animation.ValueAnimator
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.util.lerp
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsSpace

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
 * the new words', so the line it sits on never moves. [clip] clips both to the box, as a Button
 * does. With Android's animations removed the change is instant. [content] draws [words].
 */
@Composable
internal fun <T : Any> Turns(
    words: T,
    modifier: Modifier = Modifier,
    alignment: Alignment = Alignment.CenterStart,
    clip: Boolean = false,
    content: @Composable (T) -> Unit,
) {
    var shown by remember { mutableStateOf(words) }
    var leaving by remember { mutableStateOf<T?>(null) }
    val clock = remember { Animatable(1f) }
    LaunchedEffect(words) {
        if (words == shown) return@LaunchedEffect
        val animate = ValueAnimator.areAnimatorsEnabled()
        // Back to the change's start before the old words show again, so no frame shows them gone.
        if (animate) clock.snapTo(0f)
        leaving = shown
        shown = words
        if (animate) clock.animateTo(1f, tween(DsMotion.DUR_CHANGE, easing = LinearEasing))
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
        modifier = if (clip) modifier.clipToBounds() else modifier,
    ) { measurables, constraints ->
        val loose = constraints.copy(minWidth = 0, minHeight = 0)
        val arriving = measurables[0].measure(loose)
        val left = measurables.getOrNull(1)?.measure(loose)
        val width = (left?.let { turnWidth(it.width, arriving.width, t()) } ?: arriving.width)
            .coerceIn(constraints.minWidth, constraints.maxWidth)
        val height = arriving.height.coerceIn(constraints.minHeight, constraints.maxHeight)
        val box = IntSize(width, height)
        layout(width, height) {
            arriving.place(alignment.align(IntSize(arriving.width, arriving.height), box, layoutDirection))
            left?.place(alignment.align(IntSize(left.width, left.height), box, layoutDirection))
        }
    }
}
