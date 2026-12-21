package com.thaumiccast.android.ui

import androidx.activity.compose.PredictiveBackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.traversalIndex
import androidx.compose.ui.unit.Constraints
import com.thaumiccast.android.Words
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.ui.theme.PROGRESS_THRESHOLD
import com.thaumiccast.android.words
import kotlinx.coroutines.CancellationException

/** What the tour does when touched. */
interface OnboardingActions {
    /** Asks Android for the Local network permission, or opens App info if it will not ask. */
    fun allowNetwork()

    /** Asks Android for the microphone, with notifications the first time; an answer starts no cast. */
    fun allowSound()

    /** Ends the tour, finished or skipped, for the main screen. */
    fun finish()
}

/**
 * The first-run tour, the extension's compact wizard moved to the phone: each of its steps,
 * worked out from [network] and [microphone] as it opens ([stepsFor]), is a Page headed "Step
 * {{current}} of {{total}}", with the step in a Card (its title, subtitle, body and a quieter
 * note) and Skip the formalities and Carry on in the bar ([StepBar]); Ready has only That'll do. On a permission step Carry on is what makes Android
 * ask, after the step has said why, as the desktop's network step does; once [network] or
 * [microphone] is refused, the step's notice says so with Allow (Open App info once Android will
 * not ask), and Carry on moves on without asking. A step whose permission is granted, in the
 * dialog or from App info, moves on by itself, and Back passes over it ([stepBack]).
 *
 * Steps change as the main screen and Settings do ([ScreenSwap]): forward like opening
 * Settings, Back like closing it, which Android's back gesture scrubs. There is no Back button;
 * Back on the first step leaves the app, or, on a tour shown again from Settings ([replay]),
 * ends it. The steps and the one shown are kept through recreation, not a new launch, which
 * starts again at the first, as the web's does.
 *
 * TalkBack hears each step as a pane, "Step 2 of 4: Network". On a step change, not on first
 * open, focus goes to the Card's title; a refusal moves it to the notice that says so, which is
 * said at once.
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
    val page = @Composable { index: Int ->
        StepPage(
            steps[index],
            number = index + 1,
            total = steps.size,
            network = network,
            microphone = microphone,
            actions = actions,
            onCarryOn = {
                when (steps[index]) {
                    OnboardingStep.WELCOME -> forward()
                    OnboardingStep.NETWORK -> if (network == Permit.UNASKED) actions.allowNetwork() else forward()
                    OnboardingStep.SOUND -> if (microphone == Permit.UNASKED) actions.allowSound() else forward()
                    OnboardingStep.READY -> actions.finish()
                }
            },
            titleFocus = titleFocus.takeIf { index == at },
        )
    }
    val pair = swap
    ScreenSwap(
        progress = { pair.progress.value },
        open = pair.from != pair.to && at == pair.to,
        main = { page(pair.from) },
        settings = if (pair.from == pair.to) null else { { page(pair.to) } },
        arrived = settled,
    )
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
 * One step's Page: "Step [number] of [total]" over its Card, and the bar. [titleFocus] is the
 * shown step's, which its title takes on a step change.
 */
@Composable
internal fun StepPage(
    step: OnboardingStep,
    number: Int,
    total: Int,
    network: Permit,
    microphone: Permit,
    actions: OnboardingActions,
    onCarryOn: () -> Unit,
    titleFocus: FocusRequester?,
) {
    val words = words()
    val current = number.shown()
    val count = total.shown()
    Page(
        words.onboardingStepOf(current = current, total = count),
        pane = words.onboardingStepOfNamed(current = current, label = labelOf(step, words), total = count),
        bar = {
            if (step == OnboardingStep.READY) {
                Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.CenterEnd) { DsButton(words.onboardingFinish, onCarryOn) }
            } else {
                StepBar(actions::finish, onCarryOn)
            }
        },
    ) {
        when (step) {
            OnboardingStep.WELCOME -> DsCard(words.onboardingWelcomeTitle, words.onboardingWelcomeSubtitle, titleFocus = titleFocus) {
                Paragraph(words.onboardingWelcomeBodyPhone)
                QuietLine(words.onboardingWelcomeFootnote)
            }
            OnboardingStep.NETWORK -> DsCard(words.onboardingNetworkTitle, words.onboardingNetworkSubtitle, titleFocus = titleFocus) {
                PermitNotice(network, words.onboardingNetworkPrompt, words.noticeLeadLocalNetwork, words.localNetworkNeeded, actions::allowNetwork)
                QuietLine(words.onboardingFirewallReason3)
            }
            OnboardingStep.SOUND -> DsCard(words.onboardingSoundTitle, words.onboardingSoundSubtitle, titleFocus = titleFocus) {
                PermitNotice(microphone, words.onboardingSoundPrompt, words.castLeadMicrophone, words.audioPermissionNeeded, actions::allowSound)
                Paragraph(words.onboardingSoundBody)
                QuietLine(words.onboardingSoundNote)
            }
            OnboardingStep.READY -> DsCard(words.onboardingReadyTitle, words.onboardingReadySubtitle, titleFocus = titleFocus) {
                // A permission still missing says so here, with its way back, in place of the
                // desktop's checklist. Below Android 17 Local network is always allowed.
                PermitNotice(network, null, words.noticeLeadLocalNetwork, words.localNetworkNeeded, actions::allowNetwork)
                PermitNotice(microphone, null, words.castLeadMicrophone, words.audioPermissionNeeded, actions::allowSound)
                Paragraph(words.onboardingReadyScreen)
                Paragraph(words.onboardingReadyPerformance)
            }
        }
    }
}

