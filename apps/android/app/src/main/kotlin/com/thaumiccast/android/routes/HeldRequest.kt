package com.thaumiccast.android.routes

/**
 * A switcher request to start a cast, held open while the consent flow runs, so the switcher
 * shows the outcome instead of failing at once (and the user's choice is not lost).
 *
 * The request moves through three steps: [OPENING] the consent screen, [ASKING] the user, and
 * [STARTING] the cast once they allowed it. A live cast answers it; a refusal fails it, as do
 * a consent screen that does not open ([notOpened]) and the whole flow taking longer than the
 * router waits ([expire]). Only events for the held request count: the consent flow names the
 * request it was started for. Each method returns the request id to answer, if the request is
 * done. Not thread-safe: the provider calls it on the main thread.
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

    /**
     * Holds request [requestId] instead of any held before, whose consent flow may have been
     * left behind. @return the request it replaced, to fail.
     */
    fun hold(requestId: Long): Long? = release().also {
        id = requestId
        step = Step.OPENING
    }

    /** The consent screen for [requestId] opened. */
    fun opened(requestId: Long) {
        if (requestId == id && step == Step.OPENING) step = Step.ASKING
    }

    /**
     * The consent flow for [requestId] ended, with a cast [started] or not. @return the request
     * to fail when it did not start.
     */
    fun answered(requestId: Long, started: Boolean): Long? {
        if (requestId != id) return null
        if (!started) return release()
        step = Step.STARTING
        return null
    }

    /** A cast is live. @return the request to answer with its session, if its cast was allowed. */
    fun castLive(): Long? = if (step == Step.STARTING) release() else null

    /** The consent screen has not opened in time. @return the request to fail, if it has not. */
    fun notOpened(): Long? = if (step == Step.OPENING) release() else null

    /** The flow has taken longer than the router waits. @return the request to fail. */
    fun expire(): Long? = release()

    private fun release(): Long? = id.also {
        id = null
        step = null
    }
}
