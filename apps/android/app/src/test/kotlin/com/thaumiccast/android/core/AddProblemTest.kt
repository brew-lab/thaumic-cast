package com.thaumiccast.android.core

import org.junit.Assert.assertEquals
import org.junit.Test

class AddProblemTest {
    @Test
    fun `core's codes become the problems, and any other is the last one`() {
        assertEquals(AddProblem.INVALID, AddProblem.of("invalid_ip", null))
        assertEquals(AddProblem.UNREACHABLE, AddProblem.of("ip_unreachable", null))
        assertEquals(AddProblem.NOT_SONOS, AddProblem.of("not_sonos_device", null))
        assertEquals(AddProblem.NO_WIFI, AddProblem.of("core_not_running", null))
        assertEquals(AddProblem.OTHER, AddProblem.of("save_failed", null))
        assertEquals(AddProblem.OTHER, AddProblem.of(null, null))
    }

    @Test
    fun `without Wi-Fi, no answer is put down to that and not to the address`() {
        assertEquals(AddProblem.NO_WIFI, AddProblem.of("ip_unreachable", ConnectionProblem.NO_WIFI))
        assertEquals(AddProblem.UNREACHABLE, AddProblem.of("ip_unreachable", ConnectionProblem.UNREACHABLE))
        assertEquals(AddProblem.INVALID, AddProblem.of("invalid_ip", ConnectionProblem.NO_WIFI))
    }

    @Test
    fun `a try has added its speaker only once it is answered without a problem`() {
        assertEquals(false, AddTry("192.168.1.100").added)
        assertEquals(false, AddTry("192.168.1.100", running = false, AddProblem.UNREACHABLE).added)
        assertEquals(true, AddTry("192.168.1.100", running = false).added)
    }
}
