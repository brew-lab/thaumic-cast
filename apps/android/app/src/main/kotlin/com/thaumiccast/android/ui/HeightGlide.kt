package com.thaumiccast.android.ui

import android.animation.ValueAnimator
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationVector1D
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.layout.layout
import androidx.compose.ui.unit.constrainHeight
import androidx.compose.ui.util.lerp
import com.thaumiccast.android.motion.MotionTrace
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.PROGRESS_THRESHOLD
import com.thaumiccast.android.ui.theme.dsSpring
import com.thaumiccast.android.ui.theme.springTo
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.launch

/**
 * How much of a change of shape is still to come at [p] of its spring, running to [to] from
 * [turnedAt], where it began or turned back: 1 there, 0 at the end, held to that range.
 */
internal fun leftOf(p: Float, to: Float, turnedAt: Float): Float =
    if (turnedAt == to) 0f else ((p - to) / (turnedAt - to)).coerceIn(0f, 1f)

/**
 * A box's height that glides when its content changes shape after it has shown (late data: a
 * second room playing turns the cast's rows into a master line and a fold), rather than jumping
 * (DESIGN.md T-motion). From the change it runs from the height it showed to the content's
 * height now, read each frame, on one `SPRING_SPATIAL` progress, so a content that itself moves
 * on (a fold opening inside) is followed rather than chased, and the glide ends exactly on it.
 * Each change runs the spring the other way, so one that comes mid-glide starts from the height
 * then, at the spring's speed. The progress is read in layout only.
 */
@Stable
internal class HeightGlide {
    private val spring = Animatable(0f, PROGRESS_THRESHOLD)
    private var to = 0f
    private var turnedAt = 0f
    private var from = 0
    private var shown = -1

    /** Whether the height is still on its way to the content's, as last laid out. */
    var gliding = false
        private set

    /** The content changed shape, at progress [p]: glide from the height shown, once laid out. True if there was one. */
    fun change(p: Float = spring.value): Boolean {
        if (shown < 0) return false
        turnedAt = p
        to = 1 - to
        from = shown
        return true
    }

    /** The box's height for content [natural] tall, at the progress now; read in layout. */
    fun height(natural: Int, p: Float = spring.value): Int {
        val left = leftOf(p, to, turnedAt)
        gliding = left > 0f
        return lerp(natural, from, left).also { shown = it }
    }

    /** Runs the glide, or ends it at once with Android's animations removed. */
    suspend fun run(animate: Boolean) {
        if (animate) spring.springTo(to, dsSpring(DsMotion.SPRING_SPATIAL)) else spring.snapTo(to)
    }
}

/**
 * A [HeightGlide] that glides each time [shape] changes, or changes at once while what is
 * around it moves it ([LocalArrivalsHeld]). Debug and benchmark builds time each glide as
 * [trace], if named, from no tap, detailed as the shape it goes from and to ("1to3").
 */
@Composable
internal fun rememberHeightGlide(shape: Any, trace: String? = null): HeightGlide {
    val held = LocalArrivalsHeld.current
    val glide = remember { HeightGlide() }
    val last = remember { arrayOf(shape) }
    val scope = rememberCoroutineScope()
    SideEffect {
        if (last[0] == shape) return@SideEffect
        val from = last[0]
        last[0] = shape
        if (!glide.change()) return@SideEffect
        val timed = trace?.takeIf { MotionTrace.ENABLED }
        scope.launch(start = CoroutineStart.UNDISPATCHED) {
            val id = timed?.let { MotionTrace.begin(it, "${from}to$shape") } ?: 0
            try {
                glide.run(ValueAnimator.areAnimatorsEnabled() && !held())
                timed?.let { MotionTrace.end(it, "done", id) }
            } catch (e: CancellationException) {
                timed?.let { MotionTrace.end(it, "cut", id) }
                throw e
            }
        }
    }
    return glide
}

/**
 * Lays the content out at the [glide]'s height, cut there while it glides in the block axis
 * with the focus ring's room past it, as a fold is ([folded]).
 */
internal fun Modifier.glides(glide: HeightGlide): Modifier = this
    .layout { measurable, constraints ->
        val content = measurable.measure(constraints.copy(minHeight = 0))
        val height = constraints.constrainHeight(glide.height(content.height))
        layout(content.width, height) { content.place(0, 0) }
    }
    .drawWithContent {
        if (!glide.gliding) return@drawWithContent drawContent()
        val ring = (DsShape.lineBold * 2).toPx()
        clipRect(-size.width, -ring, size.width * 2, size.height + ring) { this@drawWithContent.drawContent() }
    }

/**
 * A progress that springs to [target] on [stiffness] (one of DsMotion's `SPRING_*`) each time it
 * changes, from the frame after the composition that changes it; at once with Android's
 * animations removed or while what is around it moves it ([LocalArrivalsHeld]). Starts at
 * [target]. Read its value in layout or draw only.
 */
@Composable
internal fun rememberSpringTo(target: Float, stiffness: Float): Animatable<Float, AnimationVector1D> {
    val held = LocalArrivalsHeld.current
    val anim = remember { Animatable(target, PROGRESS_THRESHOLD) }
    val asked = remember { floatArrayOf(target) }
    val scope = rememberCoroutineScope()
    SideEffect {
        if (asked[0] == target) return@SideEffect
        asked[0] = target
        scope.launch(start = CoroutineStart.UNDISPATCHED) {
            if (ValueAnimator.areAnimatorsEnabled() && !held()) anim.springTo(target, dsSpring(stiffness)) else anim.snapTo(target)
        }
    }
    return anim
}
