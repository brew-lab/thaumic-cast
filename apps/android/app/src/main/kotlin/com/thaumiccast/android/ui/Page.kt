package com.thaumiccast.android.ui

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.BringIntoViewSpec
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.interaction.FocusInteraction
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.AlignmentLine
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.HorizontalAlignmentLine
import androidx.compose.ui.layout.LastBaseline
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.layoutId
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.offset
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsTextStep
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.words
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/**
 * One screen of the app: the ground, and on it a header and [content]'s Cards, which scroll
 * together. The header is the [title], before Settings (the tonal IconButton, A-iconbtn) when
 * there is an [onSettings]. It draws no Back: Android's own back gesture and button leave a
 * screen, so a second one on the page would only repeat them. TalkBack reads the title when
 * the screen changes, or [pane] where the title says the screen's state rather than its name.
 * [heading] draws the title in place of [title]'s words, given the title's modifier: the main
 * screen's, whose words change with the cast ([CastTitle]). A [toast] or [bar] goes in the bar
 * at the end ([ActionBar]), outside the scroll, so the action it holds never scrolls out of reach;
 * [barShown] is how much of it shows (1 by default) while it slides away or back with the cast
 * change or the add list, fading in step, and the scroll gives up or takes back its room with it;
 * at 0 it is not placed. A bar whose words take more than one row ([risingWords]) takes room for
 * the last alone and rises over the end of the page by the others ([barRise]), so what they say
 * moves nothing; the page scrolls that much further ([barReach]), so nothing stays covered. A
 * [hint] stands on the bar, at the end of its column, over the page and not over any of the bar's
 * words, and goes where the bar goes; what shows it takes care of its coming and going.
 *
 * The app draws edge to edge, under transparent system bars. The status bar's inset (and a
 * cutout's) is kept outside the scroll, so the page scrolls away below the status bar on the
 * ground rather than under its icons; the navigation bar's is the bar's, or the scroll's when
 * there is no bar, so the last Card can scroll clear of the gesture handle. The column is at
 * most `--page-max` wide and centred (L-page), so a tablet held upright keeps a phone's line
 * lengths; the scroll still spans the screen, so a drag in the margin scrolls it too.
 *
 * [arrival] is what takes focus when the screen is arrived at: Settings, coming back to a screen
 * that has it, or else the title, which holds focus as a heading the web focuses with
 * `tabindex="-1"` does, so once focus leaves it, it is no Tab stop. [scroll] is the page's
 * scroll, for a page that moves it itself (the tour, between steps).
 */
