package com.thaumiccast.android.routes

import android.content.Intent
import android.icu.text.ListFormatter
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
import com.thaumiccast.android.cast.CastLevel
import com.thaumiccast.android.cast.CastState
import com.thaumiccast.android.cast.CastVolume
import com.thaumiccast.android.cast.ConsentActivity
import com.thaumiccast.android.cast.ConsentEvents
import com.thaumiccast.android.core.TAG
import com.thaumiccast.android.rooms.ChosenRoom
import com.thaumiccast.android.rooms.Room
import com.thaumiccast.android.rooms.RoomChoice
import com.thaumiccast.android.rooms.Rooms
import com.thaumiccast.android.ui.Screens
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
 * While a cast is live, one routing session ([SessionId]) names its room as selected and every
 * other room as transferable. Choosing another room moves the cast there (the new room plays,
 * then the old one stops); the request is held ([MoveRequest]) until the room plays, and failed
 * if it does not. Releasing the session stops the cast; the session's volume is the room's
 * level ([CastVolume]).
 *
 * With no cast, choosing a room starts one, which needs the user's consent. Android lets the
 * provider open the consent screen only while one of the app's screens shows ([Screens]); then
 * the request is held ([HeldRequest]) until the user has chosen, and answered with the cast's
 * session or failed, so a cancel leaves the switcher as it was. With no screen showing, it fails
 * at once. A held request fails before the router's own 30 s wait runs out, and when Android
 * unbinds the provider.
 *
 * Only Thaumic's own switcher lists the rooms: another app's lists only the routes that app asks
 * for. One room at a time for now: adding a room to the session is refused.
 *
 * Android binds it while the app asks for rooms ([RoomScan]) or has a session. Every callback
 * runs on the main thread.
 */
@RequiresApi(30)
class RoomRouteProvider : MediaRoute2ProviderService() {
    private val main = Handler(Looper.getMainLooper())
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val held = HeldRequest()
    private val notOpened = Runnable {
        held.notOpened()?.let { fail(it, REASON_REJECTED, "the consent screen did not open") }
    }
    private val expire = Runnable { held.expire()?.let { fail(it, REASON_REJECTED, "the cast did not start in time") } }

    private val moves = MoveRequest()
    private var connecting: Connecting? = null
    private var alive = false
    private val moveExpire = Runnable { moves.drop()?.let { fail(it.id, REASON_REJECTED, "the move did not play in time") } }

    private val consent = object : ConsentEvents.Listener {
        override fun opened(request: Long) = held.opened(request)

        override fun answered(request: Long, started: Boolean) {
            held.answered(request, started)?.let { fail(it, REASON_REJECTED, "consent not given") }
        }
    }

    override fun onCreate() {
        super.onCreate()
        alive = true
        ConsentEvents.listen(consent)
        scope.launch {
            combine(Rooms.list, CastState.flow, CastVolume.flow, ::Triple).collect { (rooms, cast, level) ->
                publish(rooms, cast, level)
            }
        }
        scope.launch {
            CastState.moveFailures.collect { room ->
                moves.failed(room.id)?.let { fail(it.id, REASON_REJECTED, "the room did not play") }
            }
        }
    }

    override fun onDestroy() {
        alive = false
        // Unbound: nothing here would answer a held request, so the router hears it failed.
        held.expire()?.let { fail(it, REASON_REJECTED, "the provider was unbound") }
        moves.drop()?.let { fail(it.id, REASON_REJECTED, "the provider was unbound") }
        scope.cancel()
        ConsentEvents.unlisten(consent)
        main.removeCallbacks(notOpened)
        main.removeCallbacks(expire)
        main.removeCallbacks(moveExpire)
        super.onDestroy()
    }

