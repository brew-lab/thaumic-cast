package com.thaumiccast.android.routes

import com.thaumiccast.android.cast.CastLevel
import com.thaumiccast.android.cast.CastState
import com.thaumiccast.android.rooms.Room
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/** The one route feature: a room Thaumic can cast the phone's audio to. */
const val FEATURE_ROOM = "com.thaumiccast.android.feature.ROOM"

/**
 * The live cast's routing session id. It is also the media session's volume control id, which
 * is how Android pairs the cast's media card with the session: the card's output chip names the
 * room and opens a switcher listing the others.
 *
 * Each session a switcher request creates gets a new id. Android releases the session it
 * replaces a moment later, and that release must not be taken for the end of the cast.
 */
object SessionId {
    private val current = MutableStateFlow(id(0))

    /** The id of the cast's session now. */
    val flow: StateFlow<String> = current

    /** Gives the cast's session a new id, and returns it. */
    fun renew(): String = synchronized(this) {
        id(current.value.removePrefix(PREFIX).toInt() + 1).also { current.value = it }
    }

    private fun id(n: Int) = PREFIX + n

    private const val PREFIX = "thaumic-cast-"
}

private const val ROUTE_PREFIX = "room:"

/** The route id of the room with player UUID [roomId]. */
fun routeIdOf(roomId: String): String = ROUTE_PREFIX + roomId

/** The player UUID of the room behind [routeId], or null if it is not a room's route. */
fun roomIdOf(routeId: String): String? = routeId.takeIf { it.startsWith(ROUTE_PREFIX) }?.removePrefix(ROUTE_PREFIX)

/**
 * A room as Android's media router shows it.
 *
 * @property id the route id ([routeIdOf]).
 * @property name the room's name.
 * @property groupedWith the other rooms in its Sonos group, for the route's description.
 * @property playing the cast plays there.
 * @property connecting a switcher request to move the cast here waits for the room to play.
 * @property volume its level, when the switcher may change it (the cast's room, with its level
 *   known and not fixed); null for no slider.
 */
data class RoomRoute(
    val id: String,
    val name: String,
    val groupedWith: List<String>,
    val playing: Boolean,
    val volume: Int?,
    val connecting: Boolean = false,
)

/**
 * The live cast as a routing session.
 *
 * @property name what the switcher calls it: the room's name.
 * @property selected the routes that play the cast. One room for now; a list so a cast to
 *   several rooms fits.
 * @property selectable the routes the switcher offers to add to the cast (its ⊕, or a
 *   checkbox): the other rooms in a debuggable build, none in a release. Adding one is refused
 *   for now; a test build offers them so a device test can see whether the switcher asks for
 *   it as an addition or as a move, and whether a tap on the row still moves the cast.
 * @property transferable the routes the cast can move to.
 * @property volume the session's level, when it may be changed; null for fixed.
 */
data class CastRoutes(
    val name: String,
    val selected: List<String>,
    val selectable: List<String>,
    val transferable: List<String>,
    val volume: Int?,
)

/**
 * Every room [rooms] holds as a route, with the cast's room ([cast]) at its [level], and the
 * room a switcher request waits for ([connecting], a player UUID) shown as connecting.
 */
fun roomRoutes(
    rooms: List<Room>,
    cast: CastState,
    level: CastLevel,
    connecting: String? = null,
): List<RoomRoute> = rooms.map { room ->
    val playing = cast.live && cast.room?.id == room.id
    RoomRoute(
        connecting = !playing && room.id == connecting,
        id = routeIdOf(room.id),
        name = room.name,
        groupedWith = room.groupedWith,
        playing = playing,
        volume = level.volume.takeIf { playing && level.adjustable && level.ip == room.ip },
    )
}

/**
 * The live cast's session, or null when no cast is live or its room is not among [rooms] (the
 * router lists only published routes, so a session naming an unknown one would show nothing).
 * A move shows once the new room plays. The other rooms are offered to add only with
 * [offerAdds], as adding is refused until casts to several rooms come.
 */
fun castRoutes(rooms: List<Room>, cast: CastState, level: CastLevel, offerAdds: Boolean = false): CastRoutes? {
    if (!cast.live) return null
    val room = rooms.firstOrNull { it.id == cast.room?.id } ?: return null
    val others = rooms.filter { it.id != room.id }.map { routeIdOf(it.id) }
    return CastRoutes(
        name = room.name,
        selected = listOf(routeIdOf(room.id)),
        selectable = if (offerAdds) others else emptyList(),
        transferable = others,
        volume = level.volume.takeIf { level.adjustable && level.ip == room.ip },
    )
}
