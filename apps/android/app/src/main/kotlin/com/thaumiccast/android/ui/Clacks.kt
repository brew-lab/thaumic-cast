package com.thaumiccast.android.ui

import android.animation.ValueAnimator
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalInspectionMode
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSpace
import kotlinx.coroutines.delay

/**
 * Each cell's place on the snake (packages/ui snake.ts `CLACKS_PATH`): the cells are four by two
 * in reading order, and the path runs along the top row and back along the bottom one.
 */
private val CLACKS_PATH = intArrayOf(0, 1, 2, 3, 7, 6, 5, 4)

/**
 * Whether [cell] is open at [step]. Working, the head and the two behind it on the path are open
 * (snake.ts `openCells`: the `clack` keyframes hold a shutter open for 3 of 8 steps); under
 * reduced motion a shutter is open for 4 of 8 (`clack-fade` holds it full for half its run).
 */
internal fun clacksOpen(cell: Int, step: Int, reduced: Boolean): Boolean =
    Math.floorMod(step - CLACKS_PATH[cell], CLACKS_PATH.size) < if (reduced) 4 else 3

/**
 * The Clacks (DESIGN.md A-clacks), the only busy indicator: eight shutters, four by two, in
 * [color] (the web's `currentcolor`). A shut shutter is dimmed to `--clack-dim` and, at md,
 * squashed about its middle to `--clack-shut`. [small] fits an icon slot (`--space-1 +
 * --line-hair` cells, `--line-hair` gaps: 15 × 7) and only fades, so its footprint holds still in
 * a Badge or a Button; md, at the desktop density (`--space-2 + --line-bold` cells, `--space-1`
 * gaps: 30 × 14), stands beside words.
 *
 * The web's walk is discrete (`step-end`), so a step counter drives it rather than an animation.
 * With Android's animations removed it does what the web does under `prefers-reduced-motion`: a
 * step per `--dur-fade-step`, four open, no squash. That is checked every step, so a change in
 * Settings lands on the next one. The walk only runs while the app is started: a composition
 * outlives onStop, and a searching screen can sit in the background for hours, so without the
 * gate it would wake the phone eight times a second to draw nothing; for the same reason it
 * holds while its screen or face is covered ([LocalCovered]). Previews hold the first frame. It
 * has no semantics: it is always shown with words, which say what is busy.
 */
@Composable
internal fun Clacks(small: Boolean, color: Color, modifier: Modifier = Modifier) {
    var step by remember { mutableIntStateOf(0) }
    var reduced by remember { mutableStateOf(!ValueAnimator.areAnimatorsEnabled()) }
    if (!LocalInspectionMode.current) {
        val lifecycle = LocalLifecycleOwner.current.lifecycle
        val covered = LocalCovered.current
        LaunchedEffect(lifecycle, covered) {
            if (covered) return@LaunchedEffect
            lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
                while (true) {
                    reduced = !ValueAnimator.areAnimatorsEnabled()
                    delay((if (reduced) DsMotion.DUR_FADE_STEP else DsMotion.DUR_STEP).toLong())
                    step = (step + 1) % CLACKS_PATH.size
                }
            }
        }
    }
    ClacksFrame(small, color, { step }, { reduced }, modifier)
}

/**
 * One frame of the [Clacks]. [step] and [reduced] are read in the draw only, so a step redraws
 * the shutters without recomposing anything.
 */
@Composable
internal fun ClacksFrame(small: Boolean, color: Color, step: () -> Int, reduced: () -> Boolean, modifier: Modifier = Modifier) {
    val cellDp = if (small) DsSpace.s1 + DsShape.lineHair else DsSpace.s2 + DsShape.lineBold
    val gapDp = if (small) DsShape.lineHair else DsSpace.s1
    Canvas(modifier.size(cellDp * 4 + gapDp * 3, cellDp * 2 + gapDp)) {
        val cell = cellDp.toPx()
        val gap = gapDp.toPx()
        val radius = DsShape.lineHair.toPx()
        val now = step()
        val fade = reduced()
        for (i in CLACKS_PATH.indices) {
            val open = clacksOpen(i, now, fade)
            val height = if (open || small || fade) cell else cell * DsMotion.CLACK_SHUT
            drawRoundRect(
                color,
                topLeft = Offset(i % 4 * (cell + gap), i / 4 * (cell + gap) + (cell - height) / 2),
                size = Size(cell, height),
                // The web's `scale` squashes the corners with the box, so a shut shutter's
                // ends stay nearly square rather than rounding off into a dash.
                cornerRadius = CornerRadius(radius, radius * height / cell),
                alpha = if (open) 1f else DsMotion.CLACK_DIM,
            )
        }
    }
}
