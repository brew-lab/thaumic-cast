package com.thaumiccast.android.routes

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class HeldRequestTest {
    @Test
    fun `an allowed cast answers the request once it is live`() {
        val held = HeldRequest()
        assertTrue(held.hold(7))
        held.opened()
        assertEquals(HeldRequest.Step.ASKING, held.step)
        assertNull(held.answered(started = true))
        assertEquals(HeldRequest.Step.STARTING, held.step)
        assertEquals(7L, held.castLive())
        assertNull(held.step)
    }

    @Test
    fun `a cancelled consent fails the request and frees the switcher`() {
        val held = HeldRequest()
        held.hold(7)
        held.opened()
        assertEquals(7L, held.answered(started = false))
        assertNull(held.step)
        assertTrue(held.hold(8))
    }

    @Test
    fun `a consent screen that never opens fails the request`() {
        val held = HeldRequest()
        held.hold(7)
        assertEquals(7L, held.expire())
    }

    @Test
    fun `the user takes as long as they need`() {
        val held = HeldRequest()
        held.hold(7)
        held.opened()
        assertNull(held.expire())
        assertEquals(HeldRequest.Step.ASKING, held.step)
    }

    @Test
    fun `an allowed cast that never starts fails the request`() {
        val held = HeldRequest()
        held.hold(7)
        held.opened()
        held.answered(started = true)
        assertEquals(7L, held.expire())
    }

    @Test
    fun `one request at a time`() {
        val held = HeldRequest()
        held.hold(7)
        assertFalse(held.hold(8))
        assertEquals(7L, held.castLive())
    }

    @Test
    fun `with nothing held there is nothing to answer`() {
        val held = HeldRequest()
        held.opened()
        assertNull(held.answered(started = false))
        assertNull(held.castLive())
        assertNull(held.expire())
    }
}
