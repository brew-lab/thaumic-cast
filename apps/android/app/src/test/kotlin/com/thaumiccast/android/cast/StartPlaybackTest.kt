package com.thaumiccast.android.cast

import com.thaumiccast.android.rooms.ChosenRoom
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test

class StartPlaybackTest {
    private val kitchen = ChosenRoom("RINCON_K01400", "Kitchen", "192.168.150.22")

    /** [actual] holds exactly [expected]'s keys and values, in any order. */
    private fun assertJson(expected: String, actual: JSONObject) =
        assertEquals(plain(JSONObject(expected)), plain(actual))

    /** [value] as Kotlin maps and lists, which compare by content whatever the key order. */
    private fun plain(value: Any?): Any? = when (value) {
        is JSONObject -> value.keys().asSequence().associateWith { plain(value.get(it)) }
        is JSONArray -> (0 until value.length()).map { plain(value.get(it)) }
        else -> value
    }

    @Test
    fun `START_PLAYBACK names the room by its UUID and its own IP, as the extension does`() {
        assertJson(
            """
            {
              "speakerIps": ["192.168.150.22"],
              "rooms": ["RINCON_K01400"],
              "syncSpeakers": false,
              "callId": "3",
              "startVolume": {"limit": $START_LIMIT}
            }
            """,
            startPlaybackPayload(kitchen, "3"),
        )
    }

    @Test
    fun `a room's own set and ask carry no group`() {
        val (set, setPayload) = volumeMessageOf(VolumeCommand("10.0.0.2", 40))
        assertEquals("SET_VOLUME", set)
        assertJson("""{"ip": "10.0.0.2", "volume": 40}""", setPayload)
        val (ask, askPayload) = volumeMessageOf(VolumeCommand("10.0.0.2", null))
        assertEquals("GET_VOLUME", ask)
        assertJson("""{"ip": "10.0.0.2"}""", askPayload)
        val (mute, mutePayload) = volumeMessageOf(VolumeCommand.mute("10.0.0.2", true))
        assertEquals("SET_MUTE", mute)
        assertJson("""{"ip": "10.0.0.2", "mute": true}""", mutePayload)
        val (askMute, askMutePayload) = volumeMessageOf(VolumeCommand.mute("10.0.0.2", null))
        assertEquals("GET_MUTE", askMute)
        assertJson("""{"ip": "10.0.0.2"}""", askMutePayload)
    }

    @Test
    fun `a superseded move's rooms that played, other than those kept, are strays`() {
        val results = JSONArray(
            """
            [
              {"speakerIp": "10.0.0.3", "success": true},
              {"speakerIp": "10.0.0.4", "success": false, "error": "Coordinator failed to start"},
              {"speakerIp": "10.0.0.2", "success": true},
              {"speakerIp": "10.0.0.3", "success": true},
              {"success": true}
            ]
            """,
        )
        assertEquals(listOf("10.0.0.3"), strayIps(results, setOf("10.0.0.2", "10.0.0.5")))
        assertEquals(listOf("10.0.0.3", "10.0.0.2"), strayIps(results, emptySet()))
    }

    @Test
    fun `no results means no strays`() {
        assertEquals(emptyList<String>(), strayIps(null, emptySet()))
        assertEquals(emptyList<String>(), strayIps(JSONArray(), setOf("10.0.0.2")))
    }

    @Test
    fun `a group set carries group true`() {
        val (set, payload) = volumeMessageOf(VolumeCommand("10.0.0.2", 40, group = true))
        assertEquals("SET_VOLUME", set)
        assertJson("""{"ip": "10.0.0.2", "volume": 40, "group": true}""", payload)
        val (mute, mutePayload) = volumeMessageOf(VolumeCommand.mute("10.0.0.2", false, group = true))
        assertEquals("SET_MUTE", mute)
        assertJson("""{"ip": "10.0.0.2", "mute": false, "group": true}""", mutePayload)
    }

    @Test
    fun `core has no group ask, so an ask never carries group`() {
        val (ask, payload) = volumeMessageOf(VolumeCommand("10.0.0.2", null, group = true))
        assertEquals("GET_VOLUME", ask)
        assertJson("""{"ip": "10.0.0.2"}""", payload)
    }
}
