package com.thaumiccast.android.cast

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class VolumeReportTest {
    private val ip = "192.168.150.22"

    private fun answer(type: String, payload: JSONObject): JSONObject =
        JSONObject().put("type", type).put("payload", payload)

    private fun sonos(type: String, own: Boolean = true): JSONObject =
        JSONObject().put("category", "sonos").put("type", type).put("speakerIp", ip).put("own", own)

    @Test
    fun `VOLUME_STATE reads the level from its payload and answers the command`() {
        val report = volumeReportOf(answer("VOLUME_STATE", JSONObject().put("ip", ip).put("volume", 42)))
        assertEquals(VolumeReport(ip, volume = 42, answers = true), report)
    }

    @Test
    fun `MUTE_STATE reads mute, not muted, and answers the command`() {
        val report = volumeReportOf(answer("MUTE_STATE", JSONObject().put("ip", ip).put("mute", true)))
        assertEquals(VolumeReport(ip, muted = true, answers = true), report)
        val wrongKey = volumeReportOf(answer("MUTE_STATE", JSONObject().put("ip", ip).put("muted", true)))
        assertEquals(VolumeReport(ip, muted = null, answers = true), wrongKey)
    }

    @Test
    fun `ERROR answers the command in flight and reports nothing`() {
        assertEquals(VolumeReport(answers = true), volumeReportOf(answer("ERROR", JSONObject().put("message", "x"))))
    }

    @Test
    fun `an own groupVolume reads volume and fixed and answers nothing`() {
        val report = volumeReportOf(sonos("groupVolume").put("volume", 17).put("fixed", true))
        assertEquals(VolumeReport(ip, volume = 17, fixed = true), report)
        assertEquals(VolumeReport(ip, volume = 17), volumeReportOf(sonos("groupVolume").put("volume", 17)))
    }

    @Test
    fun `an own groupMute reads muted, not mute, and answers nothing`() {
        assertEquals(VolumeReport(ip, muted = false), volumeReportOf(sonos("groupMute").put("muted", false)))
        assertEquals(VolumeReport(ip, muted = null), volumeReportOf(sonos("groupMute").put("mute", true)))
    }

    @Test
    fun `a Sonos group's level or mute, not a room's own, is ignored`() {
        assertNull(volumeReportOf(sonos("groupVolume", own = false).put("volume", 5)))
        assertNull(volumeReportOf(sonos("groupMute", own = false).put("muted", true)))
        // Core leaves `own` out, rather than false, for a group's level.
        assertNull(volumeReportOf(sonos("groupVolume").apply { remove("own") }.put("volume", 5)))
    }

    @Test
    fun `the answer to a group set is not the leading room's own level or mute`() {
        val level = VolumeReport(ip, volume = 40, answers = true)
        assertEquals(VolumeReport(answers = true), ownOf(level, VolumeCommand(ip, 40, group = true)))
        val mute = VolumeReport(ip, muted = true, answers = true)
        assertEquals(VolumeReport(answers = true), ownOf(mute, VolumeCommand.mute(ip, true, group = true)))
    }

    @Test
    fun `the answer to a room's own set or ask is its own level`() {
        val level = VolumeReport(ip, volume = 40, answers = true)
        assertEquals(level, ownOf(level, VolumeCommand(ip, 40)))
        assertEquals(level, ownOf(level, VolumeCommand(ip, null)))
        assertEquals(level, ownOf(level, null))
    }

    @Test
    fun `an own event is kept whatever is in flight`() {
        val event = VolumeReport(ip, volume = 33)
        assertEquals(event, ownOf(event, VolumeCommand(ip, 40, group = true)))
    }

    @Test
    fun `group events from another category are ignored`() {
        assertNull(volumeReportOf(sonos("groupVolume").put("category", "stream").put("volume", 5)))
    }

    @Test
    fun `a level below zero, or none, is not a level`() {
        val report = volumeReportOf(answer("VOLUME_STATE", JSONObject().put("ip", ip)))
        assertEquals(VolumeReport(ip, volume = null, answers = true), report)
        assertNull(volumeReportOf(sonos("groupVolume").put("volume", -1))?.volume)
    }

    @Test
    fun `other messages say nothing about volume`() {
        assertNull(volumeReportOf(answer("HANDSHAKE_ACK", JSONObject().put("streamId", "s"))))
        assertNull(volumeReportOf(JSONObject().put("category", "stream").put("type", "ended")))
    }
}
