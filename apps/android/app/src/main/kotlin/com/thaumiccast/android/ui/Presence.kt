package com.thaumiccast.android.ui

import android.animation.ValueAnimator
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.Measurable
import androidx.compose.ui.layout.layoutId
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.constrainHeight
import com.thaumiccast.android.ui.theme.DsSpace
import kotlin.math.roundToInt
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.launch

/** Where on the way in an arriving item's content starts to show (DESIGN.md T-motion, D4). */
internal const val ARRIVE_IN = 0.30f

/** Where on the way in an arriving item's content has arrived. */
internal const val ARRIVE_END = 0.95f

/** Where on the way out (falling from 1) a leaving item's content has gone, before its room has. */
internal const val LEAVE_OUT = 0.70f

/** The name debug and benchmark builds time the picker's rows arriving and leaving under (MotionTrace). */
internal const val ROOM_ROWS = "room-rows"

/** The name debug and benchmark builds time the banner over the Card under (MotionTrace). */
internal const val BANNER = "banner"

/** The name debug and benchmark builds time the Toast under (MotionTrace). */
internal const val TOAST = "toast"

/** An arriving or leaving item's opacity at [p] of its arrival, [arriving] or leaving. */
internal fun presenceShown(p: Float, arriving: Boolean): Float =
    if (arriving) window(p, ARRIVE_IN, ARRIVE_END) else window(p, LEAVE_OUT, 1f)

/**
 * The gap before each item of a column whose items arrive and leave, [shown] being how far
 * each is in (1 for one that does not move) and [gap] the column's gap: the gap before an item
 * grows with it and with the furthest-in item before it, so an item at 0 takes no room at all,
 * gap included, wherever it is in the column, and every item around it moves continuously.
 */
internal fun stackGaps(shown: List<Float>, gap: Int): IntArray {
    var before = 0f
    return IntArray(shown.size) { i ->
        val p = shown[i].coerceIn(0f, 1f)
        val g = if (i == 0) 0 else (gap * p * before).roundToInt()
        before = maxOf(before, p)
        g
    }
}

/** One item of a [Presences] list: its [key], its [value] (as last seen while it leaves), and whether it is [shown]. */
internal class PresentItem<T>(val key: Any, val value: T, val shown: Boolean)

/**
 * The items to show for [items] after [old]: each of [items], shown, in its order, and each of
 * [old] no longer there, leaving, after the item it followed, so it leaves where it was. An
 * item that [gone] names has finished leaving and is dropped.
 */
internal fun <T> mergePresent(old: List<PresentItem<T>>, items: List<T>, keyOf: (T) -> Any, gone: Set<Any> = emptySet()): List<PresentItem<T>> {
    val out = items.mapTo(ArrayList()) { PresentItem(keyOf(it), it, true) }
    var after = -1
    for (o in old) {
        val at = out.indexOfFirst { it.key == o.key }
        if (at >= 0) {
            after = at
        } else if (o.key !in gone) {
            out.add(++after, PresentItem(o.key, o.value, false))
        }
    }
    return out
}

/**
 * A still frame of the arrivals timed as [name] (previews only), [p] of the way through: those
 * of its items not in [before] arrive, at [p], and those in [before] no longer there leave, at
 * 1 - [p]; the rest are at rest.
 */
internal class PresenceStill(val name: String, val p: Float, val before: List<Any>)

/** Holds arrivals at a frame (previews only). */
internal val LocalPresenceStill = staticCompositionLocalOf<PresenceStill?> { null }

/**
 * Whether what is around is itself arriving, leaving or out of sight (a face of the Card in its
 * change, the bar sliding with it): then what arrives or leaves in it goes at once, as the parent
 * times it, rather than running a second entrance on top (audit #3). Read when an item comes or
 * goes, never in a composition.
 */
internal val LocalArrivalsHeld = compositionLocalOf<() -> Boolean> { { false } }

/** Holds arrivals inside [content] while [held] says so, or while the parent's are held. */
@Composable
internal fun HoldArrivals(held: () -> Boolean, content: @Composable () -> Unit) {
    val outer = LocalArrivalsHeld.current
    val now by rememberUpdatedState(held)
    val both = remember(outer) { { outer() || now() } }
    CompositionLocalProvider(LocalArrivalsHeld provides both, content = content)
}

