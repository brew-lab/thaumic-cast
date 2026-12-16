package com.thaumiccast.android.routes

import android.content.Context
import android.media.MediaRoute2Info
import android.media.MediaRouter2
import android.media.RouteDiscoveryPreference
import androidx.annotation.RequiresApi

/**
 * Asks the app's own [MediaRouter2] for rooms ([FEATURE_ROOM]) until [close]. While one is open
 * Android keeps [RoomRouteProvider] bound and the app's output switcher lists the rooms. The
 * screen opens one while it shows, and the cast's media session while the cast runs.
 */
@RequiresApi(30)
class RoomScan(context: Context) : AutoCloseable {
    private val router = MediaRouter2.getInstance(context.applicationContext)

    // The routes come to the switcher, not to the app: there is nothing to do with them here.
    private val callback = object : MediaRouter2.RouteCallback() {
        override fun onRoutesUpdated(routes: List<MediaRoute2Info>) = Unit
    }

    init {
        router.registerRouteCallback(
            context.mainExecutor,
            callback,
            RouteDiscoveryPreference.Builder(listOf(FEATURE_ROOM), false).build(),
        )
    }

    override fun close() = router.unregisterRouteCallback(callback)
}