@Composable
fun Page(
    title: String,
    modifier: Modifier = Modifier,
    pane: String = title,
    onSettings: (() -> Unit)? = null,
    arrival: FocusRequester? = null,
    toast: (@Composable () -> Unit)? = null,
    bar: (@Composable () -> Unit)? = null,
    barShown: (() -> Float)? = null,
    hint: (@Composable () -> Unit)? = null,
    heading: (@Composable (Modifier) -> Unit)? = null,
    scroll: ScrollState = rememberScrollState(),
    content: @Composable () -> Unit,
) {
    val words = words()
    val ground = LocalDsColors.current.ground
    val pinned = toast != null || bar != null
    // The navigation bar's inset is the bar's while there is one, else the scroll's; while the
    // bar slides away or back ([barShown]) the scroll takes it in step.
    val navigation = WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom)
    val shown = { if (!pinned) 0f else barShown?.invoke() ?: 1f }
    var over by remember { mutableIntStateOf(0) }
    var reach by remember { mutableIntStateOf(0) }
    val intoView = LocalBringIntoViewSpec.current
    // What takes focus is scrolled clear of the bar's rise, not only into the scroll's own room.
    val clearOfBar = remember(intoView) {
        object : BringIntoViewSpec {
            override fun calculateScrollDistance(offset: Float, size: Float, containerSize: Float) =
                intoView.calculateScrollDistance(offset, size, containerSize - over)
        }
    }
    Column(
        modifier
            .fillMaxSize()
            .background(ground)
            .semantics { paneTitle = pane }
            // Outside the scroll, so a field can scroll clear of the keyboard, and the page
            // scrolls away below the status bar.
            .imePadding()
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal)),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Layout(
            content = {
                CompositionLocalProvider(LocalBringIntoViewSpec provides clearOfBar) {
                    PageColumn(
                        Modifier
                            .layoutId(SCROLL)
                            .fillMaxWidth()
                            .verticalScroll(scroll)
                            .layout { measurable, constraints ->
                                val inset = (navigation.getBottom(this) * (1 - shown())).roundToInt() + reach
                                val placeable = measurable.measure(constraints.offset(vertical = -inset))
                                layout(placeable.width, placeable.height + inset) { placeable.place(0, 0) }
                            }
                            .padding(DsSpace.s5)
                            .pageColumn(),
                    ) {
                        Row(
                            Modifier.fillMaxWidth().heightIn(min = DsSize.controlMd),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(DsSpace.s3),
                        ) {
                            // The title takes focus on arrival until focus leaves it once.
                            val titleFocus = Modifier.weight(1f).arrivalFocus(arrival?.takeIf { onSettings == null })
                            heading?.invoke(titleFocus) ?: Heading(title, DsType.text6, titleFocus)
                            onSettings?.let {
                                val focus = arrival?.let(Modifier::focusRequester) ?: Modifier
                                DsIconButton(DsGlyphs.settings, words.settingsTitle, it, focus.testTag(SETTINGS_TAG), kind = IconButtonKind.TONAL, header = true, ringGap = ground)
                            }
                        }
                        content()
                    }
                }
                if (pinned) {
                    // While the bar slides, what arrives in it rides with it.
                    HoldArrivals({ shown() < 1f }) {
                        ActionBar(
                            { scroll.canScrollForward },
                            toast,
                            bar,
                            Modifier.layoutId(BAR).graphicsLayer {
                                val p = shown()
                                translationY = (1 - p) * size.height
                                alpha = barAlpha(1 - p)
                            },
                        )
                    }
                }
                hint?.let {
                    // In the bar's column, so it ends where the bar's actions do.
                    Box(
                        Modifier.layoutId(ON_BAR).padding(horizontal = DsSpace.s5).pageColumn(),
                        contentAlignment = Alignment.TopEnd,
                    ) { it() }
                }
            },
            modifier = Modifier.weight(1f).fillMaxWidth(),
        ) { measurables, constraints ->
            val loose = constraints.copy(minHeight = 0)
            val barPlaceable = measurables.firstOrNull { it.layoutId == BAR }?.measure(loose)
            val barHeight = barPlaceable?.height ?: 0
            val hintPlaceable = measurables.firstOrNull { it.layoutId == ON_BAR }?.measure(loose)
            over = barPlaceable?.let { barRise(it[WordsTop], it[LastRowTop], DsSpace.s3.roundToPx()) } ?: 0
            // The scroll is only looked at: the page is not laid out again as it scrolls.
            Snapshot.withoutReadObservation { reach = barReach(over, reach, scroll.value, scroll.maxValue) }
            val taken = ((barHeight - over) * shown()).roundToInt()
            val page = measurables.first { it.layoutId == SCROLL }
                .measure(constraints.copy(minHeight = constraints.maxHeight - taken, maxHeight = constraints.maxHeight - taken))
            layout(constraints.maxWidth, constraints.maxHeight) {
                page.place(0, 0)
                // Wholly away, it is not placed, so it is not drawn, hit or focused.
                if (shown() == 0f) return@layout
                val top = constraints.maxHeight - barHeight
                barPlaceable?.place(0, top)
                hintPlaceable?.place(0, top - hintPlaceable.height + ((1 - shown()) * barHeight).roundToInt())
            }
        }
    }
}

/** The column everything on a page keeps to, in the middle of it: as wide as the page, up to `--page-max`. */
private fun Modifier.pageColumn(): Modifier = wrapContentWidth().widthIn(max = DsSize.pageMax).fillMaxWidth()

