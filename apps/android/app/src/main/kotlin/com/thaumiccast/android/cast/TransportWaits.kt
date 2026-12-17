package com.thaumiccast.android.cast

/**
 * Each room's latest Sonos transport state waiting out [TRANSPORT_SETTLE_MS], as the extension
 * debounces it: a newer report for a room replaces the one waiting. Only a report heard while
 * the room was already playing the cast counts when its wait ends, so a `Stopped` from before a
 * room joined (an Undo just after a Remove, or a join) never takes it out. Not thread-safe: the
 * sender calls it under its lock.
 *
 * @param schedule runs its task once [TRANSPORT_SETTLE_MS] have passed, and returns what
 *   cancels it, or null when it was refused (the cast has stopped).
 */
internal class TransportWaits(private val schedule: (task: () -> Unit) -> (() -> Unit)?) {
    /** Report [heard], of [state], heard while the room [inCast] or not; [cancel] stops its timer. */
    private class Waiting(val heard: Long, val state: String, val inCast: Boolean, val cancel: () -> Unit)

    private val waiting = mutableMapOf<String, Waiting>()
    private var count = 0L

    /**
     * The room at [ip] reported [state] while it played the cast ([inCast]) or not. The report
     * waiting for it, if any, is dropped; once this one has held, [settle] gets its number, to
     * hand to [settled].
     */
    fun heard(ip: String, state: String, inCast: Boolean, settle: (heard: Long) -> Unit) {
        forget(ip)
        val heard = ++count
        schedule { settle(heard) }?.let { waiting[ip] = Waiting(heard, state, inCast, it) }
    }

    /**
     * The wait of report [heard] for the room at [ip] is over. @return the state it held, or
     * null when a newer report replaced it, the room's wait was forgotten, or the room did not
     * play the cast when it was heard.
     */
    fun settled(ip: String, heard: Long): String? {
        val report = waiting[ip]?.takeIf { it.heard == heard } ?: return null
        waiting.remove(ip)
        return report.state.takeIf { report.inCast }
    }

    /** Drops the report waiting for the room at [ip]: it has just joined the cast or left it. */
    fun forget(ip: String) {
        waiting.remove(ip)?.cancel?.invoke()
    }

    /** Drops every report waiting: the cast has stopped. */
    fun clear() {
        waiting.values.forEach { it.cancel() }
        waiting.clear()
    }
}
