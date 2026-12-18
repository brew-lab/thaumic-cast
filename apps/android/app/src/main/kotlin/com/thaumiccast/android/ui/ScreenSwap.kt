package com.thaumiccast.android.ui

import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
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
 * Where a screen is in the swap: [shift] of the width toward the end (less than 0 is toward
 * the start), drawn at [alpha].
 */
internal data class ScreenPose(val shift: Float, val alpha: Float)

/**
 * The main screen at [p] of the way to Settings (0 shows it, 1 Settings): it moves [SWAP_PARALLAX]
 * of the width toward the start and fades out, as Android's shared-axis X motion moves the screen
 * being left.
 */
internal fun mainPose(p: Float): ScreenPose = ScreenPose(-SWAP_PARALLAX * p, 1 - p)

/** Settings at [p] of the way to it: in from the end edge, whole, over the main screen. */
internal fun settingsPose(p: Float): ScreenPose = ScreenPose(1 - p, 1f)

/** Whether the main screen is composed at [p]: until Settings covers it. */
internal fun mainComposed(p: Float): Boolean = p < 1f

/** Whether Settings is composed at [p] while it is [open] or not: from when it is opened until it has gone. */
internal fun settingsComposed(p: Float, open: Boolean): Boolean = open || p > 0f

/**
 * The main screen and Settings, [progress] of the way from one to the other ([mainPose],
 * [settingsPose]); each is composed only while it shows ([mainComposed], [settingsComposed]), so
 * both are only during the swap. [progress] is read in the draw only, so a frame of the swap
 * recomposes nothing. In right-to-left, the end edge is the left, so it all mirrors.
 *
 * The screen being left ([open] says which) is out of the accessibility tree from the start of the
 * swap, and the one arriving says its arrival notices ([LocalOnScreen]) only once it has
 * [arrived], come to rest, so a back gesture given up, which shows the main screen for a moment,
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
        main?.let { Posed(towardEnd, { mainPose(progress()) }, shown = !open, settled = arrived && !open, it) }
        settings?.let { Posed(towardEnd, { settingsPose(progress()) }, shown = open, settled = arrived && open, it) }
    }
}

/** One screen of the swap at its [pose], in the accessibility tree while [shown]. */
@Composable
private fun Posed(towardEnd: Float, pose: () -> ScreenPose, shown: Boolean, settled: Boolean, content: @Composable () -> Unit) {
    Box(
        Modifier
            .fillMaxSize()
            .then(if (shown) Modifier else Modifier.clearAndSetSemantics { })
            .graphicsLayer {
                val now = pose()
                translationX = now.shift * size.width * towardEnd
                alpha = now.alpha
            },
    ) {
        CompositionLocalProvider(LocalOnScreen provides settled, content = content)
    }
}
