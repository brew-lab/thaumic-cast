package com.thaumiccast.android.ui

import androidx.compose.animation.core.TargetBasedAnimation
import androidx.compose.animation.core.VectorConverter
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.dsSpring
import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Arrivals (DESIGN.md T-motion, D4) frame by frame at 60 Hz on the spring the screen runs: an
 * item's slot, its gap and its content's fade all follow its one progress, what is around it
 * moves continuously from where it was without the item to where it is with it, an arrival that
 * turns back runs on with nothing jumping, and an item already shown never arrives again.
 */
class PresenceTest {
    private val frameNanos = 16_666_667L
    private val gap = 16
    private val heights = listOf(120, 80, 200)

    /** The progress and its speed on each frame from [from] (at [speed]) to [to], until it rests. */
    private fun frames(from: Float, to: Float, speed: Float = 0f): List<Pair<Float, Float>> {
        val run = TargetBasedAnimation(dsSpring(DsMotion.SPRING_SPATIAL), Float.VectorConverter, from, to, speed)
        return (0..(run.durationNanos / frameNanos + 1).toInt()).map {
            val t = minOf(it * frameNanos, run.durationNanos)
            run.getValueFromNanos(t) to run.getVelocityVectorFromNanos(t).value
        }
    }

    /** Where each item of a [PresentColumn] starts, its items [heights] tall and [shown] that far in. */
    private fun tops(shown: List<Float>): List<Int> {
        val gaps = stackGaps(shown, gap)
        var y = 0
        return shown.indices.map { i ->
            y += gaps[i]
            val top = y
            y += foldHeight(heights[i], shown[i])
            top
        }
    }

    @Test
    fun `an item at 0 takes no room, gap and all, wherever it is in the column`() {
        // The first, the middle and the last.
        for (at in heights.indices) {
            val shown = heights.indices.map { if (it == at) 0f else 1f }
            val without = heights.filterIndexed { i, _ -> i != at }
            assertEquals(without.sum() + gap * (without.size - 1), tops(shown).last() + foldHeight(heights.last(), shown.last()))
        }
        assertEquals(heights.sum() + gap * 2, tops(listOf(1f, 1f, 1f)).last() + heights.last())
    }

    @Test
    fun `arriving, the slot opens on the first frame and its neighbours glide down with it`() {
        for (at in heights.indices) {
            val ps = frames(0f, 1f).map { it.first }
            assertTrue(ps[1] > 0.05f)
            var last = tops(heights.indices.map { if (it == at) ps[0] else 1f })
            for (p in ps.drop(1)) {
                val now = tops(heights.indices.map { if (it == at) p else 1f })
                for (i in now.indices) {
                    // Each frame moves the items below by no more than the slot and gap open by.
                    val step = abs(now[i] - last[i])
                    assertTrue("item $i jumps by $step at $p", step <= (heights[at] + gap) * 0.25f)
                    assertTrue("item $i goes back up at $p", now[i] >= last[i])
                }
                last = now
            }
            // At rest, as if it had always been there.
            assertEquals(tops(listOf(1f, 1f, 1f)), last)
        }
    }

    @Test
    fun `the content waits for room to show in, and leaving it fades before the slot has closed`() {
        val arrive = frames(0f, 1f).map { it.first }
        assertEquals(0f, presenceShown(arrive[1], arriving = true), 0f)
        assertEquals(1f, presenceShown(arrive.last(), arriving = true), 0f)
        val leave = frames(1f, 0f).map { it.first }
        val faded = leave.indexOfFirst { presenceShown(it, arriving = false) == 0f }
        val closed = leave.indexOfFirst { foldHeight(heights[0], it) == 0 }
        assertTrue("faded on frame $faded, closed on $closed", faded in 1 until closed)
    }

    @Test
    fun `an arrival is all but open by about 180 ms and at rest by about 300`() {
        val p = frames(0f, 1f).map { it.first }
        val there = p.indexOfFirst { it >= CHANGE_SAID_AT } * 1000 / 60
        assertTrue("95% at $there ms", there in 160..200)
        assertTrue(p.size * 1000 / 60 <= 330)
    }

    @Test
    fun `an arrival that turns back part way runs back with no jump`() {
        for (arriving in listOf(true, false)) {
            for (at in listOf(2, 4, 6, 9)) {
                val content = RunOn(!arriving, ::presenceShown)
                content.turn(arriving, if (arriving) 0f else 1f)
                val (p0, v0) = frames(if (arriving) 0f else 1f, if (arriving) 1f else 0f)[at]
                var shown = content.at(p0)
                content.turn(!arriving, p0)
                assertEquals("the same opacity at the turn", shown, content.at(p0), 1e-5f)
                var last = p0
                var height = foldHeight(heights[0], p0)
                for ((p, _) in frames(p0, if (arriving) 0f else 1f, v0).drop(1)) {
                    assertTrue("content jumps at $p", abs(content.at(p) - shown) <= abs(p - last) * 8 + 0.01f)
                    assertTrue("slot jumps at $p", abs(foldHeight(heights[0], p) - height) <= heights[0] * abs(p - last) + 1)
                    shown = content.at(p)
                    height = foldHeight(heights[0], p)
                    last = p
                }
                assertEquals(if (arriving) 0f else 1f, shown, 0f)
            }
        }
    }

    private val key = { s: String -> s }

    @Test
    fun `the items there stay as they were, so none arrives again`() {
        val first = mergePresent(emptyList(), listOf("K", "O"), key)
        val again = mergePresent(first, listOf("K", "O"), key)
        assertEquals(listOf("K", "O"), again.map { it.key })
        assertTrue(again.all { it.shown })
    }

    @Test
    fun `a room that goes leaves where it was, showing what it showed, until it has gone`() {
        val old = mergePresent(emptyList(), listOf("K", "O", "L"), key)
        val leaving = mergePresent(old, listOf("K", "L", "B"), key)
        assertEquals(listOf("K", "O", "L", "B"), leaving.map { it.key })
        assertEquals(listOf(true, false, true, true), leaving.map { it.shown })
        assertEquals("O", leaving[1].value)
        // Several going together keep their order, the first too.
        val many = mergePresent(old, listOf("L"), key)
        assertEquals(listOf("K", "O", "L"), many.map { it.key })
        assertEquals(listOf(false, false, true), many.map { it.shown })
        // Once gone, it is dropped; back again, it is a new arrival.
        assertEquals(listOf("K", "L", "B"), mergePresent(leaving, listOf("K", "L", "B"), key, gone = setOf("O")).map { it.key })
        val back = mergePresent(leaving, listOf("K", "O", "L", "B"), key)
        assertTrue(back.all { it.shown })
    }

    @Test
    fun `a room that finishes leaving in the apply that last showed it is still dropped`() {
        // Held or with animations removed, a leave ends at once, in the item's side effect,
        // which runs before the list's own.
        val list = PresentList<String>()
        val (shown, took) = list.merge(listOf("K", "O"), key)
        list.applied(shown, took)
        val (leaving, tookNone) = list.merge(listOf("K"), key)
        assertEquals(listOf(true, false), leaving.map { it.shown })
        list.left("O")
        list.applied(leaving, tookNone)
        val (next, tookO) = list.merge(listOf("K"), key)
        assertEquals(listOf("K"), next.map { it.key })
        list.applied(next, tookO)
        // Forgotten once dropped, so it can come and go again.
        assertEquals(listOf("K", "O"), list.merge(listOf("K", "O"), key).first.map { it.key })
        assertTrue(list.merge(listOf("K"), key).second.isEmpty())
    }
}
