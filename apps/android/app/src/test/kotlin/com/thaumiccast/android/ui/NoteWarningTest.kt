package com.thaumiccast.android.ui

import com.thaumiccast.android.cast.CastNote
import com.thaumiccast.android.cast.LeftReason
import com.thaumiccast.android.rooms.ChosenRoom
import org.junit.Assert.assertEquals
import org.junit.Test

class NoteWarningTest {
    private val kitchen = ChosenRoom("K", "Kitchen", "10.0.0.2")

    @Test
    fun `a room that went without anyone asking is a warning, and other leaving rooms are news`() {
        val warned = LeftReason.entries.filter { noteWarning(CastNote.Left(kitchen, it)) }
        assertEquals(listOf(LeftReason.SPEAKER_STOPPED, LeftReason.LOST), warned)
    }

    @Test
    fun `a failed join or a room still playing is a warning, and a removal is not`() {
        assertEquals(true, noteWarning(CastNote.JoinFailed(listOf(kitchen))))
        assertEquals(true, noteWarning(CastNote.StillPlaying(kitchen)))
        assertEquals(false, noteWarning(CastNote.Removed(kitchen, 20)))
    }
}
