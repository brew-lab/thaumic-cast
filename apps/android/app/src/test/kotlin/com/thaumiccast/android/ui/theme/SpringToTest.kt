package com.thaumiccast.android.ui.theme

import androidx.compose.animation.core.Animatable
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.launch
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * [springTo] at 60 Hz: what a tap starts moves on the first frame it draws, where Compose's own
 * run from rest shows that frame where it already was; and a run cut into goes on from its last
 * frame, at its speed, as Compose's does.
 */
class SpringToTest {
    private val spec = dsSpring(DsMotion.SPRING_SPATIAL)

    /** Compose's own run ([Animatable.animateTo]) from rest, frame by frame as [springFrames]. */
    private fun composeFrames(from: Float, to: Float): List<Float> {
        val spring = Animatable(from, PROGRESS_THRESHOLD)
        val ps = mutableListOf<Float>()
        stepSpring(spring, { animateTo(to, spec) }) { ps += spring.value }
        return ps
    }

    @Test
    fun `Compose's run from rest draws nothing new on its first frame`() {
        val ps = composeFrames(0f, 1f)
        assertEquals("the first frame shows the start", 0f, ps[1], 0f)
        assertTrue("it moves a frame late: ${ps[2]}", ps[2] > 0.05f)
    }

    @Test
    fun `from rest the first frame drawn is the spring a frame on`() {
        val ps = springFrames(spec, 0f, 1f).map { it.first }
        assertTrue("p on frame 1 is ${ps[1]}", ps[1] > 0.05f)
        // The same spring a frame sooner, all the way to its end.
        assertEquals(composeFrames(0f, 1f).drop(2), ps.drop(1))
    }

    @Test
    fun `a speed handed over carries into the first frame`() {
        val still = springFrames(spec, 0.5f, 0f)[1].first
        val handed = springFrames(spec, 0.5f, 0f, velocity = -4f)[1].first
        assertTrue("handed $handed, still $still", handed < still)
    }

    @Test
    fun `a run cut into goes on from its last frame at its speed`() {
        // 0: cut into before it drew a frame, so it has none to go on from.
        for (at in listOf(0, 1, 3, 6)) {
            val spring = Animatable(0f, PROGRESS_THRESHOLD)
            val ps = mutableListOf<Float>()
            var turn = 0f to 0f
            stepSpring(spring, { springTo(1f, spec) }) { frame ->
                ps += spring.value
                if (frame == at) {
                    turn = spring.value to spring.velocity
                    launch(start = CoroutineStart.UNDISPATCHED) { spring.springTo(TURN_TO, spec) }
                }
            }
            // As a turn from rest there, at that speed, draws it.
            val back = springFrames(spec, turn.first, TURN_TO, turn.second).map { it.first }
            assertEquals("turned at $at", back, ps.drop(at))
        }
    }

    private companion object {
        /** Where a run cut into turns to: off its start, so a turn on frame 0 still moves. */
        const val TURN_TO = 0.25f
    }
}
