package com.thaumiccast.android.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class GroupShapeTest {
    @Test
    fun `one room playing alone is one room, with no Remove`() {
        val shape = groupShape(playing = 1, joining = 0)
        assertFalse(shape.several)
        assertFalse(shape.removable)
    }

    @Test
    fun `a room joining a one-room cast makes it several rooms at once`() {
        val joining = groupShape(playing = 1, joining = 1)
        assertTrue(joining.several)
        assertEquals(2, joining.count)
        // The room playing is still the last one playing, so it keeps no Remove.
        assertFalse(joining.removable)
    }

    @Test
    fun `the room having joined keeps the shape, so the card changes once`() {
        val joining = groupShape(playing = 1, joining = 1)
        val joined = groupShape(playing = 2, joining = 0)
        assertEquals(joining.count, joined.count)
        assertEquals(joining.several, joined.several)
        assertTrue(joined.removable)
    }

    @Test
    fun `rooms starting together are several before any plays`() {
        assertTrue(groupShape(playing = 0, joining = 2).several)
        assertFalse(groupShape(playing = 0, joining = 1).several)
    }
}
