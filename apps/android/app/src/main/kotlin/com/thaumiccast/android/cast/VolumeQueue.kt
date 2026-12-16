package com.thaumiccast.android.cast

/**
 * One volume command for core: set [ip]'s level to [volume] (`SET_VOLUME`), or, with a null
 * [volume], ask for it (`GET_VOLUME`).
 *
 * @property ip the speaker's IP.
 * @property volume the level to set (0-100), or null to ask.
 */
internal data class VolumeCommand(val ip: String, val volume: Int?)

/**
 * Merges volume commands so a held volume key or a dragged slider never floods core.
 *
 * Core runs a connection's control commands one at a time from a queue of 32, shared with
 * `START_PLAYBACK`; past that it answers `ERROR` and drops the command. So one volume command
 * is in flight at a time, and while it is, a newer level for a speaker replaces the waiting one:
 * a held key sends its latest level, not every step. An ask never replaces a waiting set, which
 * answers with the level anyway. Not thread-safe: the caller locks.
 */
internal class VolumeQueue {
    private var busy = false
    private val waiting = LinkedHashMap<String, Int?>()

    /**
     * Takes [command]. @return the command to send now, or null when one is in flight (this one
     * then waits, merged with any other for its speaker).
     */
    fun offer(command: VolumeCommand): VolumeCommand? {
        if (command.volume != null || command.ip !in waiting) waiting[command.ip] = command.volume
        return if (busy) null else next()
    }

    /** Core answered the command in flight. @return the next command to send, if any. */
    fun answered(): VolumeCommand? = if (busy) next() else null

    /** Forgets every command, as when the connection has gone. */
    fun clear() {
        busy = false
        waiting.clear()
    }

    private fun next(): VolumeCommand? {
        val ip = waiting.keys.firstOrNull()
        busy = ip != null
        return ip?.let { VolumeCommand(it, waiting.remove(it)) }
    }
}
