package com.thaumiccast.android.cast

import android.os.SystemClock
import android.util.Log
import com.thaumiccast.android.core.TAG
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * The live cast's room level, as the system's volume controls see it.
 *
 * @property ip the speaker the cast plays on; empty while no room plays it yet.
 * @property volume that speaker's own Sonos level (0 to [CastVolume.MAX]), or null while not
 *   known.
 * @property fixed its output is fixed (line level), so its level cannot be set.
 * @property muted that speaker is muted; false until core says otherwise, as the extension
 *   takes it.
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

/** Carries a change to core: what [CastVolume] sends through. */
internal interface LevelSender {
    /** Sets [ip]'s level to [volume]. @return false when it cannot be sent. */
    fun setVolume(ip: String, volume: Int): Boolean

    /** Mutes [ip] ([muted]) or unmutes it. @return false when it cannot be sent. */
    fun setMute(ip: String, muted: Boolean): Boolean
}

/**
 * The rules behind [CastVolume], apart from Android so they can be tested. [clock] gives
 * milliseconds on a monotonic clock. Not thread-safe: the caller locks.
 */
internal class LevelTracker(private val clock: () -> Long) {
    /** The level now. */
    var level = CastLevel()
        private set

    private var localSetAt: Long? = null
    private var muteSetAt: Long? = null

    /**
     * The cast now plays on [ip], whose output is [fixed] as far as the room list knows. Its
     * level is not known until core reports it, unless [ip] is the speaker already tracked: then
     * only [fixed] is taken. The room list is the only word on a fixed output during a cast, as
     * core's reports of a room's own level never say, and it knows it for a room that led a
     * Sonos group only once the room has left that group for the cast, so it is taken again
     * each time the list changes.
     */
    fun track(ip: String, fixed: Boolean) {
        if (ip == level.ip) {
            level = level.copy(fixed = fixed)
            return
        }
        level = CastLevel(ip, null, fixed)
        localSetAt = null
        muteSetAt = null
    }

    /**
     * Core reported [ip]'s level, and, with [fixed] not null, whether its output is fixed. Only
     * the tracked speaker's counts. A level that lands within [CastVolume.ECHO_MS] of a local
     * change answers an older set, so it is ignored, and a held key's slider does not jump back.
     *
     * @return false when the level was not taken: another speaker's, out of range, or an echo.
     */
    fun heard(ip: String, volume: Int, fixed: Boolean?): Boolean {
        if (ip.isEmpty() || ip != level.ip || volume !in 0..CastVolume.MAX) return false
        val echo = level.volume != null && localSetAt?.let { clock() - it < CastVolume.ECHO_MS } == true
        level = level.copy(volume = if (echo) level.volume else volume, fixed = fixed ?: level.fixed)
        return !echo
    }

    /**
     * Core reported whether [ip] is muted. Only the tracked speaker's counts, and, as for a
     * level, one within [CastVolume.ECHO_MS] of a local mute or unmute is ignored as its echo.
     *
     * @return false when it was not taken: another speaker's, or an echo.
     */
    fun heardMute(ip: String, muted: Boolean): Boolean {
        if (ip.isEmpty() || ip != level.ip) return false
        if (muteSetAt?.let { clock() - it < CastVolume.ECHO_MS } == true) return false
        level = level.copy(muted = muted)
        return true
    }

    /**
     * Mutes ([muted]) or unmutes the room through [to].
     *
     * @return false, with nothing sent, when it is not [CastLevel.mutable] or [to] could not
     *   send it.
     */
    fun setMute(muted: Boolean, to: LevelSender): Boolean {
        if (!level.mutable) return false
        if (!to.setMute(level.ip, muted)) return false
        muteSetAt = clock()
        level = level.copy(muted = muted)
        return true
    }

    /**
     * Sets the level to [volume], clamped, through [to]. A change while muted also unmutes, as
     * the extension's volume line does, whichever control made it: the app's line, a volume
     * key, the card's slider or the output switcher.
     *
     * @return false, with nothing sent, when the level is not [CastLevel.adjustable] or [to]
     *   could not send it.
     */
    fun set(volume: Int, to: LevelSender): Boolean {
        if (!level.adjustable) return false
        val next = volume.coerceIn(0, CastVolume.MAX)
        if (!to.setVolume(level.ip, next)) return false
        localSetAt = clock()
        level = level.copy(volume = next)
        // The level goes first, so the room does not come back at the old one.
        if (level.muted) setMute(false, to)
        return true
    }

