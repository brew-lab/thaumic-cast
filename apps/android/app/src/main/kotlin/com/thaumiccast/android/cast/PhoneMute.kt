package com.thaumiccast.android.cast

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioManager
import android.util.Log
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import com.thaumiccast.android.core.TAG
import kotlinx.coroutines.awaitCancellation

/** The phone's media sound, as [PhoneMute] uses it. */
internal interface MediaSound {
    /** Whether it is muted now, by anyone. */
    val muted: Boolean

    /** Whether we muted it and have not undone that. Outlives the process, as the mute does. */
    var owed: Boolean

    /** Asks the system to mute it, or to unmute it. The system may ignore this. */
    fun ask(mute: Boolean)
}

/**
 * Mutes the phone's own media sound while a cast plays, as the desktop app's "Mute this computer
 * while casting" does: only our own mute is undone, and a phone the user turns up during the cast
 * is not muted again behind their back. Android copies the sound of other apps before the volume,
 * so the rooms still hear it. Call it on the main thread.
 */
internal class PhoneMute(private val sound: MediaSound) {
    /** Mutes the phone, unless it already is: then that mute stays whoever's it is. */
    fun mute() {
        if (sound.muted) return
        // Kept first, so that a mute is known to be ours whatever happens next.
        sound.owed = true
        sound.ask(mute = true)
        // Refused, as by a device whose volume is fixed.
        if (!sound.muted) sound.owed = false
    }

    /**
     * The phone's sound may have changed. Once it is not muted, our mute is undone, so a mute that
     * comes later is the user's own, and stays when the cast ends.
     */
    fun changed() {
        if (sound.owed && !sound.muted) sound.owed = false
    }

    /** Undoes our own mute, if there is one. A refused unmute stays owed, for the next call. */
    fun putBack() {
        if (!sound.owed) return
        if (sound.muted) sound.ask(mute = false)
        if (!sound.muted) sound.owed = false
    }

    companion object {
        /** The mute of this phone. */
        fun of(context: Context) = PhoneMute(PhoneSound(context))

        /** Tells [mute] of every change of the phone's volume, until it is cancelled. */
        suspend fun follow(context: Context, mute: PhoneMute) {
            val watch = object : BroadcastReceiver() {
                override fun onReceive(context: Context, intent: Intent) = mute.changed()
            }
            // Android sends these, but its SDK does not name them.
            val changes = IntentFilter("android.media.VOLUME_CHANGED_ACTION").apply { addAction("android.media.STREAM_MUTE_CHANGED_ACTION") }
            ContextCompat.registerReceiver(context, watch, changes, ContextCompat.RECEIVER_NOT_EXPORTED)
            try {
                awaitCancellation()
            } finally {
                context.unregisterReceiver(watch)
            }
        }
    }
}

/** The phone's media volume, and a note on disk of our mute of it. */
private class PhoneSound(context: Context) : MediaSound {
    private val audio = context.getSystemService(AudioManager::class.java)
    private val prefs = context.getSharedPreferences("phone-mute", Context.MODE_PRIVATE)

    override val muted: Boolean get() = audio.isStreamMute(AudioManager.STREAM_MUSIC)

    override var owed: Boolean
        get() = prefs.getBoolean(OWED, false)
        set(value) = prefs.edit(commit = true) { putBoolean(OWED, value) }

    override fun ask(mute: Boolean) {
        val change = if (mute) AudioManager.ADJUST_MUTE else AudioManager.ADJUST_UNMUTE
        try {
            audio.adjustStreamVolume(AudioManager.STREAM_MUSIC, change, 0)
        } catch (e: SecurityException) { // Do Not Disturb may guard the volume.
            Log.w(TAG, "mute: Android refused ${if (mute) "a mute" else "an unmute"}", e)
        }
        Log.i(TAG, "mute: the phone is ${if (muted) "muted" else "not muted"}")
    }

    private companion object {
        const val OWED = "owed"
    }
}
