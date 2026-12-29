package com.thaumiccast.android.ui

import android.animation.ValueAnimator
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.withFrameNanos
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
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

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

/** Nanoseconds in a millisecond. */
private const val NANOS_PER_MS = 1_000_000L

/**
 * The step every Clacks shows at [nanos] on the frame clock (`System.nanoTime`), one step per
 * [stepMs]. The clock's epoch is the process's, not a Clacks', so two Clacks shown at different
 * times step on the same frames, in phase, and a Clacks that appears joins the walk where it is.
 */
internal fun clacksStepAt(nanos: Long, stepMs: Int): Int =
    Math.floorMod(nanos / (stepMs * NANOS_PER_MS), CLACKS_PATH.size.toLong()).toInt()

/**
 * The one clock every [Clacks] steps on (DESIGN.md A-clacks, §11 call 108 D6). Only one loop
 * drives it: each Clacks that is shown queues on [driver], the first runs the loop and the next
 * takes it over when that one goes, so the walk never restarts and it stops when no Clacks is
 * shown. [step] and [reduced] are State a draw reads, written only when they change.
 */
internal object ClacksClock {
    private val driver = Mutex()
    val step = mutableIntStateOf(0)
    val reduced = mutableStateOf(!ValueAnimator.areAnimatorsEnabled())

    /**
     * Sets the step for [nanos]. With Android's animations removed it does what the web does
     * under `prefers-reduced-motion`: a step per `--dur-fade-step`, four open, no squash; that is
     * checked every step, so a change in Settings lands on the next one.
     * @return the nanos at which the next step starts
     */
    private fun at(nanos: Long): Long {
        val fade = !ValueAnimator.areAnimatorsEnabled()
        val stepMs = if (fade) DsMotion.DUR_FADE_STEP else DsMotion.DUR_STEP
        reduced.value = fade
        step.intValue = clacksStepAt(nanos, stepMs)
        val stepNanos = stepMs * NANOS_PER_MS
        return (nanos / stepNanos + 1) * stepNanos
    }

    /**
     * Catches an idle clock up to now, so a Clacks that appears while none was shown draws its
     * first frame at the step the walk is at, not where it last stopped.
     */
    fun catchUp() {
        if (!driver.isLocked) at(System.nanoTime())
    }

    /**
     * Steps the clock while the caller is shown. It sleeps until the next step is due, then
     * takes that step on the frame clock, so every Clacks steps on the same vsync.
     */
    suspend fun run() {
        driver.withLock {
            while (true) {
                val next = at(withFrameNanos { it })
                delay((next - System.nanoTime() + NANOS_PER_MS - 1).coerceAtLeast(0) / NANOS_PER_MS)
            }
        }
    }
}

/**
 * The Clacks (DESIGN.md A-clacks), the only busy indicator: eight shutters, four by two, in
 * [color] (the web's `currentcolor`). A shut shutter is dimmed to `--clack-dim` and, at md,
 * squashed about its middle to `--clack-shut`. [small] fits an icon slot (`--space-1 +
 * --line-hair` cells, `--line-hair` gaps: 15 × 7) and only fades, so its footprint holds still in
 * a Button or beside a room's name; md, at the desktop density (`--space-2 + --line-bold` cells, `--space-1`
 * gaps: 30 × 14), stands beside words.
 *
 * The web's walk is discrete (`step-end`), so the [ClacksClock]'s step drives it rather than an
 * animation, and every Clacks on screen shows the same step. A Clacks keeps the clock running
 * only while the app is started: a composition outlives onStop, and a searching screen can sit
 * in the background for hours, so without the gate it would wake the phone eight times a second
 * to draw nothing; for the same reason it lets go while its screen or face is covered
 * ([LocalCovered]). Previews hold the first frame. It has no semantics: it is always shown with
 * words, which say what is busy.
 */
@Composable
internal fun Clacks(small: Boolean, color: Color, modifier: Modifier = Modifier) {
    if (!LocalInspectionMode.current) {
        val lifecycle = LocalLifecycleOwner.current.lifecycle
        val covered = LocalCovered.current
        SideEffect { if (!covered) ClacksClock.catchUp() }
        LaunchedEffect(lifecycle, covered) {
            if (!covered) lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) { ClacksClock.run() }
        }
    }
    ClacksFrame(small, color, { ClacksClock.step.intValue }, { ClacksClock.reduced.value }, modifier)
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
