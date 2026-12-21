package com.thaumiccast.android.cast

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class RoomLeftNoticeTest {
    @Test
    fun `it tells a room leaving while the main screen is out of sight`() {
        assertTrue(notifiesLeft(screenShown = false, allowed = true))
    }

    @Test
    fun `it leaves it to the cast screen's line while the main screen is in sight`() {
        assertFalse(notifiesLeft(screenShown = true, allowed = true))
    }

    @Test
    fun `it posts nothing when Android does not let the app post`() {
        assertFalse(notifiesLeft(screenShown = false, allowed = false))
        assertFalse(notifiesLeft(screenShown = true, allowed = false))
    }
}
