package com.thaumiccast.android.cast

import java.util.concurrent.CopyOnWriteArraySet

/**
 * What happens to a consent flow ([ConsentActivity]) started for a waiting request: the output
 * switcher's route provider holds a request open until the user has chosen. Each event names
 * the request it was started for ([ConsentActivity.intent]), so a flow started from the screen
 * or the tile never answers the switcher's. Called on the main thread. Thread-safe.
 */
object ConsentEvents {
    /** Hears the consent flows started for a request. */
    interface Listener {
        /** The consent screen for [request] opened. */
        fun opened(request: Long)

        /**
         * The flow for [request] ended: a cast [started], or the user cancelled or something
         * was missing.
         */
        fun answered(request: Long, started: Boolean)
    }

    private val listeners = CopyOnWriteArraySet<Listener>()

    /** Tells [listener] about each consent flow from now on, until [unlisten]. */
    fun listen(listener: Listener) {
        listeners.add(listener)
    }

    /** Stops telling [listener]. */
    fun unlisten(listener: Listener) {
        listeners.remove(listener)
    }

    /** The consent screen for [request] opened. */
    internal fun opened(request: Long) = listeners.forEach { it.opened(request) }

    /** The consent flow for [request] ended, with a cast [started] or not. */
    internal fun answered(request: Long, started: Boolean) = listeners.forEach { it.answered(request, started) }
}
