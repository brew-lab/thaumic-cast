package com.thaumiccast.android.rooms

import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test

/** The rooms "In use" through a cast of this phone's, told with the messages core sends. */
class RoomsTest {
    private val kitchen = "10.0.0.2"
    private val study = "10.0.0.4"

    private fun heard(message: String) = Rooms.heard(JSONObject(message))

    private fun group(uuid: String, name: String, ip: String) =
        """{"coordinatorUuid":"$uuid","coordinatorIp":"$ip","members":[{"uuid":"$uuid","zoneName":"$name","ip":"$ip"}]}"""

    /** A connection opens: neither room plays, or both do in the cast [stream] of this phone. */
    private fun connected(stream: String? = null) {
        val state = if (stream == null) "Stopped" else "Playing"
        val sessions = if (stream == null) emptyList() else listOf(kitchen, study)
        heard(
            """{"type":"INITIAL_STATE","payload":{
                "groups":[${group("K", "Kitchen", kitchen)},${group("S", "Study", study)}],
                "transportStates":{"$kitchen":"$state","$study":"$state"},
                "sessions":[${sessions.joinToString(",") { """{"streamId":"$stream","speakerIp":"$it","streamUrl":""}""" }}]}}""",
        )
    }

    private fun transport(ip: String, state: String) =
        heard("""{"category":"sonos","type":"transportState","speakerIp":"$ip","state":"$state","timestamp":1}""")

    private fun started(stream: String, ip: String) =
        heard("""{"category":"stream","type":"playbackStarted","streamId":"$stream","speakerIp":"$ip","streamUrl":"","timestamp":1}""")

    private fun stopped(stream: String, ip: String, reason: String) =
        heard("""{"category":"stream","type":"playbackStopped","streamId":"$stream","speakerIp":"$ip","reason":"$reason","timestamp":1}""")

    /** All core says as a cast is stopped: its rooms have no `playbackStopped` each. */
    private fun ended(stream: String) = heard("""{"category":"stream","type":"ended","streamId":"$stream","timestamp":1}""")

    private fun inUse(rooms: List<Room> = Rooms.list.value): List<String> = rooms.filter { it.playing }.map { it.name }

    /** Waits for the rooms named [names], and no others, to be in use: what is heard has to hold first. */
    private fun awaitInUse(vararg names: String) = runBlocking {
        withTimeout(10_000) { Rooms.list.first { inUse(it) == names.toList() } }
    }

    @Test
    fun `after a Stop, a room that something else plays in is in use again`() {
        connected()
        listOf(kitchen, study).forEach { started("one", it) }
        listOf(kitchen, study).forEach { transport(it, "Playing") }
        assertEquals(emptyList<String>(), inUse())
        ended("one")
        assertEquals(emptyList<String>(), inUse())
        transport(kitchen, "Stopped")
        transport(study, "Playing")
        assertEquals(emptyList<String>(), inUse())
        awaitInUse("Study")
    }

    @Test
    fun `a cast heard of from core's snapshot ends the same way`() {
        connected(stream = "two")
        assertEquals(emptyList<String>(), inUse())
        ended("two")
        transport(study, "Stopped")
        assertEquals(emptyList<String>(), inUse())
        awaitInUse("Kitchen")
    }

    @Test
    fun `the end of one cast says nothing of a room that another has, or that was taken from it`() {
        connected(stream = "three")
        stopped("three", study, "source_changed")
        stopped("three", kitchen, "speaker_taken_over")
        started("four", kitchen)
        ended("three")
        awaitInUse("Study")
    }

    @Test
    fun `a room that plays on is in use whatever the reason the cast left it for`() {
        for (reason in listOf("speaker_lost", "user_removed")) {
            connected(stream = reason)
            stopped(reason, study, reason)
            assertEquals(emptyList<String>(), inUse())
            awaitInUse("Study")
        }
    }
}
