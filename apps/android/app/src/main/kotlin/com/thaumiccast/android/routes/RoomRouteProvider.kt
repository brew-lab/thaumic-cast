package com.thaumiccast.android.routes

import android.content.Intent
import android.media.MediaRoute2Info
import android.media.MediaRoute2ProviderService
import android.media.RoutingSessionInfo
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.annotation.RequiresApi
import com.thaumiccast.android.Words
import com.thaumiccast.android.cast.CaptureService
import com.thaumiccast.android.cast.CastLevels
import com.thaumiccast.android.cast.CastState
import com.thaumiccast.android.cast.CastVolume
import com.thaumiccast.android.core.TAG
import com.thaumiccast.android.rooms.ChosenRoom
import com.thaumiccast.android.rooms.Room
import com.thaumiccast.android.rooms.chosenOf
import com.thaumiccast.android.rooms.listOfNames
import com.thaumiccast.android.rooms.Rooms
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch

/**
 * Publishes the rooms ([Rooms]) to Android's media router, so they show in Thaumic's own output
 * switcher: the one behind the cast's media card and volume panel.
 *
 * While a cast is live, one routing session ([SessionId]) names its rooms as selected and every
 * other room as transferable. Each selected room's route carries its own level, and the
 * session's volume is the cast's ([CastVolume]: the only room's, or the master of several).
 * Tapping another room plays the cast there only, which is what a transfer means on Android:
 * the room joins the cast, and once it plays every other room stops. The request is held
 * ([MoveRequest]) until the room plays, and failed if it does not. Releasing the session stops
 * the cast.
 *
 * A cast starts from the app or the tile, never here: it needs the consent screen, which
 * Android opens only over one of the app's screens. With no cast the switcher cannot be reached
 * (it opens from the cast's card), so a request to start one is failed at once.
 *
 * From Android 14 a row also has a control that adds its room to the cast or, unless it is the
 * only one playing, removes it, as the app's screen does. Those requests are not held: the
 * switcher spins the row only until the rooms next change, and the cast's own changes, a room
 * that starts joining or could not join included, do that.
 *
 * Only Thaumic's own switcher lists the rooms: another app's lists only the routes that app asks
 * for.
 *
 * Android binds it while the app asks for rooms ([RoomScan]) or has a session. Every callback
 * runs on the main thread.
 */
@RequiresApi(30)
class RoomRouteProvider : MediaRoute2ProviderService() {
    private val main = Handler(Looper.getMainLooper())
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val moves = MoveRequest()
    private var connecting: Connecting? = null
    private var alive = false
    private val moveExpire = Runnable { moves.drop()?.let { fail(it.id, REASON_REJECTED, "the move did not play in time") } }

    override fun onCreate() {
        super.onCreate()
        alive = true
        scope.launch {
            combine(Rooms.list, CastState.flow, CastVolume.flow, ::Triple).collect { (rooms, cast, level) ->
                publish(rooms, cast, level)
            }
        }
        scope.launch {
            CastState.joinFailures.collect { rooms ->
                moves.failed(rooms.map { it.id })?.let { fail(it.id, REASON_REJECTED, "the room did not play") }
            }
        }
    }

    override fun onDestroy() {
        alive = false
        // Unbound: nothing here would answer a held move, so the router hears it failed.
        moves.drop()?.let { fail(it.id, REASON_REJECTED, "the provider was unbound") }
        scope.cancel()
        main.removeCallbacks(moveExpire)
        super.onDestroy()
    }

    /**
     * Publishes the rooms as routes, creates, updates or releases the live cast's session, and
     * answers a held request the cast has settled.
     */
    private fun publish(rooms: List<Room>, cast: CastState, levels: CastLevels) {
        notifyRoutes(roomRoutes(rooms, cast, levels, setOfNotNull(connecting?.room)).map(::info))
        val routes = castRoutes(rooms, cast, levels)
        val session = routes?.let(::info)
        val id = SessionId.flow.value
        val had = getSessionInfo(id) != null
        val moved = moves.cast(cast)?.also { main.removeCallbacks(moveExpire) }
        val answered = (moved as? MoveRequest.Outcome.Played)?.held?.id
        when {
            session == null -> if (had) {
                notifySessionReleased(id)
                Log.i(TAG, "routes: session $id ended")
            }
            moved is MoveRequest.Outcome.Played && moved.held.creates -> {
                // One session at a time: a request for a new one is answered with it, under a new
                // id, so Android's release of the one it replaces does not end the cast.
                if (had) notifySessionReleased(id)
                val renewed = SessionId.renew()
                notifySessionCreated(moved.held.id, info(checkNotNull(routes)))
                Log.i(TAG, "routes: request ${moved.held.id} answered: session $renewed in ${names(cast)}")
            }
            had -> notifySessionUpdated(session)
            else -> {
                // Each cast's session has its own id, so a late release of the last cast's
                // session cannot end this one.
                val fresh = SessionId.renew()
                notifySessionCreated(REQUEST_ID_NONE, info(checkNotNull(routes)))
                Log.i(TAG, "routes: session $fresh created in ${names(cast)}")
            }
        }
        if (moved is MoveRequest.Outcome.Played && !moved.held.creates) {
            Log.i(TAG, "routes: request ${moved.held.id} answered: moved to ${names(cast)}")
        }
        // An answered request's room is no longer connecting: it plays.
        if (answered != null && connecting?.request == answered) {
            connecting = null
            notifyRoutes(roomRoutes(rooms, cast, levels).map(::info))
        }
        when {
            moved is MoveRequest.Outcome.Failed -> fail(moved.held.id, REASON_REJECTED, "the cast has ended")
            moved is MoveRequest.Outcome.Played && moved.held.creates && session == null ->
                fail(moved.held.id, REASON_REJECTED, "the room is gone")
        }
    }

