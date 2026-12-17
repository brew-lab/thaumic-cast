package com.thaumiccast.android.cast

/** What a [VolumeCommand] sets or asks for. */
internal enum class Setting {
    /** The level: `SET_VOLUME` and `GET_VOLUME`. */
    LEVEL,

    /** Mute: `SET_MUTE` and `GET_MUTE`. */
    MUTE,
}

/**
 * One volume command for core: set [ip]'s [setting] to [value], or, with a null [value], ask
 * for it.
 *
 * @property ip the speaker's IP.
 * @property value the level (0-100) for [Setting.LEVEL], 1 (muted) or 0 for [Setting.MUTE], or
 *   null to ask.
 * @property setting what it sets or asks for.
 * @property group it sets the level or mute of the whole cast that [ip] plays in (`group:
 *   true`: core finds the cast's leading room and sets its Sonos group), not [ip]'s own. Only
 *   a set is sent so; core has no group ask, and its answer to a group set (`VOLUME_STATE` or
 *   `MUTE_STATE` naming the IP the set was sent to, with the value sent to the whole group) is
 *   not any room's own level or mute.
 */
internal data class VolumeCommand(
    val ip: String,
    val value: Int?,
    val setting: Setting = Setting.LEVEL,
    val group: Boolean = false,
) {
    companion object {
        /** Mutes [ip] ([muted]) or unmutes it, or with null asks whether it is muted. */
        fun mute(ip: String, muted: Boolean?, group: Boolean = false) =
            VolumeCommand(ip, muted?.let { if (it) 1 else 0 }, Setting.MUTE, group)
    }
}

/**
 * Merges volume commands so a held volume key or a dragged slider never floods core.
 *
 * Core runs a connection's control commands one at a time from a queue of 32, shared with
 * `START_PLAYBACK`; past that it answers `ERROR` and drops the command. So one volume command
 * is in flight at a time, and while it is, a newer value for a speaker's setting replaces the
 * waiting one: a held key sends its latest level, not every step. An ask never replaces a
 * waiting set, which answers with the value anyway. A group set and a room's own set on the same
 * IP are different commands, so they never merge. Not thread-safe: the caller locks.
 */
internal class VolumeQueue {
    /** What a waiting command is merged by: its speaker, its setting, and whether it is a group set. */
    private data class Key(val ip: String, val setting: Setting, val group: Boolean)

    private val waiting = LinkedHashMap<Key, Int?>()

    /** The command core has not answered yet, or null when none is in flight. */
    var inFlight: VolumeCommand? = null
        private set

    /**
     * Takes [command]. @return the command to send now, or null when one is in flight (this one
     * then waits, merged with any other for its speaker, setting and kind).
     */
    fun offer(command: VolumeCommand): VolumeCommand? {
        val key = Key(command.ip, command.setting, command.group)
        if (command.value != null || key !in waiting) waiting[key] = command.value
        return if (inFlight != null) null else next()
    }

    /** Core answered the command in flight. @return the next command to send, if any. */
    fun answered(): VolumeCommand? = if (inFlight != null) next() else null

    /**
     * Forgets the waiting commands for the speakers at [ips], which have left the cast: their
     * own sets and asks go, and a group set moves to [groupTo], a room still in the cast, unless
     * one waits there already (it is newer) or there is none (null). The command in flight has
     * gone already.
     */
    fun forget(ips: Set<String>, groupTo: String?) {
        val gone = waiting.keys.filter { it.ip in ips }
        for (key in gone) {
            val value = waiting.remove(key)
            if (!key.group || groupTo == null || groupTo in ips) continue
            val moved = key.copy(ip = groupTo)
            if (moved !in waiting) waiting[moved] = value
        }
    }

    /** Forgets every command, as when the connection has gone. */
    fun clear() {
        inFlight = null
        waiting.clear()
    }

    private fun next(): VolumeCommand? {
        val key = waiting.keys.firstOrNull()
        inFlight = key?.let { VolumeCommand(it.ip, waiting.remove(it), it.setting, it.group) }
        return inFlight
    }
}
