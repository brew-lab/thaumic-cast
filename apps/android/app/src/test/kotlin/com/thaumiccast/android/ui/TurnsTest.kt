package com.thaumiccast.android.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TurnsTest {
    private val steps = (0..100).map { it / 100f }

    @Test
    fun `the old words are gone by 0_4 of the change and the new ones wait for half of it`() {
        assertEquals(0f, turnOut(0f), 0f)
        assertEquals(1f, turnOut(TURN_OUT_END), 1e-4f)
        assertEquals(0f, turnIn(TURN_IN_START), 0f)
        assertEquals(1f, turnIn(TURN_IN_END), 1e-4f)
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
    fun `the width goes from the old words to the new in step with the progress, and a full-width box keeps its width`() {
        assertEquals(100, turnWidth(100, 160, 0f))
        assertEquals(160, turnWidth(100, 160, 1f))
        assertEquals(130, turnWidth(100, 160, 0.5f))
        for (t in steps) assertEquals(300, turnWidth(300, 300, t))
    }

    @Test
    fun `turnOutAt finds the point of the fade the leaving words have reached`() {
        for (step in listOf(0f, 0.2f, 0.5f, 0.9f, 1f)) assertEquals(step, turnOut(turnOutAt(step)), 1e-3f)
    }

    @Test
    fun `a change from rest starts at 0`() {
        assertEquals(0f, turnRestart(1f, turning = false))
    }

    @Test
    fun `a change before the new words have shown lets the leaving ones run on`() {
        for (t in listOf(0f, 0.3f, TURN_IN_START)) assertNull(turnRestart(t, turning = true))
    }

    @Test
    fun `a change after the new words have begun to show starts them leaving from the opacity they reached`() {
        for (t in listOf(0.6f, 0.75f, 0.9f)) {
            val start = checkNotNull(turnRestart(t, turning = true))
            // Their opacity arriving at t is their opacity leaving at the new change's start.
            assertEquals(turnIn(t), 1 - turnOut(start), 1e-3f)
        }
    }

    @Test
    fun `the Casting title and the Cast button's Starting are timed from the consent, as the cast's start is`() {
        assertEquals("consent" to CONSENT_ANCHOR_MS, turnAnchor(PageTitle("Casting", live = true), "title"))
        assertEquals("consent" to CONSENT_ANCHOR_MS, turnAnchor(ButtonFace("Starting…", ButtonStatus.BUSY, null), CAST_WORDS))
        assertEquals("tap", turnAnchor(PageTitle("Cast to", live = false), "title").first)
        assertEquals("tap", turnAnchor(ButtonFace("Cast to 2 rooms", ButtonStatus.IDLE, null), CAST_WORDS).first)
    }

    @Test
    fun `another Button turning busy is timed from the tap`() {
        assertEquals("tap" to 3_000L, turnAnchor(ButtonFace("Testing…", ButtonStatus.BUSY, null), "button-words"))
    }
}
