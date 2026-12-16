package com.thaumiccast.android.routes

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class SessionIdTest {
    @Test
    fun `each renewal gives the session an id no earlier session had`() {
        val before = SessionId.flow.value
        val first = SessionId.renew()
        val second = SessionId.renew()

        assertNotEquals(before, first)
        assertNotEquals(first, second)
        assertEquals(second, SessionId.flow.value)
    }
}
