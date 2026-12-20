package com.thaumiccast.android.motion

import android.annotation.SuppressLint
import android.os.Looper
import android.os.Process
import android.os.SystemClock
import android.os.Trace
import android.util.Log
import android.util.Printer

/**
 * The main thread's slow work, for debug and benchmark builds: each message the main looper
 * takes [SLOW_NS] or more to run is logged as one `MOTION_MAIN` line under [TAG], with the
 * trace sections ([begin], [end]) that ran in it. A frame is one message (Choreographer's
 * FrameHandler), so a slow frame shows as one line, and so do a slow Handler post, a service's
 * start or bind (ActivityThread's H, by `what`) and a coroutine resumed on Main. Input and
 * idle handlers run outside messages, so they are not timed apart: input lands in the frame.
 *
 * `in=` is only the time inside those sections: a screen's section covers its composition
 * from its parent's scope, not its own scopes recomposing, nor any measure or draw, so a slow
 * line with a small or no screen section does not clear the screen. Perfetto's Compose
 * sections (Recomposer:recompose, Compose:measure, Compose:draw) place the rest.
 *
 * Looper's message logging (its Printer) is the only public hook: Looper.setObserver is hidden
 * API. With a Printer set, Looper builds two strings a message, before and after it, which is
 * the cost of the watch (about 1 µs a message on a phone); the watch itself only reads the
 * clock unless the message is slow. So it runs for as long as the process does, from
 * [MainWatchStart] in the application's bind, so the activity's launch message is timed whole.
 *
 * Main thread only, but for [begin] and [end], which only trace on other threads.
 */
internal object MainWatch : Printer {
    private const val TAG = "ThaumicMotion"
    private const val SLOW_NS = 8_000_000L
    private const val MAX_DEPTH = 16

    // The message [watch] starts in, as a Looper dispatch line ([mainMessage] keeps it raw).
    private const val BIND = "application-bind_from_process_start"

    private val mainThread = Looper.getMainLooper().thread
    private var openAt = 0L

    // The message running now ([dispatch] null between messages), and the sections that ended
    // in it, as `name:ms,`.
    private var dispatch: String? = null
    private var started = 0L
    private val sections = StringBuilder()

    // The sections open on the main thread.
    private val names = arrayOfNulls<String>(MAX_DEPTH)
    private val starts = LongArray(MAX_DEPTH)
    private var depth = 0

    /**
     * Watches the main looper, from the message running now: the application's bind, timed
     * from the process's start (Process.getStartUptimeMillis). [MainWatchStart] calls it.
     */
    fun watch() {
        val age = SystemClock.uptimeMillis() - Process.getStartUptimeMillis()
        dispatch = BIND
        started = System.nanoTime() - age * 1_000_000L
        openAt = started
        Looper.getMainLooper().setMessageLogging(this)
    }

    /**
     * Logs a screen opening, with the process's age; `sinceOpenMs` then counts from the start
     * of the message it opens in (the activity's launch).
     */
    fun open() {
        openAt = if (dispatch != null) started else System.nanoTime()
        val age = SystemClock.uptimeMillis() - Process.getStartUptimeMillis()
        Log.i(TAG, "MOTION_MAIN v=1 kind=open processAgeMs=$age slowMs=${SLOW_NS / 1_000_000}")
    }

    /** Starts the trace section [name]; on the main thread a slow message's line names it. */
    @SuppressLint("UnclosedTrace") // [end] closes it.
    fun begin(name: String) {
        Trace.beginSection(name)
        if (Thread.currentThread() !== mainThread) return
        if (depth < MAX_DEPTH) {
            names[depth] = name
            starts[depth] = System.nanoTime()
        }
        depth++
    }

    /** Ends the last section [begin] started on this thread. */
    fun end() {
        Trace.endSection()
        if (Thread.currentThread() !== mainThread || depth == 0) return
        depth--
        if (depth >= MAX_DEPTH) return
        val ns = System.nanoTime() - starts[depth]
        if (ns >= 1_000_000L) sections.append(names[depth]).append(':').append(fmtMs(ns)).append(',')
        names[depth] = null
    }

    /** Looper's line before (`>>>>> Dispatching to …`) and after (`<<<<< Finished to …`) each message. */
    override fun println(x: String) {
        val now = System.nanoTime()
        if (x.startsWith('>')) {
            dispatch = x
            started = now
            sections.setLength(0)
            return
        }
        val what = dispatch ?: return
        dispatch = null
        if (now - started < SLOW_NS) return
        val inside = if (sections.isEmpty()) "-" else sections.substring(0, sections.length - 1)
        Log.i(
            TAG,
            "MOTION_MAIN v=1 kind=slow ms=${fmtMs(now - started)} sinceOpenMs=${fmtMs(started - openAt)} " +
                "in=$inside ${mainMessage(what)}",
        )
    }
}

/**
 * The message in Looper's dispatch line [line] (`>>>>> Dispatching to Handler (class) {hash}
 * callback: what`), as `handler=… callback=… what=…`, without identity hashes; a callback's
 * spaces become `_`, so each field is one word. A line of another shape is kept whole, as `raw=`.
 */
internal fun mainMessage(line: String): String {
    val body = line.removePrefix(">>>>> Dispatching to ")
    val open = body.indexOf("Handler (")
    val close = body.indexOf(") {", open)
    val brace = body.indexOf("} ", close)
    val colon = body.lastIndexOf(": ")
    if (open != 0 || close < 0 || brace < 0 || colon < brace) return "raw=${body.replace(' ', '_')}"
    val handler = body.substring("Handler (".length, close)
    val callback = body.substring(brace + 2, colon).replace(HASH, "").replace(' ', '_')
    return "handler=$handler callback=$callback what=${body.substring(colon + 2)}"
}

/** An identity hash after a class name (`Foo@1a2b3c`). */
private val HASH = Regex("@[0-9a-f]+")
