package com.thaumiccast.android.ui

/** A scheduled action that has not run yet. */
internal fun interface Timer {
    /** Stops it from running; nothing once it has run. */
    fun cancel()
}

/** Runs an action later, on the thread the volume line runs on. */
internal fun interface Scheduler {
    /** Runs [action] after [ms] milliseconds. @return a [Timer] that can stop it. */
    fun after(ms: Long, action: () -> Unit): Timer
}

/**
 * The volume line's timing, ported from packages/ui `useVolumeControl`: the slider answers at
 * once, the speaker is told after [VOLUME_DEBOUNCE_MS], a level reported from the speaker waits
 * until the hand has been still ([INTERACTION_COOLDOWN_MS]), a level the speaker could not be
 * told goes back to the last one it reported, and mute ignores rage taps ([MUTE_DEBOUNCE_MS]).
 * A change while muted unmutes, but in [com.thaumiccast.android.cast.CastVolume], so the volume
 * keys and the media card follow the same rule. Not thread-safe: one thread drives it.
 *
 * @param initial the speaker's level when the line appears, or null while not known.
 * @param scheduler runs the delays.
 * @param show called with the level to draw each time it changes.
 */
internal class VolumeLineControl(
    initial: Int?,
    private val scheduler: Scheduler,
    private val show: (Int?) -> Unit,
) {
    /**
     * Tells the speaker a new level; read when the pause ends, so the newest one is called.
     * Returns false when it could not be told: the slider goes back once the hand is still.
     */
    var onVolume: (Int) -> Boolean = { true }

    /** Mutes or unmutes; null where there is no mute. */
    var onMuteToggle: (() -> Unit)? = null

    /** Whether the speaker is muted now. */
    var muted = false

    /**
     * The level to draw: the user's while they interact, else the speaker's; null while the
     * speaker has not reported one.
     */
    var level: Int? = initial
        private set(value) {
            field = value
            show(value)
        }

    private var reported: Int? = initial
    private var interacting = false
    private var hasPending = false
    private var pending: Int? = null
    private var muteWaiting = false
    private var volumeTimer: Timer? = null
    private var muteTimer: Timer? = null
    private var cooldown: Timer? = null

    /** The speaker reported [volume] (null: not known): drawn now, or once the hand is still. */
    fun external(volume: Int?) {
        reported = volume
        if (!interacting) {
            if (volume != level) level = volume
            hasPending = false
        } else {
            pending = volume
            hasPending = true
        }
    }

    /** The slider moved to [next]: drawn at once, sent after [VOLUME_DEBOUNCE_MS]. */
    fun change(next: Int) {
        level = next
        interacting = true
        volumeTimer?.cancel()
        volumeTimer = scheduler.after(VOLUME_DEBOUNCE_MS) {
            // Refused: show the speaker's own level again once the hand is still. One that was
            // sent comes back through [external], which replaces this.
            if (!onVolume(next)) {
                pending = reported
                hasPending = true
            }
        }
        cooldown?.cancel()
        cooldown = scheduler.after(VOLUME_DEBOUNCE_MS + INTERACTION_COOLDOWN_MS, ::endInteraction)
    }

    /** Mute or unmute, at most once per [MUTE_DEBOUNCE_MS]. */
    fun toggleMute() {
        val toggle = onMuteToggle ?: return
        if (muteWaiting) return
        muteWaiting = true
        toggle()
        muteTimer = scheduler.after(MUTE_DEBOUNCE_MS) { muteWaiting = false }
    }

    /** A drag or a press began on the slider. */
    fun pointerDown() {
        interacting = true
        cooldown?.cancel()
        cooldown = null
    }

    /** The drag or press ended or was cancelled. */
    fun pointerUp() {
        // Released without a change: no change set the cooldown, so set it here.
        if (cooldown == null) cooldown = scheduler.after(INTERACTION_COOLDOWN_MS, ::endInteraction)
    }

    /** Stops every timer, as the line goes. */
    fun dispose() {
        volumeTimer?.cancel()
        muteTimer?.cancel()
        cooldown?.cancel()
    }

    private fun endInteraction() {
        interacting = false
        cooldown = null
        if (hasPending) {
            hasPending = false
            level = pending
        }
    }

    companion object {
        /** How long the slider waits before telling the speaker, in ms (`VOLUME_DEBOUNCE_MS`). */
        const val VOLUME_DEBOUNCE_MS = 100L

        /** The least time between two mute toggles, in ms (`MUTE_DEBOUNCE_MS`). */
        const val MUTE_DEBOUNCE_MS = 200L

        /**
         * How long a reported level waits once the hand is still, in ms, so a stale report never
         * makes the slider jump (`INTERACTION_COOLDOWN_MS`): [VOLUME_DEBOUNCE_MS] + this after
         * the last change, or this after a release with no change.
         */
        const val INTERACTION_COOLDOWN_MS = 500L
    }
}