/**
 * The [Fold] an arriving or leaving item moves on ([presenceShown]): starting [startShown],
 * then going to [shown] whenever that changes, once the composition is applied; timed by
 * [trace], from no tap, as arrivals come from discovery and replies. It goes at once while
 * [held] says so ([LocalArrivalsHeld]) or Android's animations are removed, and [onGone] is
 * called once it has finished leaving, which may be within this apply. A preview's [still]
 * holds it there and runs nothing.
 */
@Composable
private fun rememberPresence(
    shown: Boolean,
    startShown: Boolean,
    trace: FoldTrace?,
    still: Float?,
    held: () -> Boolean = LocalArrivalsHeld.current,
    onGone: () -> Unit,
): Fold {
    val fold = remember { Fold(startShown, trace, ::presenceShown) }
    fold.still = still
    val gone by rememberUpdatedState(onGone)
    val scope = rememberCoroutineScope()
    SideEffect {
        if (!fold.ask(shown) || still != null) return@SideEffect
        scope.launch(start = CoroutineStart.UNDISPATCHED) {
            fold.run(ValueAnimator.areAnimatorsEnabled() && !held())
            if (!shown) gone()
        }
    }
    return fold
}

/**
 * An item that arrives and leaves (DESIGN.md T-motion, D4): [value] while there is one, and the
 * last one while it leaves, until it has gone; then null.
 */
internal class Held<T : Any>(val value: T?, val fold: Fold, val shown: Boolean)

/** Whether a [rememberPresent] item has finished leaving, and what it last showed. */
private class Last<T : Any>(var value: T?, gone: Boolean) {
    var gone by mutableStateOf(gone)
}

/**
 * One item that arrives when [value] comes and leaves when it goes ([Held]), timed as [trace]:
 * one there when this is first composed is simply there, so nothing already seen arrives again
 * (a recomposition, a screen coming back, a face of the Card built again). It comes and goes at
 * once while [held] says what is around it moves it ([LocalArrivalsHeld]).
 */
@Composable
internal fun <T : Any> rememberPresent(value: T?, trace: String? = null, held: () -> Boolean = LocalArrivalsHeld.current): Held<T> {
    val still = LocalPresenceStill.current?.takeIf { it.name == trace }
    val last = remember {
        @Suppress("UNCHECKED_CAST")
        val before = still?.before?.firstOrNull() as T?
        Last(value ?: before, gone = value == null && before == null)
    }
    // In a preview, the item moves when it is new to [PresenceStill.before] or has left it.
    val startShown = remember { if (still != null) still.before.isNotEmpty() else value != null }
    val moving = still != null && (value != null) != still.before.isNotEmpty()
    // Read only when there is no value, so a frame that has one hears nothing of the leaving.
    val shownValue = value ?: last.value.takeUnless { last.gone }
    val traced = remember { trace?.let { FoldTrace(it, anchor = null) } }
    val fold = rememberPresence(value != null, startShown, traced, still?.p?.takeIf { moving }?.let { if (value != null) it else 1 - it }, held) {
        last.gone = true
        last.value = null
    }
    SideEffect {
        if (value == null) return@SideEffect
        last.value = value
        if (last.gone) last.gone = false
    }
    return Held(shownValue, fold, value != null)
}

/**
 * An item's slot as it arrives or leaves on [fold], [shown] or not: its height opens from 0 with the progress, so
 * what is around it glides rather than jumps, and its content fades in late and out early
 * ([presenceShown]); with [rise] it also comes up `--space-2` (only the Toast does). While it
 * leaves it is out of the accessibility tree and takes no touch. A [PresentColumn] or the page
 * reads its progress for the gap before it.
 */
private fun Modifier.present(fold: Fold, shown: Boolean, rise: Boolean): Modifier = this
    .layoutId(fold)
    .folded(fold, shown)
    .then(if (rise) Modifier.graphicsLayer { translationY = (1 - fold.shown()) * DsSpace.s2.toPx() } else Modifier)

/**
 * [content] for an item that arrives when [value] comes and leaves when it goes
 * ([rememberPresent], [present]), saying nothing while it leaves ([LocalOnScreen]).
 */
@Composable
internal fun <T : Any> Present(value: T?, trace: String? = null, rise: Boolean = false, content: @Composable (T) -> Unit) {
    val held = rememberPresent(value, trace)
    held.value?.let { Slot(held, rise) { content(it) } }
}

/** The slot of an item [held] ([present]), whose [content] says nothing while it leaves ([LocalOnScreen]). */
@Composable
internal fun Slot(held: Held<*>, rise: Boolean = false, content: @Composable () -> Unit) = Slot(held.fold, held.shown, rise, content)

