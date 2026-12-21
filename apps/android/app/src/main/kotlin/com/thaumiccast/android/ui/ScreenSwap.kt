package com.thaumiccast.android.ui

import android.animation.ValueAnimator
import androidx.activity.BackEventCompat
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationVector1D
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker1D
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.ui.theme.dsSpring
import com.thaumiccast.android.ui.theme.springTo
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/** How far each screen slides on the swap's axis (M3 shared axis X, DESIGN.md P-swap). */
internal val SWAP_SHIFT = 30.dp

/** Where on the swap the screen being left has faded and the one arriving starts (M3 fade through). */
internal const val SWAP_THROUGH = 0.35f

/**
 * The back gesture's progress as the swap's: decelerated, so the screen moves most at the start
 * of the drag and the fade through lands near M3's back threshold.
 */
internal val backEasing = CubicBezierEasing(0f, 0f, 0f, 1f)

/**
 * Springs this progress to [target] on [stiffness] (one of DsMotion's `SPRING_*`), from
 * [velocity], or puts it there at once with Android's animations removed.
 */
internal suspend fun Animatable<Float, AnimationVector1D>.settleTo(target: Float, stiffness: Float, velocity: Float = this.velocity) {
    if (ValueAnimator.areAnimatorsEnabled()) springTo(target, dsSpring(stiffness), initialVelocity = velocity) else snapTo(target)
}

/**
 * Android 14's predictive back on a swap's [progress]: [follow] moves it with each event of the
 * gesture, from where it stood (so a swipe while it still slides in does not jump) toward 0,
 * even with animations removed, as direct manipulation does. Let go, [released] is the finger's
 * speed, for the spring that finishes the swap; given up, [giveUp] returns it swiftly.
 */
internal class BackScrub(private val progress: Animatable<Float, AnimationVector1D>) {
    private val from = progress.value
    private val speed = VelocityTracker1D(isDataDifferential = false)
    private var moved = false

    /** Moves the swap with [event]. */
    suspend fun follow(event: BackEventCompat) {
        moved = true
        val at = from * (1f - backEasing.transform(event.progress))
        speed.addDataPoint(event.frameTimeMillis, at)
        progress.snapTo(at)
    }

    /** The finger's speed as it let go, or null for a Back that sent no progress, as three-button navigation's may. */
    fun released(): Float? = if (moved) speed.calculateVelocity() else null

    /** Springs the swap back to 1 on [scope], unless [returns] says it has gone home meanwhile, then calls [returned]. */
    fun giveUp(scope: CoroutineScope, returns: () -> Boolean = { true }, returned: () -> Unit = {}) {
        val velocity = released() ?: 0f
        scope.launch {
            if (returns()) progress.settleTo(1f, DsMotion.SPRING_FAST, velocity)
            returned()
        }
    }
}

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
 * so neither is built mid-swap and coming back replays nothing. [settings] is null until it is
 * first composed. [progress] is read in placement and draw only, so a frame of the swap
 * recomposes nothing. In right-to-left, the end edge is the left, so it all mirrors.
 *
 * The screen being left ([open] says which) is out of the accessibility tree and takes no touch
 * from the start of the swap, and once it has faded it is not placed, so it is not drawn, hit or
 * focused; it lets go of any focus it holds from the start of the swap ([letsGoOfFocus]), so a
 * field left focused in Settings does not bring the keyboard back when the app next comes to
 * the front. A back gesture given up never leaves Settings, so it keeps its focus. The one
 * arriving says its arrival notices ([LocalOnScreen]) only once it has
 * [arrived], come to rest, so a back gesture given up, which shows the main screen for a moment,
 * says nothing, and Settings, which stayed, says nothing again. The one covered at rest holds
 * its ambient loops ([LocalCovered]).
 *
 * The few test tags below it are resource ids to UI Automator, which the Baseline Profile
 * journey (the :baselineprofile module) finds its way by.
 */
@Composable
internal fun ScreenSwap(
    progress: () -> Float,
    open: Boolean,
    main: @Composable () -> Unit,
    settings: (@Composable () -> Unit)?,
    arrived: Boolean,
) {
    Box(Modifier.fillMaxSize().semantics { testTagsAsResourceId = true }.background(LocalDsColors.current.ground)) {
        SwapPair(progress, open, arrived, Modifier.fillMaxSize(), main, settings)
    }
}

