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
 * spring the screen runs, as the page measures it: the Card is the larger of its least height
 * ([fillHeight]) and its content, and the least height reads the content's height a frame late.
 */
class PageFillTest {
    private val frameNanos = 16_666_667L
    private val space = 1200
    private val empty = 300
    private val rooms = 500

    /** The progress on each frame from [from] to [to] until it rests. */
    private fun frames(from: Float, to: Float): List<Float> {
        val run = TargetBasedAnimation(dsSpring(DsMotion.SPRING_CHANGE), Float.VectorConverter, from, to, 0f)
        return (0..(run.durationNanos / frameNanos + 1).toInt()).map { run.getValueFromNanos(minOf(it * frameNanos, run.durationNanos)) }
    }

    /**
     * The Card's height on each frame of a change to [filled], its content [before] until the
     * change and [after] from it, the frame that hears the change first.
     */
    private fun heights(filled: Boolean, before: Int, after: Int): List<Int> {
        val ps = frames(if (filled) 0f else 1f, if (filled) 1f else 0f)
        // The change's frame and the first frames of the spring: the column reads the height the
        // content had the frame before, and going to fill keeps it as the height it fitted.
        var lastNatural = before
        val fit = before
        return (listOf(ps.first()) + ps).map { p ->
            val min = fillHeight(p, filled, if (filled) fit else lastNatural, lastNatural, space)
            lastNatural = after
            maxOf(min, after)
        }
    }

    private fun assertSmooth(hs: List<Int>, from: Int, to: Int) {
        assertEquals("the first frame keeps the height it had", from, hs.first())
        assertEquals("it comes to rest on its new height", to, hs.last())
        val steps = hs.zipWithNext { a, b -> b - a }
        assertTrue("it moves one way: $hs", steps.all { it == 0 } || steps.all { it <= 0 } || steps.all { it >= 0 })
        val most = steps.maxOf { abs(it) }
        assertTrue("no step jumps (most $most of ${abs(to - from)})", most < abs(to - from) / 4)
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
    fun `rooms taller than the room left fit their content, and the page scrolls`() {
        assertEquals(2000, heights(filled = false, before = empty, after = 2000).last())
        assertEquals(2000, maxOf(fillHeight(1f, filled = true, fit = 0, natural = 2000, space = space), 2000))
    }

    @Test
    fun `at rest a filled Card is the room and a fitted one asks for nothing`() {
        assertEquals(space, fillHeight(1f, filled = true, fit = rooms, natural = empty, space = space))
        assertEquals(0, fillHeight(0f, filled = false, fit = rooms, natural = rooms, space = space))
    }
}
