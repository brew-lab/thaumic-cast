package com.thaumiccast.android.rooms

import org.junit.Assert.assertEquals
import org.junit.Test

class RoomChoiceTest {
    private val kitchen = ChosenRoom("RINCON_K", "Kitchen", "10.0.0.2")
    private val study = ChosenRoom("RINCON_S", "Study", "10.0.0.3")

    @Test
    fun `the rooms keep their order through the kept form`() {
        assertEquals(listOf(study, kitchen), decode(encode(listOf(study, kitchen))))
        assertEquals(emptyList<ChosenRoom>(), decode(encode(emptyList())))
    }

    @Test
    fun `a missing or unreadable kept form is no rooms, and a room without an id is dropped`() {
        assertEquals(emptyList<ChosenRoom>(), decode(null))
        assertEquals(emptyList<ChosenRoom>(), decode("not json"))
        assertEquals(listOf(kitchen), decode("""[{"name": "Attic"}, {"id": "RINCON_K", "name": "Kitchen", "ip": "10.0.0.2"}]"""))
    }

    @Test
    fun `a room kept twice is kept once`() {
        assertEquals(listOf(kitchen), decode(encode(listOf(kitchen, kitchen.copy(name = "Kitchen 2")))))
    }

    @Test
    fun `the single room an older version kept is read once, as a list`() {
        assertEquals(listOf(kitchen) to true, migrated(null, "RINCON_K", "Kitchen", "10.0.0.2"))
        assertEquals(listOf(ChosenRoom("RINCON_K", "", "")) to true, migrated(null, "RINCON_K", null, null))
    }

    @Test
    fun `the list, once kept, wins over the old keys`() {
        assertEquals(listOf(study) to false, migrated(encode(listOf(study)), "RINCON_K", "Kitchen", "10.0.0.2"))
        assertEquals(emptyList<ChosenRoom>() to false, migrated(encode(emptyList()), "RINCON_K", "Kitchen", "10.0.0.2"))
    }

    @Test
    fun `nothing kept is no rooms`() {
        assertEquals(emptyList<ChosenRoom>() to false, migrated(null, null, null, null))
    }

    @Test
    fun `a chosen room found again takes its new name and address, and one not found is kept`() {
        val moved = kitchen.copy(name = "Kitchen 2", ip = "10.0.0.9")
        assertEquals(listOf(study, moved), refreshed(listOf(study, kitchen), listOf(moved, ChosenRoom("RINCON_A", "Attic", "10.0.0.4"))))
        assertEquals(listOf(kitchen), refreshed(listOf(kitchen), emptyList()))
    }

    @Test
    fun `the same kept form is decoded once, and a changed one again`() {
        var decodes = 0
        val kept = LastDecoded { text -> decodes++; decode(text) }
        val one = encode(listOf(kitchen))
        assertEquals(listOf(kitchen), kept[one])
        assertEquals(listOf(kitchen), kept[one])
        assertEquals(1, decodes)
        assertEquals(listOf(study), kept[encode(listOf(study))])
        assertEquals(listOf(kitchen), kept[one])
        assertEquals(3, decodes)
    }
}
