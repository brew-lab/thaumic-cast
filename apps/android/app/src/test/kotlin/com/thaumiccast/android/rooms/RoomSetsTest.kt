package com.thaumiccast.android.rooms

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

// Ports of the extension's lib/room-sets.test.ts and the sets cases of lib/popup-rooms.test.ts.
class RoomSetsTest {
    private fun room(name: String, ip: String, groupedWith: List<String> = emptyList(), playing: Boolean = false) =
        Room("RINCON_${name.uppercase()}", name, ip, groupedWith = groupedWith, playing = playing)

    private val kitchen = room("Kitchen", "10.0.0.1")
    private val patio = room("Patio", "10.0.0.2")
    private val study = room("Study", "10.0.0.4")
    private val bedroom = room("Bedroom", "10.0.0.5")
    private val rooms = listOf(bedroom, kitchen, patio, study)
    private val garden = RoomRef("RINCON_GARDEN", "Garden")

    private fun ref(r: Room) = refOf(r)
    private fun last(vararg r: Room) = r.map(::chosenOf)
    private fun set(id: String, name: String, vararg r: Room) = SavedSet(id, name, r.map(::ref))

    @Test
    fun `nothing usable kept is no sets`() {
        assertNull(decodeSets(null))
        assertNull(decodeSets("not json"))
        assertNull(decodeSets("""{"version": 2, "lastCast": []}"""))
    }

    @Test
    fun `a damaged room or set is dropped and the rest kept`() {
        val parsed = decodeSets(
            """
            {"version": 1,
             "lastCast": [{"id": "RINCON_KITCHEN", "name": "Kitchen", "ip": "10.0.0.1"}, {"id": 7}],
             "saved": [
               {"id": "s1", "name": "Downstairs", "rooms": [{"id": "RINCON_KITCHEN", "name": "Kitchen"}, "bad", {"id": "RINCON_PATIO", "name": "Patio"}]},
               {"id": "s2", "name": "", "rooms": []},
               null
             ]}
            """,
        )
        assertEquals(RoomSets(last(kitchen), listOf(set("s1", "Downstairs", kitchen, patio))), parsed)
    }

    @Test
    fun `the sets keep their order through the kept form`() {
        val sets = RoomSets(last(study, kitchen), listOf(set("a", "Up", kitchen), set("b", "Down", patio, study)))
        assertEquals(sets, decodeSets(encodeSets(sets)))
    }

    @Test
    fun `Last cast is recorded and the saved sets kept, and an empty cast records nothing`() {
        val sets = withSaved(RoomSets(), set("a", "Downstairs", kitchen, patio))
        val after = withLastCast(sets, last(study))
        assertEquals(last(study), after.lastCast)
        assertEquals(listOf("Downstairs"), after.saved.map { it.name })
        assertEquals(after, withLastCast(after, emptyList()))
    }

    @Test
    fun `a set needs a name, trimmed`() {
        assertNull(checkSetName("   "))
        assertEquals("Up", checkSetName(" Up "))
    }

    @Test
    fun `a rename keeps the set's place`() {
        val sets = RoomSets(saved = listOf(set("a", "Up", kitchen), set("b", "Down", kitchen), set("c", "Out", kitchen)))
        assertEquals(listOf("Up", "Downstairs", "Out"), renamed(sets, "b", "Downstairs").saved.map { it.name })
    }

    @Test
    fun `a set is removed at once and put back at its place on Undo, once`() {
        val sets = RoomSets(last(study), listOf(set("a", "Up", kitchen), set("b", "Down", kitchen), set("c", "Out", kitchen)))
        val (gone, after) = removed(sets, "b")
        assertEquals(1, gone?.index)
        assertEquals(listOf("Up", "Out"), after.saved.map { it.name })
        assertEquals(last(study), after.lastCast)
        val back = restored(after, gone!!)
        assertEquals(listOf("Up", "Down", "Out"), back.saved.map { it.name })
        // A second Undo changes nothing.
        assertEquals(back, restored(back, gone))
    }

    @Test
    fun `Undo after other sets went puts the set at the end at most`() {
        val sets = RoomSets(saved = listOf(set("a", "Up", kitchen), set("b", "Down", kitchen)))
        val (gone, after) = removed(sets, "b")
        val (_, fewer) = removed(after, "a")
        assertEquals(listOf("Down"), restored(fewer, gone!!).saved.map { it.name })
    }

    @Test
    fun `nothing is removed for a set already gone`() {
        val sets = RoomSets(saved = listOf(set("a", "Up", kitchen)))
        assertEquals(null to sets, removed(sets, "gone"))
    }

    @Test
    fun `a set names the rooms that are missing`() {
        assertEquals(SetRooms(listOf(study), listOf(garden)), setRooms(listOf(garden, ref(study)), rooms))
    }

    @Test
    fun `a choice reads as a set when it is the set's present rooms, in any order`() {
        val refs = listOf(ref(patio), ref(kitchen), garden)
        assertTrue(choiceIsSet(listOf(kitchen.id, patio.id), refs, rooms))
        assertFalse(choiceIsSet(listOf(kitchen.id), refs, rooms))
        assertFalse(choiceIsSet(listOf(kitchen.id, patio.id, study.id), refs, rooms))
        assertFalse(choiceIsSet(emptyList(), listOf(garden), rooms))
    }

