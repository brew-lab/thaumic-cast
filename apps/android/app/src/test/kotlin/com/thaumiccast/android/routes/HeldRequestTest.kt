package com.thaumiccast.android.routes

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class HeldRequestTest {
    @Test
    fun `an allowed cast answers the request once it is live`() {
        val held = HeldRequest()
        assertNull(held.hold(7))
        held.opened(7)
        assertEquals(HeldRequest.Step.ASKING, held.step)
        assertNull(held.answered(7, started = true))
        assertEquals(HeldRequest.Step.STARTING, held.step)
        assertEquals(7L, held.castLive())
        assertNull(held.step)
    }

    @Test
    fun `a cancelled consent fails the request and frees the switcher`() {
        val held = HeldRequest()
        held.hold(7)
        held.opened(7)
        assertEquals(7L, held.answered(7, started = false))
        assertNull(held.step)
        assertNull(held.hold(8))
    }

    @Test
    fun `a consent screen that never opens fails the request`() {
        val held = HeldRequest()
        held.hold(7)
        assertEquals(7L, held.notOpened())
    }

    @Test
    fun `an open consent screen is not taken as never opened`() {
        val held = HeldRequest()
        held.hold(7)
        held.opened(7)
        assertNull(held.notOpened())
        assertEquals(HeldRequest.Step.ASKING, held.step)
    }

    @Test
    fun `a user still choosing past the router's wait fails the request`() {
        val held = HeldRequest()
        held.hold(7)
        held.opened(7)
        assertEquals(7L, held.expire())
        assertNull(held.step)
    }

    @Test
    fun `an allowed cast that never starts fails the request`() {
        val held = HeldRequest()
        held.hold(7)
        held.opened(7)
        held.answered(7, started = true)
        assertEquals(7L, held.expire())
    }

    @Test
    fun `a newer request replaces one whose consent was left behind`() {
        val held = HeldRequest()
        held.hold(7)
        held.opened(7)
        assertEquals(7L, held.hold(8))
        assertEquals(HeldRequest.Step.OPENING, held.step)
        // The old flow's answer no longer counts.
        assertNull(held.answered(7, started = false))
        assertEquals(HeldRequest.Step.OPENING, held.step)
    }

    @Test
    fun `a consent flow started elsewhere does not move or answer the request`() {
        val held = HeldRequest()
        held.hold(7)
        held.opened(3)
        assertEquals(HeldRequest.Step.OPENING, held.step)
        assertNull(held.answered(3, started = true))
        assertEquals(HeldRequest.Step.OPENING, held.step)
    }

    @Test
    fun `a cast that went live without this request's consent does not answer it`() {
        val held = HeldRequest()
        held.hold(7)
        held.opened(7)
        assertNull(held.castLive())
        assertEquals(HeldRequest.Step.ASKING, held.step)
    }

    @Test
    fun `with nothing held there is nothing to answer`() {
        val held = HeldRequest()
        held.opened(7)
        assertNull(held.answered(7, started = false))
        assertNull(held.castLive())
        assertNull(held.notOpened())
        assertNull(held.expire())
    }
}
