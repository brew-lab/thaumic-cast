package com.thaumiccast.android.ui

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import com.thaumiccast.android.ui.theme.LocalDsColors

/** How far each screen slides on the swap's axis (M3 shared axis X, DESIGN.md D5 P-swap). */
internal val SWAP_SHIFT = 30.dp

/** Where on the swap the screen being left has faded and the one arriving starts (M3 fade through). */
internal const val SWAP_THROUGH = 0.35f

/**
 * The back gesture's progress as the swap's: decelerated, so the screen moves most at the start
 * of the drag and the fade through lands near M3's back threshold.
 */
internal val backEasing = CubicBezierEasing(0f, 0f, 0f, 1f)

/** How far the main screen is moved toward the end at [p] of the way to Settings (0 shows it, 1 Settings), in [SWAP_SHIFT]s. */
internal fun mainShift(p: Float): Float = -p

/** The main screen's opacity at [p]: it fades over the first [SWAP_THROUGH]. */
internal fun mainShown(p: Float): Float = 1 - window(p, 0f, SWAP_THROUGH)

/** How far Settings is moved toward the end at [p], in [SWAP_SHIFT]s: it comes in from the end. */
internal fun settingsShift(p: Float): Float = 1 - p

/** Settings' opacity at [p]: it fades in after [SWAP_THROUGH]. */
internal fun settingsShown(p: Float): Float = window(p, SWAP_THROUGH, 1f)

/**
 * The main screen and Settings, [progress] of the way from one to the other, as M3's shared axis
 * X: each slides [SWAP_SHIFT] on the axis, the one being left fading over the first
 * [SWAP_THROUGH] and the one arriving after, so the two never show at once. Both stay composed,
 * so neither is built mid-swap and coming back replays nothing; the covered one is not drawn.
 * [settings] is null until it is first composed. [progress] is read in the draw only, so a frame
 * of the swap recomposes nothing. In right-to-left, the end edge is the left, so it all mirrors.
 *
 * The screen being left ([open] says which) is out of the accessibility tree and takes no touch
 * from the start of the swap, and the one arriving says its arrival notices ([LocalOnScreen])
 * only once it has [arrived], come to rest, so a back gesture given up, which shows the main screen for a moment,
 * says nothing, and Settings, which stayed, says nothing again.
 */
@Composable
internal fun ScreenSwap(
    progress: () -> Float,
    open: Boolean,
    main: @Composable () -> Unit,
    settings: (@Composable () -> Unit)?,
    arrived: Boolean,
) {
    val towardEnd = if (LocalLayoutDirection.current == LayoutDirection.Ltr) 1f else -1f
    Box(Modifier.fillMaxSize().background(LocalDsColors.current.ground)) {
        Posed(towardEnd, { mainShift(progress()) }, { mainShown(progress()) }, shown = !open, settled = arrived && !open, main)
        settings?.let { Posed(towardEnd, { settingsShift(progress()) }, { settingsShown(progress()) }, shown = open, settled = arrived && open, it) }
    }
}

/**
 * One screen of the swap, [shift] [SWAP_SHIFT]s toward the end at the opacity [alpha], in the
 * accessibility tree and touchable while [shown].
 */
@Composable
private fun Posed(towardEnd: Float, shift: () -> Float, alpha: () -> Float, shown: Boolean, settled: Boolean, content: @Composable () -> Unit) {
    Box(
        Modifier
            .fillMaxSize()
            .graphicsLayer {
                translationX = shift() * SWAP_SHIFT.toPx() * towardEnd
                this.alpha = alpha()
            }
            // Inside the layer, so only where the screen is drawn takes the touch.
            .then(if (shown) Modifier else Modifier.clearAndSetSemantics { }.pointerInput(Unit) { swallowTouches() }),
    ) {
        CompositionLocalProvider(LocalOnScreen provides settled, content = content)
    }
}

/** Takes every touch before what is inside sees it. */
internal suspend fun PointerInputScope.swallowTouches() {
    awaitPointerEventScope {
        while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() }
    }
}
