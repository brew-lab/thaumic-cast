package com.thaumiccast.android.routes

/**
 * A switcher request to start a cast, held open while the consent flow runs, so the switcher
 * shows the outcome instead of failing at once (and the user's choice is not lost).
 *
 * The request moves through three steps: [OPENING] the consent screen, [ASKING] the user, and
 * [STARTING] the cast once they allowed it. A live cast answers it; a refusal, or a step that
 * takes too long ([expire]), fails it. Each method returns the request id to answer, if the
 * request is done. Not thread-safe: the provider calls it on the main thread.
 */
internal class HeldRequest {
    /** Where a held request is. */
    enum class Step {
        /** The consent screen was asked to open: Android may refuse that without saying so. */
        OPENING,

        /** The consent screen is open, and the user is choosing. */
        ASKING,

        /** The user allowed the cast, which is starting. */
        STARTING,
    }

    private var id: Long? = null

    /** Where the held request is, or null when none is held. */
    var step: Step? = null
        private set

    /** Holds request [requestId]. @return false, holding nothing new, if one is already held. */
    fun hold(requestId: Long): Boolean {
        if (id != null) return false
        id = requestId
        step = Step.OPENING
        return true
    }

    /** The consent screen opened. */
    fun opened() {
        if (step == Step.OPENING) step = Step.ASKING
    }

    /**
     * The consent flow ended, with a cast [started] or not. @return the request to fail when it
     * did not start.
     */
    fun answered(started: Boolean): Long? {
        if (id == null) return null
        if (started) {
            step = Step.STARTING
            return null
        }
        return release()
    }

    /** A cast is live. @return the request to answer with its session. */
    fun castLive(): Long? = release()

    /** The step has taken too long. @return the request to fail, unless the user is choosing. */
    fun expire(): Long? = if (step == Step.ASKING) null else release()

    private fun release(): Long? = id.also {
        id = null
        step = null
    }
}
