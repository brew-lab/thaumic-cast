package com.thaumiccast.android.cast

import android.os.SystemClock
import android.util.Log
import com.thaumiccast.android.core.TAG
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * One level of the live cast: a room's own, or the whole cast's.
 *
 * @property ip the speaker it is set through: the room's own IP, or for the whole cast of
 *   several rooms its first room's (core sets the cast's Sonos group from any of its rooms);
 *   empty while no room plays.
 * @property volume the level (0 to [CastVolume.MAX]), or null while not known. The whole cast's
 *   is the mean of its rooms' known levels, as the extension's master shows.
 * @property fixed its output is fixed (line level), so its level cannot be set; the whole
 *   cast's is fixed only when every room's is.
 * @property muted it is muted; false until core says otherwise, as the extension takes it. The
 *   whole cast is muted only when every room is.
 */
data class CastLevel(
    val ip: String = "",
    val volume: Int? = null,
    val fixed: Boolean = false,
    val muted: Boolean = false,
) {
    /**
     * The level can be changed: a room plays, its output is not fixed, and its level is known,
     * as a step from a guessed level could make the room jump.
     */
    val adjustable: Boolean get() = ip.isNotEmpty() && !fixed && volume != null

    /** It can be muted or unmuted: a room plays and its output is not fixed. */
    val mutable: Boolean get() = ip.isNotEmpty() && !fixed
}

/**
 * The live cast's levels.
 *
 * @property rooms each playing room's own level, in the cast's order.
 * @property cast the level of the whole cast: the only room's own, or, with several, the master
 *   (the extension's GroupVolume master): what the volume keys, the volume panel, the media card
 *   and the switcher's session slider move.
 */
data class CastLevels(val rooms: List<CastLevel> = emptyList(), val cast: CastLevel = CastLevel()) {
    /** The cast plays in more than one room, so [cast] is the master, not a room's own level. */
    val several: Boolean get() = rooms.size > 1

    /** The own level of the room at [ip], or null when it does not play the cast. */
    fun of(ip: String): CastLevel? = rooms.firstOrNull { it.ip == ip }
}

/** Carries a change to core: what [CastVolume] sends through. */
internal interface LevelSender {
    /**
     * Sets [ip]'s own level to [volume], or with [group] the level of the whole cast it plays
     * in. @return false when it cannot be sent.
     */
    fun setVolume(ip: String, volume: Int, group: Boolean = false): Boolean

    /** Mutes [ip] ([muted]) or unmutes it, or with [group] the whole cast. @return false when it cannot be sent. */
    fun setMute(ip: String, muted: Boolean, group: Boolean = false): Boolean
}

/**
 * The extension's master level (packages/ui GroupVolume `meanVolume`): the mean of the levels in
 * [rooms] that are known, rounded half up, leaving out fixed outputs, which a group change does
 * not move; null while none is known.
 */
internal fun meanVolume(rooms: List<CastLevel>): Int? {
    val known = rooms.filter { !it.fixed }.mapNotNull { it.volume }
    if (known.isEmpty()) return null
    return Math.round(known.sum().toDouble() / known.size).toInt()
}

/** The extension's `allMuted`: every room that can be muted is, and there is one. */
internal fun allMuted(rooms: List<CastLevel>): Boolean {
    val mutable = rooms.filter { !it.fixed }
    return mutable.isNotEmpty() && mutable.all { it.muted }
}

/**
 * The rules behind [CastVolume], apart from Android so they can be tested. [clock] gives
 * milliseconds on a monotonic clock. Not thread-safe: the caller locks.
 *
 * Each room and the master have their own echo window: a level or mute heard within
 * [CastVolume.ECHO_MS] of a local change to that room answers an older set, so it is ignored,
 * and a held key's slider does not jump back. After a change to the master, the master shows the
 * level set until changes to it stop for [CastVolume.ECHO_MS], and then the mean again, so it
 * does not wander through the rooms' in-between levels as their reports arrive.
 */
internal class LevelTracker(private val clock: () -> Long) {
    private val rooms = LinkedHashMap<String, CastLevel>()
    private val setAt = mutableMapOf<String, Long>()
    private val muteSetAt = mutableMapOf<String, Long>()
    private var masterHeld: Int? = null
    private var masterSetAt: Long? = null

    /** The levels now. */
    val levels: CastLevels
        get() {
            val list = rooms.values.toList()
            return CastLevels(list, castOf(list))
        }

    /** The whole cast's level now ([levels]' `cast`). */
    val level: CastLevel get() = levels.cast

    private fun castOf(list: List<CastLevel>): CastLevel {
        if (list.size <= 1) return list.firstOrNull() ?: CastLevel()
        val held = masterHeld.takeIf { recent(masterSetAt) }
        return CastLevel(
            ip = list.first().ip,
            volume = held ?: meanVolume(list),
            fixed = list.all { it.fixed },
            muted = allMuted(list),
        )
    }