/** Where the words of a bar start, and where their last row does ([risingWords]). */
private val WordsTop = HorizontalAlignmentLine(::min)
private val LastRowTop = HorizontalAlignmentLine(::max)

/** Words in a [Page]'s bar that rise over the page by every row but their last, as far as they are [shown]. */
internal fun Modifier.risingWords(shown: () -> Float): Modifier = layout { measurable, constraints ->
    val words = measurable.measure(constraints)
    val rows = mapOf<AlignmentLine, Int>(WordsTop to 0, LastRowTop to ((words[LastBaseline] - words[FirstBaseline]) * shown()).roundToInt())
    layout(words.width, words.height, rows) { words.place(0, 0) }
}

/**
 * How far a bar rises over the page: from the [top] of its words to the top of their [last] row,
 * both down from the bar's own top, [pad] of which is its padding. Under a Toast or a notice the
 * words cannot rise over that, so the bar takes the room it needs, and rises as it goes.
 */
internal fun barRise(top: Int, last: Int, pad: Int): Int =
    if (top == AlignmentLine.Unspecified) 0 else (last - top - (top - pad)).coerceAtLeast(0)

/**
 * How much further the page scrolls for a bar that rises [over] it, given how much it did
 * ([had]), where its scroll is ([at]) and the [most] it goes to. It follows a taller bar at once,
 * but gives back only what is out of view: a page scrolled into it would otherwise be moved as
 * the words got shorter.
 */
internal fun barReach(over: Int, had: Int, at: Int, most: Int): Int =
    if (at == 0) over else maxOf(over, minOf(had, at - (most - had)))

/** The Settings button's test tag, which the Baseline Profile journey opens Settings by. */
internal const val SETTINGS_TAG = "settings"

private const val SCROLL = "scroll"
private const val BAR = "bar"
private const val ON_BAR = "onBar"

/**
 * The page's column: the header and the Cards, `--space-4` apart, at least as tall as the room
 * the scroll shows. One that arrives or leaves ([present], the banner) takes its gap with it. A Card with a [PageFill] ([DsCard]'s `fill`) is measured last and given what
 * room the others leave as its least height, so it reaches down to the bar and still grows past
 * it, the page scrolling, when its content is taller.
 */
@Composable
private fun PageColumn(modifier: Modifier, content: @Composable () -> Unit) {
    Layout(content, modifier) { measurables, constraints ->
        val loose = constraints.copy(minWidth = 0, minHeight = 0)
        val gaps = stackGaps(measurables.map(::presenceOf), DsSpace.s4.roundToPx())
        val fillAt = measurables.indexOfFirst { it.layoutId is PageFill }
        val placeables = measurables.mapIndexed { i, m -> if (i == fillAt) null else m.measure(loose) }.toMutableList()
        if (fillAt >= 0) {
            val taken = placeables.sumOf { it?.height ?: 0 } + gaps.sum()
            val space = (constraints.minHeight - taken).coerceAtLeast(0)
            val min = (measurables[fillAt].layoutId as PageFill).minHeight(space)
            placeables[fillAt] = measurables[fillAt].measure(loose.copy(minHeight = min))
        }
        val all = placeables.requireNoNulls()
        val height = all.sumOf { it.height } + gaps.sum()
        layout(constraints.maxWidth, height.coerceAtLeast(constraints.minHeight)) {
            var y = 0
            all.forEachIndexed { i, placeable ->
                y += gaps[i]
                placeable.place(0, y)
                y += placeable.height
            }
        }
    }
}

/**
 * The StickyActionBar (DESIGN.md L-bar), at the end of the screen: the [toast], then the [bar]'s
 * actions, `--space-2` apart, padded `--space-3` in the block and on the page's inline edges.
 * With actions it is on `--surface`; holding only a Toast it draws no surface, and the Toast sits
 * on the ground. Its `--line-hair` `--divider` hairline shows only while content runs on past it
 * ([under], read in the draw). It takes the navigation bar's inset, so its actions sit above it,
 * and its actions keep to the page's `--page-max` column while its surface spans the screen.
 */
