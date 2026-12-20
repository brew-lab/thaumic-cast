package com.thaumiccast.android.ui

import android.animation.ValueAnimator
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layoutId
import androidx.compose.ui.util.lerp
import com.thaumiccast.android.motion.MotionTrace
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.PROGRESS_THRESHOLD
import com.thaumiccast.android.ui.theme.dsSpring
import com.thaumiccast.android.ui.theme.springTo
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.launch

/** Where on the way to live the picker and "Cast to" have gone, starting (DESIGN.md P-cast-change). */
internal const val START_IDLE_OUT = 0.30f

/** Where on the way to live the live card and "Casting" start to arrive, starting. */
internal const val START_LIVE_IN = 0.35f

/** Where on the way to live the live card and "Casting" have arrived, starting. */
internal const val START_LIVE_END = 0.90f

/** Where on the way back the live card and "Casting" have gone, stopping (falling from 1). */
internal const val STOP_LIVE_OUT = 0.70f

/** Where on the way back the picker and "Cast to" start to arrive, stopping. */
internal const val STOP_IDLE_IN = 0.65f

/** Where on the way back the picker and "Cast to" have arrived, stopping. */
internal const val STOP_IDLE_END = 0.10f

/** Where on the way to live the CastBar has faded, as it slides out in step with the card. */
internal const val BAR_FADE_END = 0.6f

/** How far the change has to come before focus moves and the change is said. */
internal const val CHANGE_SAID_AT = 0.95f

/**
 * The opacity of the idle side (the picker, "Cast to") at [p] of the cast change, 0 idle and 1
 * live, [starting] (going to live) or stopping. Whichever side leaves fades first and the other
 * arrives after, in both directions.
 */
internal fun idleShown(p: Float, starting: Boolean): Float =
    if (starting) 1 - window(p, 0f, START_IDLE_OUT) else 1 - window(p, STOP_IDLE_END, STOP_IDLE_IN)

/** The opacity of the live side (the live card, "Casting") at [p] of the cast change ([idleShown]). */
internal fun liveShown(p: Float, starting: Boolean): Float =
    if (starting) window(p, START_LIVE_IN, START_LIVE_END) else window(p, STOP_LIVE_OUT, 1f)

/** The CastBar's opacity at [p]: it fades over the first [BAR_FADE_END] as it slides away. */
internal fun barAlpha(p: Float): Float = 1 - window(p, 0f, BAR_FADE_END)

/** The Card's height at [p] of the cast change, between the picker's [idle] and the live card's [live]. */
internal fun cardHeight(idle: Int, live: Int, p: Float): Int = lerp(idle, live, p)

/**
 * An opacity that is a window of a change's progress, one window each way ([shown], given the
 * progress and whether the change goes [forward], to 1). After a change that turned back part
 * way it runs on from what it showed then to the end, rather than jumping to the other
 * direction's window.
 */
internal class RunOn(forward: Boolean, private val shown: (p: Float, forward: Boolean) -> Float) {
    /** Going to 1, or back to 0. */
    var forward = forward
        private set
    private var turnedAt = Float.NaN
    private var then = 0f

    /** The change goes forward ([toForward]) or back, from [p]. */
    fun turn(toForward: Boolean, p: Float) {
        if (toForward == forward) return
        then = at(p)
        forward = toForward
        turnedAt = if (p > 0f && p < 1f) p else Float.NaN
    }

    /**
     * The opacity at [p]: this direction's, less the step at the turn (what showed then, less
     * this direction's there), which shrinks to nothing at the end the change goes to.
     */
    fun at(p: Float): Float {
        val now = shown(p, forward)
        if (turnedAt.isNaN()) return now
        val end = if (forward) 1f else 0f
        val left = ((p - end) / (turnedAt - end)).coerceIn(0f, 1f)
        return (now + (then - shown(turnedAt, forward)) * left).coerceIn(0f, 1f)
    }
}

/** The direction of the cast change, and its two sides' opacity, each run on from a turn ([RunOn]). */
internal class CastTurn(starting: Boolean) {
    private val idleSide = RunOn(starting, ::idleShown)
    private val liveSide = RunOn(starting, ::liveShown)

    /** The change goes to live ([toLive]) or back, from [p]. */
    fun turn(toLive: Boolean, p: Float) {
        idleSide.turn(toLive, p)
        liveSide.turn(toLive, p)
    }

    /** The idle side's opacity at [p]. */
    fun idle(p: Float): Float = idleSide.at(p)

    /** The live side's opacity at [p]. */
    fun live(p: Float): Float = liveSide.at(p)
}

/** A still frame of the cast change, for previews: at [p], [starting] or stopping. */
internal class CastStill(val p: Float, val starting: Boolean)

/** Holds the cast change at a frame (previews only). */
internal val LocalCastStill = staticCompositionLocalOf<CastStill?> { null }

/**
 * The cast change (DESIGN.md P-cast-change): one progress, 0 idle and 1 live, on a
 * `SPRING_CHANGE` spring, that the card's height, the faces, the title and the CastBar all read,
 * so they start and end together. A change that turns back retargets the spring from where it is,
 * velocity and all; with Android's animations removed it is instant.
 */
@Stable
internal class CastChange(live: Boolean) {
    private val spring = Animatable(if (live) 1f else 0f, PROGRESS_THRESHOLD)
    val turn = CastTurn(live)

