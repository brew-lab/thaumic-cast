package com.thaumiccast.android.settings

import android.content.Context
import android.content.SharedPreferences
import androidx.core.content.edit
import com.thaumiccast.android.motion.MotionTrace
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/**
 * The app's settings. The defaults are the other apps' (`START_CEILING_DEFAULT` in the
 * extension, `DEFAULT_PCM_CONNECT_BURST_MS` in core).
 *
 * @property startLimitOn whether a room starts a cast no louder than [startLimit].
 * @property startLimit that level, kept while [startLimitOn] is off.
 * @property lowDelay whether a cast starts with low delay, which goes without [headStartMs].
 * @property mutePhone whether the phone's own media sound is muted while a cast plays.
 * @property headStartMs the audio each speaker is handed in advance, in ms; 0 is off.
 */
data class AppSettings(
    val startLimitOn: Boolean = true,
    val startLimit: Int = 30,
    val lowDelay: Boolean = false,
    val mutePhone: Boolean = true,
    val headStartMs: Int = 500,
) {
    /** The level a room starts no louder than, or null for no limit. */
    val limit: Int? get() = startLimit.takeIf { startLimitOn }
}

/**
 * Whether what [of] reads of the settings waits for the next cast: it is no longer as it was in
 * [startedWith], the settings the live cast started with (DESIGN.md §11 call 103). False with no
 * cast. Only for a setting read as a cast starts: the phone's mute and the start limit are
 * followed while it plays.
 */
fun waitsForNextCast(startedWith: AppSettings?, now: AppSettings, of: (AppSettings) -> Any): Boolean =
    startedWith != null && of(startedWith) != of(now)

/** Keeps the [AppSettings] across launches. Thread-safe. */
object Settings {
    private const val FILE = "settings"
    private const val START_LIMIT_ON = "start_limit_on"
    private const val START_LIMIT = "start_limit"
    private const val LOW_DELAY = "low_delay"
    private const val MUTE_PHONE = "mute_phone"
    private const val HEAD_START_MS = "head_start_ms"

    private var current: MutableStateFlow<AppSettings>? = null

    /** The settings now, and each change. */
    fun flow(context: Context): StateFlow<AppSettings> = state(context)

    /** Makes [change] to the settings, keeps the result and returns it. */
    @Synchronized
    fun update(context: Context, change: (AppSettings) -> AppSettings): AppSettings {
        val next = change(state(context).value)
        state(context).value = next
        prefs(context).edit {
            putBoolean(START_LIMIT_ON, next.startLimitOn)
            putInt(START_LIMIT, next.startLimit)
            putBoolean(LOW_DELAY, next.lowDelay)
            putBoolean(MUTE_PHONE, next.mutePhone)
            putInt(HEAD_START_MS, next.headStartMs)
        }
        return next
    }

    @Synchronized
    private fun state(context: Context): MutableStateFlow<AppSettings> =
        current ?: MotionTrace.section("Settings.load") { MutableStateFlow(read(prefs(context))) }.also { current = it }

    private fun read(prefs: SharedPreferences): AppSettings {
        val default = AppSettings()
        return AppSettings(
            startLimitOn = prefs.getBoolean(START_LIMIT_ON, default.startLimitOn),
            startLimit = prefs.getInt(START_LIMIT, default.startLimit),
            lowDelay = prefs.getBoolean(LOW_DELAY, default.lowDelay),
            mutePhone = prefs.getBoolean(MUTE_PHONE, default.mutePhone),
            headStartMs = prefs.getInt(HEAD_START_MS, default.headStartMs),
        )
    }

    private fun prefs(context: Context): SharedPreferences = context.getSharedPreferences(FILE, Context.MODE_PRIVATE)
}
