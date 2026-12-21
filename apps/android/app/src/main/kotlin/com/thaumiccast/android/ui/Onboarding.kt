package com.thaumiccast.android.ui

import android.animation.ValueAnimator
import androidx.activity.compose.PredictiveBackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layoutId
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.semantics.traversalIndex
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.LayoutDirection
import com.thaumiccast.android.Words
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.Glyph
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.ui.theme.PROGRESS_THRESHOLD
import com.thaumiccast.android.ui.theme.dsSpring
import com.thaumiccast.android.words
import kotlin.math.roundToInt
import kotlinx.coroutines.CancellationException

/** What the tour does when touched. */
interface OnboardingActions {
    /** Asks Android for the Local network permission, or opens App info if it will not ask. */
    fun allowNetwork()

    /** Asks Android for the microphone; an answer starts no cast. */
    fun allowSound()

    /** Ends the tour, finished or skipped, for the main screen. */
    fun finish()
}

/**
 * The first-run tour, the extension's compact wizard moved to the phone: each of its steps,
 * worked out from [network] and [microphone] as it opens ([stepsFor]), in one Page ([TourPage])
 * headed by the step dots, with one Card that reaches down to the bar, the step kept to its top
 * (a disc, the title and subtitle, the body and a quieter note), and Skip the formalities and
 * Carry on in the bar ([StepBar]); Ready has only That'll do. On a permission step Carry on is
 * what makes Android ask, after the step has said why, as the desktop's network step does; once
 * [network] or [microphone] is refused, a notice takes the prompt's place to say so, with Allow
 * (Open App info once Android will not ask), and Carry on moves on without asking. A step whose
 * permission is granted, in the dialog or from App info, moves on by itself, and Back passes over
 * it ([stepBack]).
 *
 * Steps change inside the still Card as the main screen and Settings do ([ScreenSwap]'s shared
 * axis): forward like opening Settings, Back like closing it, which Android's back gesture
 * scrubs; the header, the Card's frame and the bar stay where they are, and only the step and the
 * dots' pill move. There is no Back button; Back on the first step leaves the app, or, on a tour
 * shown again from Settings ([replay]), ends it. The steps and the one shown are kept through
 * recreation, not a new launch, which starts again at the first, as the web's does.
 *
 * TalkBack hears each step as a pane, "Step 2 of 4: Network", which the dots are named too. On a
 * step change, not on first open, focus goes to the step's title; a refusal moves it to the
 * notice that says so, which is said at once.
 */
@Composable
fun Onboarding(network: Permit, microphone: Permit, replay: Boolean, actions: OnboardingActions) {
    val steps = rememberSaveable(saver = stepsSaver) { stepsFor(network == Permit.ALLOWED, microphone == Permit.ALLOWED) }
    var at by rememberSaveable { mutableIntStateOf(0) }
    var swap by remember { mutableStateOf(StepSwap(at, at, 0f)) }
    // Focus goes to the title on a step change, not on first open (WizardStep).
    var moved by remember { mutableStateOf(false) }
    val held = { step: OnboardingStep -> stepHeld(step, network == Permit.ALLOWED, microphone == Permit.ALLOWED) }
    val goTo = { to: Int ->
        moved = true
        swap = if (to > at) StepSwap(at, to, 0f) else StepSwap(to, at, 1f)
        at = to
    }
    val forward = { stepOn(steps, at, held)?.let(goTo) }
    // A back gesture let go hands the finger's speed to the spring that finishes it.
    val handoff = remember { floatArrayOf(0f) }
    LaunchedEffect(swap, at) {
        val target = restOf(swap, at)
        swap.progress.settleTo(target, DsMotion.SPRING_SPATIAL, handoff[0].also { handoff[0] = 0f })
    }
    // A step whose permission arrives while it shows has nothing left to say.
    val nowHeld = held(steps[at])
    LaunchedEffect(nowHeld, at) { if (nowHeld) forward() }
    val scope = rememberCoroutineScope()
    val back = stepBack(steps, at, held)
    // Android 14's predictive back: the step before follows the finger, as Settings closing does.
    // On the first step of a tour shown again, Back ends it, as there is a screen to go back to.
    PredictiveBackHandler(enabled = back != null || replay) { gesture ->
        val to = back ?: run {
            gesture.collect { }
            actions.finish()
            return@PredictiveBackHandler
        }
        val pair = StepSwap(to, at, 1f)
        swap = pair
        val scrub = BackScrub(pair.progress)
        try {
            gesture.collect { scrub.follow(it) }
            handoff[0] = scrub.released() ?: 0f
            moved = true
            at = to
        } catch (e: CancellationException) {
            scrub.giveUp(scope)
            throw e
        }
    }
    val settled by remember { derivedStateOf { swap.progress.value == restOf(swap, at) } }
    val titleFocus = remember { FocusRequester() }
    LaunchedEffect(settled, at) { if (settled && moved) runCatching { titleFocus.requestFocus() } }
    val onCarryOn: () -> Unit = {
        when (steps[at]) {
            OnboardingStep.WELCOME -> forward()
            OnboardingStep.NETWORK -> if (network == Permit.UNASKED) actions.allowNetwork() else forward()
            OnboardingStep.SOUND -> if (microphone == Permit.UNASKED) actions.allowSound() else forward()
            OnboardingStep.READY -> actions.finish()
        }
    }
    // One scroll for every step: a swap, a back gesture's too, takes it back to the top with it,
    // so the step arrives with its head and the dots in view.
    val scroll = rememberScrollState()
    LaunchedEffect(swap) {
        if (swap.from == swap.to || scroll.value == 0) return@LaunchedEffect
        if (ValueAnimator.areAnimatorsEnabled()) scroll.animateScrollTo(0, dsSpring(DsMotion.SPRING_SPATIAL)) else scroll.scrollTo(0)
    }
    val pair = swap
    TourPage(steps, at, pair.from, pair.to, { pair.progress.value }, settled, network, microphone, actions, onCarryOn, titleFocus, scroll)
}

