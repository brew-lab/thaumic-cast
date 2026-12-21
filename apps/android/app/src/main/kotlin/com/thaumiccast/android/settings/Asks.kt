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
 * What the app has learnt from asking, kept across launches, beside the [Settings]: Android for
 * its permissions, and the user through the first-run tour and the tile's offer. Only a
 * request's answer says a permission is refused for good, so it is kept from that answer and
 * cleared once the permission is found granted; a process that restarts would otherwise forget
 * it, and send the user to a request Android refuses without asking.
 */
object Asks {
    private const val FILE = "asks"
    private const val DONE = "onboarding_done"
    private const val TILE_OFFER_DONE = "tile_offer_done"
    private const val TILE_ADDED = "tile_added"

    /** Whether Android last answered a request for [permission] with a refusal for good. */
    fun refusedForGood(context: Context, permission: Refusable): Boolean = prefs(context).getBoolean(permission.key, false)

    /** Keeps whether [permission] is refused for good, from a request's answer or a check that found it granted. */
    fun keepRefusedForGood(context: Context, permission: Refusable, forGood: Boolean) {
        val prefs = prefs(context)
        if (prefs.getBoolean(permission.key, false) != forGood) prefs.edit { putBoolean(permission.key, forGood) }
    }

    /** Whether the first-run tour is over, finished or skipped, or null until that is first decided. */
    fun done(context: Context): Boolean? = prefs(context).let { if (it.contains(DONE)) it.getBoolean(DONE, false) else null }

    /** Keeps whether the tour is over: decided on the first launch, then finished or skipped. */
    fun keepDone(context: Context, done: Boolean) {
        prefs(context).edit { putBoolean(DONE, done) }
    }

    /** Whether the offer of the Quick Settings tile has shown, been answered or been put away. */
    fun tileOfferDone(context: Context): Boolean = prefs(context).getBoolean(TILE_OFFER_DONE, false)

    /** Notes that the tile's offer is over: it is made once only. */
    fun keepTileOfferDone(context: Context) {
        prefs(context).edit { putBoolean(TILE_OFFER_DONE, true) }
    }

    /** Whether the Quick Settings tile is in the user's tiles, as it last told us. */
    fun tileAdded(context: Context): Boolean = prefs(context).getBoolean(TILE_ADDED, false)

    /** Keeps whether the tile is in the user's tiles. */
    fun keepTileAdded(context: Context, added: Boolean) {
        val prefs = prefs(context)
        if (prefs.getBoolean(TILE_ADDED, false) != added) prefs.edit { putBoolean(TILE_ADDED, added) }
    }

    private fun prefs(context: Context): SharedPreferences = context.getSharedPreferences(FILE, Context.MODE_PRIVATE)
}
