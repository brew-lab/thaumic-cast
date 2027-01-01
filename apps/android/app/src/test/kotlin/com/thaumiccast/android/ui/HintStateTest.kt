package com.thaumiccast.android.ui

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class HintStateTest {
    private val hint = HintState()

    /** A tap on the toggle: it goes down there, which the screen hears next, and comes up. */
    private fun tapToggle() {
        hint.down()
        hint.downAnywhere()
        hint.show()
    }

    @Test
    fun `a tap on the toggle shows it, and the next one leaves it there`() {
        assertFalse(hint.shown)
        tapToggle()
        assertTrue(hint.shown)
        hint.down()
        hint.downAnywhere()
        assertTrue("it stays while the finger is down", hint.shown)
        hint.show()
        assertTrue(hint.shown)
    }

    @Test
    fun `a touch anywhere else ends it`() {
        tapToggle()
        hint.downAnywhere()
        assertFalse(hint.shown)
    }
}
