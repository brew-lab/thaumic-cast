package com.thaumiccast.android.ui

import androidx.compose.animation.core.tween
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
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.LocalDsColors

/**
 * The swap's timing when it runs by itself (opening, closing, a back gesture let go or given up):
 * `--dur-spatial`, as it moves a whole screen, on `--ease-effects`, with no overshoot.
 */
internal val swapSpec = tween<Float>(DsMotion.DUR_SPATIAL, easing = DsMotion.easeEffects)

/** How far the main screen moves toward the start as Settings covers it: a share of the width. */
internal const val SWAP_PARALLAX = 0.25f

/**
 * How far the main screen is moved toward the end at [p] of the way to Settings (0 shows it, 1
 * Settings), as a share of the width: it slides [SWAP_PARALLAX] of it toward the start, staying
 * whole, so the back gesture's peek shows it clearly (the slide with parallax Android uses
 * between activities).
 */
internal fun mainShift(p: Float): Float = -SWAP_PARALLAX * p

/** How far Settings is moved toward the end at [p] of the way to it: in from the end edge, over the main screen. */
internal fun settingsShift(p: Float): Float = 1 - p

/** Whether the main screen is composed at [p]: until Settings covers it. */
internal fun mainComposed(p: Float): Boolean = p < 1f

/** Whether Settings is composed at [p] while it is [open] or not: from when it is opened until it has gone. */
internal fun settingsComposed(p: Float, open: Boolean): Boolean = open || p > 0f

/**
 * The main screen and Settings, [progress] of the way from one to the other ([mainShift],
 * [settingsShift]); each is composed only while it shows ([mainComposed], [settingsComposed]), so
 * both are only during the swap. [progress] is read in the draw only, so a frame of the swap
 * recomposes nothing. In right-to-left, the end edge is the left, so it all mirrors.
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
    main: (@Composable () -> Unit)?,
    settings: (@Composable () -> Unit)?,
    arrived: Boolean,
) {
    val towardEnd = if (LocalLayoutDirection.current == LayoutDirection.Ltr) 1f else -1f
    Box(Modifier.fillMaxSize().background(LocalDsColors.current.ground)) {
        main?.let { Posed(towardEnd, { mainShift(progress()) }, shown = !open, settled = arrived && !open, it) }
        settings?.let { Posed(towardEnd, { settingsShift(progress()) }, shown = open, settled = arrived && open, it) }
    }
}

/**
 * One screen of the swap, [shift] of the width toward the end, in the accessibility tree and
 * touchable while [shown].
 */
@Composable
private fun Posed(towardEnd: Float, shift: () -> Float, shown: Boolean, settled: Boolean, content: @Composable () -> Unit) {
    Box(
        Modifier
            .fillMaxSize()
            .graphicsLayer { translationX = shift() * size.width * towardEnd }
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