    /** Moves the level one [CastVolume.STEP] up ([raise]) or down, as a volume key does. */
    fun step(raise: Boolean, to: LevelSender): Boolean {
        val now = level.volume ?: return false
        return set(now + if (raise) CastVolume.STEP else -CastVolume.STEP, to)
    }

    /** No cast plays any more. */
    fun clear() {
        level = CastLevel()
        localSetAt = null
        muteSetAt = null
    }
}

/**
 * The live cast's room level and mute: what the app's volume line, the volume keys, the volume
 * panel and the output switcher show and change.
 *
 * The capture service keeps it: [track] when a room plays the cast, [heard] and [heardMute] for
 * each level and mute core reports, [ended] when the cast stops, and [attach] for the sender
 * that carries a change to core. The screen, the media session and the route provider read
 * [flow] and call [set], [step] and [setMuted]. One level for the whole process, so the controls
 * never disagree. Thread-safe.
 */
object CastVolume {
    /** The top of a Sonos level, and of the session's and the routes' volume. */
    const val MAX = 100

    /** How far one press of a volume key moves the level. */
    const val STEP = 2

    /**
     * How long a level heard from core is ignored after a local change, as the echo of an older
     * set. The sender asks for the level once changes have stopped this long. A mute heard this
     * soon after a local mute or unmute is ignored the same way.
     */
    const val ECHO_MS = 1_500L

    private val lock = Any()
    private val tracker = LevelTracker(SystemClock::elapsedRealtime) // Under lock.
    private var sender: LevelSender? = null // Under lock.
    private val current = MutableStateFlow(CastLevel())

    /** The level now, and each change. */
    val flow: StateFlow<CastLevel> = current.asStateFlow()

    /**
     * Sets the level to [volume] (clamped to 0-[MAX]), and unmutes a muted room. [from] names
     * the control in the log.
     *
     * @return false, with nothing sent, when no room plays, its output is fixed, its level is
     *   not known yet, or there is no connection to send it on.
     */
    fun set(volume: Int, from: String): Boolean = change("volume: $volume from $from") { tracker.set(volume, it) }

    /**
     * Moves the level one [STEP] up ([raise]) or down, and unmutes a muted room. [from] names
     * the control in the log.
     * @return false as for [set].
     */
    fun step(raise: Boolean, from: String): Boolean =
        change("volume: ${if (raise) "up" else "down"} from $from") { tracker.step(raise, it) }

    /**
     * Mutes ([muted]) or unmutes the room. [from] names the control in the log.
     *
     * @return false, with nothing sent, when no room plays, its output is fixed, or there is no
     *   connection to send it on.
     */
    fun setMuted(muted: Boolean, from: String): Boolean =
        change("mute: ${if (muted) "on" else "off"} from $from") { tracker.setMute(muted, it) }

    /** Mutes the room if it plays unmuted, else unmutes it. @return false as for [setMuted]. */
    fun toggleMuted(from: String): Boolean =
        change("mute: toggle from $from") { tracker.setMute(!tracker.level.muted, it) }

    /** Carries changes to core through [next]; null for none. */
    internal fun attach(next: LevelSender?) = synchronized(lock) { sender = next }

    /**
     * The cast plays on [ip]; its output is [fixed] as far as the room list knows. Called again
     * for the same [ip] when the list changes, which keeps the level and takes [fixed].
     */
    internal fun track(ip: String, fixed: Boolean) = publish { tracker.track(ip, fixed) }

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
        current.value = tracker.level
    }

    private fun change(what: String, action: (LevelSender) -> Boolean): Boolean = synchronized(lock) {
        val to = sender
        val sent = to != null && action(to).also { current.value = tracker.level }
        Log.i(TAG, if (sent) what else "$what, refused")
        sent
    }

    private fun publish(action: () -> Unit) = synchronized(lock) {
        action()
        current.value = tracker.level
    }
}
