package com.thaumiccast.android.core

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Test

class ConnectionTest {
    private val groups = """"groups":[{"coordinatorIp":"10.0.0.2"}]"""

    private fun ConnectionState.after(message: String) = heard(JSONObject(message))

    private fun ConnectionState.afterHealth(reason: String) =
        after("""{"category":"network","type":"healthChanged","health":"degraded","reason":"$reason"}""")

    @Test
    fun `each reason core gives is a problem of its own, until core says all is well`() {
        val state = ConnectionState()
        assertEquals(ConnectionProblem.UNREACHABLE, state.afterHealth("speakers_unreachable").problem)
        assertEquals(ConnectionProblem.NOT_RESPONDING, state.afterHealth("speakers_not_responding").problem)
        assertEquals(ConnectionProblem.UPNP_OFF, state.afterHealth("speakers_upnp_disabled").problem)
        assertEquals(ConnectionProblem.NOT_RESPONDING, state.afterHealth("a reason from a later core").problem)
        val well = state.afterHealth("speakers_unreachable")
            .after("""{"category":"network","type":"healthChanged","health":"ok"}""")
        assertNull(well.problem)
    }

    @Test
    fun `the initial state carries the health too`() {
        val state = ConnectionState().after(
            """{"type":"INITIAL_STATE","payload":{"groups":[],"networkHealth":"degraded","networkHealthReason":"speakers_unreachable"}}""",
        )
        assertEquals(ConnectionProblem.UNREACHABLE, state.problem)
    }

    @Test
    fun `without Wi-Fi core calling itself well is no answer from a speaker`() {
        val state = ConnectionState(onLan = false)
        assertEquals(ConnectionProblem.NO_WIFI, state.problem)
        val started = state.after("""{"type":"INITIAL_STATE","payload":{"groups":[],"networkHealth":"ok"}}""")
        assertEquals(ConnectionProblem.NO_WIFI, started.problem)
        assertEquals(ConnectionProblem.NO_WIFI, started.afterHealth("speakers_unreachable").problem)
    }

    @Test
    fun `speakers that answer without Wi-Fi, as on the phone's hotspot, are no problem until they go`() {
        val found = ConnectionState(onLan = false).after("""{"category":"topology","type":"groupsDiscovered",$groups}""")
        assertNull(found.problem)
        assertNull(ConnectionState(onLan = false).after("""{"type":"INITIAL_STATE","payload":{$groups,"networkHealth":"ok"}}""").problem)
        val gone = found.after("""{"category":"topology","type":"groupsDiscovered","groups":[]}""")
        assertEquals(ConnectionProblem.NO_WIFI, gone.problem)
    }

    @Test
    fun `other messages change nothing`() {
        val state = ConnectionState().afterHealth("speakers_unreachable")
        assertSame(state, state.after("""{"category":"network","type":"speakerHealth","state":"low"}"""))
    }
}
