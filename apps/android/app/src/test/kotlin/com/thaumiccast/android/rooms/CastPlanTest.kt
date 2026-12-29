package com.thaumiccast.android.rooms

import org.junit.Assert.assertEquals
import org.junit.Test

/** packages/protocol's cast-plan.test.ts, for the cases a phone can meet. */
class CastPlanTest {
    /** Kitchen leads a group with Patio and Deck; Study is alone. */
    private fun rooms(vararg playing: String): List<Room> = listOf("Deck", "Kitchen", "Patio", "Study").map { name ->
        val group = if (name == "Study") listOf("Study") else listOf("Deck", "Kitchen", "Patio")
        // A room plays what its group's leader plays, so its whole group does.
        Room(name, name, "10.0.0.$name", group - name, playing = playing.any { it in group }, coordinatorId = if (name == "Study") name else "Kitchen")
    }

    private fun lines(vararg chosen: String, rooms: List<Room> = rooms()) = castBarLines(planCast(chosen.toList(), rooms), rooms)

    private fun names(rooms: List<Room>) = rooms.map { it.name }

    @Test
    fun `a member leaves its group, and nothing restarts while its leader stays`() {
        val plan = planCast(listOf("Study", "Patio"), rooms("Kitchen"))
        assertEquals(listOf("Patio", "Study"), names(plan.rooms))
        assertEquals(listOf("Patio"), names(plan.leaving))
        assertEquals(emptyList<String>(), names(plan.restarting))
    }

    @Test
    fun `a chosen leader's partners start again when their group plays, and not when it does not`() {
        val plan = planCast(listOf("Kitchen"), rooms("Kitchen"))
        assertEquals(listOf("Kitchen"), names(plan.leaving))
        assertEquals(listOf("Deck", "Patio"), names(plan.restarting))
        assertEquals(emptyList<String>(), names(planCast(listOf("Kitchen"), rooms()).restarting))
    }

    @Test
    fun `only the rooms not chosen of a group partly chosen start again`() {
        val plan = planCast(listOf("Kitchen", "Deck"), rooms("Kitchen"))
        assertEquals(listOf("Deck", "Kitchen"), names(plan.leaving))
        assertEquals(listOf("Patio"), names(plan.restarting))
    }

    @Test
    fun `a whole group chosen moves nothing`() {
        val plan = planCast(listOf("Patio", "Kitchen", "Deck"), rooms("Kitchen"))
        assertEquals(emptyList<String>(), names(plan.leaving))
        assertEquals(emptyList<String>(), names(plan.restarting))
    }

    @Test
    fun `a room chosen that is not here is left out`() {
        assertEquals(listOf("Study"), names(planCast(listOf("Gone", "Study"), rooms()).rooms))
        assertEquals(emptyList<BarLine>(), lines("Gone"))
    }

    @Test
    fun `a room that plays alone stops, and a free one does not`() {
        assertEquals(listOf(BarLine(BarSays.STOPS, listOf("Study"))), lines("Study", rooms = rooms("Study")))
    }

    @Test
    fun `who leaves is said before whose music starts again, and a room whose music goes on is not said to stop`() {
        assertEquals(
            listOf(BarLine(BarSays.LEAVES, listOf("Kitchen")), BarLine(BarSays.RESTARTS, listOf("Deck", "Patio"))),
            lines("Kitchen", rooms = rooms("Kitchen")),
        )
    }

    @Test
    fun `an unrelated room that stops is said first`() {
        assertEquals(
            listOf(BarLine(BarSays.STOPS, listOf("Study")), BarLine(BarSays.LEAVES, listOf("Kitchen")), BarLine(BarSays.RESTARTS, listOf("Deck", "Patio"))),
            lines("Kitchen", "Study", rooms = rooms("Kitchen", "Study")),
        )
    }

    @Test
    fun `a member taken from a group that plays on stops and leaves`() {
        assertEquals(listOf(BarLine(BarSays.STOPS, listOf("Patio")), BarLine(BarSays.LEAVES, listOf("Patio"))), lines("Patio", rooms = rooms("Kitchen")))
    }

    @Test
    fun `a whole group that plays stops together`() {
        assertEquals(listOf(BarLine(BarSays.STOPS, listOf("Deck", "Kitchen", "Patio"))), lines("Patio", "Kitchen", "Deck", rooms = rooms("Kitchen")))
    }

    @Test
    fun `with nothing to say it says where the cast plays, by name however the rooms were chosen`() {
        assertEquals(listOf(BarLine(BarSays.PLAYS_IN, listOf("Study"))), lines("Study"))
        assertEquals(listOf(BarLine(BarSays.PLAYS_IN, listOf("Deck", "Kitchen", "Patio"))), lines("Patio", "Kitchen", "Deck"))
        assertEquals(emptyList<BarLine>(), lines())
    }

    @Test
    fun `every room chosen is everywhere, from three rooms`() {
        val all = listOf("Deck", "Kitchen", "Patio", "Study")
        assertEquals(listOf(BarLine(BarSays.PLAYS_EVERYWHERE, all)), lines("Deck", "Kitchen", "Patio", "Study"))
        val two = listOf(Room("A", "Attic", "10.0.0.8"), Room("H", "Hall", "10.0.0.9"))
        assertEquals(listOf(BarLine(BarSays.PLAYS_IN, listOf("Attic", "Hall"))), lines("A", "H", rooms = two))
        // What the cast does to a room comes before where it plays.
        assertEquals(listOf(BarLine(BarSays.STOPS, listOf("Study"))), lines("Deck", "Kitchen", "Patio", "Study", rooms = rooms("Study")))
    }
}
