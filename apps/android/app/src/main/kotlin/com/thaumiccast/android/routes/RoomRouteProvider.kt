package com.thaumiccast.android.routes

import android.icu.text.ListFormatter
import android.media.MediaRoute2Info
import android.media.MediaRoute2ProviderService
import android.media.RoutingSessionInfo
import android.os.Build
import android.os.Bundle
import android.util.Log
import androidx.annotation.RequiresApi
import com.thaumiccast.android.Words
import com.thaumiccast.android.cast.CaptureService
import com.thaumiccast.android.cast.CastLevel
import com.thaumiccast.android.cast.CastState
import com.thaumiccast.android.cast.CastVolume
import com.thaumiccast.android.core.TAG
import com.thaumiccast.android.rooms.Room
import com.thaumiccast.android.rooms.RoomChoice
import com.thaumiccast.android.rooms.Rooms
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch

/**
 * Publishes the rooms ([Rooms]) to Android's media router, so they show in Thaumic's own output
 * switcher: the one the app opens, and the one behind the cast's media card and volume panel.
 *
 * While a cast is live, one routing session ([SESSION_ID]) names its room as selected and every
 * other room as transferable. Choosing another room moves the cast there (the new room plays,
 * then the old one stops); releasing the session stops the cast; the session's volume is the
 * room's level ([CastVolume]).
 *
 * With no cast, choosing a room fails for now: starting a cast needs the user's consent, which
 * the screen and the tile ask for.
 *
 * Only Thaumic's own switcher lists the rooms: another app's lists only the routes that app asks
 * for. One room at a time for now: adding a room to the session is refused.
 *
 * Android binds it while the app asks for rooms ([RoomScan]) or has a session. Every callback
 * runs on the main thread.
 */
