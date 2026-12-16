package com.thaumiccast.android.cast

import com.thaumiccast.android.rooms.ChosenRoom
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CastEndTest {
    private val ours = "69f501c2-0000-4000-8000-000000000000"
    private val office = "192.168.150.23"
    private val kitchen = "192.168.150.22"

    private fun stopped(ip: String, reason: String?, streamId: String = ours): JSONObject =
        JSONObject()
            .put("category", "stream")
            .put("type", "playbackStopped")
            .put("streamId", streamId)
            .put("speakerIp", ip)
            .apply { reason?.let { put("reason", it) } }
            .put("timestamp", 1L)

    private fun ended(streamId: String = ours): JSONObject =
        JSONObject().put("category", "stream").put("type", "ended").put("streamId", streamId)

    @Test
    fun `a source change in the room the cast plays in ends it with that problem`() {
        assertEquals(CastProblem.ROOM_SOURCE_CHANGED, castEndOf(stopped(office, "source_changed"), ours, office))
    }

    @Test
    fun `another cast taking the room ends it with that problem`() {
        assertEquals(CastProblem.ROOM_TAKEN_OVER, castEndOf(stopped(office, "speaker_taken_over"), ours, office))
    }

    @Test
    fun `any other reason, or none, ends it as the room stopping`() {
        for (reason in listOf("playback_stopped", "speaker_stopped", "continuation_failed", "something_new", null)) {
            assertEquals(reason, CastProblem.ROOM_STOPPED, castEndOf(stopped(office, reason), ours, office))
        }
    }

    @Test
    fun `the room before a move, stopped by the sender, does not end it`() {
        assertNull(castEndOf(stopped(office, "user_removed"), ours, kitchen))
    }

    @Test
    fun `a move's target stopping while another room plays does not end it`() {
        // The answer to the move decides it; the room the cast plays in is the one passed.
        assertNull(castEndOf(stopped(kitchen, "playback_stopped"), ours, office))
    }

    @Test
    fun `before the first room plays, the room it starts in stopping ends it`() {
        assertEquals(CastProblem.ROOM_STOPPED, castEndOf(stopped(kitchen, "playback_stopped"), ours, kitchen))
    }

    @Test
    fun `the stream ending ends it`() {
        assertEquals(CastProblem.ROOM_STOPPED, castEndOf(ended(), ours, office))
    }

    @Test
    fun `another stream's events do not end it`() {
        assertNull(castEndOf(ended("stream-1"), ours, office))
        assertNull(castEndOf(stopped(office, "source_changed", "stream-1"), ours, office))
    }

    @Test
    fun `nothing ends it before the stream has an id`() {
        assertNull(castEndOf(ended(""), "", office))
        assertNull(castEndOf(stopped(office, "source_changed", ""), "", office))
    }

    @Test
    fun `other categories and types do not end it`() {
        val volume = JSONObject()
            .put("category", "sonos")
            .put("type", "groupVolume")
            .put("streamId", ours)
            .put("speakerIp", office)
        assertNull(castEndOf(volume, ours, office))
        assertNull(castEndOf(stopped(office, "source_changed").put("category", "sonos"), ours, office))
        assertNull(castEndOf(stopped(office, null).put("type", "playbackStarted"), ours, office))
    }
}

class StreamGoneTest {
    private val ours = "69f501c2-0000-4000-8000-000000000000"

    @Test
    fun `core refusing the move because it has no such stream means the stream is gone`() {
        assertTrue(streamGone("Stream not found: $ours", ours))
    }

    @Test
    fun `any other failure is only a failed move`() {
        assertFalse(streamGone("Stream not found: another-stream", ours))
        assertFalse(streamGone("SetAVTransportURI failed: timed out", ours))
        assertFalse(streamGone("", ours))
        assertFalse(streamGone(null, ours))
    }

    @Test
    fun `nothing is gone before the stream has an id`() {
        assertFalse(streamGone("Stream not found: ", ""))
    }
}

class CastStateEndedTest {
    private val office = ChosenRoom("RINCON_1", "Office", "192.168.150.23")

    @Test
    fun `a cast that ended with a problem keeps its room to name`() {
        CastState.starting(office)
        CastState.ended(CastProblem.ROOM_SOURCE_CHANGED, office)
        val state = CastState.flow.value
        assertEquals(CastPhase.IDLE, state.phase)
        assertEquals(office, state.room)
        assertEquals(CastProblem.ROOM_SOURCE_CHANGED, state.problem)
    }

    @Test
    fun `a cast that was stopped keeps no room`() {
        CastState.starting(office)
        CastState.ended(null, office)
        assertEquals(CastState(), CastState.flow.value)
    }

    @Test
    fun `the next cast clears the problem`() {
        CastState.ended(CastProblem.ROOM_STOPPED, office)
        CastState.starting(office)
        assertEquals(CastState(CastPhase.STARTING, office), CastState.flow.value)
    }
}
