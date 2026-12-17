package com.thaumiccast.android.core

import org.junit.Assert.assertEquals
import org.junit.Test

class AddProblemTest {
    @Test
    fun `core's codes become the problems, and any other is the last one`() {
        assertEquals(AddProblem.INVALID, AddProblem.of("invalid_ip"))
        assertEquals(AddProblem.UNREACHABLE, AddProblem.of("ip_unreachable"))
        assertEquals(AddProblem.NOT_SONOS, AddProblem.of("not_sonos_device"))
        assertEquals(AddProblem.NO_WIFI, AddProblem.of("core_not_running"))
        assertEquals(AddProblem.OTHER, AddProblem.of("save_failed"))
        assertEquals(AddProblem.OTHER, AddProblem.of(null))
    }

    @Test
    fun `a try has added its speaker only once it is answered without a problem`() {
        assertEquals(false, AddTry("192.168.1.100").added)
        assertEquals(false, AddTry("192.168.1.100", running = false, AddProblem.UNREACHABLE).added)
        assertEquals(true, AddTry("192.168.1.100", running = false).added)
    }
}
