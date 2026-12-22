package com.thaumiccast.android.cast

/**
 * Each room's latest Sonos transport state waiting out [TRANSPORT_SETTLE_MS], as the extension
 * debounces it: a newer report for a room replaces the one waiting. Only a report heard while
 * the room was already playing the cast counts when its wait ends, so a `Stopped` from before a
 * room joined (an Undo just after a Remove, or a join) never takes it out. Not thread-safe: the
 * sender calls it under its lock.
 *
 * A `Stopped` from a room that has just joined waits out [START_GRACE_MS] from the join.
 *
 * @param now the time in ms, from a clock that only goes forward.
 * @param schedule runs its task once `delayMs` have passed, and returns what cancels it, or
 *   null when it was refused (the cast has stopped).
 */
internal class TransportWaits(
    private val now: () -> Long,
    private val schedule: (delayMs: Long, task: () -> Unit) -> (() -> Unit)?,
) {
    /** Report [heard], of [state], heard while the room [inCast] or not; [cancel] stops its timer. */
    private class Waiting(val heard: Long, val state: String, val inCast: Boolean, val cancel: () -> Unit)

    private val waiting = mutableMapOf<String, Waiting>()
    private val joinedAt = mutableMapOf<String, Long>()
    private var count = 0L

    /**
     * The room at [ip] reported [state] while it played the cast ([inCast]) or not. The report
     * waiting for it, if any, is dropped; once this one has held, [settle] gets its number, to
     * hand to [settled].
     *
     * @return how long the report has to hold, in ms.
     */
    fun heard(ip: String, state: String, inCast: Boolean, settle: (heard: Long) -> Unit): Long {
        forget(ip)
        val heard = ++count
        val delayMs = delayOf(ip, state)
        schedule(delayMs) { settle(heard) }?.let { waiting[ip] = Waiting(heard, state, inCast, it) }
        return delayMs
    }

    /** How long [state] has to hold in the room at [ip] before it counts, in ms. */
    private fun delayOf(ip: String, state: String): Long {
        val joined = joinedAt[ip]
        if (state != TRANSPORT_STOPPED || joined == null) return TRANSPORT_SETTLE_MS
        return maxOf(TRANSPORT_SETTLE_MS, joined + START_GRACE_MS - now())
    }

    /**
     * The room at [ip] plays the cast from now on: the report waiting for it is from before, and
     * says nothing about the cast.
     */
    fun joined(ip: String) {
        forget(ip)
        joinedAt[ip] = now()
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

    /** Drops the report waiting for the room at [ip]. */
    fun forget(ip: String) {
        waiting.remove(ip)?.cancel?.invoke()
    }

    /** Drops every report waiting: the cast has stopped. */
    fun clear() {
        waiting.values.forEach { it.cancel() }
        waiting.clear()
    }
}
