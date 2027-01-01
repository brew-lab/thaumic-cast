package com.thaumiccast.android.settings

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class AppSettingsTest {
    @Test
    fun `without the setting there is no low delay to choose`() {
        assertNull(AppSettings().nextLowDelay)
        assertNull(AppSettings(lowDelay = false, lowDelayChosen = true).nextLowDelay)
    }

    @Test
    fun `low delay is on when it is first offered, and then as it was last chosen`() {
        val offered = AppSettings().offerLowDelay(true)
        assertEquals(true, offered.nextLowDelay)
        assertEquals(false, offered.copy(lowDelayChosen = false).nextLowDelay)
    }

    @Test
    fun `turning the setting on again turns low delay on again`() {
        val off = AppSettings(lowDelay = true, lowDelayChosen = false).offerLowDelay(false)
        assertNull(off.nextLowDelay)
        assertEquals(true, off.offerLowDelay(true).nextLowDelay)
    }
}
