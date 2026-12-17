package com.thaumiccast.android.routes

import com.thaumiccast.android.cast.CastLevel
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
    private val rooms = listOf(kitchen, study)
    private fun playingIn(room: Room) = CastState(CastPhase.PLAYING, ChosenRoom(room.id, room.name, room.ip))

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
            ),
            roomRoutes(rooms, CastState(), CastLevel()),
        )
        assertNull(castRoutes(rooms, CastState(), CastLevel()))
    }

    @Test
    fun `the cast's room plays, with the cast's level once known`() {
        val cast = playingIn(kitchen)
        val unknown = roomRoutes(rooms, cast, CastLevel("10.0.0.2"))
        assertEquals(listOf(true, false), unknown.map { it.playing })
        assertNull(unknown[0].volume)
        val known = roomRoutes(rooms, cast, CastLevel("10.0.0.2", 26))
        assertEquals(26, known[0].volume)
        assertNull(known[1].volume)
    }

    @Test
    fun `a room a request waits for connects until it plays`() {
        val waiting = roomRoutes(rooms, CastState(), CastLevel(), connecting = "S")
        assertEquals(listOf(false, true), waiting.map { it.connecting })
        // The room the cast already plays in shows as playing, not connecting.
        val playing = roomRoutes(rooms, playingIn(kitchen), CastLevel(), connecting = "K")
        assertEquals(listOf(false, false), playing.map { it.connecting })
    }

    @Test
    fun `a fixed output has no slider`() {
        val routes = castRoutes(rooms, playingIn(kitchen), CastLevel("10.0.0.2", 26, fixed = true))
        assertNull(routes?.volume)
    }

    @Test
    fun `the session selects the cast's room and offers the others to move to`() {
        assertEquals(
            CastRoutes("Kitchen", listOf("room:K"), emptyList(), listOf("room:S"), 26),
            castRoutes(rooms, playingIn(kitchen), CastLevel("10.0.0.2", 26)),
        )
    }

    @Test
    fun `a test build offers the others to add as well`() {
        assertEquals(
            CastRoutes("Kitchen", listOf("room:K"), listOf("room:S"), listOf("room:S"), 26),
            castRoutes(rooms, playingIn(kitchen), CastLevel("10.0.0.2", 26), offerAdds = true),
        )
    }

    @Test
    fun `a starting cast has a session too`() {
        val starting = CastState(CastPhase.STARTING, ChosenRoom("S", "Study", "10.0.0.4"))
        assertEquals(listOf("room:S"), castRoutes(rooms, starting, CastLevel())?.selected)
    }

    @Test
    fun `a cast to a room not found yet has no session`() {
        val cast = CastState(CastPhase.PLAYING, ChosenRoom("X", "Attic", "10.0.0.9"))
        assertNull(castRoutes(rooms, cast, CastLevel()))
    }
}