    /** Publishes the state now again, as when a change was refused and a slider must go back. */
    private fun republish() = publish(Rooms.list.value, CastState.flow.value, CastVolume.flow.value)

    private fun info(route: RoomRoute): MediaRoute2Info {
        val grouped = route.groupedWith.takeIf { it.isNotEmpty() }
            ?.let { Words(resources).roomGroupedWith(names = listOfNames(it, resources.configuration.locales[0])) }
        return MediaRoute2Info.Builder(route.id, route.name)
            .addFeature(FEATURE_ROOM)
            .setDescription(grouped)
            .setVolumeHandling(handling(route.volume))
            .setVolumeMax(CastVolume.MAX)
            .setVolume(route.volume ?: 0)
            .setConnectionState(
                when {
                    route.playing -> MediaRoute2Info.CONNECTION_STATE_CONNECTED
                    route.connecting -> MediaRoute2Info.CONNECTION_STATE_CONNECTING
                    else -> MediaRoute2Info.CONNECTION_STATE_DISCONNECTED
                },
            )
            .apply { if (Build.VERSION.SDK_INT >= 34) setType(MediaRoute2Info.TYPE_REMOTE_SPEAKER) }
            .build()
    }

    private fun info(routes: CastRoutes): RoutingSessionInfo =
        RoutingSessionInfo.Builder(SessionId.flow.value, packageName)
            .setName(listOfNames(routes.names, resources.configuration.locales[0]))
            .apply {
                routes.selected.forEach(::addSelectedRoute)
                routes.transferable.forEach(::addTransferableRoute)
                // On Android 13 a tap on a row that can be added adds it, where a tap is to move
                // the cast there; from 14 the row has a control of its own to add or remove it.
                if (Build.VERSION.SDK_INT >= 34) {
                    routes.transferable.forEach(::addSelectableRoute)
                    routes.deselectable.forEach(::addDeselectableRoute)
                }
            }
            .setVolumeHandling(handling(routes.volume))
            .setVolumeMax(CastVolume.MAX)
            .setVolume(routes.volume ?: 0)
            .build()

    override fun onCreateSession(requestId: Long, packageName: String, routeId: String, sessionHints: Bundle?) {
        Log.i(TAG, "routes: request $requestId: create a session in $routeId")
        val room = roomOf(routeId) ?: return fail(requestId, REASON_ROUTE_NOT_AVAILABLE, "no such room")
        // A live cast plays in that room only, and the session is answered with once it plays.
        if (CastState.flow.value.live) return moveFor(MoveRequest.Held(requestId, room.id, creates = true), room)
        // A cast starts from the app or the tile, where Android can show the consent screen.
        fail(requestId, REASON_REJECTED, "no live cast to move")
    }

    override fun onTransferToRoute(requestId: Long, sessionId: String, routeId: String) {
        Log.i(TAG, "routes: request $requestId: move $sessionId to $routeId")
        val room = roomOf(routeId) ?: return fail(requestId, REASON_ROUTE_NOT_AVAILABLE, "no such room")
        if (!CastState.flow.value.live) return fail(requestId, REASON_REJECTED, "no live cast")
        // The cast's change updates the session.
        moveFor(MoveRequest.Held(requestId, room.id, creates = false), room)
    }

    /**
     * Plays the live cast in [room] only for the switcher's request [move], held until the room
     * plays. A room that already plays settles it at once.
     */
    private fun moveFor(move: MoveRequest.Held, room: Room) {
        moves.hold(move)?.let { fail(it.id, REASON_REJECTED, "a newer move was asked for") }
        main.removeCallbacks(moveExpire)
        if (!ask(CaptureService.moveIntent(this, chosenOf(room), "switcher"))) {
            moves.drop()
            return fail(move.id, REASON_REJECTED, "the cast could not be moved")
        }
        main.postDelayed(moveExpire, MOVE_MS)
        connect(move.id, room)
    }

