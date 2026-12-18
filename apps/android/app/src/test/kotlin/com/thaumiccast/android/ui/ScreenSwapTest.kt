package com.thaumiccast.android.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ScreenSwapTest {
    private fun assertPose(expected: ScreenPose, actual: ScreenPose) {
        assertEquals(expected.shift, actual.shift, 1e-6f)
        assertEquals(expected.alpha, actual.alpha, 1e-6f)
    }

    @Test
    fun `Settings comes in whole from the end edge while the main screen moves a little toward the start and fades`() {
        assertPose(ScreenPose(0f, 1f), mainPose(0f))
        assertPose(ScreenPose(1f, 1f), settingsPose(0f))
        assertPose(ScreenPose(-SWAP_PARALLAX, 0f), mainPose(1f))
        assertPose(ScreenPose(0f, 1f), settingsPose(1f))
        assertEquals(-SWAP_PARALLAX / 2, mainPose(0.5f).shift, 1e-6f)
        assertEquals(0.5f, mainPose(0.5f).alpha, 1e-6f)
        assertEquals(0.5f, settingsPose(0.5f).shift, 1e-6f)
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