/**
 * The two steps the swap runs between, [from] before [to] (the same one at rest after a launch),
 * and its [progress] from one to the other, which starts at [start]. A move makes a new one, so
 * the steps and where the swap stands change in one write and no frame shows them apart.
 */
@Stable
private class StepSwap(val from: Int, val to: Int, start: Float) {
    val progress = Animatable(start, PROGRESS_THRESHOLD)
}

/** The tour's steps, kept by name. */
private val stepsSaver = listSaver<List<OnboardingStep>, String>(save = { it.map(OnboardingStep::name) }, restore = { it.map(OnboardingStep::valueOf) })

/** Where [swap] comes to rest with the tour on step [at]: 1 on its later step, else 0. */
private fun restOf(swap: StepSwap, at: Int): Float = if (swap.from != swap.to && at == swap.to) 1f else 0f

/**
 * The tour's one Page with the tour on step [at] of [steps], [progress] of the way through the
 * swap from step [from] to [to] (the same one at rest), [settled] once it has come to rest. Its
 * header holds the step dots ([StepDots]), and its one Card fills down to the bar
 * ([PageFill.top]); inside it, clipped to it, the two steps' content swap ([StepsInCard]). The
 * bar is the same on every step: Skip, which fades with the step on the way to or from Ready,
 * which has none, and Carry on, which turns to That'll do on Ready ([onCarryOn]). [titleFocus]
 * is the shown step's, which its title takes on a step change. [scroll] is the page's.
 */
@Composable
internal fun TourPage(
    steps: List<OnboardingStep>,
    at: Int,
    from: Int,
    to: Int,
    progress: () -> Float,
    settled: Boolean,
    network: Permit,
    microphone: Permit,
    actions: OnboardingActions,
    onCarryOn: () -> Unit,
    titleFocus: FocusRequester?,
    scroll: ScrollState = rememberScrollState(),
) {
    val words = words()
    val step = steps[at]
    val pane = words.onboardingStepOfNamed(current = (at + 1).shown(), label = labelOf(step, words), total = steps.size.shown())
    val open = from != to && at == to
    val skips = { index: Int -> steps[index] != OnboardingStep.READY }
    // Skip's test tag is a resource id to UI Automator, for the Baseline Profile journey.
    Box(Modifier.fillMaxSize().semantics { testTagsAsResourceId = true }) {
        Page(
            pane,
            heading = { modifier -> StepDots(steps.size, at, from, to, progress, pane, modifier) },
            bar = {
                StepBar(
                    if (step == OnboardingStep.READY) words.onboardingFinish else words.onboardingNext,
                    onCarryOn,
                    onSkip = actions::finish,
                    skipLive = skips(at),
                    skipShown = { skipShown(skips(from), skips(to), progress()) },
                )
            },
            scroll = scroll,
        ) {
            DsCard(fill = rememberPageFill(filled = true, top = true), clip = true) {
                val content = @Composable { index: Int ->
                    StepContent(steps[index], network, microphone, actions, titleFocus?.takeIf { index == at })
                }
                StepsInCard(open, progress, settled, { content(from) }, if (from == to) null else { { content(to) } })
            }
        }
    }
}

