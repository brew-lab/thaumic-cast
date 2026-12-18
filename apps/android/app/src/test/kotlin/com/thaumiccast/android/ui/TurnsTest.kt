package com.thaumiccast.android.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class TurnsTest {
    private val steps = (0..100).map { it / 100f }

    @Test
    fun `the old words are gone by 0_4 of the change and the new ones wait for half of it`() {
        assertEquals(0f, turnOut(0f), 0f)
        assertEquals(1f, turnOut(TURN_OUT_END), 1e-4f)
        assertEquals(0f, turnIn(TURN_IN_START), 0f)
        assertEquals(1f, turnIn(1f), 1e-4f)
    }

    @Test
    fun `the two never show at once`() {
        // At every frame, either the old words are gone or the new ones have not begun.
        for (t in steps) assertTrue("at $t", turnOut(t) >= 1f - 1e-4f || turnIn(t) == 0f)
    }

    @Test
    fun `each fade only moves one way`() {
        steps.zipWithNext().forEach { (a, b) ->
            assertTrue(turnOut(b) >= turnOut(a))
            assertTrue(turnIn(b) >= turnIn(a))
        }
    }

    @Test
    fun `the width eases from the old words to the new, and a full-width box keeps its width`() {
        assertEquals(100, turnWidth(100, 160, 0f))
        assertEquals(160, turnWidth(100, 160, 1f))
        assertTrue(turnWidth(100, 160, 0.5f) > 130) // --ease-effects is well past half way at half time
        for (t in steps) assertEquals(300, turnWidth(300, 300, t))
    }
}
