package com.thaumiccast.android.cast

import com.thaumiccast.android.rooms.ChosenRoom
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class CastNoteTest {
    private val kitchen = ChosenRoom("K", "Kitchen", "10.0.0.2")
    private val study = ChosenRoom("S", "Study", "10.0.0.3")
    private val office = ChosenRoom("O", "Office", "10.0.0.4")

    @Test
    fun `a failed join is said until the room plays`() {
        val note = CastNote.JoinFailed(listOf(study, office))
        assertEquals(note, note.given(listOf(kitchen)))
        assertEquals(CastNote.JoinFailed(listOf(office)), note.given(listOf(kitchen, study)))
        assertNull(note.given(listOf(kitchen, study, office)))
    }

    @Test
    fun `a room that left is said until it plays again`() {
        val note = CastNote.Left(study, LeftReason.LOST)
        assertEquals(note, note.given(listOf(kitchen)))
        assertNull(note.given(listOf(kitchen, study)))
    }

    @Test
    fun `other lines stay, whichever rooms play`() {
        for (note in listOf(CastNote.Removed(study, 20), CastNote.StillPlaying(study), CastNote.Moved)) {
            assertEquals(note, note.given(listOf(kitchen, study)))
        }
    }
}