/**
 * The two steps of a swap inside the still Card, [progress] of the way from [first] to [second]
 * as the main screen and Settings swap ([SwapPair]), [open] when [second] is the one shown. The
 * Card's clip keeps them inside it. Once [arrived] it is as tall as the step shown, so one left
 * behind, taller, never stretches the Card; on the way it is as tall as the taller, so a page
 * scrolled down, which the swap takes back to the top, is not cut short in one frame.
 */
@Composable
private fun StepsInCard(open: Boolean, progress: () -> Float, arrived: Boolean, first: @Composable () -> Unit, second: (@Composable () -> Unit)?) {
    Layout(content = { SwapPair(progress, open, arrived, Modifier.fillMaxWidth(), first, second) }) { measurables, constraints ->
        val placeables = measurables.map { it.measure(constraints.copy(minHeight = 0)) }
        val height = if (arrived) placeables[if (open) placeables.lastIndex else 0].height else placeables.maxOf { it.height }
        layout(constraints.maxWidth, height) { placeables.forEach { it.place(0, 0) } }
    }
}

/**
 * One step's content in the Card, `--space-4` apart: its head ([StepHead]), then its body. On a
 * permission step the prompt is a paragraph, and a refusal's notice takes its place
 * ([PermitAsk]). Ready says any permission still missing, each with its own way back, as its
 * disc does ([readyDone]). [titleFocus] is the shown step's.
 */
@Composable
private fun StepContent(step: OnboardingStep, network: Permit, microphone: Permit, actions: OnboardingActions, titleFocus: FocusRequester?) {
    val words = words()
    PresentColumn(DsSpace.s4, Modifier.fillMaxWidth()) {
        when (step) {
            OnboardingStep.WELCOME -> {
                StepHead(words.onboardingWelcomeTitle, words.onboardingWelcomeSubtitle, titleFocus) { DiscGlyph(DsGlyphs.cast) }
                Paragraph(words.onboardingWelcomeBodyPhone)
                QuietLine(words.onboardingWelcomeFootnote)
            }
            OnboardingStep.NETWORK -> {
                StepHead(words.onboardingNetworkTitle, words.onboardingNetworkSubtitle, titleFocus) { DiscGlyph(DsGlyphs.speaker) }
                PermitAsk(network, words.onboardingNetworkPrompt, words.noticeLeadLocalNetwork, words.localNetworkNeeded, actions::allowNetwork)
                QuietLine(words.onboardingFirewallReason3)
            }
            OnboardingStep.SOUND -> {
                StepHead(words.onboardingSoundTitle, words.onboardingSoundSubtitle, titleFocus) { DiscGlyph(DsGlyphs.volume) }
                PermitAsk(microphone, words.onboardingSoundPrompt, words.castLeadMicrophone, words.audioPermissionNeeded, actions::allowSound)
                Paragraph(words.onboardingSoundBody)
                QuietLine(words.onboardingSoundNote)
            }
            OnboardingStep.READY -> {
                // Ready claims nothing while a notice below says otherwise.
                val done = readyDone(network, microphone)
                StepHead(
                    if (done) words.onboardingReadyTitle else words.onboardingNearlyTitle,
                    if (done) words.onboardingReadySubtitle else words.onboardingNearlySubtitle,
                    titleFocus,
                ) { ReadyGlyph(done) }
                // A permission still missing says so here, with its way back, in place of the
                // desktop's checklist. Below Android 17 Local network is always allowed.
                PermitAsk(network, null, words.noticeLeadLocalNetwork, words.localNetworkNeeded, actions::allowNetwork)
                PermitAsk(microphone, null, words.castLeadMicrophone, words.audioPermissionNeeded, actions::allowSound)
                Paragraph(words.onboardingReadyScreen)
                Paragraph(words.onboardingReadyPerformance)
            }
        }
    }
}

/**
 * A step's head (M-wizardstep): the [disc] beside the [title], the screen's one heading at
 * `--text-6`, which takes focus on a step change ([titleFocus]), and the [subtitle] `--space-3`
 * under it in `--text-3`. The disc is `--size-art-lg`, `--space-2` clear of the row's ends.
 */
@Composable
private fun StepHead(title: String, subtitle: String, titleFocus: FocusRequester?, disc: @Composable BoxScope.() -> Unit) {
    val c = LocalDsColors.current
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(DsSpace.s4)) {
        Box(
            Modifier.padding(vertical = DsSpace.s2).size(DsSize.sizeArtLg).background(c.containerHigh, CircleShape),
            contentAlignment = Alignment.Center,
            content = disc,
        )
        Column(Modifier.weight(1f).padding(top = DsSpace.s2), verticalArrangement = Arrangement.spacedBy(DsSpace.s3)) {
            Heading(title, DsType.text6, Modifier.arrivalFocus(titleFocus))
            BasicText(subtitle, style = body(DsType.text3, c.onSurfaceVariant))
        }
    }
}

