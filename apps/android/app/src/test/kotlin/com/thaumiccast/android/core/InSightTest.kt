package com.thaumiccast.android.core

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class InSightTest {
    @Test
    fun `an activity starting before the one it covers stops keeps the app in sight`() {
        InSight.started() // The main screen.
        InSight.started() // The capture consent, over it.
        InSight.stopped() // The main screen, covered.
        assertTrue(InSight.shown)
        InSight.stopped()
        assertFalse(InSight.shown)
    }

    @Test
    fun `a stop with nothing started leaves the app out of sight`() {
        InSight.stopped()
        InSight.started()
        assertTrue(InSight.shown)
        InSight.stopped()
        assertFalse(InSight.shown)
    }
}