/** The step's name in its pane title: "Network". */
private fun labelOf(step: OnboardingStep, words: Words): String = when (step) {
    OnboardingStep.WELCOME -> words.onboardingStepWelcome
    OnboardingStep.NETWORK -> words.onboardingStepNetwork
    OnboardingStep.SOUND -> words.onboardingStepSound
    OnboardingStep.READY -> words.onboardingStepReady
}

/**
 * A permission's notice ([permit]): before it is refused, the [prompt] saying what Android is
 * about to ask, in the info tone with no lead or action, said politely; once refused (or with no
 * prompt, on Ready), the danger notice, [lead] and [text], with Allow, which asks again, or Open
 * App info once Android will not ask, though it still asks first ([onAllow], [permitAction]). A
 * new refusal takes focus to it and is said at once, so the user hears that Carry on now moves
 * on. On Ready, with no prompt, an allowed permission has nothing to say.
 */
@Composable
private fun PermitNotice(permit: Permit, prompt: String?, lead: String, text: String, onAllow: () -> Unit) {
    if (permit == Permit.ALLOWED && prompt == null) return
    val focus = remember { FocusRequester() }
    val refused = permit != Permit.ALLOWED && (prompt == null || permit != Permit.UNASKED)
    // Only an answer that changes it moves focus: not arriving at a step already refused.
    var was by remember { mutableStateOf(permit) }
    LaunchedEffect(permit) {
        if (was != permit && refused) runCatching { focus.requestFocus() }
        was = permit
    }
    if (!refused) {
        DsNotice(Tone.INFO, null, text = prompt)
        return
    }
    DsNotice(
        Tone.DANGER,
        lead,
        Modifier.focusRequester(focus).focusable(),
        text = text,
        action = permitAction(permit == Permit.REFUSED_FOR_GOOD, words(), onAllow),
        urgent = true,
    )
}

/** A paragraph of a step's body, in the rows' type. */
@Composable
private fun Paragraph(text: String) {
    BasicText(text, style = body(DsType.text4Fixed, LocalDsColors.current.onSurface))
}

/**
 * The tour's bar (L-wizard): Skip the formalities ([onSkip], quiet and flush, so its words start
 * on the bar's edge) at the start and Carry on ([onCarryOn], filled) at the end, `--space-3`
 * apart. Where they do not fit side by side, as at large text sizes, Carry on goes first, full
 * width, and Skip under it; TalkBack still reads Skip first, as the row does.
 */
@Composable
private fun StepBar(onSkip: () -> Unit, onCarryOn: () -> Unit) {
    val words = words()
    Layout(
        content = {
            DsButton(words.onboardingSkip, onSkip, Modifier.semantics { traversalIndex = 0f }.testTag(SKIP_TAG), kind = ButtonKind.QUIET, flush = true)
            DsButton(words.onboardingNext, onCarryOn, Modifier.semantics { traversalIndex = 1f })
        },
        modifier = Modifier.fillMaxWidth().semantics { isTraversalGroup = true },
    ) { (skip, next), constraints ->
        val width = constraints.maxWidth
        val gap = DsSpace.s3.roundToPx()
        val loose = constraints.copy(minWidth = 0, minHeight = 0)
        val skipped = skip.measure(loose)
        val row = barFits(skipped.width, next.maxIntrinsicWidth(constraints.maxHeight), gap, width)
        val carried = next.measure(if (row) loose else Constraints.fixedWidth(width))
        if (row) {
            val height = maxOf(skipped.height, carried.height)
            layout(width, height) {
                skipped.placeRelative(0, (height - skipped.height) / 2)
                carried.placeRelative(width - carried.width, (height - carried.height) / 2)
            }
        } else {
            layout(width, carried.height + gap + skipped.height) {
                carried.placeRelative(0, 0)
                skipped.placeRelative(0, carried.height + gap)
            }
        }
    }
}

/** The tour's Skip, for the Baseline Profile journey (ScreenSwap shows it as a resource id). */
internal const val SKIP_TAG = "skip"
