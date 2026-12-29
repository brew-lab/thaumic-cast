package com.thaumiccast.android.rooms

import org.json.JSONArray
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class RoomsOfTest {
    private fun member(uuid: String, name: String, ip: String, invisible: Boolean = false) =
        """{"uuid":"$uuid","zoneName":"$name","ip":"$ip","invisible":$invisible}"""

    private fun group(coordinator: String, ip: String, vararg members: String) =
        """{"coordinatorUuid":"$coordinator","coordinatorIp":"$ip","members":[${members.joinToString(",")}]}"""

    @Test
    fun `a lone room takes its group's level, transport and fixed output`() {
        val groups = JSONArray("[${group("K", "10.0.0.2", member("K", "Kitchen", "10.0.0.2"))}]")
        val levels = Levels(
            volumes = mapOf("10.0.0.2" to 24),
            fixed = mapOf("10.0.0.2" to true),
            transport = mapOf("10.0.0.2" to "Playing"),
        )
        assertEquals(
            listOf(Room("K", "Kitchen", "10.0.0.2", volume = 24, fixed = true, playing = true)),
            roomsOf(groups, levels),
        )
    }

    @Test
    fun `grouped rooms name each other and the coordinator's own level is not known`() {
        val groups = JSONArray(
            "[${group("L", "10.0.0.3", member("S", "Study", "10.0.0.4"), member("L", "Living Room", "10.0.0.3"))}]",
        )
        val rooms = roomsOf(groups, Levels(volumes = mapOf("10.0.0.3" to 40, "10.0.0.4" to 12)))
        assertEquals(listOf("Living Room", "Study"), rooms.map { it.name })
        assertEquals(listOf("Study"), rooms[0].groupedWith)
        assertNull(rooms[0].volume)
        assertEquals(12, rooms[1].volume)
        // The group is told by the room that leads it.
        assertEquals(listOf("L", "L"), rooms.map { it.coordinatorId })
    }

    @Test
    fun `bonded devices play as their room's primary`() {
        val groups = JSONArray(
            "[${group(
                "T",
                "10.0.0.5",
                member("T", "TV Room", "10.0.0.5"),
                member("SUB", "TV Room", "10.0.0.6", invisible = true),
                member("SL", "TV Room", "10.0.0.7"),
            )}]",
        )
        assertEquals(listOf(Room("T", "TV Room", "10.0.0.5")), roomsOf(groups, Levels()))
    }

    @Test
    fun `no groups make no rooms`() {
        assertEquals(emptyList<Room>(), roomsOf(null, Levels()))
    }
}
