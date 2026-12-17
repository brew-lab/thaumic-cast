package com.thaumiccast.android.ui

import com.thaumiccast.android.ui.VolumeLineControl.Companion.INTERACTION_COOLDOWN_MS
import com.thaumiccast.android.ui.VolumeLineControl.Companion.MUTE_DEBOUNCE_MS
import com.thaumiccast.android.ui.VolumeLineControl.Companion.VOLUME_DEBOUNCE_MS
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** A clock that only moves when told, running what falls due. */
private class FakeScheduler : Scheduler {
    var now = 0L
    private val due = mutableListOf<Triple<Long, Int, () -> Unit>>()
    private var next = 0

    override fun after(ms: Long, action: () -> Unit): Timer {
        val entry = Triple(now + ms, next++, action)
        due += entry
        return Timer { due.remove(entry) }
    }

    fun advance(ms: Long) {
        val until = now + ms
        while (true) {
            val first = due.filter { it.first <= until }.minWithOrNull(compareBy({ it.first }, { it.second })) ?: break
            due.remove(first)
            now = first.first
            first.third()
        }
        now = until
    }
}

class VolumeLineControlTest {
    private val clock = FakeScheduler()
    private val shown = mutableListOf<Int?>()
    private val sent = mutableListOf<Int>()
    private var toggles = 0
    private var accepts = true

    private fun control(initial: Int? = 20) = VolumeLineControl(initial, clock) { shown += it }.apply {
        onVolume = { sent += it; accepts }
        onMuteToggle = { toggles++ }
    }

    @Test
    fun `the slider answers at once and the speaker hears the newest level after the pause`() {
        val c = control()
        c.change(25)
        c.change(30)
        assertEquals(30, c.level)
        clock.advance(VOLUME_DEBOUNCE_MS - 1)
        assertTrue(sent.isEmpty())
        clock.advance(1)
        assertEquals(listOf(30), sent)
    }

    @Test
    fun `a report while the hand moves waits until it has been still`() {
        val c = control()
        c.change(40)
        c.external(22)
        assertEquals(40, c.level)
        clock.advance(VOLUME_DEBOUNCE_MS + INTERACTION_COOLDOWN_MS - 1)
        assertEquals(40, c.level)
        clock.advance(1)
        assertEquals(22, c.level)
    }

    @Test
    fun `a report with the hand still shows at once`() {
        val c = control()
        c.external(55)
        assertEquals(55, c.level)
        c.external(null)
        assertNull(c.level)
    }

    @Test
    fun `a held finger keeps reports waiting until it lifts and the cooldown passes`() {
        val c = control()
        c.pointerDown()
        c.change(60)
        c.pointerDown() // A drag goes on: the change's cooldown is dropped.
        clock.advance(5_000)
        c.external(33)
        assertEquals(60, c.level)
        c.pointerUp()
        clock.advance(VOLUME_DEBOUNCE_MS + INTERACTION_COOLDOWN_MS)
        assertEquals(33, c.level)
    }

    @Test
    fun `a press released without a change ends after the cooldown`() {
        val c = control()
        c.pointerDown()
        c.external(70)
        c.pointerUp()
        clock.advance(INTERACTION_COOLDOWN_MS - 1)
        assertEquals(20, c.level)
        clock.advance(1)
        assertEquals(70, c.level)
    }

    @Test
    fun `a change while muted leaves the unmute to the level's store`() {
        val c = control()
        c.muted = true
        c.change(30)
        clock.advance(VOLUME_DEBOUNCE_MS)
        assertEquals(0, toggles)
        assertEquals(listOf(30), sent)
    }

    @Test
    fun `a level the speaker could not be told goes back once the hand is still`() {
        val c = control(initial = 30)
        accepts = false
        c.change(70)
        clock.advance(VOLUME_DEBOUNCE_MS)
        assertEquals(70, c.level)
        clock.advance(INTERACTION_COOLDOWN_MS)
        assertEquals(30, c.level)
    }

    @Test
    fun `after a refusal, a level that was sent and reported stays`() {
        val c = control(initial = 30)
        accepts = false
        c.change(70)
        clock.advance(VOLUME_DEBOUNCE_MS)
        accepts = true
        c.change(50)
        clock.advance(VOLUME_DEBOUNCE_MS)
        c.external(50)
        clock.advance(INTERACTION_COOLDOWN_MS)
        assertEquals(50, c.level)
    }

    @Test
    fun `mute ignores rage taps`() {
        val c = control()
        c.toggleMute()
        c.toggleMute()
        clock.advance(MUTE_DEBOUNCE_MS - 1)
        c.toggleMute()
        assertEquals(1, toggles)
        clock.advance(1)
        c.toggleMute()
        assertEquals(2, toggles)
    }

    @Test
    fun `dispose stops a level not yet sent`() {
        val c = control()
        c.change(90)
        c.dispose()
        clock.advance(10_000)
        assertTrue(sent.isEmpty())
    }
}