    override fun onReleaseSession(requestId: Long, sessionId: String) {
        val current = SessionId.flow.value
        if (sessionId != current) {
            // A session a newer one replaced: the cast goes on in the newer one.
            Log.i(TAG, "routes: request $requestId: release of replaced session $sessionId ignored")
            return
        }
        Log.i(TAG, "routes: request $requestId: release session $sessionId, which ends the cast")
        if (!CastState.flow.value.live) return notifySessionReleased(sessionId)
        // The cast's end releases the session.
        if (!ask(CaptureService.stopIntent(this, "switcher"))) notifySessionReleased(sessionId)
    }

    override fun onSelectRoute(requestId: Long, sessionId: String, routeId: String) {
        Log.i(TAG, "routes: request $requestId: add $routeId to $sessionId")
        val room = roomOf(routeId) ?: return fail(requestId, REASON_ROUTE_NOT_AVAILABLE, "no such room")
        if (!CastState.flow.value.live) return fail(requestId, REASON_REJECTED, "no live cast")
        if (!ask(CaptureService.addIntent(this, listOf(chosenOf(room)), "switcher"))) {
            fail(requestId, REASON_REJECTED, "the room could not be added")
        }
    }

    override fun onDeselectRoute(requestId: Long, sessionId: String, routeId: String) {
        Log.i(TAG, "routes: request $requestId: remove $routeId from $sessionId")
        val room = castRoomOf(routeId)
            ?: return fail(requestId, REASON_ROUTE_NOT_AVAILABLE, "the room does not play the cast")
        if (!ask(CaptureService.removeIntent(this, room, "switcher"))) {
            fail(requestId, REASON_REJECTED, "the room could not be removed")
        }
    }

    override fun onSetRouteVolume(requestId: Long, routeId: String, volume: Int) {
        // Only the cast's rooms have a slider; each sets that room's own level.
        val room = castRoomOf(routeId)
        if (room == null || !CastVolume.set(volume, "the switcher's room slider", ip = room.ip)) republish()
    }

    override fun onSetSessionVolume(requestId: Long, sessionId: String, volume: Int) {
        if (!CastVolume.set(volume, "the switcher's slider")) republish()
    }

    /**
     * Sends the capture service [intent], to change or stop the live cast.
     *
     * @return false if Android refused to reach the capture service.
     */
    private fun ask(intent: Intent): Boolean {
        return try {
            startService(intent)
            true
        } catch (e: IllegalStateException) { // Android refused a start from the background.
            Log.w(TAG, "routes: could not reach the cast: ${e.message}")
            false
        }
    }

    /** Shows [room] as connecting while the switcher's request [requestId] waits. */
    private fun connect(requestId: Long, room: Room) {
        connecting = Connecting(requestId, room.id)
        republish()
    }

    private fun fail(requestId: Long, reason: Int, why: String) {
        Log.i(TAG, "routes: request $requestId failed: $why")
        notifyRequestFailed(requestId, reason)
        // Android's switcher ignores a failed transfer and would show the room connecting until
        // reopened; the route's change back to disconnected is what makes it list the room anew.
        if (connecting?.request == requestId) {
            connecting = null
            if (alive) republish()
        }
    }

    /** The room a switcher request waits for, shown as connecting until it is answered. */
    private data class Connecting(val request: Long, val room: String)

    private companion object {
        /** How long a move may take to play before its request fails, under the router's 30 s. */
        const val MOVE_MS = 25_000L

        /** The playing rooms' names, for the log. */
        fun names(cast: CastState): String = cast.rooms.joinToString { it.name }

        fun roomOf(routeId: String): Room? {
            val id = roomIdOf(routeId) ?: return null
            return Rooms.list.value.firstOrNull { it.id == id }
        }

        /**
         * The room behind [routeId] that plays the live cast, by the cast's own rooms: Sonos leaves
         * a room out of the list for a moment while the household regroups. A room whose address
         * changed during the cast can be in it at both, the new one last.
         */
        fun castRoomOf(routeId: String): ChosenRoom? =
            CastState.flow.value.takeIf { it.live }?.rooms?.lastOrNull { routeIdOf(it.id) == routeId }

        fun handling(volume: Int?): Int =
            if (volume == null) MediaRoute2Info.PLAYBACK_VOLUME_FIXED else MediaRoute2Info.PLAYBACK_VOLUME_VARIABLE
    }
}
