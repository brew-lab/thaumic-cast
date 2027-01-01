package com.thaumiccast.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerEventTimeoutCancellationException
import androidx.compose.ui.input.pointer.changedToDownIgnoreConsumed
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.clearAndSetSemantics
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.LocalDsColors

/** The name debug and benchmark builds time a hint under (MotionTrace). */
internal const val HINT = "hint"

/**
 * Whether a toggle's hint shows: from a touch on the toggle ([showsHint]) until the next one
 * anywhere else ([endsHint]). It takes no focus and no timer ends it.
 */
@Stable
internal class HintState {
    /** The hint shows. */
    var shown by mutableStateOf(false)
        private set

    private var own = false

    /** The finger now going down is on the toggle itself: said just before [downAnywhere]. */
    fun down() {
        own = true
    }

    /** The toggle was tapped, or is held. */
    fun show() {
        shown = true
    }

    /** A finger went down on the screen, on the toggle or elsewhere. */
    fun downAnywhere() {
        if (!own) shown = false
        own = false
    }
}

/**
 * Shows [hint] as a tap on this toggle ends, with the state the tap gives it, and as it is held,
 * when letting go does not toggle it: a long press is how Android is asked what a button is. Only a
 * touch does: TalkBack has the same words from the toggle, and its next touch would not end it.
 */
internal fun Modifier.showsHint(hint: HintState): Modifier = pointerInput(hint) {
    awaitEachGesture {
        awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
        hint.down()
        try {
            val tapped = withTimeout(viewConfiguration.longPressTimeoutMillis) { waitForUpOrCancellation(PointerEventPass.Initial) }
            if (tapped != null) hint.show()
        } catch (_: PointerEventTimeoutCancellationException) {
            hint.show()
            waitForUpOrCancellation(PointerEventPass.Initial)?.consume()
        }
    }
}

/**
 * Ends [hint] as a finger goes down anywhere on this screen but the toggle, and takes nothing of
 * the touch, which goes on to what it is on.
 */
internal fun Modifier.endsHint(hint: HintState): Modifier = pointerInput(hint) {
    awaitPointerEventScope {
        // Heard after the toggle, which hears it on the Initial pass.
        while (true) if (awaitPointerEvent().changes.any { it.changedToDownIgnoreConsumed() }) hint.downAnywhere()
    }
}

/**
 * A toggle's hint (DESIGN.md A-tooltip with its `lead`): [lead], the state in strong words, over
 * [text], what it is for, on the inverse surface. It stands over the page ([Page]'s `hint`), so it
 * has a shadow, and comes and goes as the Toast does, on [fold]. TalkBack does not hear it, as the
 * toggle says the same, and it takes a touch on it, so nothing under it is pressed unseen.
 */
@Composable
internal fun DsHint(lead: String, text: String, fold: Fold) {
    val c = LocalDsColors.current
    Column(
        Modifier
            .graphicsLayer {
                alpha = fold.shown()
                translationY = (1 - alpha) * DsSpace.s2.toPx()
                shadowElevation = DsSpace.s3.toPx()
                shape = RoundedCornerShape(DsShape.radiusControl)
                clip = true
            }
            .background(c.inverseSurface)
            .pointerInput(Unit) {}
            .clearAndSetSemantics { }
            .padding(horizontal = DsSpace.s3, vertical = DsSpace.s2),
    ) {
        BasicText(lead, style = body(DsType.text3, c.onInverseSurface, strong = true))
        BasicText(text, style = body(DsType.text3, c.onInverseSurface))
    }
}
