package com.thaumiccast.android.cast

import android.os.SystemClock
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * The live cast's room level, as the system's volume controls see it.
 *
 * @property ip the speaker the cast plays on; empty while no room plays it yet.
 * @property volume that speaker's Sonos level (0 to [CastVolume.MAX]), or null while not known.
 * @property fixed its output is fixed (line level), so its level cannot be set.
 */
data class CastLevel(val ip: String = "", val volume: Int? = null, val fixed: Boolean = false) {
    /**
     * The level can be changed: a room plays, its output is not fixed, and its level is known,
     * as a step from a guessed level could make the room jump.
     */
    val adjustable: Boolean get() = ip.isNotEmpty() && !fixed && volume != null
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

    /**
     * The cast now plays on [ip], whose output is [fixed] as far as the room list knows. Its
     * level is not known until core reports it, unless [ip] is the speaker already tracked.
     */
    fun track(ip: String, fixed: Boolean) {
        if (ip == level.ip) return
        level = CastLevel(ip, null, fixed)
        localSetAt = null
    }

    /**
     * Core reported [ip]'s level, and, with [fixed] not null, whether its output is fixed. Only
     * the tracked speaker's counts. A level that lands within [CastVolume.ECHO_MS] of a local
     * change answers an older set, so it is ignored, and a held key's slider does not jump back.
     */
    fun heard(ip: String, volume: Int, fixed: Boolean?) {
        if (ip.isEmpty() || ip != level.ip || volume !in 0..CastVolume.MAX) return
        val echo = level.volume != null && localSetAt?.let { clock() - it < CastVolume.ECHO_MS } == true
        level = level.copy(volume = if (echo) level.volume else volume, fixed = fixed ?: level.fixed)
    }

    /**
     * Sets the level to [volume], clamped, through [send] (the speaker's IP and the level).
     *
     * @return false, with nothing sent, when the level is not [CastLevel.adjustable] or [send]
     *   could not send it.
     */
    fun set(volume: Int, send: (String, Int) -> Boolean): Boolean {
        if (!level.adjustable) return false
        val next = volume.coerceIn(0, CastVolume.MAX)
        if (!send(level.ip, next)) return false
        localSetAt = clock()
        level = level.copy(volume = next)
        return true
    }

    /** Moves the level one [CastVolume.STEP] up ([raise]) or down, as a volume key does. */
    fun step(raise: Boolean, send: (String, Int) -> Boolean): Boolean {
        val now = level.volume ?: return false
        return set(now + if (raise) CastVolume.STEP else -CastVolume.STEP, send)
    }

    /** No cast plays any more. */
    fun clear() {
        level = CastLevel()
        localSetAt = null
    }
}

/**
 * The live cast's room level: what the volume keys, the volume panel and the output switcher
 * show and change.
 *
 * The capture service keeps it: [track] when a room plays the cast, [heard] for each level core
 * reports, [ended] when the cast stops, and [attach] for the sender that carries a change to
 * core. The media session and the route provider read [flow] and call [set] and [step]. One
 * level for the whole process, so the controls never disagree. Thread-safe.
 */
object CastVolume {
    /** The top of a Sonos level, and of the session's and the routes' volume. */
    const val MAX = 100

    /** How far one press of a volume key moves the level. */
    const val STEP = 2

    /**
     * How long a level heard from core is ignored after a local change, as the echo of an older
     * set. The sender asks for the level once changes have stopped this long.
     */
    const val ECHO_MS = 1_500L

    private val lock = Any()
    private val tracker = LevelTracker(SystemClock::elapsedRealtime) // Under lock.
    private var send: ((String, Int) -> Boolean)? = null // Under lock.
    private val current = MutableStateFlow(CastLevel())

    /** The level now, and each change. */
    val flow: StateFlow<CastLevel> = current.asStateFlow()

    /**
     * Sets the level to [volume] (clamped to 0-[MAX]).
     *
     * @return false, with nothing sent, when no room plays, its output is fixed, its level is
     *   not known yet, or there is no connection to send it on.
     */
    fun set(volume: Int): Boolean = change { tracker.set(volume, it) }

    /** Moves the level one [STEP] up ([raise]) or down. @return false as for [set]. */
    fun step(raise: Boolean): Boolean = change { tracker.step(raise, it) }

    /** Carries changes to core through [sender] (the speaker's IP and the level); null for none. */
    internal fun attach(sender: ((String, Int) -> Boolean)?) = synchronized(lock) { send = sender }

    /** The cast plays on [ip]; its output is [fixed] as far as the room list knows. */
    internal fun track(ip: String, fixed: Boolean) = publish { tracker.track(ip, fixed) }

    /** Core reported [ip]'s level ([fixed] null when it did not say). */
    internal fun heard(ip: String, volume: Int, fixed: Boolean?) = publish { tracker.heard(ip, volume, fixed) }

    /** The cast ended. */
    internal fun ended() = synchronized(lock) {
        send = null
        tracker.clear()
        current.value = tracker.level
    }

    private fun change(action: ((String, Int) -> Boolean) -> Boolean): Boolean = synchronized(lock) {
        val sender = send ?: return false
        action(sender).also { current.value = tracker.level }
    }

    private fun publish(action: () -> Unit) = synchronized(lock) {
        action()
        current.value = tracker.level
    }
}
