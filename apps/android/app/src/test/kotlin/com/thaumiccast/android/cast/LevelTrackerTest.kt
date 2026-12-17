package com.thaumiccast.android.cast

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LevelTrackerTest {
    private var now = 0L
    private val sent = mutableListOf<Pair<String, Int>>()
    private val mutes = mutableListOf<Pair<String, Boolean>>()
    private val groupSent = mutableListOf<Pair<String, Int>>()
    private val groupMutes = mutableListOf<Pair<String, Boolean>>()

    /** Records what it sends, a room's own and a group set apart; [works] false refuses everything. */
    private inner class Sender(private val works: Boolean = true) : LevelSender {
        override fun setVolume(ip: String, volume: Int, group: Boolean): Boolean =
            works.also { if (it) (if (group) groupSent else sent) += ip to volume }
        override fun setMute(ip: String, muted: Boolean, group: Boolean): Boolean =
            works.also { if (it) (if (group) groupMutes else mutes) += ip to muted }
    }

    private val send = Sender()
    private val mute = send
    private val refuse = Sender(works = false)

    private fun tracker(ip: String = "10.0.0.2", level: Int? = 20) = LevelTracker { now }.apply {
        track(listOf(ip)) { false }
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
        assertFalse(t.heard("10.0.0.2", 22, null))
        assertEquals(30, t.level.volume)
        now += 1
        assertTrue(t.heard("10.0.0.2", 28, null))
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
        assertFalse(t.heard("10.0.0.9", 80, true))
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
        t.track(listOf("10.0.0.2")) { false }
        assertEquals(20, t.level.volume)
        t.track(listOf("10.0.0.3")) { false }
        assertNull(t.level.volume)
        t.heard("10.0.0.3", 12, null)
        assertEquals(12, t.level.volume)
    }

    @Test
    fun `the room list's later word on a fixed output is taken for the same room`() {
        val t = tracker(level = 20)
        t.heardMute("10.0.0.2", true)
        // A room that led a Sonos group: the list knows its output only once it plays alone.
        t.track(listOf("10.0.0.2")) { true }
        assertEquals(CastLevel("10.0.0.2", 20, fixed = true, muted = true), t.level)
        assertFalse(t.step(raise = true, send))
        t.track(listOf("10.0.0.2")) { false }
        assertTrue(t.step(raise = true, send))
    }

    @Test
    fun `a set that cannot be sent changes nothing`() {
        val t = tracker(level = 20)
        assertFalse(t.set(40, refuse))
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
        assertTrue(t.setMute(null, true, mute))
        assertTrue(t.level.muted)
        assertEquals(listOf("10.0.0.2" to true), mutes)
    }

    @Test
    fun `a mute heard just after a local mute is an echo`() {
        val t = tracker()
        t.setMute(null, true, mute)
        now += CastVolume.ECHO_MS - 1
        assertFalse(t.heardMute("10.0.0.2", false))
        assertTrue(t.level.muted)
        now += 1
        assertTrue(t.heardMute("10.0.0.2", false))
        assertFalse(t.level.muted)
    }

    @Test
    fun `a fixed output, or no room, cannot be muted`() {
        val fixed = tracker()
        fixed.heard("10.0.0.2", 20, fixed = true)
        assertFalse(fixed.setMute(null, true, mute))
        assertFalse(LevelTracker { now }.setMute(null, true, mute))
        assertTrue(mutes.isEmpty())
    }

    @Test
    fun `a mute that cannot be sent changes nothing`() {
        val t = tracker()
        assertFalse(t.setMute(null, true, refuse))
        assertFalse(t.level.muted)
    }

    @Test
    fun `a new room starts unmuted until heard`() {
        val t = tracker()
        t.heardMute("10.0.0.2", true)
        t.track(listOf("10.0.0.3")) { false }
        assertFalse(t.level.muted)
    }

    @Test
    fun `a level change while muted unmutes, after the level`() {
        val t = tracker(level = 30)
        t.heardMute("10.0.0.2", true)
        assertTrue(t.set(40, send))
        assertFalse(t.level.muted)
        assertEquals(listOf("10.0.0.2" to 40), sent)
        assertEquals(listOf("10.0.0.2" to false), mutes)
    }

    @Test
    fun `a volume key while muted unmutes too`() {
        val t = tracker(level = 30)
        t.heardMute("10.0.0.2", true)
        assertTrue(t.step(raise = true, send))
        assertTrue(t.step(raise = false, send))
        assertFalse(t.level.muted)
        assertEquals(listOf("10.0.0.2" to 32, "10.0.0.2" to 30), sent)
        assertEquals(listOf("10.0.0.2" to false), mutes)
    }

    @Test
    fun `a level change while unmuted sends no mute`() {
        val t = tracker(level = 30)
        t.set(40, send)
        assertTrue(mutes.isEmpty())
    }

    @Test
    fun `a refused level change leaves the room muted`() {
        val t = tracker(level = 30)
        t.heardMute("10.0.0.2", true)
        assertFalse(t.set(40, refuse))
        assertTrue(t.level.muted)
    }

    private val a = "10.0.0.2"
    private val b = "10.0.0.3"
    private val c = "10.0.0.4"

    /** A tracker for a cast in [ips], each heard at its level in [levels] (null: not heard). */
    private fun several(vararg levels: Pair<String, Int?>, fixed: Set<String> = emptySet()) = LevelTracker { now }.apply {
        track(levels.map { it.first }) { it in fixed }
        for ((ip, level) in levels) level?.let { heard(ip, it, null) }
    }

    @Test
    fun `the master is the rounded mean of the known levels, set through the first room`() {
        val t = several(a to 20, b to 31, c to null)
        assertEquals(CastLevel(a, 26, fixed = false, muted = false), t.level)
        assertEquals(listOf(a, b, c), t.levels.rooms.map { it.ip })
        assertTrue(t.levels.several)
    }

    @Test
    fun `the mean rounds half up, as the extension's Math round`() {
        assertEquals(26, meanVolume(listOf(CastLevel(a, 25), CastLevel(b, 26))))
        assertEquals(null, meanVolume(listOf(CastLevel(a), CastLevel(b))))
        assertEquals(20, meanVolume(listOf(CastLevel(a, 20), CastLevel(b, 90, fixed = true))))
    }

    @Test
    fun `the master is muted only when every room that can be is`() {
        assertFalse(allMuted(listOf(CastLevel(a, muted = true), CastLevel(b))))
        assertTrue(allMuted(listOf(CastLevel(a, muted = true), CastLevel(b, muted = true))))
        assertTrue(allMuted(listOf(CastLevel(a, muted = true), CastLevel(b, fixed = true))))
        assertFalse(allMuted(listOf(CastLevel(a, fixed = true))))
        assertFalse(allMuted(emptyList()))
    }

    @Test
    fun `the master is fixed only when every room is`() {
        assertFalse(several(a to 20, b to 30, fixed = setOf(b)).level.fixed)
        assertTrue(several(a to 20, b to 30, fixed = setOf(a, b)).level.fixed)
    }

    @Test
    fun `a master change is one group set, and shows the level set until changes stop`() {
        val t = several(a to 20, b to 40)
        assertTrue(t.set(50, send))
        assertEquals(listOf(a to 50), groupSent)
        assertTrue(sent.isEmpty())
        // The rooms' own levels arrive one by one: the master holds what was set.
        assertTrue(t.heard(a, 33, null))
        assertEquals(50, t.level.volume)
        assertEquals(33, t.levels.of(a)?.volume)
        now += CastVolume.ECHO_MS - 1
        assertTrue(t.heard(b, 71, null))
        assertEquals(50, t.level.volume)
        // Changes stopped long enough: the mean again.
        now += 1
        assertEquals(52, t.level.volume)
    }

    @Test
    fun `a key on several rooms steps the master`() {
        val t = several(a to 20, b to 40)
        assertTrue(t.step(raise = true, send))
        assertEquals(listOf(a to 32), groupSent)
        assertTrue(t.step(raise = true, send))
        assertEquals(listOf(a to 32, a to 34), groupSent)
    }

    @Test
    fun `each room has its own echo window`() {
        val t = several(a to 20, b to 40)
        assertTrue(t.set(30, send, ip = a))
        assertEquals(listOf(a to 30), sent)
        assertFalse(t.heard(a, 22, null))
        assertTrue(t.heard(b, 44, null))
        assertEquals(30, t.levels.of(a)?.volume)
        assertEquals(44, t.levels.of(b)?.volume)
        assertEquals(37, t.level.volume)
    }

    @Test
    fun `a master change leaves each room's reports to be taken`() {
        val t = several(a to 20, b to 40)
        t.set(50, send)
        assertTrue(t.heard(a, 40, null))
        assertTrue(t.heard(b, 60, null))
    }

    @Test
    fun `muting the master is one group mute that every room shows at once`() {
        val t = several(a to 20, b to 40, c to 10, fixed = setOf(c))
        assertTrue(t.setMute(null, true, mute))
        assertEquals(listOf(a to true), groupMutes)
        assertEquals(listOf(true, true, false), t.levels.rooms.map { it.muted })
        assertTrue(t.level.muted)
        // Each room's echo window holds.
        assertFalse(t.heardMute(b, false))
    }

    @Test
    fun `a master change while every room is muted unmutes them, after the level`() {
        val t = several(a to 20, b to 40)
        t.heardMute(a, true)
        t.heardMute(b, true)
        assertTrue(t.set(30, send))
        assertEquals(listOf(a to 30), groupSent)
        assertEquals(listOf(a to false), groupMutes)
        assertFalse(t.level.muted)
    }

    @Test
    fun `a room's own mute is its own`() {
        val t = several(a to 20, b to 40)
        assertTrue(t.setMute(b, true, mute))
        assertEquals(listOf(b to true), mutes)
        assertEquals(listOf(false, true), t.levels.rooms.map { it.muted })
        assertFalse(t.level.muted)
    }

    @Test
    fun `a room that is not in the cast cannot be set`() {
        val t = several(a to 20, b to 40)
        assertFalse(t.set(30, send, ip = c))
        assertFalse(t.setMute(c, true, mute))
        assertFalse(t.heard(c, 30, null))
    }

    @Test
    fun `rooms joining and leaving keep the others' levels, and one room left is the cast`() {
        val t = several(a to 20, b to 40)
        t.set(50, send)
        t.track(listOf(a, b, c)) { false }
        assertEquals(listOf(20, 40, null), t.levels.rooms.map { it.volume })
        t.track(listOf(b)) { false }
        assertFalse(t.levels.several)
        assertEquals(CastLevel(b, 40), t.level)
        // One room: a change is its own set, not a group set.
        t.set(42, send)
        assertEquals(listOf(b to 42), sent)
    }
}
