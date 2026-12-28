package com.thaumiccast.android.routes

import com.thaumiccast.android.cast.CastLevels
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
 * @property connecting the room is joining the cast, or a switcher request to play the cast
 *   there waits for it.
 * @property volume its own level, when the switcher may change it (a room of the cast, with its
 *   level known and not fixed); null for no slider.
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
 * @property names the playing rooms' names, in order: the switcher calls the session by them.
 * @property selected the routes that play the cast, in its order.
 * @property transferable the routes the cast can move to (a tap plays it there only) or add. A
 *   room that is joining stays among them: before Android 16 QPR2 the switcher does not show that
 *   it joins, and a second tap on its add control must not become a move.
 * @property deselectable the routes that can be removed from the cast.
 * @property volume the session's level, the cast's ([CastLevels.cast]), when it may be changed;
 *   null for fixed.
 */
data class CastRoutes(
    val names: List<String>,
    val selected: List<String>,
    val transferable: List<String>,
    val deselectable: List<String>,
    val volume: Int?,
)

/**
 * [rooms], and after them the live cast's own rooms that it lacks. The room list is empty until
 * core has found the speakers, and Sonos leaves a room out of it for a second or so while the
 * household regroups; a room the cast plays in, or is joining, is known all the same, and the
 * cast's session must neither wait for it nor end over it.
 */
private fun withCastRooms(rooms: List<Room>, cast: CastState): List<Room> {
    if (!cast.live) return rooms
    val listed = rooms.mapTo(HashSet()) { it.id }
    return rooms + (cast.rooms + cast.joining).filter { listed.add(it.id) }.map { Room(it.id, it.name, it.ip) }
}

/**
 * Every room [rooms] holds as a route, and any of the cast's it lacks, with the cast's rooms
 * ([cast]) at their own [levels], and the rooms joining it, or that a switcher request waits for
 * ([connecting], player UUIDs), shown as connecting.
 */
fun roomRoutes(
    rooms: List<Room>,
    cast: CastState,
    levels: CastLevels,
    connecting: Set<String> = emptySet(),
): List<RoomRoute> = withCastRooms(rooms, cast).map { room ->
    val playing = cast.live && cast.rooms.any { it.id == room.id }
    val joining = cast.live && cast.joining.any { it.id == room.id }
    val level = levels.of(room.ip)
    RoomRoute(
        connecting = !playing && (joining || room.id in connecting),
        id = routeIdOf(room.id),
        name = room.name,
        groupedWith = room.groupedWith,
        playing = playing,
        volume = level?.volume.takeIf { playing && level?.adjustable == true },
    )
}

/**
 * The live cast's session, or null when no cast is live or no room plays it yet. It selects the
 * rooms that play, each of which [roomRoutes] publishes whether or not [rooms] holds it. The
 * cast can move to any other room or add it, and remove one that plays unless it is the last
 * (Stop ends the cast).
 */
fun castRoutes(rooms: List<Room>, cast: CastState, levels: CastLevels): CastRoutes? {
    if (!cast.live) return null
    val playing = cast.rooms
    if (playing.isEmpty()) return null
    val selected = playing.map { routeIdOf(it.id) }
    val others = withCastRooms(rooms, cast).filter { r -> playing.none { it.id == r.id } }.map { routeIdOf(it.id) }
    return CastRoutes(
        names = playing.map { it.name },
        selected = selected,
        transferable = others,
        deselectable = if (playing.size > 1) selected else emptyList(),
        volume = levels.cast.volume.takeIf { levels.cast.adjustable },
    )
}
