package com.thaumiccast.android.settings

import com.thaumiccast.android.cast.CastState
import com.thaumiccast.android.rooms.ChosenRoom
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class NextCastTest {
    private val started = AppSettings(lowDelay = false, headStartMs = 500)

    @After
    fun noCast() = CastState.stopped()

    @Test
    fun `a setting waits while it differs from the one the cast started with`() {
        val now = started.copy(headStartMs = 750)
        assertTrue(waitsForNextCast(started, now) { it.headStartMs })
        assertFalse(waitsForNextCast(started, now) { it.lowDelay })
        assertFalse(waitsForNextCast(started, started) { it.headStartMs })
    }

    @Test
    fun `nothing waits without a cast`() {
        assertFalse(waitsForNextCast(null, started) { it.headStartMs })
    }

    @Test
    fun `a cast holds what it started with until it ends`() {
        CastState.startedWith(started)
        assertNull("no cast is live", CastState.flow.value.startedWith)
        CastState.starting(listOf(ROOM))
        CastState.startedWith(started)
        CastState.rooms(listOf(ROOM), emptyList())
        assertEquals(started, CastState.flow.value.startedWith)
        CastState.stopped()
        assertNull(CastState.flow.value.startedWith)
    }

    private companion object {
        val ROOM = ChosenRoom("RINCON_1", "Office", "192.168.1.40")
    }
}
