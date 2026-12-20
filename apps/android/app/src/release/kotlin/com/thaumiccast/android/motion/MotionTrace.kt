package com.thaumiccast.android.motion

import android.app.Activity
import android.view.MotionEvent

/**
 * The motion probe's no-op: debug and benchmark builds' MotionTrace (src/probe) times
 * transitions with JankStats; a release build measures nothing and carries no JankStats.
 * Callers guard their own bookkeeping with [ENABLED], which the compiler drops here.
 */
@Suppress("UNUSED_PARAMETER", "unused")
object MotionTrace {
    /** False: a release build times nothing. */
    const val ENABLED = false

    /** Nothing in a release build. */
    fun install(activity: Activity) = Unit

    /** Nothing in a release build. */
    fun touch(event: MotionEvent) = Unit

    /** Nothing in a release build. */
    fun anchor(kind: String) = Unit

    /** Nothing in a release build. */
    fun begin(name: String, detail: String? = null, anchor: String? = null, maxAgeMs: Long = 3_000L): Int = 0

    /** Nothing in a release build. */
    fun mark(name: String, label: String) = Unit

    /** Nothing in a release build. */
    fun release(name: String, outcome: String, detail: String? = null) = Unit

    /** Nothing in a release build. */
    fun end(name: String, outcome: String = "done", id: Int = 0) = Unit

    /** Nothing in a release build. */
    fun window(name: String, ms: Long, detail: String? = null, anchor: String? = null) = Unit

    /** Nothing in a release build. */
    fun beginSection(name: String) = Unit

    /** Nothing in a release build. */
    fun endSection() = Unit

    /** Only [block] in a release build. */
    inline fun <T> section(name: String, block: () -> T): T = block()

    /** Nothing in a release build. */
    fun count(counter: String) = Unit
}
