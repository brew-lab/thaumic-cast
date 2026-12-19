package com.thaumiccast.android.ui

import androidx.compose.animation.core.TargetBasedAnimation
import androidx.compose.animation.core.VectorConverter
import androidx.compose.animation.core.getVelocityFromNanos
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.dsSpring
import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The cast change frame by frame at 60 Hz, on the spring the screen runs: the card's height, the
 * CastBar's slide and the two sides' opacity all follow the one progress, start on its first
 * frame and end together, and a change that turns back runs on with nothing jumping.
 */
class CastChangeTest {
    private val frameNanos = 16_666_667L

    /** The progress on each frame from [from] to [to], starting at [velocity], until it rests. */
    private fun frames(from: Float, to: Float, velocity: Float = 0f): List<Pair<Float, Float>> {
        val run = TargetBasedAnimation(dsSpring(DsMotion.SPRING_CHANGE), Float.VectorConverter, from, to, velocity)
        return (0..(run.durationNanos / frameNanos + 1).toInt()).map {
            val t = minOf(it * frameNanos, run.durationNanos)
            run.getValueFromNanos(t) to run.getVelocityFromNanos(t)
        }
    }

    @Test
    fun `starting, the height, the bar and the leaving side all move on the first frame`() {
        val p1 = frames(0f, 1f)[1].first
        assertTrue("p on frame 1 is $p1", p1 > 0.03f)
        assertTrue(cardHeight(400, 200, p1) < 400)
        assertTrue(barAlpha(p1) < 1f)
        assertTrue(idleShown(p1, starting = true) < 1f)
    }

    @Test
    fun `the change is all but there by about 240 ms and at rest by about 400`() {
        val p = frames(0f, 1f).map { it.first }
        val there = p.indexOfFirst { it >= CHANGE_SAID_AT } * 1000 / 60
        assertTrue("95% at $there ms", there in 220..260)
        assertTrue("at rest after ${p.size * 1000 / 60} ms", p.size * 1000 / 60 <= 420)
    }

    @Test
    fun `every part reads the one progress, so they start and end together`() {
        for ((p, _) in frames(0f, 1f)) {
            assertEquals(lerp(400f, 200f, p), cardHeight(400, 200, p).toFloat(), 0.5f)
            assertEquals(barAlpha(p), 1 - window(p, 0f, BAR_FADE_END), 0f)
        }
        val last = frames(0f, 1f).last().first
        assertEquals(1f, last, 0f)
        assertEquals(0f, idleShown(last, starting = true), 0f)
        assertEquals(1f, liveShown(last, starting = true), 0f)
        assertEquals(0f, barAlpha(last), 0f)
    }

    @Test
    fun `the two faces never show at once, starting or stopping`() {
        for ((p, _) in frames(0f, 1f)) assertTrue("start $p", idleShown(p, true) == 0f || liveShown(p, true) == 0f)
        for ((p, _) in frames(1f, 0f)) assertTrue("stop $p", idleShown(p, false) == 0f || liveShown(p, false) == 0f)
    }

    @Test
    fun `stopping, the live card goes first and the picker comes after`() {
        val stop = frames(1f, 0f).map { it.first }
        val liveGone = stop.indexOfFirst { liveShown(it, false) == 0f }
        val idleBegins = stop.indexOfFirst { idleShown(it, false) > 0f }
        assertTrue("live gone on frame $liveGone, picker from $idleBegins", liveGone in 1..idleBegins)
    }

    @Test
    fun `a change that turns back part way runs back with no jump`() {
        for (at in listOf(3, 6, 9, 12)) {
            val turn = CastTurn(starting = false)
            turn.turn(toLive = true, p = 0f)
            val start = frames(0f, 1f)
            val (p0, v0) = start[at]
            var idle = turn.idle(p0)
            var live = turn.live(p0)
            turn.turn(toLive = false, p = p0)
            // The same opacity at the turn, then no step bigger than the spring's own pace allows.
            assertEquals(idle, turn.idle(p0), 1e-5f)
            assertEquals(live, turn.live(p0), 1e-5f)
            var last = p0
            for ((p, _) in frames(p0, 0f, v0).drop(1)) {
                val step = abs(p - last) * 8 + 0.01f
                assertTrue("idle jumps at $p (turned at $p0)", abs(turn.idle(p) - idle) <= step)
                assertTrue("live jumps at $p (turned at $p0)", abs(turn.live(p) - live) <= step)
                idle = turn.idle(p)
                live = turn.live(p)
                last = p
            }
            assertEquals(1f, idle, 0f)
            assertEquals(0f, live, 0f)
        }
    }

    private fun lerp(a: Float, b: Float, t: Float) = a + (b - a) * t
}
