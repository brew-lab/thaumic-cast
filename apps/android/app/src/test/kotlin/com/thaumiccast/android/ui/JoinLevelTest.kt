package com.thaumiccast.android.ui

import com.thaumiccast.android.cast.START_LIMIT
import com.thaumiccast.android.rooms.ChosenRoom
import com.thaumiccast.android.rooms.Room
import org.junit.Assert.assertEquals
import org.junit.Test

class JoinLevelTest {
    private val kitchen = ChosenRoom("K", "Kitchen", "10.0.0.2")

    @Test
    fun `a room asked to start at a level shows it`() {
        val rooms = listOf(Room("K", "Kitchen", "10.0.0.2", volume = 60))
        assertEquals(45, joinLevelOf(kitchen, mapOf("K" to 45), rooms))
    }

    @Test
    fun `else it shows its level now, no louder than the limit`() {
        assertEquals(12, joinLevelOf(kitchen, emptyMap(), listOf(Room("K", "Kitchen", "10.0.0.2", volume = 12))))
        assertEquals(START_LIMIT, joinLevelOf(kitchen, emptyMap(), listOf(Room("K", "Kitchen", "10.0.0.2", volume = 80))))
    }

    @Test
    fun `a room whose level is not known shows the limit`() {
        assertEquals(START_LIMIT, joinLevelOf(kitchen, emptyMap(), listOf(Room("K", "Kitchen", "10.0.0.2"))))
        assertEquals(START_LIMIT, joinLevelOf(kitchen, emptyMap(), emptyList()))
    }
}
