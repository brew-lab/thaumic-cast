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
 * A fold ("Add a room", the rooms fold) frame by frame at 60 Hz, on the spring the screen runs:
 * its height, its chevron, its content's fade and the add list's bar all follow the one progress,
 * start on its first frame and end together, and a fold that turns back runs on with nothing
 * jumping.
 */
class FoldTest {
    private val frameNanos = 16_666_667L
    private val full = 600

    /** The progress and its speed on each frame from [from] (at [speed]) to [to], until it rests. */
    private fun frames(from: Float, to: Float, speed: Float = 0f): List<Pair<Float, Float>> {
        val run = TargetBasedAnimation(dsSpring(DsMotion.SPRING_SPATIAL), Float.VectorConverter, from, to, speed)
        return (0..(run.durationNanos / frameNanos + 1).toInt()).map {
            val t = minOf(it * frameNanos, run.durationNanos)
            run.getValueFromNanos(t) to run.getVelocityVectorFromNanos(t).value
        }
    }

    /** The bar's slide and fade at [p] of the add list, as Page draws a bar [p] shown. */
    private fun barSlide(p: Float) = 1 - p
    private fun barFade(p: Float) = barAlpha(1 - p)

    @Test
    fun `opening, the height, the chevron and the bar all move on the first frame`() {
        val p1 = frames(0f, 1f)[1].first
        assertTrue("p on frame 1 is $p1", p1 > 0.05f)
        assertTrue(foldHeight(full, p1) > 0)
        assertTrue(chevronTurn(p1) > 0f)
        assertTrue(barSlide(p1) < 1f)
        // The content waits for room to show in.
        assertEquals(0f, foldShown(p1, opening = true), 0f)
    }

    @Test
    fun `the fold is all but open by about 180 ms and at rest by about 300`() {
        val p = frames(0f, 1f).map { it.first }
        val there = p.indexOfFirst { it >= CHANGE_SAID_AT } * 1000 / 60
        assertTrue("95% at $there ms", there in 160..200)
        assertTrue("at rest after ${p.size * 1000 / 60} ms", p.size * 1000 / 60 <= 330)
    }

    @Test
    fun `every part reads the one progress, so they start and end together`() {
        for ((p, _) in frames(0f, 1f)) {
            assertEquals(full * p, foldHeight(full, p).toFloat(), 0.5f)
            assertEquals(180f * p, chevronTurn(p), 1e-3f)
            assertEquals(1 - p, barSlide(p), 0f)
        }
        val open = frames(0f, 1f).last().first
        assertEquals(1f, open, 0f)
        assertEquals(full, foldHeight(full, open))
        assertEquals(180f, chevronTurn(open), 0f)
        assertEquals(1f, foldShown(open, opening = true), 0f)
        assertEquals(1f, barFade(open), 0f)
        val shut = frames(1f, 0f).last().first
        assertEquals(0, foldHeight(full, shut))
        assertEquals(0f, foldShown(shut, opening = false), 0f)
        assertEquals(0f, barFade(shut), 0f)
    }

    @Test
    fun `shutting, the content fades before the height has gone`() {
        val shut = frames(1f, 0f).map { it.first }
        val gone = shut.indexOfFirst { foldShown(it, opening = false) == 0f }
        val heightGone = shut.indexOfFirst { foldHeight(full, it) == 0 }
        assertTrue("content gone on frame $gone, height on $heightGone", gone in 1 until heightGone)
    }

    @Test
    fun `a spring that carries past its end holds the height and the chevron there`() {
        assertEquals(full, foldHeight(full, 1.02f))
        assertEquals(0, foldHeight(full, -0.02f))
        assertEquals(180f, chevronTurn(1.02f), 0f)
    }

    @Test
    fun `a fold that turns back part way runs back with no jump`() {
        for (toOpen in listOf(true, false)) {
            for (at in listOf(2, 4, 6, 9)) {
                val content = RunOn(!toOpen, ::foldShown)
                content.turn(toOpen, if (toOpen) 0f else 1f)
                val out = frames(if (toOpen) 0f else 1f, if (toOpen) 1f else 0f)
                val (p0, v0) = out[at]
                var shown = content.at(p0)
                content.turn(!toOpen, p0)
                assertEquals("the same opacity at the turn", shown, content.at(p0), 1e-5f)
                var last = p0
                var height = foldHeight(full, p0)
                // Back from where the spring is, at its speed, as Animatable retargets.
                for ((p, _) in frames(p0, if (toOpen) 0f else 1f, v0).drop(1)) {
                    val step = abs(p - last) * 8 + 0.01f
                    assertTrue("content jumps at $p (turned at $p0)", abs(content.at(p) - shown) <= step)
                    assertTrue("height jumps at $p", abs(foldHeight(full, p) - height) <= full * abs(p - last) + 1)
                    shown = content.at(p)
                    height = foldHeight(full, p)
                    last = p
                }
                assertEquals(if (toOpen) 0f else 1f, shown, 0f)
            }
        }
    }
}