/** A disc's glyph: `--icon-lg` in `--on-surface-variant`, decorative. */
@Composable
private fun DiscGlyph(paths: List<String>, modifier: Modifier = Modifier) {
    Glyph(paths, LocalDsColors.current.onSurfaceVariant, DsSize.iconLg, modifier)
}

/** Ready's glyph: the check once nothing is missing ([done]), else the warning, cross-faded on `SPRING_EFFECTS`. */
@Composable
private fun ReadyGlyph(done: Boolean) {
    val check = rememberSpringTo(if (done) 1f else 0f, DsMotion.SPRING_EFFECTS)
    DiscGlyph(DsGlyphs.check, Modifier.graphicsLayer { alpha = check.value })
    DiscGlyph(DsGlyphs.warning, Modifier.graphicsLayer { alpha = 1 - check.value })
}

/** The step's name in its pane title: "Network". */
private fun labelOf(step: OnboardingStep, words: Words): String = when (step) {
    OnboardingStep.WELCOME -> words.onboardingStepWelcome
    OnboardingStep.NETWORK -> words.onboardingStepNetwork
    OnboardingStep.SOUND -> words.onboardingStepSound
    OnboardingStep.READY -> words.onboardingStepReady
}

/**
 * A permission's ask ([permit]): before it is refused, the [prompt], a paragraph saying what
 * Android is about to ask; once refused (or with no prompt, on Ready, whenever it is missing),
 * the danger notice, [lead] and [text], with Allow, which asks again, or Open App info once
 * Android will not ask, though it still asks first ([onAllow], [permitAction]). The two take
 * turns in their slots ([Present]), so what is below glides. A new refusal takes focus to the
 * notice and is said at once, so the user hears that Carry on now moves on.
 */
@Composable
private fun PermitAsk(permit: Permit, prompt: String?, lead: String, text: String, onAllow: () -> Unit) {
    val focus = remember { FocusRequester() }
    val refused = permit != Permit.ALLOWED && (prompt == null || permit != Permit.UNASKED)
    // Only an answer that changes it moves focus: not arriving at a step already refused.
    var was by remember { mutableStateOf(permit) }
    LaunchedEffect(permit) {
        if (was != permit && refused) runCatching { focus.requestFocus() }
        was = permit
    }
    prompt?.let { Present(it.takeUnless { refused }) { words -> Paragraph(words) } }
    Present(permit.takeIf { refused }) { shown ->
        DsNotice(
            Tone.DANGER,
            lead,
            Modifier.focusRequester(focus).focusable(),
            text = text,
            action = permitAction(shown == Permit.REFUSED_FOR_GOOD, words(), onAllow),
            urgent = true,
        )
    }
}

/** A paragraph of a step's body, in the rows' type. */
@Composable
private fun Paragraph(text: String) {
    BasicText(text, style = body(DsType.text4Fixed, LocalDsColors.current.onSurface))
}

/**
 * The tour's progress (A-step), centred in the header row ([modifier]): a dot per step of
 * [count], `--space-2` apart, the shown one ([at]) a pill three dots wide in `--primary`, those
 * done filled in it, those to come a `--line-hair` `--outline` ring. The pill moves with the swap
 * from [from] to [to] ([progress], read in the draw), its width passing from one dot to the next
 * ([dotWidth], [dotFilled]), so the row keeps its width and a frame recomposes nothing. It starts
 * at the start edge, so it mirrors in right-to-left. TalkBack reads it as a progress bar [named]
 * "Step 2 of 4: Network", said as its state, so no percentage is made up for it; it is no focus
 * stop. Each dot is drawn by [LocalStepDot]: round, unless a debug preview swaps it.
 */
@Composable
private fun StepDots(count: Int, at: Int, from: Int, to: Int, progress: () -> Float, named: String, modifier: Modifier) {
    val c = LocalDsColors.current
    val draw = LocalStepDot.current
    val dot = DsSize.sizeDotMd
    val gap = DsSpace.s2
    Box(modifier, contentAlignment = Alignment.Center) {
        Spacer(
            Modifier
                .size(dot * (count + PILL_DOTS - 1) + gap * (count - 1), dot)
                .semantics {
                    stateDescription = named
                    progressBarRangeInfo = ProgressBarRangeInfo((at + 1).toFloat(), 1f..count.toFloat(), steps = (count - 2).coerceAtLeast(0))
                }
                .drawWithCache {
                    val d = dot.toPx()
                    val g = gap.toPx()
                    val ring = Stroke(DsShape.lineHair.toPx())
                    onDrawBehind {
                        val p = progress()
                        var x = 0f
                        for (i in 0 until count) {
                            val w = dotWidth(i, from, to, p) * d
                            val start = if (layoutDirection == LayoutDirection.Rtl) size.width - x - w else x
                            draw(Offset(start, 0f), Size(w, d), dotFilled(i, from, to, p), c.primary, c.outline, ring)
                            x += w + g
                        }
                    }
                },
        )
    }
}

