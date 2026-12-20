package com.thaumiccast.android.motion

import android.app.Activity
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.util.Log
import android.view.MotionEvent
import android.view.ViewConfiguration
import androidx.metrics.performance.FrameDataApi31
import androidx.metrics.performance.JankStats
import androidx.metrics.performance.PerformanceMetricsState
import kotlin.math.hypot

/**
 * The motion probe of debug and benchmark builds: times the app's transitions against the
 * frames Android drew for them (JankStats), and logs one line per transition under [TAG], to be
 * read off the phone with logcat. The release build has a no-op of the same name.
 *
 * A transition runs from [begin] to [end] (or for a [window]); its frames are those whose UI work
 * ended after it began and that started before it ended. An anchor ([anchor], or a touch through
 * [touch]) is the input it answers: its latency is from that input to the end of its first frame,
 * and `warm` counts the frames drawn just before the input ([warmFrames]), as on a screen that
 * was drawing that first frame is the next one, whatever it shows.
 * A gesture's [release] starts the part its frames are judged on, after its hold.
 * Each line is logged [SETTLE_MS] after the end, as frame data arrives late.
 *
 * Main thread only, but for the frame listener.
 */
object MotionTrace {
    /** True: debug and benchmark builds time transitions (a release build's no-op is false). */
    const val ENABLED = true

    private const val TAG = "ThaumicMotion"
    private const val SETTLE_MS = 1_000L
    private const val KEEP_NS = 30_000_000_000L
    private const val PRESS_TAIL_MS = 300L

    private class Anchor(val kind: String, val nanos: Long)

    private class Run(
        val id: Int,
        val name: String,
        var detail: String?,
        val begin: Long,
        val anchor: Anchor?,
        val counts: Map<String, Int>,
    ) {
        val marks = mutableListOf<String>()
        var from = begin
        var settled: String? = null
        var end = 0L
        var outcome = ""
        var after: Map<String, Int> = emptyMap()

        fun mark(label: String, at: Long) {
            marks += "$label@${fmtMs(at - begin)}"
        }
    }

    private val frames = ArrayDeque<MotionFrame>()
    private val runs = HashMap<String, Run>()
    private val counts = HashMap<String, Int>()
    private val anchors = HashMap<String, Anchor>()
    private val main = Handler(Looper.getMainLooper())
    private var ids = 0
    private var jank: JankStats? = null
    private var holder: PerformanceMetricsState.Holder? = null
    private var hz = 60f
    private var slop = 0
    private var downAt = 0f to 0f
    private var moved = false

    /**
     * Tracks [activity]'s window, in place of any window tracked before, and logs the opening
     * to the main thread's watch ([MainWatch]).
     */
    fun install(activity: Activity) {
        MainWatch.open()
        jank?.isTrackingEnabled = false
        val window = activity.window
        jank = JankStats.createAndTrack(window) { frame ->
            val api31 = frame as? FrameDataApi31
            val f = MotionFrame(
                frame.frameStartNanos,
                frame.frameDurationUiNanos,
                api31?.frameDurationTotalNanos ?: frame.frameDurationUiNanos,
                frame.isJank,
                (api31?.frameOverrunNanos ?: 0L) > 0L,
            )
            synchronized(frames) {
                frames.addLast(f)
                while (frames.isNotEmpty() && f.start - frames.first().start > KEEP_NS) frames.removeFirst()
            }
        }
        holder = PerformanceMetricsState.getHolderForHierarchy(window.decorView)
        hz = window.decorView.display?.refreshRate ?: hz
        slop = ViewConfiguration.get(activity).scaledTouchSlop
        val scale = Settings.Global.getFloat(activity.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f)
        Log.i(
            TAG,
            "MOTION_DEVICE v=1 model=${Build.MODEL.replace(' ', '_')} sdk=${Build.VERSION.SDK_INT} " +
                "hz=${fmt(hz.toDouble())} animScale=${fmt(scale.toDouble())}",
        )
    }