/**
 * The swap's two sides, [progress] of the way from [first] to [second], [open] when [second] is
 * the one shown: [first] leaves as the main screen does and [second] arrives as Settings does
 * ([Posed]), each sized by [modifier], in the caller's layout. The main screen and Settings use
 * it ([ScreenSwap]), and the tour's steps inside their still Card ([Onboarding]), so the two
 * swaps are one motion.
 */
@Composable
internal fun SwapPair(
    progress: () -> Float,
    open: Boolean,
    arrived: Boolean,
    modifier: Modifier,
    first: @Composable () -> Unit,
    second: (@Composable () -> Unit)?,
) {
    val towardEnd = if (LocalLayoutDirection.current == LayoutDirection.Ltr) 1f else -1f
    Posed(towardEnd, { mainShift(progress()) }, { mainShown(progress()) }, shown = !open, arrived, modifier, first)
    second?.let { Posed(towardEnd, { settingsShift(progress()) }, { settingsShown(progress()) }, shown = open, arrived, modifier, it) }
}

/**
 * One screen of the swap, [shift] [SWAP_SHIFT]s toward the end ([towardEnd] being 1, or -1 in
 * right-to-left) at the opacity [alpha], in the accessibility tree while [shown] ([seenOnly]),
 * and holding no focus while not ([letsGoOfFocus]). [modifier] sizes it ([SwapPair]).
 */
@Composable
private fun Posed(
    towardEnd: Float,
    shift: () -> Float,
    alpha: () -> Float,
    shown: Boolean,
    arrived: Boolean,
    modifier: Modifier,
    content: @Composable () -> Unit,
) {
    var hasFocus by remember { mutableStateOf(false) }
    val focus = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(shown, hasFocus) {
        if (!letsGoOfFocus(shown, hasFocus)) return@LaunchedEffect
        focus.clearFocus(force = true)
        keyboard?.hide()
    }
    Box(
        modifier
            .onFocusChanged { hasFocus = it.hasFocus }
            .placedWhile(shown, alpha)
            .graphicsLayer {
                translationX = shift() * SWAP_SHIFT.toPx() * towardEnd
                this.alpha = alpha()
            }
            // Inside the layer, so only where the screen is drawn takes the touch.
            .seenOnly(shown, alpha),
    ) {
        CompositionLocalProvider(
            LocalOnScreen provides (arrived && shown),
            LocalCovered provides (arrived && !shown),
            content = content,
        )
    }
}

/**
 * Whether a screen of the swap that is [shown] or not, and [hasFocus] in it, lets go of that
 * focus: one that leaves or is covered holds none, so no field in it keeps the keyboard.
 */
internal fun letsGoOfFocus(shown: Boolean, hasFocus: Boolean): Boolean = !shown && hasFocus

/**
 * Whether the screen around is covered by another at rest ([ScreenSwap]), or is a face of the
 * Card that is not shown ([CardFaces]): its ambient loops (the live gradient's drift, the
 * Clacks) hold where they are, so a screen no one sees asks for no frames.
 */
internal val LocalCovered = compositionLocalOf { false }

/**
 * Places the content only while it is [shown] or still seen ([alpha] above 0), so once one
 * that leaves has faded it is not drawn, hit or focused. [alpha] is read in placement only.
 */
internal fun Modifier.placedWhile(shown: Boolean, alpha: () -> Float): Modifier = layout { measurable, constraints ->
    val placeable = measurable.measure(constraints)
    layout(placeable.width, placeable.height) { if (shown || alpha() > 0f) placeable.place(0, 0) }
}

/**
 * Out of the accessibility tree unless [shown], and taking every touch before the content sees
 * it unless it is shown and seen ([alpha] above 0), so neither the side leaving nor one not yet
 * visible can be pressed.
 */
internal fun Modifier.seenOnly(shown: Boolean, alpha: () -> Float): Modifier =
    (if (shown) this else clearAndSetSemantics { }).pointerInput(shown) { swallowTouches { !shown || alpha() <= 0f } }

/** Takes every touch before what is inside sees it, while [take] says so. */
internal suspend fun PointerInputScope.swallowTouches(take: () -> Boolean) {
    awaitPointerEventScope {
        while (true) {
            val event = awaitPointerEvent(PointerEventPass.Initial)
            if (take()) event.changes.forEach { it.consume() }
        }
    }
}
