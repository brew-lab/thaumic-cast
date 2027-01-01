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

    private val one = setOf(office)
    private val two = setOf(office, kitchen)

    @Test
    fun `a source change in the cast's last room ends it with that problem`() {
        assertEquals(
            StreamStop.Ended(CastProblem.ROOM_SOURCE_CHANGED, office),
            castEndOf(stopped(office, "source_changed"), ours, one),
        )
    }

    @Test
    fun `another cast taking the last room ends it with that problem`() {
        assertEquals(
            StreamStop.Ended(CastProblem.ROOM_TAKEN_OVER, office),
            castEndOf(stopped(office, "speaker_taken_over"), ours, one),
        )
    }

    @Test
    fun `the last room no longer answering ends it with that problem`() {
        assertEquals(StreamStop.Ended(CastProblem.ROOM_LOST, office), castEndOf(stopped(office, "speaker_lost"), ours, one))
    }

    @Test
    fun `the companion losing its network ends it with that problem`() {
        assertEquals(StreamStop.Ended(CastProblem.NETWORK_LOST, office), castEndOf(stopped(office, "network_lost"), ours, one))
    }

    @Test
    fun `the last room not moving off UPnP ends it with that problem`() {
        assertEquals(StreamStop.Ended(CastProblem.ROOM_MOVE_FAILED, office), castEndOf(stopped(office, "move_failed"), ours, one))
    }

    @Test
    fun `a cast moved off UPnP goes on, and only its own stream's move counts`() {
        fun moved(streamId: String) =
            JSONObject().put("category", "stream").put("type", "castMoved").put("streamId", streamId)
        assertNull(castEndOf(moved(ours), ours, one))
        assertTrue(movedBy(moved(ours), ours))
        assertFalse(movedBy(moved("stream-1"), ours))
        assertFalse(movedBy(moved(""), ""))
        assertFalse(movedBy(stopped(office, "move_failed"), ours))
    }

    @Test
    fun `any other reason, or none, ends it as the room stopping`() {
        for (reason in listOf("playback_stopped", "speaker_stopped", "continuation_failed", "something_new", null)) {
            assertEquals(reason, StreamStop.Ended(CastProblem.ROOM_STOPPED, office), castEndOf(stopped(office, reason), ours, one))
        }
    }

    @Test
    fun `one of several rooms stopping leaves, and the cast carries on`() {
        assertEquals(
            StreamStop.Left(kitchen, LeftReason.SOURCE_CHANGED),
            castEndOf(stopped(kitchen, "source_changed"), ours, two),
        )
        assertEquals(
            StreamStop.Left(office, LeftReason.TAKEN_OVER),
            castEndOf(stopped(office, "speaker_taken_over"), ours, two),
        )
    }

    @Test
    fun `a leaving room's reason is core's playbackStopped reason, or other`() {
        assertEquals(LeftReason.SPEAKER_STOPPED, leftReasonOf("speaker_stopped"))
        assertEquals(LeftReason.CONTINUATION_FAILED, leftReasonOf("continuation_failed"))
        assertEquals(LeftReason.LOST, leftReasonOf("speaker_lost"))
        assertEquals(LeftReason.MOVE_FAILED, leftReasonOf("move_failed"))
        assertEquals(LeftReason.OTHER, leftReasonOf("playback_stopped"))
        assertEquals(LeftReason.OTHER, leftReasonOf(""))
        // Stopped with a room this phone removed: said by no line, as in the extension.
        assertNull(leftReasonOf("user_removed"))
    }

    @Test
    fun `a room the sender stopped, or one still joining, does not count`() {
        assertNull(castEndOf(stopped(kitchen, "user_removed"), ours, one))
        assertNull(castEndOf(stopped(kitchen, "playback_stopped"), ours, one))
        assertNull(castEndOf(stopped(kitchen, "playback_stopped"), ours, emptySet()))
    }

    @Test
    fun `the stream ending ends it, naming the room if it plays`() {
        assertEquals(StreamStop.Ended(CastProblem.ROOM_STOPPED, null), castEndOf(ended(), ours, two))
        assertEquals(
            StreamStop.Ended(CastProblem.ROOM_STOPPED, office),
            castEndOf(ended().put("speakerIp", office), ours, two),
        )
    }

    @Test
    fun `another stream's events do not end it`() {
        assertNull(castEndOf(ended("stream-1"), ours, one))
        assertNull(castEndOf(stopped(office, "source_changed", "stream-1"), ours, one))
    }

    @Test
    fun `nothing ends it before the stream has an id`() {
        assertNull(castEndOf(ended(""), "", one))
        assertNull(castEndOf(stopped(office, "source_changed", ""), "", one))
    }

    @Test
    fun `other categories and types do not end it`() {
        val volume = JSONObject()
            .put("category", "sonos")
            .put("type", "groupVolume")
            .put("streamId", ours)
            .put("speakerIp", office)
        assertNull(castEndOf(volume, ours, one))
        assertNull(castEndOf(stopped(office, "source_changed").put("category", "sonos"), ours, one))
        assertNull(castEndOf(stopped(office, null).put("type", "playbackStarted"), ours, one))
    }
}

