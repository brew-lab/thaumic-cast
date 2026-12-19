package com.thaumiccast.android.ui

import com.thaumiccast.android.ui.theme.DsMotion
import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The walk against packages/ui snake.ts and the `clack` / `clack-fade` keyframes. */
class ClacksTest {
    private fun openCells(step: Int, reduced: Boolean = false) = (0 until 8).filter { clacksOpen(it, step, reduced) }

    @Test
    fun `three shutters walk the snake, the top row then back along the bottom`() {
        // snake.ts openCells for every step of one cycle (atoms.test.ts holds 1, 2 and 4).
        val cycle = listOf(
            listOf(0, 4, 5),
            listOf(0, 1, 4),
            listOf(0, 1, 2),
            listOf(1, 2, 3),
            listOf(2, 3, 7),
            listOf(3, 6, 7),
            listOf(5, 6, 7),
            listOf(4, 5, 6),
        )
        cycle.forEachIndexed { step, open ->
            assertEquals("step $step", open, openCells(step))
            assertEquals("step ${step + 8} wraps", open, openCells(step + 8))
        }
    }

    @Test
    fun `under reduced motion four shutters are open at each step`() {
        assertEquals(listOf(0, 4, 5, 6), openCells(0, reduced = true))
        assertEquals(listOf(0, 1, 2, 4), openCells(2, reduced = true))
        assertEquals(listOf(1, 2, 3, 7), openCells(4, reduced = true))
        assertEquals(listOf(3, 5, 6, 7), openCells(6, reduced = true))
    }

    @Test
    fun `the walk is the one the web's keyframes and delays draw`() {
        // Clacks.module.css: the shutter with DOM index i (from 1) sits at walk place
        // i + clamp(0, i - 4, 1) * (13 - 2i), and runs its keyframes 8 steps long, delayed by
        // (place - 9) steps. `clack` holds it open for the first 3 steps, `clack-fade` for 4.
        for (reduced in listOf(false, true)) {
            for (t in 0 until 16) {
                for (cell in 0 until 8) {
                    val i = cell + 1
                    val place = i + (i - 4).coerceIn(0, 1) * (13 - 2 * i)
                    val local = Math.floorMod(t - (place - 9), 8)
                    assertEquals("t $t cell $cell", local < if (reduced) 4 else 3, clacksOpen(cell, t, reduced))
                }
            }
        }
    }

    @Test
    fun `the clock steps on the process's epoch, so a Clacks that appears joins mid-walk`() {
        val step = 133
        val stepNanos = step * 1_000_000L
        // Shown 9 s after the epoch, not on a step boundary: 9 s is 67 whole 133 ms steps, and
        // 67 mod 8 is 3, so the walk is at step 3, not 0.
        val shown = 9_000_000_000L
        assertEquals(3, clacksStepAt(shown, step))
        // It changes exactly on each step boundary of the clock, and wraps after eight.
        val boundary = 68 * stepNanos
        assertEquals(3, clacksStepAt(boundary - 1, step))
        assertEquals(4, clacksStepAt(boundary, step))
        assertEquals(3, clacksStepAt(boundary - 1 + 8 * stepNanos, step))
    }

    @Test
    fun `a step is within a twentieth of 8, 12 and 16 frames at 60, 90 and 120 Hz`() {
        for ((hz, frames) in listOf(60 to 8, 90 to 12, 120 to 16)) {
            val exact = DsMotion.DUR_STEP * hz / 1000.0
            assertTrue("$hz Hz: $exact frames", abs(exact - frames) < 0.05)
        }
    }
}
