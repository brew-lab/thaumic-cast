package com.thaumiccast.android.ui

import java.util.concurrent.atomic.AtomicInteger

/**
 * Counts the app's screens that are showing (started). While one is, Android lets a service of
 * the app open an activity, as the output switcher's route provider does to ask for a cast's
 * consent; with none, it refuses. Thread-safe.
 */
object Screens {
    private val started = AtomicInteger()

    /** Whether one of the app's screens is showing. */
    val visible: Boolean get() = started.get() > 0

    /** A screen started; call [hidden] when it stops. */
    fun shown() {
        started.incrementAndGet()
    }

    /** A screen stopped. */
    fun hidden() {
        started.updateAndGet { maxOf(0, it - 1) }
    }
}
