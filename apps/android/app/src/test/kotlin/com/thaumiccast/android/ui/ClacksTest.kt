package com.thaumiccast.android.ui

import org.junit.Assert.assertEquals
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
}
