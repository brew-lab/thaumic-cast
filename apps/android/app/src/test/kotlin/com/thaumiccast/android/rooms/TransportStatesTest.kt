package com.thaumiccast.android.rooms

import com.thaumiccast.android.cast.TRANSPORT_SETTLE_MS
import org.junit.Assert.assertEquals
import org.junit.Test

class TransportStatesTest {
    private val kitchen = "10.0.0.2"
    private val study = "10.0.0.4"
    private val tasks = mutableListOf<Pair<Long, () -> Unit>>()
    private var changes = 0
    private val states = TransportStates({ delayMs, task -> tasks += delayMs to task }, { changes++ })

    /** Every wait there is ends, in the order they began. */
    private fun waited() {
        val due = tasks.toList()
        tasks.clear()
        due.forEach { (_, task) -> task() }
    }

    @Test
    fun `core's snapshot counts at once, and so does the first state heard for a speaker`() {
        states.snapshot(mapOf(kitchen to "Playing"), emptyMap())
        states.heard(study, "Playing")
        assertEquals(mapOf(kitchen to "Playing", study to "Playing"), states.now())
        assertEquals(0, tasks.size)
    }

    @Test
    fun `a new state counts only once it has held`() {
        states.heard(kitchen, "Playing")
        states.heard(kitchen, "Stopped")
        assertEquals(listOf(TRANSPORT_SETTLE_MS), tasks.map { it.first })
        assertEquals("Playing", states.now()[kitchen])
        assertEquals(1, changes)
        waited()
        assertEquals("Stopped", states.now()[kitchen])
        assertEquals(2, changes)
    }

    @Test
    fun `a track change, back to the same state within the wait, changes nothing`() {
        states.heard(kitchen, "Playing")
        states.heard(kitchen, "Transitioning")
        states.heard(kitchen, "Playing")
        waited()
        assertEquals("Playing", states.now()[kitchen])
        assertEquals(1, changes)
    }

    @Test
    fun `a newer state starts the wait again, each speaker on its own`() {
        states.snapshot(mapOf(kitchen to "Playing", study to "Stopped"), emptyMap())
        states.heard(kitchen, "Transitioning")
        states.heard(study, "Playing")
        val first = tasks.toList()
        tasks.clear()
        states.heard(kitchen, "Stopped")
        first.forEach { (_, task) -> task() }
        assertEquals(mapOf(kitchen to "Playing", study to "Playing"), states.now())
        waited()
        assertEquals("Stopped", states.now()[kitchen])
    }

    @Test
    fun `a snapshot is newer than the states waiting`() {
        states.heard(kitchen, "Playing")
        states.heard(kitchen, "Stopped")
        states.snapshot(mapOf(kitchen to "Playing"), emptyMap())
        waited()
        assertEquals("Playing", states.now()[kitchen])
    }

    @Test
    fun `a speaker this phone casts to is not in use, during the cast or after a Stop`() {
        states.castStarted(kitchen, "cast")
        states.heard(kitchen, "Playing")
        assertEquals(emptyMap<String, String>(), states.now())
        // The cast's own Playing, for the moment until the speaker says it has stopped.
        states.castStopped(kitchen)
        assertEquals(emptyMap<String, String>(), states.now())
        states.heard(kitchen, "Stopped")
        assertEquals(emptyMap<String, String>(), states.now())
        waited()
        assertEquals("Stopped", states.now()[kitchen])
    }

    @Test
    fun `a speaker that plays on once the cast has left it is in use when that has held`() {
        states.castStarted(kitchen, "cast")
        states.heard(kitchen, "Playing")
        states.castStopped(kitchen)
        assertEquals(listOf(TRANSPORT_SETTLE_MS), tasks.map { it.first })
        assertEquals(emptyMap<String, String>(), states.now())
        waited()
        assertEquals("Playing", states.now()[kitchen])
    }

    @Test
    fun `what a speaker last said has to hold after the cast, and not what counted before it`() {
        states.castStarted(kitchen, "cast")
        states.heard(kitchen, "Playing")
        states.heard(kitchen, "Stopped")
        states.castStopped(kitchen)
        assertEquals(emptyMap<String, String>(), states.now())
        waited()
        assertEquals("Stopped", states.now()[kitchen])
    }

    @Test
    fun `the end of a cast is one change, whatever it played in, and none when it played in nothing`() {
        states.snapshot(mapOf(kitchen to "Playing", study to "Playing"), mapOf(kitchen to "cast", study to "cast"))
        states.castEnded("cast")
        assertEquals(1, changes)
        assertEquals(emptyMap<String, String>(), states.now())
        states.castEnded("cast")
        assertEquals(1, changes)
        waited()
        assertEquals(mapOf(kitchen to "Playing", study to "Playing"), states.now())
    }

    @Test
    fun `a cast that stops where it did not play leaves what counts there`() {
        states.heard(kitchen, "Playing")
        states.castStopped(kitchen)
        assertEquals("Playing", states.now()[kitchen])
    }

    @Test
    fun `a new connection's snapshot says which speakers the cast plays in, and forgets the last cast's`() {
        states.castStarted(kitchen, "cast")
        states.heard(kitchen, "Playing")
        states.snapshot(mapOf(study to "Playing"), mapOf(study to "cast"))
        assertEquals(emptyMap<String, String>(), states.now())
        states.castStopped(study)
        waited()
        assertEquals(mapOf(study to "Playing"), states.now())
    }
}
