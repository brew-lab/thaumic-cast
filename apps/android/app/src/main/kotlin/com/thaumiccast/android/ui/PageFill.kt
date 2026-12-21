package com.thaumiccast.android.ui

import android.animation.ValueAnimator
import androidx.compose.animation.core.Animatable
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.layout
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.util.lerp
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.PROGRESS_THRESHOLD
import com.thaumiccast.android.ui.theme.dsSpring
import com.thaumiccast.android.ui.theme.springTo
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.launch

/**
 * The Card's least height at [p] of the change between fitting its content (0) and filling the
 * page's room down to the bar (1), [filled] being the side it goes to: [space] is that room and
 * [natural] the content's height now. At rest it is the room while filled, and nothing while not,
 * so the content alone sizes it. On the way it runs from [from], the height the Card showed when
 * the change began or turned back at [turnedAt], to where it goes, so the Card neither snaps nor
 * stops short, and a change that turns back part way runs on from the height it had, at its speed.
 */
internal fun fillHeight(p: Float, filled: Boolean, from: Int, turnedAt: Float, natural: Int, space: Int): Int {
    val end = if (filled) 1f else 0f
    if (filled && p >= 1f || !filled && p <= 0f || turnedAt == end) return if (filled) space else 0
    // Past 1 while the spring's speed still carries it on from the turn, so the height does too.
    val left = ((p - end) / (turnedAt - end)).coerceAtLeast(0f)
    return lerp(if (filled) maxOf(space, natural) else natural, from, left)
}

/**
 * A Card that fills the page's room down to the bar while [filled] (DESIGN.md §11 call 109): the
 * page's column ([Page]) gives it that room as its least height, and it centres its content in it,
 * or keeps it to the top while [top] (the tour's steps, whose heads must not move between steps;
 * §11 call 110) ([fillContent]). Its height eases between fitting and filling on one `SPRING_CHANGE` progress,
 * the cast change's spring, so a fill that changes with a cast stopping moves with it as one.
 * The Card notes its height each frame of the way ([measured]), and the column reads it the frame
 * after ([fillHeight]).
 */
@Stable
class PageFill internal constructor(filled: Boolean, internal val top: Boolean = false) {
    private val spring = Animatable(if (filled) 1f else 0f, PROGRESS_THRESHOLD)

    /** Filling, or going to: state the column reads, so it measures again when it flips. */
    private var filled by mutableStateOf(filled)

    /** The side last asked for, kept out of state so the composition that asks never reads it. */
    private var asked = filled
    private var heard = filled
    private var natural = 0
    private var shown = 0
    private var from = 0
    private var turnedAt = if (filled) 1f else 0f

    /** Goes to the side [filled] names: true if that is a change, for the caller to [run]. */
    internal fun ask(filled: Boolean): Boolean {
        if (filled == asked) return false
        asked = filled
        this.filled = filled
        return true
    }

    /** The Card's height with its content alone ([natural]) and as it was laid out ([height]). */
    internal fun measured(natural: Int, height: Int) {
        this.natural = natural
        shown = height
    }

    /** A preview's frame of the change to the side asked for, from rest on the other. */
    internal var still: Float? = null

    /** The Card's least height in a page with [space] left for it, at progress [p]: read in layout. */
    internal fun minHeight(space: Int, p: Float = spring.value): Int {
        still?.let { return fillHeight(it, filled, if (filled) natural else space, if (filled) 0f else 1f, natural, space) }
        // The change starts, or turns back, from the height the Card showed last frame: the
        // frame that swaps the content measures the Card after this.
        if (filled != heard) {
            heard = filled
            from = shown
            turnedAt = p
        }
        return fillHeight(p, filled, from, turnedAt, natural, space)
    }

    /** Runs to the side [filled] names, or goes there at once with Android's animations removed. */
    internal suspend fun run(animate: Boolean) {
        val to = if (asked) 1f else 0f
        if (animate) spring.springTo(to, dsSpring(DsMotion.SPRING_CHANGE)) else spring.snapTo(to)
    }
}

/** Holds a [PageFill] at a frame of its change (previews only). */
internal val LocalFillStill = staticCompositionLocalOf<Float?> { null }

/**
 * A [PageFill] that fills while [filled], easing when that changes, from the next frame; its
 * content kept to the [top] rather than centred.
 */
@Composable
internal fun rememberPageFill(filled: Boolean, top: Boolean = false): PageFill {
    val fill = remember { PageFill(filled, top) }
    fill.still = LocalFillStill.current
    val changed = fill.ask(filled)
    val scope = rememberCoroutineScope()
    SideEffect { if (changed) scope.launch(start = CoroutineStart.UNDISPATCHED) { fill.run(ValueAnimator.areAnimatorsEnabled()) } }
    return fill
}

/**
 * Inside a filling Card's padding ([PageFill]): measures the content as it is, notes the Card's
 * height with it ([padding] being the Card's padding in the block, both ends), and centres it in
 * the height the Card was given, or places it at the top ([PageFill.top]).
 */
internal fun Modifier.fillContent(fill: PageFill, padding: Dp): Modifier = layout { measurable, constraints ->
    val content = measurable.measure(constraints.copy(minHeight = 0))
    val height = maxOf(content.height, constraints.minHeight)
    fill.measured(content.height + padding.roundToPx(), height + padding.roundToPx())
    layout(content.width, height) { content.place(0, if (fill.top) 0 else (height - content.height) / 2) }
}
