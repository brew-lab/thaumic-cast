package com.thaumiccast.android.ui

import android.animation.ValueAnimator
import androidx.compose.animation.core.Animatable
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.layout
import androidx.compose.ui.util.lerp
import com.thaumiccast.android.motion.MotionTrace
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.PROGRESS_THRESHOLD
import com.thaumiccast.android.ui.theme.dsSpring
import com.thaumiccast.android.ui.theme.springTo
import kotlin.coroutines.cancellation.CancellationException
import kotlin.math.abs
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.launch

/** Where on the way open a fold's content starts to show (DESIGN.md M-disclosure). */
internal const val FOLD_IN = 0.20f

/** Where on the way open a fold's content has arrived. */
internal const val FOLD_IN_END = 0.90f

/** Where on the way shut (falling from 1) a fold's content has gone, before its height has. */
internal const val FOLD_OUT = 0.70f

/** The name debug and benchmark builds time the cast's rooms fold under (MotionTrace). */
internal const val ROOMS_FOLD = "rooms-fold"

/** The name debug and benchmark builds time the add list and its bar under (MotionTrace). */
internal const val ADD_FOLD = "add-fold"

/** The name debug and benchmark builds time a room's start level's slider under (MotionTrace). */
internal const val START_FOLD = "start-fold"

/** A fold's content's opacity at [p], 0 shut and 1 open, [opening] or shutting. */
internal fun foldShown(p: Float, opening: Boolean): Float =
    if (opening) window(p, FOLD_IN, FOLD_IN_END) else window(p, FOLD_OUT, 1f)

/** A fold's height at [p], its content being [full] tall. */
internal fun foldHeight(full: Int, p: Float): Int = lerp(0, full, p.coerceIn(0f, 1f))

/** A fold's chevron's turn at [p], in degrees: down shut, up open. */
internal fun chevronTurn(p: Float): Float = 180f * p.coerceIn(0f, 1f)

/**
 * Turns the chevron of a Button that opens a fold with it, [opened] of the way, read in the draw;
 * without that, it shows [expanded] as it is.
 */
internal fun Modifier.chevronTurned(expanded: Boolean, opened: (() -> Float)?): Modifier =
    graphicsLayer { rotationZ = chevronTurn(opened?.invoke() ?: if (expanded) 1f else 0f) }

/** A still frame of the fold timed as [name] ([ROOMS_FOLD], [ADD_FOLD], [START_FOLD]), at [p], for previews. */
internal class FoldStill(val name: String, val p: Float)

/** Holds a fold at a frame (previews only). */
internal val LocalFoldStill = staticCompositionLocalOf<FoldStill?> { null }

/**
 * A fold (DESIGN.md M-disclosure): one progress, 0 shut and 1 open, on a `SPRING_SPATIAL`
 * spring, that its height, its content's fade, its chevron and anything that comes with it (the
 * add list's bar) all read, so they start and end together. A fold that turns back retargets the
 * spring from where it is, speed and all, and its content's fade runs on from what it showed
 * ([RunOn]); with Android's animations removed it is instant. An arrival ([Presence]) is a fold
 * too, its content fading on its own windows ([shownAt]).
 */
@Stable
class Fold internal constructor(
    open: Boolean,
    private val trace: FoldTrace?,
    private val shownAt: (p: Float, opening: Boolean) -> Float = ::foldShown,
) {
    private val spring = Animatable(if (open) 1f else 0f, PROGRESS_THRESHOLD)
    private val content = RunOn(open, shownAt)
    internal var still: Float? = null

    /** The progress now: read it in layout or draw. */
    fun p(): Float = still ?: spring.value

    /** The content's opacity now: read it in the draw. */
    fun shown(): Float = still?.let { shownAt(it, content.forward) } ?: content.at(spring.value)

    /**
     * Goes [open] or shut: true if that is a change, for the caller to [run]. Called once a
     * composition is applied, never in it: it reads the spring, which would tie the composition
     * to the spring's frames, and turns the fold, which a composition thrown away would not undo.
     */
    internal fun ask(open: Boolean): Boolean {
        if (open == content.forward) return false
        content.turn(open, spring.value)
        return true
    }

    /**
     * Runs to the side last asked for, or goes there at once with Android's animations removed
     * ([animate] false). Debug and benchmark builds time it from the tap until it comes to rest,
     * marking `p95` where it has all but arrived, or until a turn back cuts it short.
     */
    internal suspend fun run(animate: Boolean) {
        val to = if (content.forward) 1f else 0f
        val t = trace?.takeIf { MotionTrace.ENABLED }
        val id = t?.begin(to == 1f) ?: 0
        var marked = false
        try {
            if (!animate) {
                spring.snapTo(to)
            } else {
                spring.springTo(to, dsSpring(DsMotion.SPRING_SPATIAL)) {
                    if (t != null && !marked && abs(value - to) <= 1 - CHANGE_SAID_AT) {
                        marked = true
                        t.near()
                    }
                }
            }
            t?.end("done", id)
        } catch (e: CancellationException) {
            t?.end("cut", id)
            throw e
        }
    }
}

