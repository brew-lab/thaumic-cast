package com.thaumiccast.android.ui

import android.animation.ValueAnimator
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layoutId
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.util.lerp
import com.thaumiccast.android.motion.MotionTrace
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.PROGRESS_THRESHOLD
import com.thaumiccast.android.ui.theme.dsSpring
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** How far through a change's progress the words being left have faded (packages/ui morph.ts `OUT_END`). */
internal const val TURN_OUT_END = 0.4f

/** How far through a change's progress the new words start to fade in (morph.ts `IN_START`). */
internal const val TURN_IN_START = 0.5f

/** How far through a change's progress the new words have arrived: before the spring's slow tail. */
internal const val TURN_IN_END = 0.97f

/** How far [p] is through the window [from] to [to] of a progress: 0 before it, 1 after (`win`). */
internal fun window(p: Float, from: Float, to: Float): Float = ((p - from) / (to - from)).coerceIn(0f, 1f)

/**
 * How far the words being left are through their fade at [p] of the change: over the first
 * [TURN_OUT_END] of it, linear in the progress (the spring already eases it). Their opacity is 1
 * less this; they rise by this share of `--space-1`.
 */
internal fun turnOut(p: Float): Float = window(p, 0f, TURN_OUT_END)

/**
 * How far the new words are through their fade at [p] of the change: from [TURN_IN_START] to
 * [TURN_IN_END]. Their opacity is this; they come up from this share short of `--space-1` below.
 */
internal fun turnIn(p: Float): Float = window(p, TURN_IN_START, TURN_IN_END)

/** The box's inline size at [t] of the change, from [from] to [to], in step with the progress. */
internal fun turnWidth(from: Int, to: Int, t: Float): Int = lerp(from, to, t.coerceIn(0f, 1f))

/** The point of a change at which the leaving words are [step] of the way through their fade ([turnOut]). */
internal fun turnOutAt(step: Float): Float = step.coerceIn(0f, 1f) * TURN_OUT_END

/**
 * Where the progress of a new change starts when it comes at [p] of the last ([turning] while
 * that runs): at 0 from rest. Cutting in, the words that were arriving become the ones leaving,
 * so it starts where they leave from the opacity they have reached ([turnOutAt]); or null while
 * they have not begun to show, when the words already leaving go on leaving and the new words
 * take the arriving slot.
 */
internal fun turnRestart(p: Float, turning: Boolean): Float? = when {
    !turning -> 0f
    p <= TURN_IN_START -> null
    else -> turnOutAt(1 - turnIn(p))
}

/** A still frame of a change, for previews: from [from] to the words shown, at [at] of it. */
internal class TurnStill(val from: Any, val at: Float)

/** Holds every [Turns] whose words are of [TurnStill.from]'s class at that frame (previews only). */
internal val LocalTurnStill = staticCompositionLocalOf<TurnStill?> { null }

/**
 * A [Turns]' change: the words it comes [from] (null at rest) and goes [to], on one spring
 * progress [p], 0 at [from] and 1 at [to]. Planned in the composition that brings new words, so
 * the change begins on the next frame; run by [run], which keeps the spring's velocity when a
 * change cuts into another.
 */
private class TurnPlan<T : Any>(var to: T) {
    var from: T? = null
    val p = Animatable(1f, PROGRESS_THRESHOLD)

    /** 1 while going to [to]; 0 while a change has turned back to [from]. */
    var target = 1f

    /** Where the progress snaps before it runs, for a change that starts over; null to run on. */
    var restartAt: Float? = null

    /** The width the box was last laid out at, and the width and point the change eases from. */
    var laidOut = 0
    var startWidth = 0
    var startAt = 0f

    /** Whether a plan waits for [run]. */
    var pending = false

    /** Bumped when a change ends, so the words left go from the composition. */
    private var settled by mutableIntStateOf(0)

    /** Reads [settled], so the composition that calls it is redone when a change ends. */
    fun observeEnd(): Int = settled

    /** The words shown at rest, or being gone to. */
    val goal: T get() = if (target == 1f) to else from ?: to

    /** Plans the change to [words] at [p] of the one running, if any. */
    fun plan(words: T) {
        val now = p.value
        val from = from
        when {
            words == goal -> return
            from != null && words == from -> target = 0f
            from != null && words == to -> target = 1f
            from == null -> restart(to, words, 0f)
            turnIn(now) == 0f -> {
                to = words
                target = 1f
            }
            else -> restart(to, words, checkNotNull(turnRestart(now, turning = true)))
        }
        pending = true
    }

    private fun restart(leaving: T, words: T, at: Float) {
        from = leaving
        to = words
        target = 1f
        restartAt = at
        startWidth = laidOut
        startAt = at
    }

    /** Runs the planned change to its end, then lets the words left go; timed under [trace]. */
    suspend fun run(animate: Boolean, trace: String?) {
        val timed = if (MotionTrace.ENABLED) traceTurn(goal, trace) else null
        try {
            restartAt?.let { p.snapTo(it) }
            restartAt = null
            if (animate) p.animateTo(target, dsSpring(DsMotion.SPRING_SPATIAL)) else p.snapTo(target)
            timed?.let { MotionTrace.end(it.first, "done", it.second) }
        } catch (e: CancellationException) {
            timed?.let { MotionTrace.end(it.first, "cut", it.second) }
            throw e
        }
        if (target == 0f) to = from ?: to
        from = null
        target = 1f
        p.snapTo(1f)
        settled++
    }
}

