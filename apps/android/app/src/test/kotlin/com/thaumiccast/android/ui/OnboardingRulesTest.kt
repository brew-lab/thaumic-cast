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
}