class TransportStopTest {
    private val office = "192.168.150.23"
    private val kitchen = "192.168.150.22"
    private val one = setOf(office)
    private val two = setOf(office, kitchen)

    private fun transport(ip: String?, state: String?, category: String = "sonos"): JSONObject =
        JSONObject()
            .put("category", category)
            .put("type", "transportState")
            .apply { ip?.let { put("speakerIp", it) } }
            .apply { state?.let { put("state", it) } }
            .put("timestamp", 1L)

    @Test
    fun `core's transport broadcast gives the room and its state`() {
        assertEquals(office to "Stopped", transportOf(transport(office, "Stopped")))
        assertEquals(kitchen to "PAUSED_PLAYBACK", transportOf(transport(kitchen, "PAUSED_PLAYBACK")))
    }

    @Test
    fun `anything else, or a report missing its room or state, is no transport report`() {
        assertNull(transportOf(transport(office, "Stopped", category = "stream")))
        assertNull(transportOf(transport(null, "Stopped")))
        assertNull(transportOf(transport(office, null)))
        assertNull(transportOf(transport(office, "Stopped").put("type", "groupVolume")))
    }

    @Test
    fun `one of several rooms that stays stopped leaves, and the cast carries on`() {
        assertEquals(
            StreamStop.Left(office, LeftReason.SPEAKER_STOPPED),
            transportStopOf(office, TRANSPORT_STOPPED, two),
        )
    }

    @Test
    fun `the last room staying stopped ends the cast as the room stopping`() {
        assertEquals(
            StreamStop.Ended(CastProblem.ROOM_STOPPED, office),
            transportStopOf(office, TRANSPORT_STOPPED, one),
        )
    }

    @Test
    fun `it means what core's playbackStopped with speaker_stopped means`() {
        for (playing in listOf(one, two, setOf(kitchen))) {
            val core = JSONObject()
                .put("category", "stream")
                .put("type", "playbackStopped")
                .put("streamId", "s")
                .put("speakerIp", office)
                .put("reason", "speaker_stopped")
            assertEquals(castEndOf(core, "s", playing), transportStopOf(office, TRANSPORT_STOPPED, playing))
        }
    }

    @Test
    fun `a paused room stays in the cast, as do playing and loading ones`() {
        for (state in listOf(TRANSPORT_PAUSED, "Playing", "Transitioning", "something_new")) {
            assertNull(state, transportStopOf(office, state, one))
            assertNull(state, transportStopOf(office, state, two))
        }
    }

    @Test
    fun `a room the cast does not play in, such as one joining or one being stopped, does not count`() {
        assertNull(transportStopOf(kitchen, TRANSPORT_STOPPED, one))
        assertNull(transportStopOf(office, TRANSPORT_STOPPED, emptySet()))
    }

