package com.thaumiccast.android.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ScreenSwapTest {
    private val steps = (0..100).map { it / 100f }

    @Test
    fun `each screen slides one shift on the axis, Settings in from the end and the main screen toward the start`() {
        assertEquals(0f, mainShift(0f), 1e-6f)
        assertEquals(-1f, mainShift(1f), 1e-6f)
        assertEquals(1f, settingsShift(0f), 1e-6f)
        assertEquals(0f, settingsShift(1f), 1e-6f)
        assertEquals(-0.5f, mainShift(0.5f), 1e-6f)
    }

    @Test
    fun `the screens fade through, so the two never show at once`() {
        assertEquals(1f, mainShown(0f), 0f)
        assertEquals(0f, mainShown(SWAP_THROUGH), 0f)
        assertEquals(0f, settingsShown(SWAP_THROUGH), 0f)
        assertEquals(1f, settingsShown(1f), 0f)
        for (p in steps) assertTrue("at $p", mainShown(p) == 0f || settingsShown(p) == 0f)
    }

    @Test
    fun `a back gesture moves the swap most at its start and ends where it began`() {
        assertEquals(0f, backEasing.transform(0f), 1e-4f)
        assertEquals(1f, backEasing.transform(1f), 1e-4f)
        assertTrue(backEasing.transform(0.2f) > 0.4f)
    }

    @Test
    fun `a screen that leaves or is covered lets go of its focus, and one still shown keeps it`() {
        assertTrue(letsGoOfFocus(shown = false, hasFocus = true))
        // A back gesture given up never leaves Settings, so its field keeps the focus.
        assertFalse(letsGoOfFocus(shown = true, hasFocus = true))
        assertFalse(letsGoOfFocus(shown = false, hasFocus = false))
    }
}