@Composable
private fun ActionBar(under: () -> Boolean, toast: (@Composable () -> Unit)?, bar: (@Composable () -> Unit)?, modifier: Modifier) {
    val c = LocalDsColors.current
    val rule = c.divider
    Column(
        modifier
            .fillMaxWidth()
            .background(if (bar != null) c.surface else c.ground)
            // The page runs on beneath its rise, and takes no touch through it.
            .pointerInput(Unit) {}
            .drawBehind { if (under()) drawRect(rule, size = Size(size.width, DsShape.lineHair.toPx())) }
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom))
            .padding(horizontal = DsSpace.s5, vertical = DsSpace.s3),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        PresentColumn(DsSpace.s2, Modifier.widthIn(max = DsSize.pageMax).fillMaxWidth()) {
            toast?.invoke()
            bar?.invoke()
        }
    }
}

/**
 * A Card on the ground (C-card), its [content] `--space-4` apart. With a [title] (C-section) the
 * heading and the content share the text edge of the room rows; a [subtitle] sits right under
 * the heading, `--space-1` below, in `--text-2` and `--on-surface-variant`. With a [fill] it
 * reaches down to the page's bar while that fills, its content centred in it or kept to the top
 * ([PageColumn], [PageFill.top]). With [clip] it clips its content to its shape, for content
 * that moves inside it (the tour's steps).
 */
@Composable
fun DsCard(
    title: String? = null,
    subtitle: String? = null,
    fill: PageFill? = null,
    clip: Boolean = false,
    content: @Composable ColumnScope.() -> Unit = {},
) {
    val c = LocalDsColors.current
    val card = RoundedCornerShape(DsShape.radiusCard)
    // The Card's desktop padding: --space-5 all round.
    val padding = DsSpace.s5
    Column(
        (fill?.let { Modifier.layoutId(it) } ?: Modifier)
            .then(if (clip) Modifier.clip(card) else Modifier)
            .fillMaxWidth()
            .background(c.surface, card)
            .border(DsShape.lineHair, c.cardEdge, card)
            .padding(padding)
            .padding(horizontal = if (title == null) 0.dp else DsSpace.s3)
            .then(fill?.let { Modifier.fillContent(it, padding * 2) } ?: Modifier),
        verticalArrangement = Arrangement.spacedBy(DsSpace.s4),
    ) {
        title?.let {
            Column(verticalArrangement = Arrangement.spacedBy(DsSpace.s1)) {
                Heading(it, DsType.text5)
                subtitle?.let { line -> QuietLine(line) }
            }
        }
        content()
    }
}

/**
 * Lets a title take focus when [focus] asks, on arrival, as the web focuses a heading with
 * `tabindex="-1"`: it holds focus until focus leaves it once, and is no stop after that, nor
 * without [focus]. A new [focus], as a step of the tour's that arrives again, holds again.
 */
internal fun Modifier.arrivalFocus(focus: FocusRequester?): Modifier = if (focus == null) this else composed {
    val source = remember { MutableInteractionSource() }
    var holds by remember(focus) { mutableStateOf(true) }
    LaunchedEffect(source) { source.interactions.collect { if (it is FocusInteraction.Unfocus) holds = false } }
    if (holds) Modifier.focusRequester(focus).focusable(interactionSource = source) else Modifier
}

/**
 * A heading in Geist at [step]; a [live] one in the live gradient, which spans the words alone
 * (they sit in a box that takes [modifier]), so a short title still runs from purple to pink.
 */
@Composable
internal fun Heading(text: String, step: DsTextStep, modifier: Modifier = Modifier, live: Boolean = false) {
    if (!live) {
        BasicText(text, modifier.semantics { heading() }, style = heading(step))
        return
    }
    val c = LocalDsColors.current
    val drift = rememberDrift()
    Box(modifier) {
        BasicText(text, Modifier.semantics { heading() }.liveGradient(c.liveFrom, c.liveTo, drift), style = heading(step))
    }
}