/**
 * How debug and benchmark builds time a fold's runs under [name] (MotionTrace), from the last
 * tap if [anchor] names it (null for a change nothing tapped). A [shared] one times every fold
 * given it as one run, from the first to start until the last comes to rest, so a list's items
 * moving together read as one change rather than each cutting the last; otherwise each run is
 * its own, and a turn back cuts the one before.
 */
internal class FoldTrace(private val name: String, private val anchor: String? = "tap", private val shared: Boolean = false) {
    private var id = 0
    private var running = 0
    private var marked = false

    /** A run starts, [opening] or shutting: returns its id, for [end]. */
    fun begin(opening: Boolean): Int {
        if (shared && running++ > 0) return id
        id = MotionTrace.begin(name, if (opening) "open" else "shut", anchor = anchor)
        marked = false
        return id
    }

    /** A run has all but arrived (`p95`); shared, only the first to get there says so. */
    fun near() {
        if (marked) return
        marked = shared
        MotionTrace.mark(name, "p95")
    }

    /** The run [id] ends as [outcome]; shared, the timing ends with the last. */
    fun end(outcome: String, id: Int) {
        if (shared && --running > 0) return
        MotionTrace.end(name, outcome, id)
    }
}

/**
 * A fold [open] or shut, moving when that changes ([Fold]), or going there at once while [held]
 * says what is around it moves it ([LocalArrivalsHeld]); timed as [trace] in debug and benchmark
 * builds, and held at a preview's [LocalFoldStill] of that name.
 */
@Composable
internal fun rememberFold(open: Boolean, trace: String? = null, held: () -> Boolean = { false }): Fold {
    val fold = remember { Fold(open, trace?.let(::FoldTrace)) }
    fold.still = LocalFoldStill.current?.takeIf { it.name == trace }?.p
    val scope = rememberCoroutineScope()
    SideEffect { if (fold.ask(open)) scope.launch(start = CoroutineStart.UNDISPATCHED) { fold.run(ValueAnimator.areAnimatorsEnabled() && !held()) } }
    return fold
}

/**
 * The content of a [fold], [open] or shut: as tall as [foldHeight] says, cut there in the block
 * axis only, with the focus ring's room past it and none on its sides, so a flush Button inside
 * keeps the surface it reaches back with (M-disclosure); faded by [Fold.shown]. Shut, it stays
 * composed but is not placed, so it is not drawn, hit or focused, and opening it only lays it out
 * and draws it. From the moment it shuts it is out of the accessibility tree and takes no touch
 * ([seenOnly]). The progress is read in layout and draw only, so a frame of the fold recomposes
 * nothing.
 */
internal fun Modifier.folded(fold: Fold, open: Boolean): Modifier = this
    .layout { measurable, constraints ->
        val content = measurable.measure(constraints.copy(minHeight = 0))
        val p = fold.p()
        layout(content.width, foldHeight(content.height, p)) { if (open || p > 0f) content.place(0, 0) }
    }
    .drawWithContent {
        if (fold.p() >= 1f) {
            drawContent()
        } else {
            val ring = (DsShape.lineBold * 2).toPx()
            clipRect(-size.width, -ring, size.width * 2, size.height + ring) { this@drawWithContent.drawContent() }
        }
    }
    .graphicsLayer { alpha = fold.shown() }
    .seenOnly(open, fold::shown)