    /** Live, or going to it: state, so every reader in a composition hears it flip. */
    var live by mutableStateOf(live)
        private set
    internal var still: CastStill? = null
    internal var pending = false

    /** The progress now: read it in layout or draw. */
    fun p(): Float = still?.p ?: spring.value

    /** The idle side's opacity now ([CastTurn.idle]). */
    fun idle(): Float = still?.let { idleShown(it.p, it.starting) } ?: turn.idle(spring.value)

    /** The live side's opacity now ([CastTurn.live]). */
    fun live(): Float = still?.let { liveShown(it.p, it.starting) } ?: turn.live(spring.value)

    /** Whether the change has all but come to the side it goes to ([CHANGE_SAID_AT] of the way). */
    fun nearlyThere(): Boolean = if (live) p() >= CHANGE_SAID_AT else p() <= 1 - CHANGE_SAID_AT

    /** Plans the change to [toLive], in the composition that hears it. */
    fun plan(toLive: Boolean) {
        if (toLive == live) return
        // Read unobserved: a read here would recompose the screen again on the spring's first frame.
        turn.turn(toLive, Snapshot.withoutReadObservation { spring.value })
        live = toLive
        pending = true
    }

    /** Runs the planned change: launched beside any change it cuts into, so velocity carries. */
    suspend fun run(animate: Boolean) {
        val to = if (live) 1f else 0f
        if (animate) spring.springTo(to, dsSpring(DsMotion.SPRING_CHANGE)) else spring.snapTo(to)
    }
}

/** The cast change for a screen [live] or not, planned as it changes ([CastChange]). */
@Composable
internal fun rememberCastChange(live: Boolean): CastChange {
    val change = remember { CastChange(live) }
    change.still = LocalCastStill.current
    change.plan(live)
    val scope = rememberCoroutineScope()
    SideEffect {
        if (!change.pending) return@SideEffect
        change.pending = false
        scope.launch(start = CoroutineStart.UNDISPATCHED) { change.run(ValueAnimator.areAnimatorsEnabled()) }
    }
    return change
}

/**
 * The Card's two faces, [idle] (the picker) and [live] (the live card, or null while there is
 * none to show), each in a slot of its own, so the face that leaves is the same node that was
 * there, mid-press and all. The Card's height is between the two faces' at the change's
 * progress, and each face fades in its window of it, clipped by the Card ([CastChange]). The face
 * not being gone to is out of the accessibility tree and takes no touch from the change's first
 * frame, and its notices say nothing ([LocalOnScreen]); once it has faded it is not placed, so it
 * is not drawn, hit or focused, and at rest its loops hold ([LocalCovered]). The face gone to
 * takes no touch until it shows. The picker stays composed under the live card, so coming back
 * to it replays nothing. What arrives or leaves in a face while it moves or is out of view goes at
 * once ([HoldArrivals]), so nothing runs a second entrance on top of the change's.
 */
@Composable
internal fun CardFaces(change: CastChange, idle: @Composable () -> Unit, live: (@Composable () -> Unit)?) {
    val onScreen = LocalOnScreen.current
    val covered = LocalCovered.current
    val atRest by remember(change) { derivedStateOf { change.p() == if (change.live) 1f else 0f } }
    // The Card's padding, which a focus ring or the bevel may reach into.
    val bleed = DsSpace.s5
    Layout(
        content = {
            key(IDLE) { Face(IDLE, shown = !change.live, onScreen, covered || (change.live && atRest), { change.idle() }, idle) }
            live?.let { key(LIVE) { Face(LIVE, shown = change.live, onScreen, covered || (!change.live && atRest), { change.live() }, it) } }
        },
        modifier = Modifier.drawWithContent {
            val b = bleed.toPx()
            clipRect(-b, -b, size.width + b, size.height + b) { this@drawWithContent.drawContent() }
        },
    ) { measurables, constraints ->
        MotionTrace.count("card")
        val loose = constraints.copy(minHeight = 0)
        val picker = measurables.first { it.layoutId == IDLE }.measure(loose)
        val card = measurables.firstOrNull { it.layoutId == LIVE }?.measure(loose)
        val height = cardHeight(picker.height, card?.height ?: picker.height, change.p()).coerceIn(constraints.minHeight, constraints.maxHeight)
        layout(constraints.maxWidth, height) {
            picker.place(0, 0)
            card?.place(0, 0)
        }
    }
}

/** One face of the Card: [shown] (the one gone to) or not, at the opacity [alpha] ([placedWhile], [seenOnly]). */
@Composable
private fun Face(id: String, shown: Boolean, onScreen: Boolean, covered: Boolean, alpha: () -> Float, content: @Composable () -> Unit) {
    Box(
        Modifier
            .layoutId(id)
            .placedWhile(shown, alpha)
            .graphicsLayer { this.alpha = alpha() }
            .seenOnly(shown, alpha),
    ) {
        CompositionLocalProvider(LocalOnScreen provides (onScreen && shown), LocalCovered provides covered) {
            // What comes or goes in a face that is not settled in view goes with the face.
            HoldArrivals({ !shown || alpha() < 1f }, content)
        }
    }
}

private const val IDLE = "idle"
private const val LIVE = "live"
