package com.thaumiccast.android.motion

import java.util.Locale
import kotlin.math.roundToInt

private const val NS_PER_MS = 1_000_000.0

/** A frame Android drew (JankStats): its start, UI-thread and total time, all in nanoseconds. */
internal class MotionFrame(val start: Long, val ui: Long, val total: Long, val jank: Boolean, val late: Boolean)

/**
 * The frame fields of a transition's MOTION line, from the [frames] drawn around it, at [hz].
 *
 * It begins at [begin] and ends at [end]; its first frame (latency from [anchor], or from [begin])
 * is the first whose UI work ended after [begin]. A gesture's hold, from [begin] to [from], is
 * reported apart (`holdMs`): the frames, jank, skipped vsyncs, fps and duration are those from
 * [from], so a finger held still is not read as dropped frames. `fps` is per vsync of the span
 * the frames cover (60 = no vsync missed between the first and the last), so time after the
 * motion ends within a fixed window does not lower it. `lastFrameMs` is from [from] to the end
 * of the last frame drawn before [end]: within a fixed window, when the motion settled, if
 * nothing else on screen (a level meter, a spinner) went on drawing.
 */
internal fun motionStats(frames: List<MotionFrame>, begin: Long, from: Long, end: Long, anchor: Long?, hz: Float): Map<String, String> {
    val first = frames.firstOrNull { it.start + it.ui >= begin && it.start <= end }
    val seen = frames.filter { it.start + it.ui >= from && it.start <= end }
    val period = 1e9 / hz
    val skipped = seen.zipWithNext { a, b -> ((b.start - a.start) / period).roundToInt() - 1 }.sumOf { it.coerceAtLeast(0) }
    return linkedMapOf(
        "latencyMs" to (first?.let { fmtMs(it.start + it.total - (anchor ?: begin)) } ?: "-"),
        "toFrameMs" to (first?.let { fmtMs(it.start + it.total - begin) } ?: "-"),
        "durMs" to fmtMs(end - from),
        "lastFrameMs" to (seen.lastOrNull()?.let { fmtMs(it.start + it.total - from) } ?: "-"),
        "holdMs" to if (from == begin) "-" else fmtMs(from - begin),
        "frames" to seen.size.toString(),
        "jank" to seen.count { it.jank }.toString(),
        "late" to seen.count { it.late }.toString(),
        "skipped" to skipped.toString(),
        "worstMs" to fmtMs(seen.maxOfOrNull { it.total } ?: 0L),
        "worstUiMs" to fmtMs(seen.maxOfOrNull { it.ui } ?: 0L),
        "meanMs" to fmt(if (seen.isEmpty()) 0.0 else seen.sumOf { it.total } / seen.size / NS_PER_MS),
        "fps" to fmt(if (seen.isEmpty()) 0.0 else hz * seen.size.toDouble() / (seen.size + skipped)),
    )
}

/** How long before an input [warmFrames] looks for frames. */
internal const val WARM_NS = 100_000_000L

/**
 * How many of [frames] started in the [WARM_NS] before the input at [anchor]: more than 0, the
 * screen was drawing (a cast's live title) and the input's first frame came with the next one,
 * whatever it showed; 0, the screen was still, and the first frame is the input's own.
 */
internal fun warmFrames(frames: List<MotionFrame>, anchor: Long): Int = frames.count { it.start in anchor - WARM_NS until anchor }

/**
 * How a transition ended as [outcome] is logged: a gesture let go as [settled] (commit or cancel)
 * stays that when a new one cuts its settle short.
 */
internal fun settledOutcome(outcome: String, settled: String?): String = if (outcome == "cut" && settled != null) settled else outcome

/** [ns] in milliseconds, to a tenth. */
internal fun fmtMs(ns: Long): String = fmt(ns / NS_PER_MS)

/** [v] to one decimal place, with a point whatever the phone's language. */
internal fun fmt(v: Double): String = String.format(Locale.ROOT, "%.1f", v)
