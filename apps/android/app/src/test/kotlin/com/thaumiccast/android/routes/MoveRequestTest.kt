package com.thaumiccast.android.routes

import com.thaumiccast.android.cast.CastPhase
import com.thaumiccast.android.cast.CastState
import com.thaumiccast.android.rooms.ChosenRoom
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class MoveRequestTest {
    private val lounge = ChosenRoom("L", "Lounge", "10.0.0.2")
    private val kitchen = ChosenRoom("K", "Kitchen", "10.0.0.3")
    private val toKitchen = MoveRequest.Held(7, "K", creates = false)

    @Test
    fun `the move is answered once the room plays`() {
        val moves = MoveRequest()
        moves.hold(toKitchen)
        assertNull(moves.cast(CastState(CastPhase.PLAYING, listOf(lounge))))
        assertEquals(MoveRequest.Outcome.Played(toKitchen), moves.cast(CastState(CastPhase.PLAYING, listOf(kitchen))))
        assertNull(moves.cast(CastState(CastPhase.PLAYING, listOf(kitchen))))
    }

    @Test
    fun `a room still starting does not answer the move`() {
        val moves = MoveRequest()
        moves.hold(toKitchen)
        assertNull(moves.cast(CastState(CastPhase.STARTING, joining = listOf(kitchen))))
    }

    @Test
    fun `a move to the room that plays is answered at once`() {
        val moves = MoveRequest()
        moves.hold(MoveRequest.Held(7, "L", creates = true))
        val withAnother = CastState(CastPhase.PLAYING, listOf(lounge, kitchen))
        assertEquals(MoveRequest.Outcome.Played(MoveRequest.Held(7, "L", creates = true)), moves.cast(withAnother))
    }

    @Test
    fun `a move that does not play fails, however often it happens`() {
        val moves = MoveRequest()
        moves.hold(toKitchen)
        assertEquals(toKitchen, moves.failed(listOf("K")))
        val toOffice = MoveRequest.Held(8, "O", creates = false)
        moves.hold(toOffice)
        assertEquals(toOffice, moves.failed(listOf("O")))
    }

    @Test
    fun `a failure for another room leaves the move held`() {
        val moves = MoveRequest()
        moves.hold(toKitchen)
        assertNull(moves.failed(listOf("O")))
        assertEquals(toKitchen, moves.drop())
    }

    @Test
    fun `the cast ending fails the move`() {
        val moves = MoveRequest()
        moves.hold(toKitchen)
        assertEquals(MoveRequest.Outcome.Failed(toKitchen), moves.cast(CastState()))
    }

    @Test
    fun `a newer move replaces the one before`() {
        val moves = MoveRequest()
        moves.hold(toKitchen)
        assertEquals(toKitchen, moves.hold(MoveRequest.Held(8, "L", creates = false)))
    }

    @Test
    fun `a join that failed with other rooms fails the move to one of them`() {
        val moves = MoveRequest()
        moves.hold(toKitchen)
        assertEquals(toKitchen, moves.failed(listOf("O", "K")))
    }
}
