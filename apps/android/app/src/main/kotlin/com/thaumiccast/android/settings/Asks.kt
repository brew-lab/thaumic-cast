package com.thaumiccast.android.settings

import android.content.Context
import android.content.SharedPreferences
import androidx.core.content.edit

/** A permission whose refusal for good is kept, as Android does not say so until it is asked. */
enum class Refusable(internal val key: String) {
    /** Local network (Android 17 and up): without it no room can be found or played to. */
    LOCAL_NETWORK("local_network_for_good"),

    /** The microphone, under which Android files hearing other apps: without it a cast has no sound. */
    MICROPHONE("microphone_for_good"),
}

/**
 * What the app has learnt from asking Android for its permissions, kept across launches, beside
 * the [Settings]. Only a request's answer says a permission is refused for good, so it is kept
 * from that answer and cleared once the permission is found granted; a process that restarts
 * would otherwise forget it, and send the user to a request Android refuses without asking.
 */
object Asks {
    private const val FILE = "asks"
    private const val NOTIFICATIONS_ASKED = "notifications_asked"

    /** Whether Android last answered a request for [permission] with a refusal for good. */
    fun refusedForGood(context: Context, permission: Refusable): Boolean = prefs(context).getBoolean(permission.key, false)

    /** Keeps whether [permission] is refused for good, from a request's answer or a check that found it granted. */
    fun keepRefusedForGood(context: Context, permission: Refusable, forGood: Boolean) {
        val prefs = prefs(context)
        if (prefs.getBoolean(permission.key, false) != forGood) prefs.edit { putBoolean(permission.key, forGood) }
    }

    /** Whether notifications have been asked for: they are optional, so they are asked once only. */
    fun notificationsAsked(context: Context): Boolean = prefs(context).getBoolean(NOTIFICATIONS_ASKED, false)

    /** Notes that notifications have been asked for. */
    fun keepNotificationsAsked(context: Context) {
        prefs(context).edit { putBoolean(NOTIFICATIONS_ASKED, true) }
    }

    private fun prefs(context: Context): SharedPreferences = context.getSharedPreferences(FILE, Context.MODE_PRIVATE)
}