    /** Notes a touch on the main window: a press runs from its down until [PRESS_TAIL_MS] after its up. */
    fun touch(event: MotionEvent) {
        val nanos = if (Build.VERSION.SDK_INT >= 34) event.eventTimeNanos else event.eventTime * 1_000_000L
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                anchors["down"] = Anchor("down", nanos)
                downAt = event.rawX to event.rawY
                moved = false
                begin("press", anchor = "down")
            }
            MotionEvent.ACTION_MOVE ->
                if (hypot(event.rawX - downAt.first, event.rawY - downAt.second) > slop) moved = true
            MotionEvent.ACTION_UP -> {
                anchors["tap"] = Anchor("tap", nanos)
                val id = runs["press"]?.id ?: return
                val outcome = if (moved) "drag" else "tap"
                main.postDelayed({ end("press", outcome, id) }, PRESS_TAIL_MS)
            }
            MotionEvent.ACTION_CANCEL -> end("press", "cancel")
        }
    }

    /** Notes an input of [kind] now, for a later [begin] to answer. */
    fun anchor(kind: String) {
        anchors[kind] = Anchor(kind, System.nanoTime())
    }

    /**
     * Starts the transition [name] (ending one of that name still running, as cut), answering the
     * last [anchor] input if it came within [maxAgeMs]. Returns its id, for [end].
     */
    fun begin(name: String, detail: String? = null, anchor: String? = null, maxAgeMs: Long = 3_000L): Int {
        end(name, "cut")
        val now = System.nanoTime()
        val from = anchor?.let(anchors::get)?.takeIf { now - it.nanos in 0..maxAgeMs * 1_000_000L }
        runs[name] = Run(++ids, name, detail, now, from, HashMap(counts))
        holder?.state?.putState(name, detail ?: "on")
        return ids
    }

    /** Notes [label] at this point of the transition [name]. */
    fun mark(name: String, label: String) {
        runs[name]?.mark(label, System.nanoTime())
    }

    /**
     * Notes the finger letting go of the gesture [name] (with [detail], if given): its frames are
     * judged from here, the time before is its hold, and it ends as [outcome] even if cut short.
     */
    fun release(name: String, outcome: String, detail: String? = null) {
        val run = runs[name] ?: return
        run.from = System.nanoTime()
        run.mark("release", run.from)
        run.settled = outcome
        detail?.let { run.detail = it }
    }

    /** Ends the transition [name], if it runs (as begun with [id], unless 0), as [outcome]. */
    fun end(name: String, outcome: String = "done", id: Int = 0) {
        if (id != 0 && runs[name]?.id != id) return
        val run = runs.remove(name) ?: return
        run.end = System.nanoTime()
        run.outcome = settledOutcome(outcome, run.settled)
        if (outcome != run.outcome) run.mark(outcome, run.end)
        run.after = HashMap(counts)
        holder?.state?.removeState(name)
        main.postDelayed({ report(run) }, SETTLE_MS)
    }

    /** A transition [name] of [ms], for changes that end by themselves. */
    fun window(name: String, ms: Long, detail: String? = null, anchor: String? = null) {
        val id = begin(name, detail, anchor)
        main.postDelayed({ end(name, id = id) }, ms)
    }

    /**
     * Starts the trace section [name], for Perfetto; on the main thread, a slow message's
     * `MOTION_MAIN` line names it too. Ends with [endSection], on the same thread.
     */
    fun beginSection(name: String) = MainWatch.begin(name)

    /** Ends the last section [beginSection] started on this thread. */
    fun endSection() = MainWatch.end()

    /** Runs [block] in the trace section [name] ([beginSection]). */
    inline fun <T> section(name: String, block: () -> T): T {
        beginSection(name)
        try {
            return block()
        } finally {
            endSection()
        }
    }

    /** Counts one pass of [counter] (a composition or a layout), reported per transition. */
    fun count(counter: String) {
        counts[counter] = (counts[counter] ?: 0) + 1
    }

    private fun report(run: Run) {
        val (seen, warm) = synchronized(frames) {
            frames.filter { it.start + it.ui >= run.begin && it.start <= run.end } to run.anchor?.let { warmFrames(frames, it.nanos) }
        }
        val fields = linkedMapOf(
            "name" to run.name,
            "detail" to (run.detail ?: "-"),
            "outcome" to run.outcome,
            "anchor" to (run.anchor?.kind ?: "-"),
            "anchorToBeginMs" to (run.anchor?.let { fmtMs(run.begin - it.nanos) } ?: "-"),
            "warm" to (warm?.toString() ?: "-"),
        )
        fields += motionStats(seen, run.begin, run.from, run.end, run.anchor?.nanos, hz)
        fields["hz"] = fmt(hz.toDouble())
        fields["marks"] = run.marks.joinToString(",").ifEmpty { "-" }
        (run.after.keys + run.counts.keys).sorted().forEach { k ->
            fields["c.$k"] = ((run.after[k] ?: 0) - (run.counts[k] ?: 0)).toString()
        }
        Log.i(TAG, "MOTION v=2 " + fields.entries.joinToString(" ") { "${it.key}=${it.value}" })
    }
}