    @Test
    fun `the choice on open is Last cast's rooms`() {
        val sets = RoomSets(last(study) + ChosenRoom("X", "Gone", ""))
        // Rooms not found yet stay chosen: core finds them one by one.
        assertEquals(listOf(study.id, "X"), choiceOnOpen(sets, rooms))
    }

    @Test
    fun `with no Last cast the choice on open is a room alone in its group and playing nothing`() {
        val grouped = kitchen.copy(groupedWith = listOf("Patio"))
        val playing = patio.copy(playing = true)
        assertEquals(listOf(study.id), choiceOnOpen(RoomSets(), listOf(grouped, playing, study)))
        assertEquals(listOf(grouped.id), choiceOnOpen(RoomSets(), listOf(grouped, playing)))
        assertEquals(listOf(playing.id), choiceOnOpen(RoomSets(), listOf(playing)))
        assertEquals(emptyList<String>(), choiceOnOpen(RoomSets(), emptyList()))
    }

    @Test
    fun `once rooms are found a choice none of which is found falls back to a free room`() {
        val grouped = kitchen.copy(groupedWith = listOf("Patio"))
        // Last cast's rooms gone for good (replaced, or on another network).
        assertEquals(listOf(study.id), choiceOnceFound(listOf("gone"), listOf(grouped, study)))
        assertEquals(listOf(study.id), choiceOnceFound(emptyList(), listOf(grouped, study)))
        // A chosen room that is found, or no room found yet, leaves the choice alone.
        assertNull(choiceOnceFound(listOf("gone", grouped.id), listOf(grouped, study)))
        assertNull(choiceOnceFound(listOf("gone"), emptyList()))
    }

    @Test
    fun `the picker offers Last cast, the saved sets, then Everywhere from three rooms`() {
        val sets = RoomSets(last(kitchen), listOf(set("evenings", "Evenings", kitchen, study)))
        val views = setViews(sets, rooms, listOf(kitchen.id))
        assertEquals(
            listOf(LAST_CAST_ID to true, "evenings" to false, EVERYWHERE_ID to false),
            views.map { it.id to it.pressed },
        )
        assertEquals("Evenings", views[1].name)
        assertEquals(emptyList<SetView>(), setViews(RoomSets(), listOf(kitchen, study), emptyList()))
    }

    @Test
    fun `a set with a missing room is kept and names it, and one with none here is dropped`() {
        val sets = RoomSets(
            listOf(ChosenRoom(garden.id, garden.name, "")),
            listOf(SavedSet("out", "Outside", listOf(garden, ref(study)))),
        )
        val views = setViews(sets, listOf(kitchen, study), listOf(study.id))
        assertEquals(listOf("out"), views.map { it.id })
        assertEquals(listOf(garden), views[0].missing)
        assertEquals(listOf(study), views[0].present)
        assertTrue(views[0].pressed)
    }

    @Test
    fun `Everywhere reads pressed only when every room is chosen`() {
        val all = setViews(RoomSets(), rooms, rooms.map { it.id })
        assertTrue(all.single { it.id == EVERYWHERE_ID }.pressed)
        assertFalse(setViews(RoomSets(), rooms, listOf(kitchen.id)).single().pressed)
    }

    @Test
    fun `one set reads pressed when the choice is several - Everywhere, then saved, then Last cast`() {
        val sets = { lastCast: List<Room> ->
            RoomSets(
                lastCast.map(::chosenOf),
                listOf(
                    set("evenings", "Evenings", kitchen, study),
                    set("again", "Again", study, kitchen),
                    SavedSet("house", "House", rooms.map(::ref)),
                ),
            )
        }
        val pressed = { s: RoomSets, choice: List<String> -> setViews(s, rooms, choice).filter { it.pressed }.map { it.id } }
        assertEquals(listOf("evenings"), pressed(sets(listOf(kitchen, study)), listOf(kitchen.id, study.id)))
        assertEquals(listOf(EVERYWHERE_ID), pressed(sets(rooms), rooms.map { it.id }))
        assertEquals(listOf(LAST_CAST_ID), pressed(sets(listOf(kitchen)), listOf(kitchen.id)))
    }

    @Test
    fun `Last cast is left out when a saved set or Everywhere holds exactly its rooms`() {
        val ids = { lastCast: List<Room> ->
            setViews(RoomSets(lastCast.map(::chosenOf), listOf(set("evenings", "Evenings", study, kitchen))), rooms, emptyList()).map { it.id }
        }
        assertEquals(listOf("evenings", EVERYWHERE_ID), ids(listOf(kitchen, study)))
        assertEquals(listOf("evenings", EVERYWHERE_ID), ids(rooms))
        assertEquals(listOf(LAST_CAST_ID, "evenings", EVERYWHERE_ID), ids(listOf(kitchen)))
    }

    @Test
    fun `saving is offered for two or more rooms that equal no set`() {
        val two = listOf(kitchen.id, study.id)
        assertTrue(canSaveSet(two, setViews(RoomSets(), rooms, two)))
        assertFalse(canSaveSet(listOf(kitchen.id), setViews(RoomSets(), rooms, listOf(kitchen.id))))
        val all = rooms.map { it.id }
        assertFalse(canSaveSet(all, setViews(RoomSets(), rooms, all)))
    }
}
