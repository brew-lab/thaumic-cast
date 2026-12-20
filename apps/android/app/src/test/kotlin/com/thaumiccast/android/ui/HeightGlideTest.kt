package com.thaumiccast.android.ui

import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.dsSpring
import com.thaumiccast.android.ui.theme.springFrames
import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * A box whose content changes shape after it has shown (late data: a second room playing turns
 * the rows into a master line and a fold), frame by frame at 60 Hz on the spring the screen runs:
 * its height glides from what it showed to the content's, never jumps, follows content that moves
 * on, and a change mid-glide starts from where it is.
 */
class HeightGlideTest {
    private fun frames(from: Float, to: Float, speed: Float = 0f): List<Pair<Float, Float>> =
        springFrames(dsSpring(DsMotion.SPRING_SPATIAL), from, to, speed)

    @Test
    fun `at rest it is the content's height, and a change glides there from the height shown`() {
        val glide = HeightGlide()
        assertEquals(300, glide.height(300, 0f))
        assertTrue(glide.change())
        // The frame that changes the shape still shows the old height.
        assertEquals(300, glide.height(420, 0f))
        val ps = frames(0f, 1f).map { it.first }
        var last = 300
        for (p in ps.drop(1)) {
            val h = glide.height(420, p)
            assertTrue("jumps to $h from $last", h >= last && h - last <= 120 * 0.25f)
            last = h
        }
        assertEquals(420, last)
        assertTrue(!glide.gliding)
    }

    @Test
    fun `content that moves on as it glides is followed, and the glide ends on it`() {
        val glide = HeightGlide()
        glide.height(300, 0f)
        glide.change()
        val ps = frames(0f, 1f).map { it.first }
        ps.forEachIndexed { i, p -> glide.height(420 + i * 4, p) }
        assertEquals(420 + (ps.size - 1) * 4, glide.height(420 + (ps.size - 1) * 4, 1f))
    }

    @Test
    fun `a change mid-glide starts from the height then, at the spring's speed`() {
        for (at in listOf(2, 5, 8)) {
            val glide = HeightGlide()
            glide.height(300, 0f)
            glide.change()
            val out = frames(0f, 1f)
            out.take(at + 1).forEach { glide.height(420, it.first) }
            val (p0, v0) = out[at]
            var last = glide.height(420, p0)
            glide.change(p0)
            assertEquals(last, glide.height(200, p0))
            for ((p, _) in frames(p0, 0f, v0).drop(1)) {
                val h = glide.height(200, p)
                assertTrue("jumps from $last to $h", abs(h - last) <= 220 * 0.25f)
                last = h
            }
            assertEquals(200, last)
        }
    }
}