    /**
     * Publishes the rooms as routes, creates, updates or releases the live cast's session, and
     * answers a held request the cast has settled.
     */
    private fun publish(rooms: List<Room>, cast: CastState, level: CastLevel) {
        notifyRoutes(roomRoutes(rooms, cast, level, connecting?.room).map(::info))
        val routes = castRoutes(rooms, cast, level)
        val session = routes?.let(::info)
        val id = SessionId.flow.value
        val had = getSessionInfo(id) != null
        val moved = moves.cast(cast)?.also { main.removeCallbacks(moveExpire) }
        var answered: Long? = (moved as? MoveRequest.Outcome.Played)?.held?.id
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
                Log.i(TAG, "routes: request ${moved.held.id} answered: session $renewed in ${cast.room?.name}")
            }
            had -> notifySessionUpdated(session)
            else -> {
                // A switcher request waiting on this cast is answered with its session.
                val request = held.castLive()?.also { main.removeCallbacks(expire) } ?: REQUEST_ID_NONE
                if (request != REQUEST_ID_NONE) answered = request
                // Each cast's session has its own id too, so a late release of the last cast's
                // session cannot end this one.
                val fresh = SessionId.renew()
                notifySessionCreated(request, info(checkNotNull(routes)))
                val answering = if (request != REQUEST_ID_NONE) ", answering request $request" else ""
                Log.i(TAG, "routes: session $fresh created in ${cast.room?.name}$answering")
            }
        }
        if (moved is MoveRequest.Outcome.Played && !moved.held.creates) {
            Log.i(TAG, "routes: request ${moved.held.id} answered: moved to ${cast.room?.name}")
        }
        // An answered request's room is no longer connecting: it plays.
        if (answered != null && connecting?.request == answered) {
            connecting = null
            notifyRoutes(roomRoutes(rooms, cast, level).map(::info))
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
            ?.let { Words(resources).roomGroupedWith(names = ListFormatter.getInstance().format(it)) }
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
        Log.i(TAG, "routes: request $requestId: create a session in $routeId")
        val room = roomOf(routeId) ?: return fail(requestId, REASON_ROUTE_NOT_AVAILABLE, "no such room")
        // A live cast moves, and the session is answered with once the room plays.
        if (CastState.flow.value.live) return moveFor(MoveRequest.Held(requestId, room.id, creates = true), room)
        // Android opens the consent screen only while one of ours shows.
        if (!Screens.visible) return fail(requestId, REASON_REJECTED, "no screen to ask for consent from")
        held.hold(requestId)?.let { fail(it, REASON_REJECTED, "a newer cast is being started") }
        connect(requestId, room)
        main.removeCallbacks(notOpened)
        main.removeCallbacks(expire)
        main.postDelayed(notOpened, OPEN_MS)
        main.postDelayed(expire, HOLD_MS)
        val chosen = ChosenRoom(room.id, room.name, room.ip)
        startActivity(ConsentActivity.intent(this, chosen, requestId).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }

    override fun onTransferToRoute(requestId: Long, sessionId: String, routeId: String) {
        Log.i(TAG, "routes: request $requestId: move $sessionId to $routeId")
        val room = roomOf(routeId) ?: return fail(requestId, REASON_ROUTE_NOT_AVAILABLE, "no such room")
        if (!CastState.flow.value.live) return fail(requestId, REASON_REJECTED, "no live cast")
        // The cast's change updates the session.
        moveFor(MoveRequest.Held(requestId, room.id, creates = false), room)
    }

    /**
     * Moves the live cast to [room] for the switcher's request [move], held until the room
     * plays. A room that already plays settles it at once.
     */
    private fun moveFor(move: MoveRequest.Held, room: Room) {
        moves.hold(move)?.let { fail(it.id, REASON_REJECTED, "a newer move was asked for") }
        main.removeCallbacks(moveExpire)
        if (!move(room)) {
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
        try {
            startService(CaptureService.stopIntent(this, "switcher"))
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
        /** How long the consent screen may take to open before Android is taken to have refused. */
        const val OPEN_MS = 5_000L

        /**
         * How long a request to start a cast is held, consent included, before it fails: under
         * the 30 s the router waits, so it hears the failure rather than giving up on its own.
         * A cast allowed later still starts, with no request to answer.
         */
        const val HOLD_MS = 25_000L

        /** How long a move may take to play before its request fails, under the router's 30 s. */
        const val MOVE_MS = 25_000L

        fun roomOf(routeId: String): Room? {
            val id = roomIdOf(routeId) ?: return null
            return Rooms.list.value.firstOrNull { it.id == id }
        }

        fun handling(volume: Int?): Int =
            if (volume == null) MediaRoute2Info.PLAYBACK_VOLUME_FIXED else MediaRoute2Info.PLAYBACK_VOLUME_VARIABLE
    }
}