    /**
     * The cast now plays on [ips], in order; [fixed] says whether each one's output is fixed as
     * far as the room list knows. A room already tracked keeps its level and mute and takes only
     * [fixed]; a new one's level is not known until core reports it. The room list is the only
     * word on a fixed output during a cast, as core's reports of a room's own level never say,
     * and it knows it for a room that led a Sonos group only once the room has left that group
     * for the cast, after it began playing, so it is taken again each time the list changes.
     */
    fun track(ips: List<String>, fixed: (String) -> Boolean) {
        val before = rooms.toMap()
        rooms.clear()
        for (ip in ips.distinct()) rooms[ip] = before[ip]?.copy(fixed = fixed(ip)) ?: CastLevel(ip, null, fixed(ip))
        setAt.keys.retainAll(rooms.keys)
        muteSetAt.keys.retainAll(rooms.keys)
        if (rooms.size <= 1) {
            masterHeld = null
            masterSetAt = null
        }
    }

    /**
     * Core reported [ip]'s own level, and, with [fixed] not null, whether its output is fixed.
     * Only a playing room's counts, and not within its echo window.
     *
     * @return false when the level was not taken: another speaker's, out of range, or an echo.
     */
    fun heard(ip: String, volume: Int, fixed: Boolean?): Boolean {
        val room = rooms[ip] ?: return false
        if (volume !in 0..CastVolume.MAX) return false
        val echo = room.volume != null && recent(setAt[ip])
        rooms[ip] = room.copy(volume = if (echo) room.volume else volume, fixed = fixed ?: room.fixed)
        return !echo
    }

    /**
     * Core reported whether [ip] is muted. Only a playing room's counts, and not within its
     * echo window for a mute.
     *
     * @return false when it was not taken: another speaker's, or an echo.
     */
    fun heardMute(ip: String, muted: Boolean): Boolean {
        val room = rooms[ip] ?: return false
        if (recent(muteSetAt[ip])) return false
        rooms[ip] = room.copy(muted = muted)
        return true
    }

    /**
     * Mutes ([muted]) or unmutes the room at [ip] through [to], or with a null [ip] the whole
     * cast: with several rooms, one group mute, which every room shows at once, as the
     * extension's master does.
     *
     * @return false, with nothing sent, when it is not [CastLevel.mutable] or [to] could not
     *   send it.
     */
    fun setMute(ip: String?, muted: Boolean, to: LevelSender): Boolean {
        val target = (if (ip == null) level else rooms[ip]) ?: return false
        if (!target.mutable) return false
        val group = ip == null && rooms.size > 1
        if (!to.setMute(target.ip, muted, group)) return false
        val now = clock()
        val changed = if (group) rooms.keys.filter { rooms[it]?.fixed == false } else listOf(target.ip)
        for (each in changed) {
            muteSetAt[each] = now
            rooms[each] = rooms.getValue(each).copy(muted = muted)
        }
        return true
    }

    /**
     * Sets the level of the room at [ip], or with a null [ip] of the whole cast, to [volume],
     * clamped, through [to]. With several rooms the whole cast is one group set, as the
     * extension's master does. A change while muted also unmutes, as the extension's volume
     * line does, whichever control made it: the app's line, a volume key, the card's slider or
     * the output switcher.
     *
     * @return false, with nothing sent, when the level is not [CastLevel.adjustable] or [to]
     *   could not send it.
     */
    fun set(volume: Int, to: LevelSender, ip: String? = null): Boolean {
        val target = (if (ip == null) level else rooms[ip]) ?: return false
        if (!target.adjustable) return false
        val next = volume.coerceIn(0, CastVolume.MAX)
        val group = ip == null && rooms.size > 1
        if (!to.setVolume(target.ip, next, group)) return false
        val now = clock()
        if (group) {
            masterHeld = next
            masterSetAt = now
        } else {
            setAt[target.ip] = now
            rooms[target.ip] = rooms.getValue(target.ip).copy(volume = next)
        }
        // The level goes first, so the room does not come back at the old one.
        if (target.muted) setMute(ip, false, to)
        return true
    }

    /** Moves the whole cast's level one [CastVolume.STEP] up ([raise]) or down, as a volume key does. */
    fun step(raise: Boolean, to: LevelSender): Boolean {
        val now = level.volume ?: return false
        return set(now + if (raise) CastVolume.STEP else -CastVolume.STEP, to)
    }

    /** No cast plays any more. */
    fun clear() {
        rooms.clear()
        setAt.clear()
        muteSetAt.clear()
        masterHeld = null
        masterSetAt = null
    }

    private fun recent(at: Long?): Boolean = at != null && clock() - at < CastVolume.ECHO_MS
}