/** One item's slot: [present], and on screen only while [shown]. */
@Composable
private fun Slot(fold: Fold, shown: Boolean, rise: Boolean, content: @Composable () -> Unit) {
    Box(Modifier.present(fold, shown, rise)) {
        CompositionLocalProvider(LocalOnScreen provides (LocalOnScreen.current && shown), content = content)
    }
}

/**
 * What a [Presences] list showed, the items that have since finished leaving ([left]), and
 * whether it has been composed yet. An item can finish leaving within the apply of the
 * composition that last showed it (held, or with animations removed), before [applied]; so
 * [applied] forgets only the gone items that composition had already dropped, and the rest are
 * dropped by the next.
 */
internal class PresentList<T>(shown: List<PresentItem<T>> = emptyList()) {
    var shown = shown
        private set
    private var gone by mutableStateOf(emptySet<Any>())
    var composed = false
        private set

    /** The items to compose for [items] ([mergePresent]), and the gone keys that dropped. */
    fun merge(items: List<T>, keyOf: (T) -> Any): Pair<List<PresentItem<T>>, Set<Any>> {
        val dropped = gone
        return mergePresent(shown, items, keyOf, dropped) to dropped
    }

    /** The item [key] has finished leaving: the next composition drops it. */
    fun left(key: Any) {
        gone = gone + key
    }

    /** A composition of [merged], which took in [dropped], has been applied. */
    fun applied(merged: List<PresentItem<T>>, dropped: Set<Any>) {
        composed = true
        shown = merged
        if (dropped.isNotEmpty()) gone = gone - dropped
    }
}

/**
 * The [items] of a list, each arriving and leaving on its own progress as the list changes
 * ([present]), with no stagger: a batch arrives together, and a lone late item when it comes. An
 * item that leaves keeps its place and what it showed until it has gone. Those there when the
 * list is first composed are simply there, so none arrives again on a recomposition or a screen
 * coming back. It emits one slot per item, keyed by [keyOf], for a [PresentColumn] to stack;
 * [trace] names them for debug and benchmark builds.
 */
@Composable
internal fun <T : Any> Presences(items: List<T>, keyOf: (T) -> Any, trace: String? = null, content: @Composable (T) -> Unit) {
    val still = LocalPresenceStill.current?.takeIf { it.name == trace }
    val list = remember {
        @Suppress("UNCHECKED_CAST")
        PresentList(still?.let { s -> (s.before as List<T>).map { PresentItem(keyOf(it), it, true) } }.orEmpty())
    }
    val traced = remember { trace?.let { FoldTrace(it, anchor = null, shared = true) } }
    val (merged, dropped) = list.merge(items, keyOf)
    val firstPass = !list.composed
    val before = still?.let { s -> s.before.mapTo(HashSet()) { @Suppress("UNCHECKED_CAST") keyOf(it as T) } }
    for (item in merged) {
        key(item.key) {
            // Only in the first composition is an item simply there; in a preview, those new
            // to [PresenceStill.before] arrive and those gone from it leave.
            val new = !firstPass || (before != null && item.key !in before)
            val moving = before != null && (item.key !in before || !item.shown)
            val at = still?.p?.takeIf { moving }?.let { if (item.shown) it else 1 - it }
            val fold = rememberPresence(item.shown, !new, traced, at) { list.left(item.key) }
            Slot(fold, item.shown, rise = false) { content(item.value) }
        }
    }
    SideEffect { list.applied(merged, dropped) }
}

/**
 * A column of [content] [gap] apart, start-aligned, whose arriving and leaving items ([present])
 * take their gap with them ([stackGaps]), so an item at 0 takes no room and what is around it
 * glides.
 */
@Composable
internal fun PresentColumn(gap: Dp, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Layout(content, modifier) { measurables, constraints ->
        val loose = constraints.copy(minHeight = 0)
        val placeables = measurables.map { it.measure(loose) }
        val gaps = stackGaps(measurables.map(::presenceOf), gap.roundToPx())
        val width = maxOf(constraints.minWidth, placeables.maxOfOrNull { it.width } ?: 0)
        val height = placeables.sumOf { it.height } + gaps.sum()
        layout(width, constraints.constrainHeight(height)) {
            var y = 0
            placeables.forEachIndexed { i, placeable ->
                y += gaps[i]
                placeable.placeRelative(0, y)
                y += placeable.height
            }
        }
    }
}

/** How far in a column's item is: its [present] progress, or 1 for one that does not move. */
internal fun presenceOf(measurable: Measurable): Float = (measurable.layoutId as? Fold)?.p() ?: 1f
