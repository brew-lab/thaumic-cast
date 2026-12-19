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
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.layout
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.util.lerp
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.PROGRESS_THRESHOLD
import com.thaumiccast.android.ui.theme.dsSpring
import kotlinx.coroutines.launch

/**
 * The Card's least height at [p] of the change between fitting its content (0) and filling the
 * page's room down to the bar (1), [filled] being the side it goes to: [space] is that room, [fit]
 * the height the Card fitted, and [natural] its content's height now. At rest it is the room
 * while filled, and nothing while not, so the content alone sizes it; on the way it runs from the
 * fitted height to the room, so the Card neither snaps to its new content nor stops short of it.
 */
internal fun fillHeight(p: Float, filled: Boolean, fit: Int, natural: Int, space: Int): Int = when {
    filled && p >= 1f -> space
    !filled && p <= 0f -> 0
    else -> lerp(fit, maxOf(space, natural), p)
}

/**
 * A Card that fills the page's room down to the bar while [filled] (DESIGN.md §11 call 109): the
 * page's column ([Page]) gives it that room as its least height, and it centres its content in it
 * ([fillCentre]). Its height eases between fitting and filling on one `SPRING_CHANGE` progress,
 * the cast change's spring, so a fill that changes with a cast stopping moves with it as one.
 * The Card measures its content each frame of the way, and the column reads that height the frame
 * after ([fillHeight]).
 */
@Stable
class PageFill internal constructor(filled: Boolean) {
    private val spring = Animatable(if (filled) 1f else 0f, PROGRESS_THRESHOLD)

    /** Filling, or going to: state, so the column measures again when it flips. */
    var filled by mutableStateOf(filled)
        internal set

    /** The Card's height with its content alone, as last measured. */
    internal var natural = 0
    private var fit = 0
    private var heard = filled

    /** The Card's least height in a page with [space] left for it: read it in layout. */
    internal fun minHeight(space: Int): Int {
        // Going to fill, the height it fitted is the content it had before: the frame that
        // swaps the content measures the Card after this.
        if (filled != heard) {
            heard = filled
            if (filled) fit = natural
        }
        return fillHeight(spring.value, filled, if (filled) fit else natural, natural, space)
    }

    /** Runs to the side [filled] names, or goes there at once with Android's animations removed. */
    internal suspend fun run(animate: Boolean) {
        val to = if (filled) 1f else 0f
        if (animate) spring.animateTo(to, dsSpring(DsMotion.SPRING_CHANGE)) else spring.snapTo(to)
    }
}

/** A [PageFill] that fills while [filled], easing when that changes. */
@Composable
internal fun rememberPageFill(filled: Boolean): PageFill {
    val fill = remember { PageFill(filled) }
    val changed = fill.filled != filled
    fill.filled = filled
    val scope = rememberCoroutineScope()
    SideEffect { if (changed) scope.launch { fill.run(ValueAnimator.areAnimatorsEnabled()) } }
    return fill
}

/**
 * Inside a filling Card's padding ([PageFill]): measures the content as it is, notes the Card's
 * height with it ([padding] being the Card's padding in the block, both ends), and centres it in
 * the height the Card was given.
 */
internal fun Modifier.fillCentre(fill: PageFill, padding: Dp): Modifier = layout { measurable, constraints ->
    val content = measurable.measure(constraints.copy(minHeight = 0))
    fill.natural = content.height + padding.roundToPx()
    val height = maxOf(content.height, constraints.minHeight)
    layout(content.width, height) { content.place(0, (height - content.height) / 2) }
}