/**
 * The live cast's levels and mutes: what the app's volume lines, the volume keys, the volume
 * panel and the output switcher show and change.
 *
 * The capture service keeps it: [track] when the rooms that play the cast change, [heard] and
 * [heardMute] for each level and mute core reports, [ended] when the cast stops, and [attach]
 * for the sender that carries a change to core. The screen, the media session and the route
 * provider read [flow] and call [set], [step] and [setMuted]: with no IP for the whole cast,
 * which is the only room's own level, or with several rooms the master, set as one Sonos group;
 * with an IP for that room's own. One set of levels for the whole process, so the controls never
 * disagree. Thread-safe.
 */
object CastVolume {
    /** The top of a Sonos level, and of the session's and the routes' volume. */
    const val MAX = 100

    /** How far one press of a volume key moves the level. */
    const val STEP = 2

    /**
     * How long a level heard from core is ignored after a local change, as the echo of an older
     * set. The sender asks for the level once changes have stopped this long. A mute heard this
     * soon after a local mute or unmute is ignored the same way, and the master shows the level
     * set this long after its last change.
     */
    const val ECHO_MS = 1_500L

    private val lock = Any()
    private val tracker = LevelTracker(SystemClock::elapsedRealtime) // Under lock.
    private var sender: LevelSender? = null // Under lock.
    private val current = MutableStateFlow(CastLevels())

    /** The levels now, and each change. */
    val flow: StateFlow<CastLevels> = current.asStateFlow()

    /**
     * Sets the level of the room at [ip], or with no [ip] of the whole cast, to [volume]
     * (clamped to 0-[MAX]), and unmutes it if muted. [from] names the control in the log.
     *
     * @return false, with nothing sent, when no such room plays, its output is fixed, its level
     *   is not known yet, or there is no connection to send it on.
     */
    fun set(volume: Int, from: String, ip: String? = null): Boolean =
        change("volume: $volume${on(ip)} from $from") { tracker.set(volume, it, ip) }

    /**
     * Moves the whole cast's level one [STEP] up ([raise]) or down, and unmutes it if muted.
     * [from] names the control in the log.
     * @return false as for [set].
     */
    fun step(raise: Boolean, from: String): Boolean =
        change("volume: ${if (raise) "up" else "down"} from $from") { tracker.step(raise, it) }

    /**
     * Mutes ([muted]) or unmutes the room at [ip], or with no [ip] the whole cast. [from] names
     * the control in the log.
     *
     * @return false, with nothing sent, when no such room plays, its output is fixed, or there
     *   is no connection to send it on.
     */
    fun setMuted(muted: Boolean, from: String, ip: String? = null): Boolean =
        change("mute: ${if (muted) "on" else "off"}${on(ip)} from $from") { tracker.setMute(ip, muted, it) }

    /** Mutes the whole cast if it plays unmuted, else unmutes it. @return false as for [setMuted]. */
    fun toggleMuted(from: String): Boolean =
        change("mute: toggle from $from") { tracker.setMute(null, !tracker.level.muted, it) }

    /** Carries changes to core through [next]; null for none. */
    internal fun attach(next: LevelSender?) = synchronized(lock) { sender = next }

    /**
     * The cast plays on [ips]; [fixed] says whether each one's output is fixed as far as the room
     * list knows. Called again with the same rooms when the list changes, which keeps their
     * levels and takes [fixed].
     */
    internal fun track(ips: List<String>, fixed: (String) -> Boolean) = publish { tracker.track(ips, fixed) }

    /** Core reported [ip]'s level ([fixed] null when it did not say). */
    internal fun heard(ip: String, volume: Int, fixed: Boolean?) = publish {
        val taken = tracker.heard(ip, volume, fixed)
        Log.i(TAG, "volume: $ip reports $volume${if (taken) "" else ", not taken"}")
    }

    /** Core reported whether [ip] is muted. */
    internal fun heardMute(ip: String, muted: Boolean) = publish {
        val taken = tracker.heardMute(ip, muted)
        Log.i(TAG, "mute: $ip reports ${if (muted) "on" else "off"}${if (taken) "" else ", not taken"}")
    }

    /** The cast ended. */
    internal fun ended() = synchronized(lock) {
        sender = null
        tracker.clear()
        current.value = tracker.levels
    }

    private fun on(ip: String?): String = ip?.let { " on $it" } ?: " on the cast"

    private fun change(what: String, action: (LevelSender) -> Boolean): Boolean = synchronized(lock) {
        val to = sender
        val sent = to != null && action(to).also { current.value = tracker.levels }
        Log.i(TAG, if (sent) what else "$what, refused")
        sent
    }

    private fun publish(action: () -> Unit) = synchronized(lock) {
        action()
        current.value = tracker.levels
    }
}
