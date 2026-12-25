package com.thaumiccast.android.ui

import com.thaumiccast.android.cast.CastLevels
import com.thaumiccast.android.cast.CastNote
import com.thaumiccast.android.cast.CastPhase
import com.thaumiccast.android.cast.CastProblem
import com.thaumiccast.android.cast.CastState
import com.thaumiccast.android.cast.LeftReason
import com.thaumiccast.android.core.ConnectionProblem
import com.thaumiccast.android.rooms.ChosenRoom
import com.thaumiccast.android.rooms.Room
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CastScreenRulesTest {
    private val kitchen = ChosenRoom("K", "Kitchen", "10.0.0.2")

    @Test
    fun `without the permission or off Wi-Fi the picker is offline, even with rooms found before`() {
        assertEquals(PickerState.OFFLINE, pickerState(networkAllowed = false, problem = null, rooms = 3))
        assertEquals(PickerState.OFFLINE, pickerState(networkAllowed = true, problem = ConnectionProblem.NO_WIFI, rooms = 3))
    }

    @Test
    fun `rooms found are offered whatever else core reports`() {
        for (problem in listOf(null, ConnectionProblem.UNREACHABLE, ConnectionProblem.NOT_RESPONDING, ConnectionProblem.UPNP_OFF)) {
            assertEquals(PickerState.READY, pickerState(networkAllowed = true, problem = problem, rooms = 1))
        }
    }

    @Test
    fun `no rooms is a search under way until core says none can be reached`() {
        assertEquals(PickerState.SEARCHING, pickerState(networkAllowed = true, problem = null, rooms = 0))
        assertEquals(PickerState.SEARCHING, pickerState(networkAllowed = true, problem = ConnectionProblem.NOT_RESPONDING, rooms = 0))
        assertEquals(PickerState.EMPTY, pickerState(networkAllowed = true, problem = ConnectionProblem.UNREACHABLE, rooms = 0))
        assertEquals(PickerState.EMPTY, pickerState(networkAllowed = true, problem = ConnectionProblem.UPNP_OFF, rooms = 0))
    }

    @Test
    fun `the permission is the banner before any connection problem, info till it is refused`() {
        val banners = Permit.entries.associateWith { bannerOf(it, ConnectionProblem.UNREACHABLE, noReplyDismissed = false) }
        assertEquals(
            mapOf(
                Permit.UNASKED to Banner.LOCAL_NETWORK_ASK,
                Permit.REFUSED to Banner.LOCAL_NETWORK,
                Permit.REFUSED_FOR_GOOD to Banner.LOCAL_NETWORK_FOR_GOOD,
                Permit.ALLOWED to Banner.UNREACHABLE,
            ),
            banners,
        )
        assertEquals(Tone.INFO, Banner.LOCAL_NETWORK_ASK.tone)
    }

    @Test
    fun `each connection problem has its banner, and none without one`() {
        assertNull(bannerOf(Permit.ALLOWED, problem = null, noReplyDismissed = false))
        val banners = ConnectionProblem.entries.associateWith { bannerOf(Permit.ALLOWED, it, noReplyDismissed = false) }
        assertEquals(
            mapOf(
                ConnectionProblem.NO_WIFI to Banner.NO_WIFI,
                ConnectionProblem.UNREACHABLE to Banner.UNREACHABLE,
                ConnectionProblem.NOT_RESPONDING to Banner.NO_REPLY,
                ConnectionProblem.UPNP_OFF to Banner.UPNP_OFF,
            ),
            banners,
        )
    }

    @Test
    fun `only no reply can be put away, and it is a warning where the rest block as danger`() {
        assertNull(bannerOf(Permit.ALLOWED, problem = ConnectionProblem.NOT_RESPONDING, noReplyDismissed = true))
        assertEquals(Banner.UNREACHABLE, bannerOf(Permit.ALLOWED, problem = ConnectionProblem.UNREACHABLE, noReplyDismissed = true))
        assertEquals(listOf(Banner.NO_REPLY), Banner.entries.filter { it.dismissible })
        assertEquals(listOf(Banner.LOCAL_NETWORK_ASK, Banner.NO_REPLY), Banner.entries.filter { it.tone != Tone.DANGER })
    }

    @Test
    fun `a permission granted is allowed whatever was kept, and refused for good outranks a refusal`() {
        for (refused in listOf(false, true)) for (forGood in listOf(false, true)) {
            assertEquals(Permit.ALLOWED, permitOf(granted = true, refused = refused, forGood = forGood))
        }
        assertEquals(Permit.REFUSED_FOR_GOOD, permitOf(granted = false, refused = true, forGood = true))
        assertEquals(Permit.REFUSED_FOR_GOOD, permitOf(granted = false, refused = false, forGood = true))
        assertEquals(Permit.REFUSED, permitOf(granted = false, refused = true, forGood = false))
    }

    @Test
    fun `an Only this time grant that has lapsed is asked for again, with the words that come first`() {
        // It was granted, so nothing was refused or kept; now it is not granted.
        assertEquals(Permit.UNASKED, permitOf(granted = false, refused = false, forGood = false))
        // Asking again: granted, or refused with Android still willing to ask.
        assertEquals(Permit.ALLOWED, outcomeOf(granted = true, rationaleAfter = false))
        assertEquals(Permit.REFUSED, outcomeOf(granted = false, rationaleAfter = true))
    }

    @Test
    fun `a request refused with no rationale after it is refused for good`() {
        assertEquals(Permit.REFUSED_FOR_GOOD, outcomeOf(granted = false, rationaleAfter = false))
        assertEquals(Permit.ALLOWED, outcomeOf(granted = true, rationaleAfter = true))
    }

    @Test
    fun `a press still asks first, so a reset to Ask every time is asked at once and App info opens only without asking`() {
        // Refused for good before; reset in App info, Android asks, and the answer decides.
        assertFalse(opensAppInfo(outcomeOf(granted = true, rationaleAfter = false), wasForGood = true))
        assertFalse(opensAppInfo(outcomeOf(granted = false, rationaleAfter = true), wasForGood = true))
        // Still refused for good: Android answers without asking, so App info is the way back.
        assertTrue(opensAppInfo(outcomeOf(granted = false, rationaleAfter = false), wasForGood = true))
        // Refused for good for the first time: the banner offers App info, and opens nothing yet.
        assertFalse(opensAppInfo(Permit.REFUSED_FOR_GOOD, wasForGood = false))
    }

    @Test
    fun `the microphone's line comes first, then the last cast's failure or a cast called off`() {
        for (problem in CastProblem.entries + null) {
            assertEquals(CastLine.MICROPHONE_FOR_GOOD, castLineOf(Permit.REFUSED_FOR_GOOD, problem))
            assertEquals(CastLine.MICROPHONE_REFUSED, castLineOf(Permit.REFUSED, problem))
        }
        assertEquals(CastLine.CAST_FAILED, castLineOf(Permit.ALLOWED, CastProblem.CAST_FAILED))
        assertEquals(CastLine.PLAYBACK_FAILED, castLineOf(Permit.ALLOWED, CastProblem.PLAYBACK_FAILED))
        assertEquals(CastLine.ROOM_NOT_ANSWERING, castLineOf(Permit.ALLOWED, CastProblem.ROOM_NOT_ANSWERING))
        assertEquals(CastLine.CALLED_OFF, castLineOf(Permit.ALLOWED, CastProblem.CALLED_OFF))
        assertNull(castLineOf(Permit.ALLOWED, null))
    }

    @Test
    fun `what Android is about to ask shows while the microphone has not been asked for`() {
        for (problem in CastProblem.entries + null) assertEquals(CastLine.ASKS, castLineOf(Permit.UNASKED, problem))
    }

    @Test
    fun `Cast reads Allow and cast while the microphone is missing, whichever line shows`() {
        for (microphone in Permit.entries - Permit.ALLOWED) for (ready in listOf(false, true)) {
            assertEquals(CastLabel.ALLOW, castLabelOf(starting = false, microphone = microphone, ready = ready))
        }
        assertEquals(CastLabel.CAST_TO, castLabelOf(starting = false, microphone = Permit.ALLOWED, ready = true))
        assertEquals(CastLabel.CAST, castLabelOf(starting = false, microphone = Permit.ALLOWED, ready = false))
        assertEquals(CastLabel.STARTING, castLabelOf(starting = true, microphone = Permit.ALLOWED, ready = true))
    }

    @Test
    fun `Cast is ready only with the rooms listed and one of them chosen`() {
        assertTrue(castReady(PickerState.READY, chosen = 1))
        assertFalse(castReady(PickerState.READY, chosen = 0))
        for (state in PickerState.entries - PickerState.READY) assertFalse(castReady(state, chosen = 2))
    }

    @Test
    fun `a cast that never played or was called off is said on the bar's line, and one that played and ended gets the Toast`() {
        val toast = CastProblem.entries.filter(::endsInToast)
        assertEquals(CastProblem.entries - CastProblem.CAST_FAILED - CastProblem.PLAYBACK_FAILED - CastProblem.ROOM_NOT_ANSWERING - CastProblem.CALLED_OFF, toast)
    }

    @Test
    fun `a room that did not join or still plays is danger, one gone unasked a warning, and the rest news`() {
        assertEquals(Tone.DANGER, noteTone(CastNote.JoinFailed(listOf(kitchen))))
        assertEquals(Tone.DANGER, noteTone(CastNote.StillPlaying(kitchen)))
        val warned = LeftReason.entries.filter { noteTone(CastNote.Left(kitchen, it)) == Tone.WARNING }
        assertEquals(listOf(LeftReason.SPEAKER_STOPPED, LeftReason.LOST, LeftReason.MOVE_FAILED), warned)
        for (reason in LeftReason.entries - warned) assertEquals(Tone.INFO, noteTone(CastNote.Left(kitchen, reason)))
        assertEquals(Tone.INFO, noteTone(CastNote.Removed(kitchen, null)))
        assertEquals(Tone.WARNING, noteTone(CastNote.Moved))
    }

    @Test
    fun `a starting cast keeps the picker with Cast busy, and the live card waits for a room to play`() {
        assertEquals(CastView.PICKER, castView(CastPhase.IDLE))
        assertEquals(CastView.STARTING, castView(CastPhase.STARTING))
        assertEquals(CastView.LIVE, castView(CastPhase.PLAYING))
    }

    private fun live(rooms: List<ChosenRoom>, joining: List<ChosenRoom> = emptyList(), add: AddRooms? = null, expanded: Boolean = false) =
        LiveInputs(CastState(CastPhase.PLAYING, rooms, joining), CastLevels(), expanded, add)

    @Test
    fun `while the add list shuts the card keeps its rooms and the list it showed`() {
        val office = ChosenRoom("O", "Office", "10.0.0.3")
        val list = AddRooms(open = true, rooms = listOf(Room("O", "Office", "10.0.0.3")), chosen = listOf("O"), leaving = null)
        val open = live(listOf(kitchen), add = list)
        // "Add 1 room": the list shuts, Office starts joining and nothing is left to add.
        val now = live(listOf(kitchen), joining = listOf(office), add = null, expanded = true)
        val shutting = liveWhileAddShuts(open, now, shutting = true)
        assertEquals(listOf(kitchen), shutting.cast.rooms)
        assertTrue(shutting.cast.joining.isEmpty())
        assertEquals(list.copy(open = false), shutting.add)
        assertTrue(shutting.expanded)
        // Held across the frames it shuts in, then the card takes the cast as it is.
        assertTrue(liveWhileAddShuts(shutting, now, shutting = true).cast.joining.isEmpty())
        val shut = liveWhileAddShuts(shutting, now, shutting = false)
        assertEquals(listOf(office), shut.cast.joining)
        assertNull(shut.add)
    }

    @Test
    fun `the cast's phase and line are never held`() {
        val list = AddRooms(open = true, rooms = emptyList(), chosen = emptyList(), leaving = null)
        val open = live(listOf(kitchen), add = list)
        val now = LiveInputs(CastState(CastPhase.PLAYING, listOf(kitchen), note = CastNote.StillPlaying(kitchen)), CastLevels(), false, list.copy(open = false))
        assertEquals(CastNote.StillPlaying(kitchen), liveWhileAddShuts(open, now, shutting = true).cast.note)
    }

    @Test
    fun `a playing cast says it has no sound until it has heard some`() {
        assertFalse(showsNoSound(CastState(CastPhase.STARTING)))
        assertTrue(showsNoSound(CastState(CastPhase.PLAYING)))
        assertFalse(showsNoSound(CastState(CastPhase.PLAYING, heard = true)))
        assertFalse(showsNoSound(CastState()))
    }
}
