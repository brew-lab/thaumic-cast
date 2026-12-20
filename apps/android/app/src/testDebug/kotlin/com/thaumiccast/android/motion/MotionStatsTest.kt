package com.thaumiccast.android.motion

import org.junit.Assert.assertEquals
import org.junit.Test

class MotionStatsTest {
    private val period = 16_666_667L
    private val ms = 1_000_000L

    /** A frame on vsync [i], [total] ms long, 5 ms of it on the UI thread. */
    private fun frame(i: Int, total: Long = 10) = MotionFrame(i * period, 5 * ms, total * ms, jank = false, late = false)

    @Test
    fun `a finger held still is the hold, not skipped vsyncs`() {
        // A back swipe begun at vsync 10: two frames as it starts, nothing while the finger is
        // still, let go at vsync 100, then 20 frames of the release.
        val frames = listOf(frame(10), frame(11)) + (100 until 120).map { frame(it) }
        val stats = motionStats(frames, begin = 10 * period, from = 100 * period, end = 120 * period, anchor = null, hz = 60f)
        assertEquals("1500.0", stats["holdMs"])
        assertEquals("20", stats["frames"])
        assertEquals("0", stats["skipped"])
        assertEquals("60.0", stats["fps"])
        assertEquals("333.3", stats["durMs"])
        // The response to the swipe's start is still from its first frame.
        assertEquals("10.0", stats["toFrameMs"])
    }

    @Test
    fun `without a release the whole transition is judged`() {
        val frames = listOf(frame(10), frame(11)) + (100 until 120).map { frame(it) }
        val stats = motionStats(frames, begin = 10 * period, from = 10 * period, end = 120 * period, anchor = null, hz = 60f)
        assertEquals("-", stats["holdMs"])
        assertEquals("22", stats["frames"])
        assertEquals("88", stats["skipped"])
    }

    @Test
    fun `fps counts the vsyncs the frames span, not a window that outlasts the motion`() {
        // 22 frames in a row, then nothing until the 468 ms window ends.
        val frames = (0 until 22).map { frame(it) }
        val stats = motionStats(frames, begin = 0, from = 0, end = 468 * ms, anchor = null, hz = 60f)
        assertEquals("60.0", stats["fps"])
        // A frame missed in the middle is still counted.
        val gap = frames.filter { it.start != 10 * period }
        assertEquals("57.3", motionStats(gap, begin = 0, from = 0, end = 468 * ms, anchor = null, hz = 60f)["fps"])
    }

    @Test
    fun `lastFrame reads when the motion settled inside a longer window`() {
        // 22 frames from vsync 0, the last ending 10 ms into vsync 21, in a 468 ms window.
        val frames = (0 until 22).map { frame(it) }
        val stats = motionStats(frames, begin = 0, from = 0, end = 468 * ms, anchor = null, hz = 60f)
        assertEquals("468.0", stats["durMs"])
        assertEquals("360.0", stats["lastFrameMs"])
        assertEquals("-", motionStats(emptyList(), begin = 0, from = 0, end = 468 * ms, anchor = null, hz = 60f)["lastFrameMs"])
    }

    @Test
    fun `latency runs from the anchor, toFrame from the begin, to the first frame's end`() {
        val frames = listOf(frame(0), frame(3, total = 40), frame(4))
        val stats = motionStats(frames, begin = 2 * period, from = 2 * period, end = 5 * period, anchor = period, hz = 60f)
        assertEquals("73.3", stats["latencyMs"])
        assertEquals("56.7", stats["toFrameMs"])
        assertEquals("40.0", stats["worstMs"])
        assertEquals("5.0", stats["worstUiMs"])
    }

    @Test
    fun `a gesture let go stays committed or cancelled when the next one cuts its settle`() {
        assertEquals("cancel", settledOutcome("cut", "cancel"))
        assertEquals("commit", settledOutcome("commit", "commit"))
        assertEquals("cut", settledOutcome("cut", null))
        assertEquals("done", settledOutcome("done", null))
    }

    @Test
    fun `warm counts the frames drawn in the 100 ms before the input`() {
        // A down 1 ms after vsync 20, on a screen drawing every vsync and on one still since vsync 5.
        val drawing = (0 until 30).map { frame(it) }
        assertEquals(6, warmFrames(drawing, anchor = 20 * period + ms))
        assertEquals(0, warmFrames((0..5).map { frame(it) }, anchor = 20 * period + ms))
    }
}
