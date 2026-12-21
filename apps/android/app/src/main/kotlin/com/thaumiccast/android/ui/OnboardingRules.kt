package com.thaumiccast.android.ui

/** A step of the first-run tour ([Onboarding]), in the order they come. */
enum class OnboardingStep {
    /** What the app is, and that Android has a question or two. */
    WELCOME,

    /** Why Android is about to ask about the local network (Android 17 and up); Carry on asks. */
    NETWORK,

    /** Why Android is about to ask about the microphone; Carry on asks. */
    SOUND,

    /** What each cast still asks, and any permission still missing. */
    READY,
}

/**
 * The tour's steps, worked out once as it opens, so its count never changes under the user:
 * Welcome, then each permission still to ask for, [network] (Local network, which below Android
 * 17 is always held, as there is no such permission) and [microphone], then Ready. A phone that
 * has granted both sees Welcome and Ready only, which is what Show again gives once everything
 * is allowed.
 */
internal fun stepsFor(network: Boolean, microphone: Boolean): List<OnboardingStep> = buildList {
    add(OnboardingStep.WELCOME)
    if (!network) add(OnboardingStep.NETWORK)
    if (!microphone) add(OnboardingStep.SOUND)
    add(OnboardingStep.READY)
}

/**
 * Whether [step] has nothing left to do: its permission is held ([network], [microphone]),
 * granted from App info or in the system dialog. Welcome and Ready always have something to say.
 */
internal fun stepHeld(step: OnboardingStep, network: Boolean, microphone: Boolean): Boolean = when (step) {
    OnboardingStep.NETWORK -> network
    OnboardingStep.SOUND -> microphone
    OnboardingStep.WELCOME, OnboardingStep.READY -> false
}

/**
 * The step after [at] in [steps], passing over any whose permission has been granted since the
 * tour opened ([held]). Ready is never held, so there always is one until Ready, which has none.
 */
internal fun stepOn(steps: List<OnboardingStep>, at: Int, held: (OnboardingStep) -> Boolean): Int? =
    (at + 1 until steps.size).firstOrNull { !held(steps[it]) }

/**
 * The step before [at] that Back goes to, passing over any now held, as arriving at one would
 * only move on again; null on the first step, where Back leaves the app.
 */
internal fun stepBack(steps: List<OnboardingStep>, at: Int, held: (OnboardingStep) -> Boolean): Int? =
    (at - 1 downTo 0).firstOrNull { !held(steps[it]) }

/**
 * Whether the Quick Settings tile is still to be offered, once: Android can only be asked to add
 * it from 13 ([sdk] 33) up, the offer is over once it has shown or been answered ([done]), and a
 * tile already added ([added]) needs no offer. [done] and [added] are read only from 13 up.
 */
internal fun offersTile(sdk: Int, done: () -> Boolean, added: () -> Boolean): Boolean = sdk >= TILE_REQUEST_SDK && !done() && !added()

/** The first Android that lets an app ask for its Quick Settings tile to be added. */
private const val TILE_REQUEST_SDK = 33

/**
 * Whether the tour's bar holds Skip ([skip] wide) and Carry on ([next] wide) side by side, [gap]
 * apart, in [width]; else they stack ([StepBar]), as large text makes them too wide to share it.
 */
internal fun barFits(skip: Int, next: Int, gap: Int, width: Int): Boolean = skip + gap + next <= width

/** How many dots wide the current step's pill is (A-step): the others are a dot each. */
internal const val PILL_DOTS = 3f

/**
 * How many dots wide dot [index] of the tour's StepDots is at [p] of the swap from step [from] to
 * [to] (the same one at rest): the pill on the step shown, a dot on the rest, the pill shrinking
 * on [from] as it grows on [to]. The dots' total never changes, so the row keeps its width.
 */
internal fun dotWidth(index: Int, from: Int, to: Int, p: Float): Float = when {
    from == to -> if (index == from) PILL_DOTS else 1f
    index == from -> PILL_DOTS - (PILL_DOTS - 1) * p
    index == to -> 1 + (PILL_DOTS - 1) * p
    else -> 1f
}

/**
 * How filled dot [index] is at [p] of the swap from [from] to [to] (A-step): 1 for a step done
 * or shown, 0 for a step to come (a ring); a step the swap passes on to, or over, fills with it.
 */
internal fun dotFilled(index: Int, from: Int, to: Int, p: Float): Float = when {
    index <= from -> 1f
    index <= to -> p
    else -> 0f
}

/**
 * Whether Ready's disc shows the check: only once nothing is missing, so it never says ready over
 * a notice that says a permission is not ([network] being always allowed below Android 17).
 * Otherwise it shows the warning glyph.
 */
internal fun readyDone(network: Permit, microphone: Permit): Boolean = network == Permit.ALLOWED && microphone == Permit.ALLOWED

/**
 * How much of the bar's Skip shows at [p] of the swap from a step that has it ([from]) or not to
 * one that has it ([to]) or not: Ready has none, so Skip fades out with the step it leaves, or in
 * with the step it comes with, as the steps' content does ([mainShown], [settingsShown]).
 */
internal fun skipShown(from: Boolean, to: Boolean, p: Float): Float = when {
    from && to -> 1f
    from -> mainShown(p)
    to -> settingsShown(p)
    else -> 0f
}
