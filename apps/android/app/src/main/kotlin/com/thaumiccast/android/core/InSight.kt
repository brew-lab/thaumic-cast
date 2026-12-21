package com.thaumiccast.android.core

/**
 * Whether the app is in sight: some activity of it, the main screen or the capture consent's,
 * is started. The screens' hold on core ([CoreHost.screenShown]) and the notice that a room
 * left read it. Counted, not one flag, as the activity coming into sight starts before the one
 * it covers or replaces stops. Every activity tells it in onStart and onStop. Main thread only.
 */
object InSight {
    private var started = 0

    /** Whether an activity of the app is started. */
    val shown: Boolean get() = started > 0

    /** An activity of the app started. */
    fun started() {
        started++
    }

    /** An activity of the app stopped; never below none. */
    fun stopped() {
        if (started > 0) started--
    }
}
