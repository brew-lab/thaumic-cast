package com.thaumiccast.android.cast

import java.util.concurrent.Executor

/**
 * The order of a cast's starts and stops, between the main thread and the control thread.
 *
 * The caller tells [CastState] first, on the main thread, so the screen moves on the next frame.
 * The blocking work (binder calls to the system and the audio server, the reader's join) then
 * runs on [control], one step at a time in the order asked: a stop's teardown always ends before
 * the next start's work begins. What comes back to [main] runs only if no start or stop came
 * since, so a late step of a cast that has ended is dropped.
 *
 * Main thread only, but for the work it runs on [control].
 *
 * @param main runs on the main thread.
 * @param control runs one task at a time, in order, off the main thread.
 */
internal class CastSteps(private val main: Executor, private val control: Executor) {
    /** Bumped by every start and stop: a step for an older one is dropped. */
    var generation = 0
        private set

    /**
     * Starts a cast: [work] runs on [control] with the start's [generation], and what it returns
     * runs on [main], unless a start or stop came since.
     */
    fun start(work: (Int) -> () -> Unit) {
        val gen = ++generation
        control.execute {
            val then = work(gen)
            main.execute { if (gen == generation) then() }
        }
    }

    /**
     * Stops a cast: [teardown] runs on [control], after any work queued before it, then
     * [finish] runs on [main], told whether this stop is still the latest start or stop.
     */
    fun stop(teardown: () -> Unit, finish: (latest: Boolean) -> Unit) {
        val gen = ++generation
        control.execute {
            teardown()
            main.execute { finish(gen == generation) }
        }
    }
}
