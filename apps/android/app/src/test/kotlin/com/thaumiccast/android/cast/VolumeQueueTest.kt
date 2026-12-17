package com.thaumiccast.android.cast

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class VolumeQueueTest {
    @Test
    fun `sends the first command at once`() {
        val queue = VolumeQueue()
        assertEquals(VolumeCommand("a", 10), queue.offer(VolumeCommand("a", 10)))
    }

    @Test
    fun `holds commands while one is in flight and keeps only the newest level`() {
        val queue = VolumeQueue()
        queue.offer(VolumeCommand("a", 10))
        assertNull(queue.offer(VolumeCommand("a", 12)))
        assertNull(queue.offer(VolumeCommand("a", 14)))
        assertNull(queue.offer(VolumeCommand("a", 16)))
        assertEquals(VolumeCommand("a", 16), queue.answered())
        assertNull(queue.answered())
    }

    @Test
    fun `an ask never replaces a waiting set`() {
        val queue = VolumeQueue()
        queue.offer(VolumeCommand("a", 10))
        queue.offer(VolumeCommand("a", 20))
        queue.offer(VolumeCommand("a", null))
        assertEquals(VolumeCommand("a", 20), queue.answered())
    }

    @Test
    fun `a set replaces a waiting ask`() {
        val queue = VolumeQueue()
        queue.offer(VolumeCommand("a", null))
        queue.offer(VolumeCommand("a", null))
        queue.offer(VolumeCommand("a", 30))
        assertEquals(VolumeCommand("a", 30), queue.answered())
    }

    @Test
    fun `speakers wait in the order they were first offered`() {
        val queue = VolumeQueue()
        queue.offer(VolumeCommand("a", 1))
        queue.offer(VolumeCommand("b", null))
        queue.offer(VolumeCommand("c", 3))
        queue.offer(VolumeCommand("b", 2))
        assertEquals(VolumeCommand("b", 2), queue.answered())
        assertEquals(VolumeCommand("c", 3), queue.answered())
        assertNull(queue.answered())
    }

    @Test
    fun `holding a key keeps at most one command in flight`() {
        val queue = VolumeQueue()
        var inFlight = 0
        var maxInFlight = 0
        repeat(100) { press ->
            if (queue.offer(VolumeCommand("a", press)) != null) inFlight++
            maxInFlight = maxOf(maxInFlight, inFlight)
            if (press % 10 == 9) {
                inFlight--
                if (queue.answered() != null) inFlight++
            }
        }
        assertEquals(1, maxInFlight)
    }

    @Test
    fun `an answer with nothing in flight sends nothing`() {
        assertNull(VolumeQueue().answered())
    }

    @Test
    fun `clear forgets the waiting commands and the one in flight`() {
        val queue = VolumeQueue()
        queue.offer(VolumeCommand("a", 1))
        queue.offer(VolumeCommand("a", 2))
        queue.clear()
        assertNull(queue.answered())
        assertEquals(VolumeCommand("a", 3), queue.offer(VolumeCommand("a", 3)))
    }

    @Test
    fun `a speaker's mute waits beside its level, and each keeps only its newest value`() {
        val queue = VolumeQueue()
        queue.offer(VolumeCommand("a", 10))
        queue.offer(VolumeCommand.mute("a", true))
        queue.offer(VolumeCommand("a", 20))
        queue.offer(VolumeCommand.mute("a", false))
        assertEquals(VolumeCommand("a", 0, Setting.MUTE), queue.answered())
        assertEquals(VolumeCommand("a", 20), queue.answered())
        assertNull(queue.answered())
    }

    @Test
    fun `an ask for mute never replaces a waiting mute`() {
        val queue = VolumeQueue()
        queue.offer(VolumeCommand("a", 10))
        queue.offer(VolumeCommand.mute("a", true))
        queue.offer(VolumeCommand.mute("a", null))
        assertEquals(VolumeCommand("a", 1, Setting.MUTE), queue.answered())
    }

    @Test
    fun `a group set and the room's own set on one IP wait apart, each keeping its newest`() {
        val queue = VolumeQueue()
        queue.offer(VolumeCommand("a", 1))
        queue.offer(VolumeCommand("a", 10, group = true))
        queue.offer(VolumeCommand("a", 20))
        queue.offer(VolumeCommand("a", 30, group = true))
        assertEquals(VolumeCommand("a", 30, group = true), queue.answered())
        assertEquals(VolumeCommand("a", 20), queue.answered())
        assertNull(queue.answered())
    }

    @Test
    fun `a group mute waits apart from the room's own mute`() {
        val queue = VolumeQueue()
        queue.offer(VolumeCommand("a", 1))
        queue.offer(VolumeCommand.mute("a", true, group = true))
        queue.offer(VolumeCommand.mute("a", false))
        assertEquals(VolumeCommand("a", 1, Setting.MUTE, group = true), queue.answered())
        assertEquals(VolumeCommand("a", 0, Setting.MUTE), queue.answered())
    }

    @Test
    fun `the command in flight is known until it is answered`() {
        val queue = VolumeQueue()
        assertNull(queue.inFlight)
        queue.offer(VolumeCommand("a", 10, group = true))
        queue.offer(VolumeCommand("a", null))
        assertEquals(VolumeCommand("a", 10, group = true), queue.inFlight)
        queue.answered()
        assertEquals(VolumeCommand("a", null), queue.inFlight)
        queue.answered()
        assertNull(queue.inFlight)
        queue.offer(VolumeCommand("b", 5))
        queue.clear()
        assertNull(queue.inFlight)
    }

    @Test
    fun `a room that left loses its waiting commands, and a group set moves to a room still in the cast`() {
        val queue = VolumeQueue()
        queue.offer(VolumeCommand("x", 1))
        queue.offer(VolumeCommand("a", 20))
        queue.offer(VolumeCommand("a", 30, group = true))
        queue.offer(VolumeCommand.mute("a", null))
        queue.offer(VolumeCommand("b", 40))
        queue.forget(setOf("a"), "b")
        assertEquals(VolumeCommand("b", 40), queue.answered())
        assertEquals(VolumeCommand("b", 30, group = true), queue.answered())
        assertNull(queue.answered())
    }

    @Test
    fun `a newer group set waiting on the room still in the cast is kept`() {
        val queue = VolumeQueue()
        queue.offer(VolumeCommand("x", 1))
        queue.offer(VolumeCommand("a", 30, group = true))
        queue.offer(VolumeCommand("b", 35, group = true))
        queue.forget(setOf("a"), "b")
        assertEquals(VolumeCommand("b", 35, group = true), queue.answered())
        assertNull(queue.answered())
    }

    @Test
    fun `a group set with no room left to take it is forgotten`() {
        val queue = VolumeQueue()
        queue.offer(VolumeCommand("x", 1))
        queue.offer(VolumeCommand("a", 30, group = true))
        queue.forget(setOf("a"), null)
        assertNull(queue.answered())
    }
}
