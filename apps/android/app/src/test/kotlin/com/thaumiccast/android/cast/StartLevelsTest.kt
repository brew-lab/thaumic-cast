package com.thaumiccast.android.cast

import com.thaumiccast.android.rooms.ChosenRoom
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * packages/protocol's stream.test.ts for `plannedStartLevel`, the levels set by hand, and how an
 * Intent carries them.
 */
class StartLevelsTest {
    @Test
    fun `a room above the limit is turned down to it, and none is turned up`() {
        assertEquals(30, plannedStartLevel(72, 30, null))
        assertEquals(10, plannedStartLevel(10, 30, null))
        assertEquals(30, plannedStartLevel(30, 30, null))
    }

    @Test
    fun `a level not known yet has no start until Cast`() {
        assertNull(plannedStartLevel(null, 30, null))
        assertNull(plannedStartLevel(null, null, null))
    }

    @Test
    fun `a level set by hand wins, above the limit, with the level not known, and at 0`() {
        assertEquals(45, plannedStartLevel(20, 30, 45))
        assertEquals(45, plannedStartLevel(null, 30, 45))
        assertEquals(0, plannedStartLevel(20, 30, 0))
    }

    @Test
    fun `with the limit off a room starts where it is`() {
        assertEquals(90, plannedStartLevel(90, null, null))
    }

    @Test
    fun `a cast gets the levels of its own rooms only, 0 included`() {
        val starts = StartLevels()
        starts["K"] = 0
        starts["O"] = 24
        assertEquals(mapOf("K" to 0), starts.levelsFor(listOf("K", "L")))
        assertEquals(emptyMap<String, Int>(), starts.levelsFor(emptyList()))
    }

    @Test
    fun `the last level set by hand for a room stands`() {
        val starts = StartLevels()
        starts["K"] = 40
        starts["K"] = 45
        assertEquals(45, starts["K"])
        assertNull(starts["O"])
    }

    @Test
    fun `a slider opens and shuts, and each room has its own`() {
        val starts = StartLevels()
        starts.toggle("K")
        starts.toggle("O")
        starts.toggle("K")
        assertFalse(starts.isOpen("K"))
        assertTrue(starts.isOpen("O"))
    }

    @Test
    fun `forgetting leaves no level and no open slider`() {
        val starts = StartLevels(mapOf("K" to 18), listOf("K"))
        assertEquals(18, starts["K"])
        assertTrue(starts.isOpen("K"))
        starts.clear()
        assertNull(starts["K"])
        assertFalse(starts.isOpen("K"))
    }

    @Test
    fun `a cast that played uses up the levels for the next one, however it ends`() {
        val kitchen = ChosenRoom("K", "Kitchen", "10.0.0.2")
        for (end in listOf(CastState::stopped, { CastState.ended(CastProblem.ROOM_STOPPED, listOf(kitchen)) })) {
            StartLevels.next["K"] = 70
            StartLevels.next.toggle("K")
            CastState.starting(listOf(kitchen), StartLevels.next.levelsFor(listOf("K")))
            CastState.rooms(listOf(kitchen), emptyList())
            // The picker shows it still as it leaves.
            assertEquals(70, StartLevels.next["K"])
            end()
            assertNull(StartLevels.next["K"])
            assertFalse(StartLevels.next.isOpen("K"))
        }
    }

    @Test
    fun `a cast that never played, or was called off, leaves the levels for Cast again`() {
        val kitchen = ChosenRoom("K", "Kitchen", "10.0.0.2")
        StartLevels.next["K"] = 5
        CastState.calledOff()
        CastState.starting(listOf(kitchen))
        CastState.ended(CastProblem.PLAYBACK_FAILED, emptyList())
        CastState.starting(listOf(kitchen))
        CastState.stopped()
        assertEquals(5, StartLevels.next["K"])
        StartLevels.next.clear()
    }

    @Test
    fun `levels come back as they were sent`() {
        val levels = mapOf("RINCON_K01400" to 0, "RINCON_S01400" to 100)
        assertEquals(levels, decodeLevels(encodeLevels(levels)))
        assertEquals(emptyMap<String, Int>(), decodeLevels(encodeLevels(emptyMap())))
    }

    @Test
    fun `missing or damaged text is no levels, and one off the scale is dropped`() {
        assertEquals(emptyMap<String, Int>(), decodeLevels(null))
        assertEquals(emptyMap<String, Int>(), decodeLevels("not json"))
        assertEquals(mapOf("A" to 12), decodeLevels("""{"A": 12, "B": 101, "C": -1, "D": "loud"}"""))
    }
}
