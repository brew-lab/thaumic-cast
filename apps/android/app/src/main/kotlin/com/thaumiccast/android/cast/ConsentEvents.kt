package com.thaumiccast.android.cast

import java.util.concurrent.CopyOnWriteArraySet

/**
 * What happens to the consent flow ([ConsentActivity]), for whoever waits on it: the output
 * switcher's route provider holds a request open until the user has chosen. Called on the main
 * thread. Thread-safe.
 */
object ConsentEvents {
    /** Hears the consent flow. */
    interface Listener {
        /** The consent screen opened. */
        fun opened()

        /** The flow ended: a cast [started], or the user cancelled or something was missing. */
        fun answered(started: Boolean)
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

    /** The consent screen opened. */
    internal fun opened() = listeners.forEach { it.opened() }

    /** The consent flow ended, with a cast [started] or not. */
    internal fun answered(started: Boolean) = listeners.forEach { it.answered(started) }
}