/**
 * Words that take turns when they change (DESIGN.md A-button "Changing state", §11 call 75), on
 * one progress, a `SPRING_SPATIAL` spring (D3): the words being left fade out with a `--space-1`
 * rise by [TURN_OUT_END] of it, held where they were at [alignment], out of the flow and the
 * accessibility tree; the new ones fade in from `--space-1` below from [TURN_IN_START] to
 * [TURN_IN_END], so the two never show at once. The box takes its inline size from the old words
 * to the new in step with the progress ([turnWidth]); its block size is the new words', so the
 * line it sits on never moves. Each words' box keeps its node for as long as it shows, so a
 * change that turns back runs back from where it is, velocity and all, and the Clacks in it never
 * restart. Neither is clipped to the box: a Button clips them at its own edge. With Android's
 * animations removed the change is instant. [content] draws [words]. Debug and benchmark builds
 * time a change under [trace] ([traceTurn]).
 */
@Composable
internal fun <T : Any> Turns(
    words: T,
    modifier: Modifier = Modifier,
    alignment: Alignment = Alignment.CenterStart,
    trace: String? = null,
    content: @Composable (T) -> Unit,
) {
    val plan = remember { TurnPlan(words) }
    plan.observeEnd()
    val still = LocalTurnStill.current?.takeIf { it.from::class == words::class }
    if (still == null) plan.plan(words)
    val scope = rememberCoroutineScope()
    SideEffect {
        if (!plan.pending) return@SideEffect
        plan.pending = false
        // Launched beside the run it replaces, so the spring keeps its velocity.
        scope.launch { plan.run(ValueAnimator.areAnimatorsEnabled(), trace) }
    }
    @Suppress("UNCHECKED_CAST")
    val from = still?.from as T? ?: plan.from
    val to = if (still != null) words else plan.to
    val goalIsTo = still != null || plan.target == 1f
    // Read in layout and draw only, so a frame of the change recomposes nothing.
    val t = { if (from == null) 1f else still?.at ?: plan.p.value }
    Layout(
        content = {
            from?.let {
                key(it) {
                    Box(
                        Modifier
                            .layoutId(FROM)
                            .then(if (goalIsTo) Modifier.clearAndSetSemantics { } else Modifier)
                            .graphicsLayer {
                                val step = turnOut(t())
                                alpha = 1 - step
                                translationY = -step * DsSpace.s1.toPx()
                            },
                    ) { content(it) }
                }
            }
            key(to) {
                Box(
                    Modifier
                        .layoutId(TO)
                        .then(if (goalIsTo) Modifier else Modifier.clearAndSetSemantics { })
                        .graphicsLayer {
                            val step = turnIn(t())
                            alpha = step
                            translationY = (1 - step) * DsSpace.s1.toPx()
                        },
                ) { content(to) }
            }
        },
        modifier = modifier,
    ) { measurables, constraints ->
        MotionTrace.count("turn")
        val loose = constraints.copy(minWidth = 0, minHeight = 0)
        val arriving = measurables.first { it.layoutId == TO }.measure(loose)
        val left = measurables.firstOrNull { it.layoutId == FROM }?.measure(loose)
        val width = when {
            left == null -> arriving.width
            still != null -> turnWidth(left.width, arriving.width, still.at)
            else -> turnWidth(plan.startWidth, arriving.width, (t() - plan.startAt) / (1 - plan.startAt))
        }.coerceIn(constraints.minWidth, constraints.maxWidth)
        plan.laidOut = width
        val height = arriving.height.coerceIn(constraints.minHeight, constraints.maxHeight)
        val box = IntSize(width, height)
        layout(width, height) {
            arriving.place(alignment.align(IntSize(arriving.width, arriving.height), box, layoutDirection))
            left?.place(alignment.align(IntSize(left.width, left.height), box, layoutDirection))
        }
    }
}

private const val FROM = "from"
private const val TO = "to"

/**
 * Debug and benchmark builds time a change to [words] (MotionTrace) until its effect ends,
 * from the input it answers ([turnAnchor]): under [trace], or by default the title and button
 * words by kind; and what they turn to. Returns the name and the run's id, to end it.
 */
private fun traceTurn(words: Any, trace: String?): Pair<String, Int> {
    val (kind, detail) = when (words) {
        is PageTitle -> "title" to if (words.live) "live" else "idle"
        is ButtonFace -> "button-words" to words.status.name.lowercase(java.util.Locale.ROOT)
        else -> "words" to null
    }
    val name = trace ?: kind
    val (anchor, maxAgeMs) = turnAnchor(words, name)
    return name to MotionTrace.begin(name, detail, anchor, maxAgeMs)
}

/**
 * The input a change to [words] timed as [trace] answers, and how old it may be: the Cast
 * button's "Starting…" ([CAST_WORDS]) and the "Casting" title answer the consent given, as the
 * cast's start does (CastScreen), so the time the rooms take to start is not read as the
 * screen's; the rest, such as another Button turning busy, answer a tap.
 */
internal fun turnAnchor(words: Any, trace: String): Pair<String, Long> =
    if (trace == CAST_WORDS && words is ButtonFace && words.status == ButtonStatus.BUSY || words is PageTitle && words.live) {
        "consent" to CONSENT_ANCHOR_MS
    } else {
        "tap" to 3_000L
    }
