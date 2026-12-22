package com.thaumiccast.android.cast

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TransportWaitsTest {
    private val office = "192.168.150.23"
    private val kitchen = "192.168.150.22"

    /** A timer that fires only when told: each wait is a task and whether it was cancelled. */
    private class Timer {
        class Task(val delayMs: Long, val run: () -> Unit) {
            var cancelled = false
        }

        val tasks = mutableListOf<Task>()
        var refuse = false
        var now = 1_000_000L

        fun schedule(delayMs: Long, run: () -> Unit): (() -> Unit)? {
            if (refuse) return null
            val task = Task(delayMs, run).also { tasks += it }
            return { task.cancelled = true }
        }

        /** Fires every wait not cancelled, as the executor would once its time has passed. */
        fun fireAll() = tasks.toList().filterNot { it.cancelled }.forEach { it.run() }
    }

    private val timer = Timer()
    private val waits = TransportWaits({ timer.now }, timer::schedule)

    /** What each wait gave as it ended: the room and the state that counts, if any. */
    private val decided = mutableListOf<Pair<String, String?>>()

    private fun hear(ip: String, state: String, inCast: Boolean = true) =
        waits.heard(ip, state, inCast) { heard -> decided += ip to waits.settled(ip, heard) }

    @Test
    fun `a Stopped that holds counts once its wait ends`() {
        hear(office, TRANSPORT_STOPPED)
        assertTrue(decided.isEmpty())
        timer.fireAll()
        assertEquals(listOf(office to TRANSPORT_STOPPED), decided)
    }

    @Test
    fun `a Playing within the wait replaces the Stopped, which never counts`() {
        hear(office, TRANSPORT_STOPPED)
        hear(office, "PLAYING")
        assertTrue(timer.tasks[0].cancelled)
        timer.fireAll()
        assertEquals(listOf(office to "PLAYING"), decided)
        assertNull(transportStopOf(office, "PLAYING", setOf(office, kitchen)))
    }

    @Test
    fun `a Stopped the timer runs after it was replaced still decides nothing`() {
        hear(office, TRANSPORT_STOPPED)
        hear(office, "PLAYING")
        timer.tasks[0].run() // Cancelled too late: the task had already started.
        assertEquals(listOf(office to null), decided)
    }

    @Test
    fun `Stopped then Stopped decides once`() {
        hear(office, TRANSPORT_STOPPED)
        hear(office, TRANSPORT_STOPPED)
        timer.fireAll()
        assertEquals(listOf(office to TRANSPORT_STOPPED), decided)
    }

    @Test
    fun `each room waits on its own`() {
        hear(office, TRANSPORT_STOPPED)
        hear(kitchen, "PLAYING")
        timer.fireAll()
        assertEquals(listOf(office to TRANSPORT_STOPPED, kitchen to "PLAYING"), decided)
    }

    @Test
    fun `a Stopped heard before the room joined never counts`() {
        // Remove, then Undo: the room reports Stopped while out of the cast, joins again, and
        // no Playing comes (a follower is unsubscribed) before the wait ends.
        hear(office, TRANSPORT_STOPPED, inCast = false)
        timer.fireAll()
        assertEquals(listOf(office to null), decided)
    }

    @Test
    fun `a room that joins forgets the report waiting for it`() {
        hear(office, TRANSPORT_STOPPED, inCast = false)
        waits.joined(office) // The join answer lands within the wait.
        assertTrue(timer.tasks[0].cancelled)
        timer.tasks[0].run()
        assertEquals(listOf(office to null), decided)
    }

    @Test
    fun `a Stopped just after the join waits out the start`() {
        waits.joined(office)
        timer.now += 100
        hear(office, TRANSPORT_STOPPED)
        assertEquals(START_GRACE_MS - 100, timer.tasks.single().delayMs)
        hear(office, "Playing")
        assertEquals(TRANSPORT_SETTLE_MS, timer.tasks.last().delayMs)
    }

    @Test
    fun `a Stopped later in the cast waits only to settle`() {
        waits.joined(office)
        timer.now += START_GRACE_MS - 100
        hear(office, TRANSPORT_STOPPED)
        timer.now += 100
        hear(office, TRANSPORT_STOPPED)
        assertEquals(listOf(TRANSPORT_SETTLE_MS, TRANSPORT_SETTLE_MS), timer.tasks.map { it.delayMs })
    }

    @Test
    fun `a room that joins again gets its start afresh`() {
        waits.joined(office)
        timer.now += 60_000
        waits.joined(office)
        hear(office, TRANSPORT_STOPPED)
        hear(kitchen, TRANSPORT_STOPPED)
        assertEquals(listOf(START_GRACE_MS, TRANSPORT_SETTLE_MS), timer.tasks.map { it.delayMs })
    }

    @Test
    fun `a room the app removes within the wait decides nothing`() {
        hear(office, TRANSPORT_STOPPED)
        waits.forget(office)
        timer.tasks[0].run()
        assertEquals(listOf(office to null), decided)
    }

    @Test
    fun `a cast that stops within the wait decides nothing`() {
        hear(office, TRANSPORT_STOPPED)
        hear(kitchen, TRANSPORT_STOPPED)
        waits.clear()
        assertTrue(timer.tasks.all { it.cancelled })
        timer.tasks.forEach { it.run() }
        assertEquals(listOf(office to null, kitchen to null), decided)
    }

    @Test
    fun `a report the timer refuses is not kept`() {
        timer.refuse = true
        hear(office, TRANSPORT_STOPPED)
        assertTrue(timer.tasks.isEmpty())
        assertNull(waits.settled(office, 1))
    }
}
