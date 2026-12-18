package com.thaumiccast.android.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ScreenSwapTest {
    @Test
    fun `Settings comes in whole from the end edge while the main screen moves a little toward the start`() {
        assertEquals(0f, mainShift(0f), 1e-6f)
        assertEquals(1f, settingsShift(0f), 1e-6f)
        assertEquals(-SWAP_PARALLAX, mainShift(1f), 1e-6f)
        assertEquals(0f, settingsShift(1f), 1e-6f)
        assertEquals(-SWAP_PARALLAX / 2, mainShift(0.5f), 1e-6f)
        assertEquals(0.5f, settingsShift(0.5f), 1e-6f)
    }

    @Test
    fun `only the main screen is composed at rest on it, and only Settings at rest on Settings`() {
        assertTrue(mainComposed(0f))
        assertFalse(settingsComposed(0f, open = false))
        assertFalse(mainComposed(1f))
        assertTrue(settingsComposed(1f, open = true))
    }

    @Test
    fun `both are composed while the swap runs, and Settings from the moment it is opened`() {
        assertTrue(settingsComposed(0f, open = true))
        for (p in listOf(0.01f, 0.5f, 0.99f)) {
            assertTrue(mainComposed(p))
            assertTrue(settingsComposed(p, open = true))
            // Closing, or a back gesture let go: Settings stays until it has gone.
            assertTrue(settingsComposed(p, open = false))
        }
    }
}
