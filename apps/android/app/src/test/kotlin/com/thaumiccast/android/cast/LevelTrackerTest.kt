package com.thaumiccast.android.cast

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LevelTrackerTest {
    private var now = 0L
    private val sent = mutableListOf<Pair<String, Int>>()
    private val send: (String, Int) -> Boolean = { ip, level -> sent += ip to level; true }
    private val mutes = mutableListOf<Pair<String, Boolean>>()
    private val mute: (String, Boolean) -> Boolean = { ip, muted -> mutes += ip to muted; true }

    private fun tracker(ip: String = "10.0.0.2", level: Int? = 20) = LevelTracker { now }.apply {
        track(ip, fixed = false)
        level?.let { heard(ip, it, null) }
    }

    @Test
    fun `a key before the level is known sends nothing`() {
        val t = tracker(level = null)
        assertFalse(t.step(raise = true, send))
        assertFalse(t.set(50, send))
        assertTrue(sent.isEmpty())
        assertFalse(t.level.adjustable)
    }

    @Test
    fun `each key press moves the level by two, within 0 to 100`() {
        val t = tracker(level = 99)
        assertTrue(t.step(raise = true, send))
        assertEquals(100, t.level.volume)
        val low = tracker(level = 1)
        assertTrue(low.step(raise = false, send))
        assertEquals(0, low.level.volume)
        val mid = tracker(level = 20)
        mid.step(raise = true, send)
        mid.step(raise = true, send)
        assertEquals(24, mid.level.volume)
        assertEquals(listOf("10.0.0.2" to 100, "10.0.0.2" to 0, "10.0.0.2" to 22, "10.0.0.2" to 24), sent)
    }

    @Test
    fun `a level heard just after a local change is an echo`() {
        val t = tracker(level = 20)
        t.set(30, send)
        now += CastVolume.ECHO_MS - 1
        t.heard("10.0.0.2", 22, null)
        assertEquals(30, t.level.volume)
        now += 1
        t.heard("10.0.0.2", 28, null)
        assertEquals(28, t.level.volume)
    }

    @Test
    fun `a change from the Sonos side shows when no local change is recent`() {
        val t = tracker(level = 20)
        now += 60_000
        t.heard("10.0.0.2", 45, null)
        assertEquals(45, t.level.volume)
    }

    @Test
    fun `another speaker's level is ignored`() {
        val t = tracker(level = 20)
        t.heard("10.0.0.9", 80, true)
        assertEquals(CastLevel("10.0.0.2", 20, false), t.level)
    }

    @Test
    fun `a fixed output cannot be set`() {
        val t = tracker(level = 20)
        t.heard("10.0.0.2", 20, fixed = true)
        assertFalse(t.step(raise = true, send))
        assertTrue(sent.isEmpty())
    }

    @Test
    fun `a new room's level is unknown until heard, and the same room keeps its level`() {
        val t = tracker(level = 20)
        t.track("10.0.0.2", fixed = false)
        assertEquals(20, t.level.volume)
        t.track("10.0.0.3", fixed = false)
        assertNull(t.level.volume)
        t.heard("10.0.0.3", 12, null)
        assertEquals(12, t.level.volume)
    }

    @Test
    fun `a set that cannot be sent changes nothing`() {
        val t = tracker(level = 20)
        assertFalse(t.set(40) { _, _ -> false })
        assertEquals(20, t.level.volume)
    }

    @Test
    fun `out of range levels are ignored`() {
        val t = tracker(level = 20)
        t.heard("10.0.0.2", 101, null)
        t.heard("10.0.0.2", -1, null)
        assertEquals(20, t.level.volume)
    }

    @Test
    fun `clear forgets the room`() {
        val t = tracker(level = 20)
        t.clear()
        assertEquals(CastLevel(), t.level)
    }

    @Test
    fun `mute is off until heard, and follows the Sonos side`() {
        val t = tracker()
        assertFalse(t.level.muted)
        t.heardMute("10.0.0.2", true)
        assertTrue(t.level.muted)
        t.heardMute("10.0.0.9", false)
        assertTrue(t.level.muted)
    }

    @Test
    fun `muting sends and shows at once, before the level is known`() {
        val t = tracker(level = null)
        assertTrue(t.setMute(true, mute))
        assertTrue(t.level.muted)
        assertEquals(listOf("10.0.0.2" to true), mutes)
    }

    @Test
    fun `a mute heard just after a local mute is an echo`() {
        val t = tracker()
        t.setMute(true, mute)
        now += CastVolume.ECHO_MS - 1
        t.heardMute("10.0.0.2", false)
        assertTrue(t.level.muted)
        now += 1
        t.heardMute("10.0.0.2", false)
        assertFalse(t.level.muted)
    }

    @Test
    fun `a fixed output, or no room, cannot be muted`() {
        val fixed = tracker()
        fixed.heard("10.0.0.2", 20, fixed = true)
        assertFalse(fixed.setMute(true, mute))
        assertFalse(LevelTracker { now }.setMute(true, mute))
        assertTrue(mutes.isEmpty())
    }

    @Test
    fun `a mute that cannot be sent changes nothing`() {
        val t = tracker()
        assertFalse(t.setMute(true) { _, _ -> false })
        assertFalse(t.level.muted)
    }

    @Test
    fun `a new room starts unmuted until heard`() {
        val t = tracker()
        t.heardMute("10.0.0.2", true)
        t.track("10.0.0.3", fixed = false)
        assertFalse(t.level.muted)
    }
}
