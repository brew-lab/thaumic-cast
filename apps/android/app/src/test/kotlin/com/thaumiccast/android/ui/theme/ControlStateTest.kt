package com.thaumiccast.android.ui.theme

import androidx.compose.runtime.snapshots.Snapshot
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.yield
import org.junit.Assert.assertTrue
import org.junit.Test

/** A touch's press feedback at 60 Hz: the first frame after the finger comes down shows it. */
class ControlStateTest {
    @Test
    fun `a press shows its state layer and bevel on the first frame after the down`() = runBlocking {
        val clock = SteppedClock()
        withContext(clock) {
            val state = ControlState()
            val drive = launch(start = CoroutineStart.UNDISPATCHED) { state.drive() }
            // At rest: the springs' first runs to where they already are end.
            repeat(3) { clock.frame() }
            state.press(touch = true)
            // What Compose does on the main thread before the next frame: the write is applied,
            // and the springs hear it.
            Snapshot.sendApplyNotifications()
            repeat(5) { yield() }
            clock.frame()
            assertTrue("layer ${state.layer}", state.layer > 0f)
            assertTrue("morph ${state.morph}", state.morph > 0.05f)
            drive.cancel()
        }
    }
}