    @Test
    fun `the wait is the extension's`() {
        assertEquals(500L, TRANSPORT_SETTLE_MS)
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
    private val kitchen = ChosenRoom("RINCON_2", "Kitchen", "192.168.150.22")

    @Test
    fun `a cast that ended with a problem keeps its room to name`() {
        CastState.starting(listOf(office))
        CastState.ended(CastProblem.ROOM_SOURCE_CHANGED, listOf(office))
        val state = CastState.flow.value
        assertEquals(CastPhase.IDLE, state.phase)
        assertEquals(listOf(office), state.rooms)
        assertEquals(CastProblem.ROOM_SOURCE_CHANGED, state.problem)
    }

    @Test
    fun `a cast that was stopped keeps no room`() {
        CastState.starting(listOf(office))
        CastState.ended(null, listOf(office))
        assertEquals(CastState(), CastState.flow.value)
    }

    @Test
    fun `the next cast clears the problem, and its rooms join`() {
        CastState.ended(CastProblem.ROOM_STOPPED, listOf(office))
        CastState.starting(listOf(office, kitchen))
        assertEquals(CastState(CastPhase.STARTING, joining = listOf(office, kitchen)), CastState.flow.value)
    }

    @Test
    fun `the cast plays from its first room, and keeps playing`() {
        CastState.starting(listOf(office, kitchen))
        CastState.rooms(emptyList(), listOf(office, kitchen))
        assertEquals(CastPhase.STARTING, CastState.flow.value.phase)
        CastState.rooms(listOf(office), listOf(kitchen))
        assertEquals(CastState(CastPhase.PLAYING, listOf(office), listOf(kitchen)), CastState.flow.value)
        assertTrue(CastState.flow.value.has(kitchen.id))
        CastState.rooms(listOf(office), emptyList())
        assertFalse(CastState.flow.value.has(kitchen.id))
        CastState.ended(null, emptyList())
    }

    @Test
    fun `a note shows while the cast lives, and goes with it`() {
        CastState.starting(listOf(office))
        CastState.rooms(listOf(office, kitchen), emptyList())
        val note = CastNote.Left(kitchen, LeftReason.SOURCE_CHANGED)
        CastState.note(note)
        assertEquals(note, CastState.flow.value.note)
        CastState.ended(null, emptyList())
        CastState.note(note)
        assertNull(CastState.flow.value.note)
    }

    @Test
    fun `a note's X clears that note, and not one that took its place`() {
        CastState.starting(listOf(office))
        CastState.rooms(listOf(office, kitchen), emptyList())
        val left = CastNote.Left(kitchen, LeftReason.LOST)
        CastState.note(left)
        CastState.dismissNote(left)
        assertNull(CastState.flow.value.note)
        val still = CastNote.StillPlaying(office)
        CastState.note(left)
        CastState.note(still)
        CastState.dismissNote(left)
        assertEquals(still, CastState.flow.value.note)
        CastState.ended(null, emptyList())
    }

    @Test
    fun `a cast that ended in every room keeps them all to name`() {
        CastState.starting(listOf(office, kitchen))
        CastState.ended(CastProblem.ROOM_STOPPED, listOf(office, kitchen))
        assertEquals(listOf(office, kitchen), CastState.flow.value.rooms)
    }

    @Test
    fun `the next action clears a removal's line, and no other`() {
        CastState.starting(listOf(office))
        CastState.rooms(listOf(office, kitchen), emptyList())
        CastState.note(CastNote.Removed(kitchen, 20))
        CastState.dismissRemoved()
        assertNull(CastState.flow.value.note)
        val still = CastNote.StillPlaying(kitchen)
        CastState.note(still)
        CastState.dismissRemoved()
        assertEquals(still, CastState.flow.value.note)
        CastState.ended(null, emptyList())
    }

    @Test
    fun `a joining room keeps the level it was asked to start at`() {
        CastState.starting(listOf(office))
        CastState.rooms(listOf(office), listOf(kitchen), mapOf(kitchen.id to 12))
        assertEquals(mapOf(kitchen.id to 12), CastState.flow.value.joinLevels)
        CastState.ended(null, emptyList())
    }

    @Test
    fun `a cast keeps the low delay and the head start it started with until it ends`() {
        CastState.headStart(500)
        assertNull("no cast is live", CastState.flow.value.headStartMs)
        CastState.starting(listOf(office), lowDelay = true)
        CastState.headStart(500)
        CastState.rooms(listOf(office), listOf(kitchen))
        CastState.rooms(listOf(kitchen), emptyList())
        assertTrue(CastState.flow.value.lowDelay)
        assertEquals(500, CastState.flow.value.headStartMs)
        CastState.ended(null, emptyList())
        assertFalse(CastState.flow.value.lowDelay)
        assertNull(CastState.flow.value.headStartMs)
    }

    @Test
    fun `a cast called off takes the place of why the last one ended, until its X`() {
        CastState.ended(CastProblem.CAST_FAILED, listOf(office))
        CastState.calledOff()
        assertEquals(CastState(problem = CastProblem.CALLED_OFF), CastState.flow.value)
        CastState.dismissEnded()
        assertEquals(CastState(), CastState.flow.value)
    }

    @Test
    fun `the next cast clears a cast called off, and a live cast is never called off`() {
        CastState.calledOff()
        CastState.starting(listOf(office))
        assertNull(CastState.flow.value.problem)
        CastState.calledOff()
        assertEquals(CastState(CastPhase.STARTING, joining = listOf(office)), CastState.flow.value)
        CastState.ended(null, emptyList())
    }
}
