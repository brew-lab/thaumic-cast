package com.thaumiccast.android.routes

import com.thaumiccast.android.cast.CastLevel
import com.thaumiccast.android.cast.CastLevels
import com.thaumiccast.android.cast.CastPhase
import com.thaumiccast.android.cast.CastState
import com.thaumiccast.android.rooms.ChosenRoom
import com.thaumiccast.android.rooms.Room
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class RoomRoutesTest {
    private val kitchen = Room("K", "Kitchen", "10.0.0.2", volume = 30)
    private val study = Room("S", "Study", "10.0.0.4", groupedWith = listOf("Living Room"), volume = 12)
    private val office = Room("O", "Office", "10.0.0.5")
    private val rooms = listOf(kitchen, study, office)
    private fun chosen(room: Room) = ChosenRoom(room.id, room.name, room.ip)
    private fun playingIn(vararg rooms: Room, joining: List<Room> = emptyList()) =
        CastState(CastPhase.PLAYING, rooms.map(::chosen), joining.map(::chosen))

    /** The levels of a cast in [rooms], each at its level; the master as the tracker makes it. */
    private fun levels(vararg rooms: CastLevel, cast: CastLevel = rooms.single()) = CastLevels(rooms.toList(), cast)

    @Test
    fun `route ids carry the room's id`() {
        assertEquals("room:RINCON_1", routeIdOf("RINCON_1"))
        assertEquals("RINCON_1", roomIdOf("room:RINCON_1"))
        assertNull(roomIdOf("bluetooth:1"))
    }

    @Test
    fun `with no cast every room is a route with no slider`() {
        assertEquals(
            listOf(
                RoomRoute("room:K", "Kitchen", emptyList(), playing = false, volume = null),
                RoomRoute("room:S", "Study", listOf("Living Room"), playing = false, volume = null),
                RoomRoute("room:O", "Office", emptyList(), playing = false, volume = null),
            ),
            roomRoutes(rooms, CastState(), CastLevels()),
        )
        assertNull(castRoutes(rooms, CastState(), CastLevels()))
    }

    @Test
    fun `each of the cast's rooms plays, at its own level once known`() {
        val cast = playingIn(kitchen, study)
        val routes = roomRoutes(rooms, cast, levels(CastLevel("10.0.0.2", 26), CastLevel("10.0.0.4"), cast = CastLevel("10.0.0.2", 26)))
        assertEquals(listOf(true, true, false), routes.map { it.playing })
        assertEquals(listOf(26, null, null), routes.map { it.volume })
    }

    @Test
    fun `a joining room, or one a request waits for, connects until it plays`() {
        val joining = roomRoutes(rooms, playingIn(kitchen, joining = listOf(study)), CastLevels(), setOf("O"))
        assertEquals(listOf(false, true, true), joining.map { it.connecting })
        // A room the cast already plays in shows as playing, not connecting.
        val playing = roomRoutes(rooms, playingIn(kitchen), CastLevels(), setOf("K"))
        assertEquals(listOf(false, false, false), playing.map { it.connecting })
    }

    @Test
    fun `a fixed output has no slider`() {
        val fixed = CastLevel("10.0.0.2", 26, fixed = true)
        assertNull(castRoutes(rooms, playingIn(kitchen), levels(fixed))?.volume)
        assertNull(roomRoutes(rooms, playingIn(kitchen), levels(fixed))[0].volume)
    }

    @Test
    fun `the session selects the cast's room and offers the others to move to or add`() {
        assertEquals(
            CastRoutes(
                names = listOf("Kitchen"),
                selected = listOf("room:K"),
                transferable = listOf("room:S", "room:O"),
                deselectable = emptyList(), // The last room: Stop ends the cast.
                volume = 26,
            ),
            castRoutes(rooms, playingIn(kitchen), levels(CastLevel("10.0.0.2", 26))),
        )
    }

    @Test
    fun `with several rooms each can be removed, and the session's volume is the cast's`() {
        val levels = levels(CastLevel("10.0.0.4", 20), CastLevel("10.0.0.2", 40), cast = CastLevel("10.0.0.4", 30))
        assertEquals(
            CastRoutes(
                names = listOf("Study", "Kitchen"),
                selected = listOf("room:S", "room:K"),
                transferable = listOf("room:O"),
                deselectable = listOf("room:S", "room:K"),
                volume = 30,
            ),
            castRoutes(rooms, playingIn(study, kitchen), levels),
        )
    }

    @Test
    fun `a joining room is still offered, and the one room playing cannot be removed`() {
        val joining = castRoutes(rooms, playingIn(kitchen, joining = listOf(study)), CastLevels())
        assertEquals(listOf("room:S", "room:O"), joining?.transferable)
        assertEquals(emptyList<String>(), joining?.deselectable)
    }

    @Test
    fun `a starting cast has no session until a room plays`() {
        val starting = CastState(CastPhase.STARTING, joining = listOf(chosen(study)))
        assertNull(castRoutes(rooms, starting, CastLevels()))
    }

    @Test
    fun `a cast has its session and routes before any room is found`() {
        val cast = playingIn(kitchen, joining = listOf(study))
        val session = castRoutes(emptyList(), cast, CastLevels())
        assertEquals(listOf("room:K"), session?.selected)
        assertEquals(listOf("Kitchen"), session?.names)
        val routes = roomRoutes(emptyList(), cast, levels(CastLevel("10.0.0.2", 26)))
        assertEquals(listOf("room:K", "room:S"), routes.map { it.id })
        assertEquals(listOf(true, false), routes.map { it.playing })
        assertEquals(listOf(false, true), routes.map { it.connecting })
        assertEquals(listOf(26, null), routes.map { it.volume })
    }

    @Test
    fun `a cast's room that drops out of the list while Sonos regroups keeps its session and route`() {
        val without = listOf(study, office)
        assertEquals(
            listOf("room:K") to listOf("room:S", "room:O"),
            castRoutes(without, playingIn(kitchen), CastLevels())?.let { it.selected to it.transferable },
        )
        assertEquals(listOf("room:S", "room:O", "room:K"), roomRoutes(without, playingIn(kitchen), CastLevels()).map { it.id })
        assertEquals(listOf("room:S", "room:O"), roomRoutes(without, CastState(), CastLevels()).map { it.id })
    }
}