@RequiresApi(30)
class RoomRouteProvider : MediaRoute2ProviderService() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    override fun onCreate() {
        super.onCreate()
        scope.launch {
            combine(Rooms.list, CastState.flow, CastVolume.flow, ::Triple).collect { (rooms, cast, level) ->
                publish(rooms, cast, level)
            }
        }
    }

    override fun onDestroy() {
        scope.cancel()
        super.onDestroy()
    }

    /** Publishes the rooms as routes, and creates, updates or releases the live cast's session. */
    private fun publish(rooms: List<Room>, cast: CastState, level: CastLevel) {
        notifyRoutes(roomRoutes(rooms, cast, level).map(::info))
        val session = castRoutes(rooms, cast, level)?.let(::info)
        val had = getSessionInfo(SESSION_ID) != null
        when {
            session == null -> if (had) notifySessionReleased(SESSION_ID)
            had -> notifySessionUpdated(session)
            else -> notifySessionCreated(REQUEST_ID_NONE, session)
        }
    }

    /** Publishes the state now again, as when a change was refused and a slider must go back. */
    private fun republish() = publish(Rooms.list.value, CastState.flow.value, CastVolume.flow.value)

    private fun info(route: RoomRoute): MediaRoute2Info {
        val grouped = route.groupedWith.takeIf { it.isNotEmpty() }
            ?.let { Words(resources).roomGroupedWith(names = ListFormatter.getInstance().format(it)) }
        return MediaRoute2Info.Builder(route.id, route.name)
            .addFeature(FEATURE_ROOM)
            .setDescription(grouped)
            .setVolumeHandling(handling(route.volume))
            .setVolumeMax(CastVolume.MAX)
            .setVolume(route.volume ?: 0)
            .setConnectionState(
                if (route.playing) {
                    MediaRoute2Info.CONNECTION_STATE_CONNECTED
                } else {
                    MediaRoute2Info.CONNECTION_STATE_DISCONNECTED
                },
            )
            .apply { if (Build.VERSION.SDK_INT >= 34) setType(MediaRoute2Info.TYPE_REMOTE_SPEAKER) }
            .build()
    }

    private fun info(routes: CastRoutes): RoutingSessionInfo =
        RoutingSessionInfo.Builder(SESSION_ID, packageName)
            .setName(routes.name)
            .apply {
                routes.selected.forEach(::addSelectedRoute)
                routes.transferable.forEach(::addTransferableRoute)
            }
            .setVolumeHandling(handling(routes.volume))
            .setVolumeMax(CastVolume.MAX)
            .setVolume(routes.volume ?: 0)
            .build()

    override fun onCreateSession(requestId: Long, packageName: String, routeId: String, sessionHints: Bundle?) {
        val room = roomOf(routeId) ?: return fail(requestId, REASON_ROUTE_NOT_AVAILABLE, "no such room")
        if (CastState.flow.value.live) {
            if (!move(room)) return fail(requestId, REASON_REJECTED, "the cast could not be moved")
            // One session at a time: answer the request with it, playing in the chosen room.
            val session = castRoutes(Rooms.list.value, CastState.flow.value, CastVolume.flow.value, room)
                ?: return fail(requestId, REASON_REJECTED, "the cast has ended")
            if (getSessionInfo(SESSION_ID) != null) notifySessionReleased(SESSION_ID)
            notifySessionCreated(requestId, info(session))
            return
        }
        fail(requestId, REASON_REJECTED, "no live cast; starting one needs consent")
    }

    override fun onTransferToRoute(requestId: Long, sessionId: String, routeId: String) {
        val room = roomOf(routeId) ?: return fail(requestId, REASON_ROUTE_NOT_AVAILABLE, "no such room")
        if (!CastState.flow.value.live) return fail(requestId, REASON_REJECTED, "no live cast")
        // The cast's change updates the session.
        if (!move(room)) fail(requestId, REASON_REJECTED, "the cast could not be moved")
    }

    override fun onReleaseSession(requestId: Long, sessionId: String) {
        if (!CastState.flow.value.live) return notifySessionReleased(sessionId)
        // The cast's end releases the session.
        try {
            startService(CaptureService.stopIntent(this))
        } catch (e: IllegalStateException) { // Android refused a start from the background.
            Log.w(TAG, "routes: could not stop the cast: ${e.message}")
            notifySessionReleased(sessionId)
        }
    }

    override fun onSelectRoute(requestId: Long, sessionId: String, routeId: String) =
        fail(requestId, REASON_INVALID_COMMAND, "one room at a time")

    override fun onDeselectRoute(requestId: Long, sessionId: String, routeId: String) =
        fail(requestId, REASON_INVALID_COMMAND, "one room at a time")

    override fun onSetRouteVolume(requestId: Long, routeId: String, volume: Int) {
        // Only the cast's room has a slider.
        val room = roomOf(routeId) ?: return
        if (room.id != CastState.flow.value.room?.id || !CastVolume.set(volume)) republish()
    }

    override fun onSetSessionVolume(requestId: Long, sessionId: String, volume: Int) {
        if (!CastVolume.set(volume)) republish()
    }

    /**
     * Moves the live cast to [room], as the screen's picker does: it becomes the chosen room,
     * and the capture service plays the cast there.
     *
     * @return false if Android refused to reach the capture service.
     */
    private fun move(room: Room): Boolean {
        val chosen = RoomChoice.set(this, room)
        return try {
            startService(CaptureService.moveIntent(this, chosen))
            true
        } catch (e: IllegalStateException) { // Android refused a start from the background.
            Log.w(TAG, "routes: could not move the cast: ${e.message}")
            false
        }
    }

    private fun fail(requestId: Long, reason: Int, why: String) {
        Log.i(TAG, "routes: request failed: $why")
        notifyRequestFailed(requestId, reason)
    }

    private companion object {
        fun roomOf(routeId: String): Room? {
            val id = roomIdOf(routeId) ?: return null
            return Rooms.list.value.firstOrNull { it.id == id }
        }

        fun handling(volume: Int?): Int =
            if (volume == null) MediaRoute2Info.PLAYBACK_VOLUME_FIXED else MediaRoute2Info.PLAYBACK_VOLUME_VARIABLE
    }
}
