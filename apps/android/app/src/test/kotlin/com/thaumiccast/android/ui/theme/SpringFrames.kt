package com.thaumiccast.android.ui.theme

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationVector1D
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.runtime.MonotonicFrameClock
import kotlin.coroutines.resume
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.job
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.yield

/** A 60 Hz frame. */
internal const val FRAME_NANOS = 16_666_667L

/** A frame clock a test steps by hand: each [frame] is a period on and runs what waits for it. */
internal class SteppedClock : MonotonicFrameClock {
    private var now = 0L
    private val waiting = mutableListOf<(Long) -> Unit>()

    override suspend fun <R> withFrameNanos(onFrame: (frameTimeNanos: Long) -> R): R = suspendCancellableCoroutine { c ->
        val awaiter: (Long) -> Unit = { c.resume(onFrame(it)) }
        waiting += awaiter
        c.invokeOnCancellation { waiting -= awaiter }
    }

    /**
     * Draws a frame: lets what was started since the last go on, as the main thread does before
     * the next vsync (a run cut into hands over in a few dispatches), runs what waits for the
     * frame, then lets what that woke go on.
     */
    suspend fun frame() {
        settle()
        now += FRAME_NANOS
        val due = waiting.toList()
        waiting.clear()
        due.forEach { it(now) }
        settle()
    }

    private suspend fun settle() = repeat(SETTLE_DISPATCHES) { yield() }

    private companion object {
        const val SETTLE_DISPATCHES = 10
    }
}

/**
 * A spring the screen runs ([springTo] on an [Animatable], as the app's are), frame by frame on a
 * 60 Hz clock, until every run launched has ended: [then] runs on the frame that asks for [run]
 * (0) and after each frame drawn, given its number, and may launch a run of its own.
 */
internal fun stepSpring(
    spring: Animatable<Float, AnimationVector1D>,
    run: suspend Animatable<Float, AnimationVector1D>.() -> Unit,
    then: CoroutineScope.(frame: Int) -> Unit = {},
): Unit = runBlocking {
    val clock = SteppedClock()
    withContext(clock) {
        launch(start = CoroutineStart.UNDISPATCHED) { spring.run() }
        var frame = 0
        then(frame)
        while (coroutineContext.job.children.any { !it.isCompleted }) {
            clock.frame()
            then(++frame)
            check(frame < 1_000) { "the spring never rests" }
        }
    }
}

/**
 * The progress and its velocity on each frame of [spec] from [from] (at [velocity]) to [to], as
 * the screen draws them ([stepSpring]): the first is the frame that asks, at [from].
 */
internal fun springFrames(spec: FiniteAnimationSpec<Float>, from: Float, to: Float, velocity: Float = 0f): List<Pair<Float, Float>> {
    val spring = Animatable(from, PROGRESS_THRESHOLD)
    val out = mutableListOf<Pair<Float, Float>>()
    stepSpring(spring, { springTo(to, spec, velocity) }) { out += spring.value to if (it == 0) velocity else spring.velocity }
    return out
}
