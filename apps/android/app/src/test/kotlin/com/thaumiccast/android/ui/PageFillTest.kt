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
 * The picker's Card filling the room down to the bar and back, frame by frame at 60 Hz on the
 * spring the screen runs, through [PageFill] as the page lays it out: the column asks for the
 * least height, then the Card, the larger of that and its content, notes its height.
 */
class PageFillTest {
    private val frameNanos = 16_666_667L
    private val space = 1200
    private val empty = 300
    private val rooms = 500

    /** The progress and its speed on each frame from [from] (at speed [speed]) to [to] until it rests. */
    private fun frames(from: Float, to: Float, speed: Float = 0f): List<Pair<Float, Float>> {
        val run = TargetBasedAnimation(dsSpring(DsMotion.SPRING_CHANGE), Float.VectorConverter, from, to, speed)
        return (0..(run.durationNanos / frameNanos + 1).toInt()).map {
            val t = minOf(it * frameNanos, run.durationNanos)
            run.getValueFromNanos(t) to run.getVelocityVectorFromNanos(t).value
        }
    }

    /** A Card at rest, [filled] or not, holding content [content] tall. */
    private fun card(filled: Boolean, content: Int): PageFill = PageFill(filled).also { lay(it, if (filled) 1f else 0f, content) }

    /** One frame's layout at progress [p], the content [content] tall: the Card's height. */
    private fun lay(fill: PageFill, p: Float, content: Int): Int =
        maxOf(fill.minHeight(space, p), content).also { fill.measured(content, it) }

    /**
     * The Card's height on each frame of a change to [filled] from rest, its content [before]
     * until the change and [after] from it, the frame that hears the change first.
     */
    private fun heights(filled: Boolean, before: Int, after: Int): List<Int> {
        val fill = card(!filled, before)
        val shown = lay(fill, if (filled) 0f else 1f, before)
        fill.ask(filled)
        val ps = frames(if (filled) 0f else 1f, if (filled) 1f else 0f).map { it.first }
        return listOf(shown) + (listOf(ps.first()) + ps).map { lay(fill, it, after) }
    }

    private fun assertSmooth(hs: List<Int>, from: Int, to: Int, oneWay: Boolean = true) {
        assertEquals("the first frame keeps the height it had", from, hs.first())
        assertEquals("it comes to rest on its new height", to, hs.last())
        val steps = hs.zipWithNext { a, b -> b - a }
        if (oneWay) assertTrue("it moves one way: $hs", steps.all { it <= 0 } || steps.all { it >= 0 })
        val most = steps.maxOf { abs(it) }
        assertTrue("no step jumps (most $most of ${abs(to - from)}): $hs", most < maxOf(abs(to - from), abs(space - rooms)) / 4)
        assertTrue("it eases in to rest, not stopping short: ${steps.takeLast(3)}", steps.takeLast(3).all { abs(it) <= most / 4 + 1 })
    }

    @Test
    fun `rooms arriving ease the Card from the bar to the rooms' height`() {
        assertSmooth(heights(filled = false, before = empty, after = rooms), space, rooms)
    }

    @Test
    fun `the list emptying eases the Card from the rooms' height down to the bar`() {
        assertSmooth(heights(filled = true, before = rooms, after = empty), rooms, space)
    }

    @Test
    fun `the live card giving way to an empty picker eases from its height to the bar`() {
        assertSmooth(heights(filled = true, before = 700, after = empty), 700, space)
    }

    @Test
    fun `a change that turns back part way runs on from the height it had`() {
        for (toFill in listOf(true, false)) {
            val (before, after) = if (toFill) rooms to empty else empty to rooms
            val fill = card(!toFill, before)
            val hs = mutableListOf(lay(fill, if (toFill) 0f else 1f, before))
            fill.ask(toFill)
            val out = frames(if (toFill) 0f else 1f, if (toFill) 1f else 0f).take(6)
            hs += (listOf(out.first()) + out).map { lay(fill, it.first, after) }
            // Back to the content it had, from where the spring is, at its speed.
            val (p, speed) = out.last()
            fill.ask(!toFill)
            val back = frames(p, if (toFill) 0f else 1f, speed)
            hs += (listOf(back.first()) + back).map { lay(fill, it.first, before) }
            assertSmooth(hs, hs.first(), hs.first(), oneWay = false)
            // No step at the turn larger than a change from rest takes on any frame.
            val usual = heights(toFill, before, after).zipWithNext { a, b -> abs(b - a) }.max()
            val most = hs.zipWithNext { a, b -> abs(b - a) }.max()
            assertTrue("the turn steps $most, more than the usual $usual: $hs", most <= usual)
        }
    }

    @Test
    fun `rooms taller than the room left fit their content, and the page scrolls`() {
        assertEquals(2000, heights(filled = false, before = empty, after = 2000).last())
        assertEquals(2000, heights(filled = true, before = rooms, after = 2000).last())
    }

    @Test
    fun `at rest a filled Card is the room and a fitted one asks for nothing`() {
        assertEquals(space, card(filled = true, content = empty).minHeight(space, 1f))
        assertEquals(0, card(filled = false, content = rooms).minHeight(space, 0f))
    }
}