/**
 * Draws one of the [StepDots] at `at`, `size`: `filled` of the way from a `ring` (stroked with
 * `stroke`, inside its edge) to a `fill`.
 */
internal typealias StepDot = DrawScope.(at: Offset, size: Size, filled: Float, fill: Color, ring: Color, stroke: Stroke) -> Unit

/** The round dot, as rects, so no small path waits on the path atlas. */
private val roundDot: StepDot = { at, size, filled, fill, ring, stroke ->
    val hair = stroke.width
    val ringSize = Size(size.width - hair, size.height - hair)
    if (filled < 1f) drawRoundRect(ring, at + Offset(hair / 2, hair / 2), ringSize, CornerRadius(ringSize.height / 2), stroke, alpha = 1 - filled)
    if (filled > 0f) drawRoundRect(fill, at, size, CornerRadius(size.height / 2), alpha = filled)
}

/**
 * How the [StepDots] draw each dot: round. A debug preview swaps in octagons for the owner's
 * comparison only, as DESIGN.md keeps the octagon for focus and press.
 */
internal val LocalStepDot = staticCompositionLocalOf { roundDot }

/**
 * The tour's bar (L-wizard): Skip the formalities ([onSkip], quiet and flush, so its words start
 * on the bar's edge) at the start and the filled [label] ([onCarryOn]) at the end, `--space-3`
 * apart. Where they do not fit side by side, as at large text sizes, Carry on goes first, full
 * width, and Skip under it; TalkBack still reads Skip first, as the row does. Skip shows
 * [skipShown] of itself while it fades with a swap, only while [skipLive] is it read or touched,
 * and at none (Ready) it is not placed, so the label sits at the end alone. The bar sets its row
 * or stack by Skip on every step, so it keeps its shape on Ready; stacked, Skip's row comes and
 * goes with Skip, so the Card above eases with the swap rather than jumping.
 */
@Composable
private fun StepBar(label: String, onCarryOn: () -> Unit, onSkip: () -> Unit, skipLive: Boolean, skipShown: () -> Float) {
    val words = words()
    Layout(
        content = {
            DsButton(
                words.onboardingSkip,
                onSkip,
                Modifier
                    .layoutId(SKIP_TAG)
                    .semantics { traversalIndex = 0f }
                    .graphicsLayer { alpha = skipShown() }
                    .seenOnly(skipLive, skipShown)
                    .testTag(SKIP_TAG),
                kind = ButtonKind.QUIET,
                flush = true,
            )
            DsButton(label, onCarryOn, Modifier.layoutId(NEXT).semantics { traversalIndex = 1f })
        },
        modifier = Modifier.fillMaxWidth().semantics { isTraversalGroup = true },
    ) { measurables, constraints ->
        val width = constraints.maxWidth
        val gap = DsSpace.s3.roundToPx()
        val loose = constraints.copy(minWidth = 0, minHeight = 0)
        val next = measurables.first { it.layoutId == NEXT }
        val skipped = measurables.first { it.layoutId == SKIP_TAG }.measure(loose)
        val row = barFits(skipped.width, next.maxIntrinsicWidth(constraints.maxHeight), gap, width)
        val carried = next.measure(if (row) loose else Constraints.fixedWidth(width))
        if (row) {
            val height = maxOf(skipped.height, carried.height)
            // Skip's share is read in placement only, so a frame of the swap measures nothing.
            layout(width, height) {
                if (skipShown() > 0f) skipped.placeRelative(0, (height - skipped.height) / 2)
                carried.placeRelative(width - carried.width, (height - carried.height) / 2)
            }
        } else {
            val shown = skipShown()
            layout(width, carried.height + ((gap + skipped.height) * shown).roundToInt()) {
                carried.placeRelative(0, 0)
                if (shown > 0f) skipped.placeRelative(0, carried.height + gap)
            }
        }
    }
}

/** Carry on's place in the bar's layout. */
private const val NEXT = "next"

/** The tour's Skip, for the Baseline Profile journey (the tour shows it as a resource id). */
internal const val SKIP_TAG = "skip"
