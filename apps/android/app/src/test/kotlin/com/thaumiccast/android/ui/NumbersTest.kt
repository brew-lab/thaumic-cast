package com.thaumiccast.android.ui

import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Test

class NumbersTest {
    @Test
    fun `a number is shown in the locale's digits, without grouping`() {
        assertEquals("1500", 1500.shown(Locale.ENGLISH))
        assertEquals("٣٠", 30.shown(Locale.forLanguageTag("ar-EG")))
    }
}
