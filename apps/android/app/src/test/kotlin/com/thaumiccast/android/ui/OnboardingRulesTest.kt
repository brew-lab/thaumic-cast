package com.thaumiccast.android.ui

import com.thaumiccast.android.ui.OnboardingStep.NETWORK
import com.thaumiccast.android.ui.OnboardingStep.READY
import com.thaumiccast.android.ui.OnboardingStep.SOUND
import com.thaumiccast.android.ui.OnboardingStep.WELCOME
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class OnboardingRulesTest {
    @Test
    fun `each permission not yet held has its step, between welcome and ready`() {
        assertEquals(listOf(WELCOME, NETWORK, SOUND, READY), stepsFor(network = false, microphone = false))
        assertEquals(listOf(WELCOME, NETWORK, READY), stepsFor(network = false, microphone = true))
        assertEquals(listOf(WELCOME, SOUND, READY), stepsFor(network = true, microphone = false))
        assertEquals(listOf(WELCOME, READY), stepsFor(network = true, microphone = true))
    }

    @Test
    fun `a permission step is held once its permission is, and welcome and ready never are`() {
        assertTrue(stepHeld(NETWORK, network = true, microphone = false))
        assertFalse(stepHeld(NETWORK, network = false, microphone = true))
        assertTrue(stepHeld(SOUND, network = false, microphone = true))
        assertFalse(stepHeld(SOUND, network = true, microphone = false))
        for (step in listOf(WELCOME, READY)) assertFalse(stepHeld(step, network = true, microphone = true))
    }

    @Test
    fun `carrying on passes over a step granted since the tour opened, and ends at ready`() {
        val steps = listOf(WELCOME, NETWORK, SOUND, READY)
        val none = { _: OnboardingStep -> false }
        assertEquals(1, stepOn(steps, 0, none))
        assertEquals(2, stepOn(steps, 0) { it == NETWORK })
        assertEquals(3, stepOn(steps, 0) { it == NETWORK || it == SOUND })
        assertNull(stepOn(steps, 3, none))
    }

    @Test
    fun `back passes over a step granted since, and leaves the app from the first`() {
        val steps = listOf(WELCOME, NETWORK, SOUND, READY)
        assertEquals(1, stepBack(steps, 2) { false })
        assertEquals(0, stepBack(steps, 2) { it == NETWORK })
        assertEquals(0, stepBack(steps, 3) { it == NETWORK || it == SOUND })
        assertNull(stepBack(steps, 0) { false })
    }

    @Test
    fun `the tile is offered from Android 13, once, and not when it is already added`() {
        val no = { false }
        val yes = { true }
        assertFalse(offersTile(32, done = no, added = no))
        assertFalse(offersTile(32, done = { error("not read below 13") }, added = no))
        assertTrue(offersTile(33, done = no, added = no))
        assertTrue(offersTile(37, done = no, added = no))
        assertFalse(offersTile(33, done = yes, added = no))
        assertFalse(offersTile(33, done = no, added = yes))
    }

    @Test
    fun `the bar stacks once skip and carry on do not fit side by side`() {
        // About 360 dp at 2.75x: "Skip the formalities" and "Carry on" at 1x, then at 2x font.
        val gap = 33
        assertTrue(barFits(skip = 440, next = 300, gap = gap, width = 880))
        assertFalse(barFits(skip = 880, next = 600, gap = gap, width = 880))
        assertTrue(barFits(skip = 400, next = 447, gap = gap, width = 880))
        assertFalse(barFits(skip = 400, next = 448, gap = gap, width = 880))
    }

    @Test
    fun `the dots keep their width through a swap, the pill passing from one step to the next`() {
        val count = 4
        for (p in listOf(0f, 0.2f, 0.5f, 0.8f, 1f)) {
            val total = (0 until count).sumOf { dotWidth(it, 1, 2, p).toDouble() }
            assertEquals(count + PILL_DOTS - 1.0, total, 1e-5)
        }
        assertEquals(PILL_DOTS, dotWidth(1, 1, 2, 0f))
        assertEquals(1f, dotWidth(2, 1, 2, 0f))
        assertEquals(1f, dotWidth(1, 1, 2, 1f))
        assertEquals(PILL_DOTS, dotWidth(2, 1, 2, 1f))
        assertEquals(1f, dotWidth(0, 1, 2, 0.5f))
        // At rest, the shown step is the pill.
        assertEquals(PILL_DOTS, dotWidth(3, 3, 3, 0f))
        assertEquals(1f, dotWidth(0, 3, 3, 0f))
    }

    @Test
    fun `dots done or shown are filled, those to come are rings, and a step passed over fills with the swap`() {
        assertEquals(1f, dotFilled(0, 2, 2, 0f))
        assertEquals(1f, dotFilled(2, 2, 2, 0f))
        assertEquals(0f, dotFilled(3, 2, 2, 0f))
        assertEquals(0.4f, dotFilled(2, 1, 2, 0.4f))
        assertEquals(0.4f, dotFilled(1, 0, 2, 0.4f))
        assertEquals(0f, dotFilled(3, 0, 2, 0.4f))
    }

    @Test
    fun `ready's disc shows the check only once nothing is missing`() {
        assertTrue(readyDone(Permit.ALLOWED, Permit.ALLOWED))
        for (missing in listOf(Permit.UNASKED, Permit.REFUSED, Permit.REFUSED_FOR_GOOD)) {
            assertFalse(readyDone(missing, Permit.ALLOWED))
            assertFalse(readyDone(Permit.ALLOWED, missing))
        }
    }

    @Test
    fun `skip fades with the step it leaves or comes with, and stays between steps that both have it`() {
        assertEquals(1f, skipShown(from = true, to = true, p = 0.5f))
        assertEquals(0f, skipShown(from = false, to = false, p = 0.5f))
        assertEquals(1f, skipShown(from = true, to = false, p = 0f))
        assertEquals(0f, skipShown(from = true, to = false, p = SWAP_THROUGH))
        assertEquals(0f, skipShown(from = false, to = true, p = SWAP_THROUGH))
        assertEquals(1f, skipShown(from = false, to = true, p = 1f))
    }
}
