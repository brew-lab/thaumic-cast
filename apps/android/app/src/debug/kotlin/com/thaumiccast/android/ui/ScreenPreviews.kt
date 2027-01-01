package com.thaumiccast.android.ui

import android.content.res.Configuration
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalLocale
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.LayoutDirection
import com.thaumiccast.android.cast.CastLevel
import com.thaumiccast.android.cast.CastLevels
import com.thaumiccast.android.cast.CastNote
import com.thaumiccast.android.cast.CastPhase
import com.thaumiccast.android.cast.CastProblem
import com.thaumiccast.android.cast.CastState
import com.thaumiccast.android.cast.LeftReason
import com.thaumiccast.android.core.ConnectionProblem
import com.thaumiccast.android.rooms.ChosenRoom
import com.thaumiccast.android.rooms.Room
import com.thaumiccast.android.rooms.SetView
import com.thaumiccast.android.settings.AppSettings
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsTheme
import com.thaumiccast.android.ui.theme.MorphShape
import com.thaumiccast.android.words

// The main screen in each of its states, and the settings, light and dark, with made-up rooms and
// casts, for review without a phone: `android preview render` in apps/android/app.

/** Light and dark on a phone (portrait only). */
@Preview(name = "light", widthDp = 412, heightDp = 915)
@Preview(name = "dark", widthDp = 412, heightDp = 915, uiMode = Configuration.UI_MODE_NIGHT_YES)
annotation class Screen

/** A shorter phone, where ten rooms run past the screen's end. */
@Preview(name = "light", widthDp = 412, heightDp = 560)
@Preview(name = "dark", widthDp = 412, heightDp = 560, uiMode = Configuration.UI_MODE_NIGHT_YES)
annotation class ShortScreen

/**
 * The narrowest common phone, 360 dp, light and dark, and with Android's font size at 1.3: where
 * room rows, the fold's summary, notices and the bar's actions first run short of room.
 */
@Preview(name = "narrow light", widthDp = 360, heightDp = 800)
@Preview(name = "narrow dark", widthDp = 360, heightDp = 800, uiMode = Configuration.UI_MODE_NIGHT_YES)
@Preview(name = "narrow large", widthDp = 360, heightDp = 800, fontScale = 1.3f)
annotation class Narrow

internal object None : CastActions {
    override fun toggle(room: Room) = Unit
    override fun chooseSet(set: SetView) = Unit
    override fun saveSet(name: String) = true
    override fun chooseLowDelay(on: Boolean) = Unit
    override fun cast() = Unit
    override fun stop() = Unit
    override fun undo(removed: CastNote.Removed) = Unit
    override fun dismiss() = Unit
    override fun dismissNote(note: CastNote) = Unit
    override fun dismissEnded() = Unit
    override fun dismissNoReply() = Unit
    override fun allowNetwork() = Unit
    override fun openAppInfo() = Unit
    override fun openSettings() = Unit
    override fun addTile() = Unit
    override fun dismissTileOffer() = Unit
    override fun tileOfferSeen() = Unit
    override fun volume(ip: String?, volume: Int) = true
    override fun mute(ip: String?, muted: Boolean) = Unit
    override fun remove(room: ChosenRoom) = Unit
    override fun fold(open: Boolean) = Unit
    override fun openAdd(open: Boolean) = Unit
    override fun toggleAdd(room: Room) = Unit
    override fun addChosen() = Unit
}

/** The add list open on [rooms] with those [chosen] ticked, and the line that says what adding them does. */
@Composable
internal fun adding(rooms: List<Room>, vararg chosen: String): AddRooms =
    AddRooms(true, rooms, chosen.toList(), barLine(chosen.toList(), rooms, words(), LocalLocale.current.platformLocale))

private val three = listOf(
    Room("K", "Kitchen", "10.0.0.2", volume = 12),
    Room("O", "Office", "10.0.0.3", volume = 44, playing = true, groupedWith = listOf("Study")),
    Room("L", "Living Room", "10.0.0.4", volume = 60),
)
private val ten = three + listOf("Bathroom", "Bedroom", "Dining Room", "Garage", "Hall", "Patio", "Study")
    .mapIndexed { i, name -> Room("R$i", name, "10.0.1.$i", volume = 20 + i * 5) }
private val k = ChosenRoom("K", "Kitchen", "10.0.0.2")
private val o = ChosenRoom("O", "Office", "10.0.0.3")
private val l = ChosenRoom("L", "Living Room", "10.0.0.4")
private val one = CastLevels(listOf(CastLevel("10.0.0.2", 12)), CastLevel("10.0.0.2", 12))
private val two = CastLevels(listOf(CastLevel("10.0.0.2", 12), CastLevel("10.0.0.3", 44)), CastLevel(volume = 28))
private val live2 = CastState(CastPhase.PLAYING, listOf(k, o), heard = true)

@Composable
private fun Show(
    rooms: List<Room> = three,
    chosen: List<String> = listOf("K", "O"),
    cast: CastState = CastState(),
    levels: CastLevels = CastLevels(),
    network: Permit = Permit.ALLOWED,
    microphone: Permit = Permit.ALLOWED,
    problem: ConnectionProblem? = null,
    expanded: Boolean = false,
    add: AddRooms? = null,
    tileOffer: Boolean = false,
    lowDelay: Boolean? = null,
) = DsTheme { CastScreen(rooms, chosen, cast, levels, network, microphone, problem, false, 30, expanded, add, None, tileOffer = tileOffer, lowDelay = lowDelay) }

@Screen @Narrow @Composable fun Idle3() = Show()
@Screen @Composable fun IdleNoneChosen() = Show(chosen = emptyList())
@ShortScreen @Composable fun Idle10() = Show(ten)
@Screen @Composable fun Starting() = Show(cast = CastState(CastPhase.STARTING, joining = listOf(k, o)))
@Screen @Composable fun Live1() = Show(cast = CastState(CastPhase.PLAYING, listOf(k), heard = true), levels = one, add = AddRooms(false, three.drop(1), emptyList(), null))
@Screen @Composable fun NoSound() = Show(cast = CastState(CastPhase.PLAYING, listOf(k)), levels = one, add = AddRooms(false, three.drop(1), emptyList(), null))
@Screen @Narrow @Composable fun LiveMany() = Show(
    cast = CastState(CastPhase.PLAYING, listOf(k, o), joining = listOf(l), heard = true),
    levels = two,
    expanded = true,
    add = adding(ten.drop(3).take(3), "R0"),
)
// A room added to a one-room cast: while it joins, then once it has joined, shut and open.
private val joinOne = CastState(CastPhase.PLAYING, listOf(k), joining = listOf(o), heard = true)
private val addLiving = AddRooms(false, listOf(three[2]), emptyList(), null)
@Screen @Composable fun JoinOne() = Show(cast = joinOne, levels = one, add = addLiving)
@Screen @Composable fun JoinOneOpen() = Show(cast = joinOne, levels = one, expanded = true, add = addLiving)
@Screen @Composable fun JoinedOne() = Show(cast = live2, levels = two, add = addLiving)
@Screen @Composable fun JoinedOneOpen() = Show(cast = live2, levels = two, expanded = true, add = addLiving)
@Screen @Composable fun LiveLeft() = Show(cast = live2.copy(note = CastNote.Left(l, LeftReason.SOURCE_CHANGED)), levels = two)
@Screen @Composable fun LiveLost() = Show(cast = live2.copy(note = CastNote.Left(l, LeftReason.LOST)), levels = two)
@Screen @Narrow @Composable fun LiveMoveFailed() = Show(cast = live2.copy(note = CastNote.Left(l, LeftReason.MOVE_FAILED)), levels = two)
@Screen @Narrow @Composable fun LiveMoved() = Show(cast = live2.copy(note = CastNote.Moved), levels = two)
@Screen @Narrow @Composable fun LiveJoinFailed() = Show(cast = live2.copy(note = CastNote.JoinFailed(listOf(l))), levels = two)
@Screen @Composable fun LiveStillPlaying() = Show(cast = live2.copy(note = CastNote.StillPlaying(l)), levels = two)
@Screen @Narrow @Composable fun UndoToast() = Show(cast = live2.copy(note = CastNote.Removed(l, 20)), levels = two, add = AddRooms(false, listOf(three[2]), emptyList(), null))
@Screen @Composable fun ConnNoWifi() = Show(problem = ConnectionProblem.NO_WIFI)
@Screen @Composable fun ConnUnreachable() = Show(problem = ConnectionProblem.UNREACHABLE)
@Screen @Narrow @Composable fun ConnNoReply() = Show(problem = ConnectionProblem.NOT_RESPONDING)
@Screen @Composable fun ConnUpnpOff() = Show(problem = ConnectionProblem.UPNP_OFF)
// A room's own reason ends a cast only in its last room, so it names one; `ended` names them all.
@Composable private fun Ended(problem: CastProblem, rooms: List<ChosenRoom> = listOf(k)) = Show(cast = CastState(rooms = rooms, problem = problem))
@Screen @Composable fun EndCastFailed() = Ended(CastProblem.CAST_FAILED)
@Screen @Composable fun EndPlaybackFailed() = Ended(CastProblem.PLAYBACK_FAILED)
@Screen @Narrow @Composable fun EndNotAnswering() = Ended(CastProblem.ROOM_NOT_ANSWERING)
@Screen @Composable fun EndSourceChanged() = Ended(CastProblem.ROOM_SOURCE_CHANGED)
@Screen @Composable fun EndTakenOver() = Ended(CastProblem.ROOM_TAKEN_OVER)
@Screen @Composable fun EndRoomLost() = Ended(CastProblem.ROOM_LOST)
@Screen @Narrow @Composable fun EndMoveFailed() = Ended(CastProblem.ROOM_MOVE_FAILED)
@Screen @Composable fun EndNetworkLost() = Ended(CastProblem.NETWORK_LOST)
@Screen @Narrow @Composable fun EndRoomStopped() = Ended(CastProblem.ROOM_STOPPED, listOf(k, o))
@Screen @Composable fun EmptySearching() = Show(rooms = emptyList())
@Screen @Composable fun EmptyNoRooms() = Show(rooms = emptyList(), problem = ConnectionProblem.UNREACHABLE)
@Screen @Composable fun EmptyUpnpOff() = Show(rooms = emptyList(), problem = ConnectionProblem.UPNP_OFF)
@Screen @Composable fun EmptyOffline() = Show(rooms = emptyList(), problem = ConnectionProblem.NO_WIFI)
// Before each permission is asked for, once refused, and once refused for good; a cast called off.
@Screen @Narrow @Composable fun AskFirst() = Show(rooms = emptyList(), network = Permit.UNASKED, microphone = Permit.UNASKED)
@Screen @Composable fun NoPermission() = Show(rooms = emptyList(), network = Permit.REFUSED)
@Screen @Composable fun NoPermissionForGood() = Show(rooms = emptyList(), network = Permit.REFUSED_FOR_GOOD)
@Screen @Narrow @Composable fun AskSound() = Show(microphone = Permit.UNASKED)
@Screen @Composable fun NoMicrophone() = Show(microphone = Permit.REFUSED)
@Screen @Narrow @Composable fun NoMicrophoneForGood() = Show(microphone = Permit.REFUSED_FOR_GOOD)
@Screen @Composable fun CalledOff() = Ended(CastProblem.CALLED_OFF, emptyList())
// The Quick Settings tile's offer, once the first cast plays.
@Screen @Narrow @Composable fun TileOffer() = Show(cast = live2, levels = two, tileOffer = true)

// Low delay chosen for the next cast, beside Cast: on, off, with no room chosen, as the cast starts,
// and while the cast that has it plays.
private val quiet = listOf("K", "L")
@Screen @Narrow @SmallestLargeText @Composable fun LowDelayOn() = Show(chosen = quiet, lowDelay = true)
@Screen @Composable fun LowDelayOff() = Show(chosen = quiet, lowDelay = false)
@Screen @Composable fun LowDelayNoneChosen() = Show(chosen = emptyList(), lowDelay = true)
@Screen @Composable fun LowDelayOffNoneChosen() = Show(chosen = emptyList(), lowDelay = false)
@Screen @Composable fun LowDelayStarting() = Show(chosen = quiet, cast = CastState(CastPhase.STARTING, joining = listOf(k, l)), lowDelay = true)
@Preview(name = "rtl", widthDp = 412, heightDp = 560)
@Composable fun LowDelayOnRtl() = Directed(rtl = true) { LowDelayHint(on = true) }
@Screen @Narrow @Composable fun LiveLowDelay1() = Show(
    cast = CastState(CastPhase.PLAYING, listOf(k), heard = true, lowDelay = true),
    levels = one,
    add = AddRooms(false, three.drop(1), emptyList(), null),
)
@Screen @Narrow @Composable fun LiveLowDelay2() = Show(cast = live2.copy(lowDelay = true), levels = two, add = addLiving)
@Screen @Narrow @SmallestLargeText @Composable fun LiveLowDelayAdd() = Show(
    cast = live2.copy(lowDelay = true),
    levels = two,
    expanded = true,
    add = adding(ten.drop(3).take(3), "R0"),
)

/** The first room just chosen: Cast's words are still as narrow as "Cast", and the bar is as tall as at rest. */
@Composable
private fun FirstRoom(lowDelay: Boolean?) = CompositionLocalProvider(LocalTurnStill provides TurnStill(ButtonFace("Cast", ButtonStatus.IDLE, null), 0.1f)) {
    Show(chosen = listOf("L"), lowDelay = lowDelay)
}

@Screen @Composable fun FirstRoomChosen() = FirstRoom(lowDelay = null)
@Screen @Composable fun FirstRoomChosenLowDelay() = FirstRoom(lowDelay = true)

/** The bolt's hint over the bar, held as it is just before it goes. */
@Composable
private fun LowDelayHint(on: Boolean, rooms: List<Room> = three, ended: CastState = CastState()) =
    CompositionLocalProvider(LocalPresenceStill provides PresenceStill(HINT, 0f, listOf(on))) {
        Show(rooms = rooms, chosen = quiet, cast = ended, lowDelay = on)
    }

@Screen @Narrow @SmallestLargeText @Tablet @Composable fun LowDelayHintOn() = LowDelayHint(on = true)
@Screen @Composable fun LowDelayHintOff() = LowDelayHint(on = false)

// Over a line of several rows, over a failure, and over a Toast, none of whose words it covers.
private val busy = listOf(
    Room("K", "Kitchen", "10.0.0.2", volume = 12, groupedWith = listOf("Patio"), playing = true, coordinatorId = "K"),
    Room("L", "Living Room", "10.0.0.4", volume = 60, playing = true),
    Room("P", "Patio", "10.0.0.5", volume = 41, groupedWith = listOf("Kitchen"), playing = true, coordinatorId = "K"),
)
@Screen @Composable fun LowDelayHintWarning() = LowDelayHint(on = false, rooms = busy)
@Screen @Composable fun LowDelayHintFailure() = LowDelayHint(on = true, ended = CastState(rooms = listOf(k), problem = CastProblem.PLAYBACK_FAILED))
@Screen @Composable fun LowDelayHintToast() = LowDelayHint(on = true, ended = CastState(rooms = listOf(k), problem = CastProblem.ROOM_STOPPED))

// The first-run tour's steps on Android 17, before and after each refusal, its bar stacked at
// twice the font size, right to left, and its dots round beside octagons, for the owner's choice.
internal object NoTour : OnboardingActions {
    override fun allowNetwork() = Unit
    override fun allowSound() = Unit
    override fun finish() = Unit
}

private val tour = listOf(OnboardingStep.WELCOME, OnboardingStep.NETWORK, OnboardingStep.SOUND, OnboardingStep.READY)

/** Lays [content] out right to left while [rtl]. */
@Composable
internal fun Directed(rtl: Boolean, content: @Composable () -> Unit) =
    CompositionLocalProvider(LocalLayoutDirection provides if (rtl) LayoutDirection.Rtl else LayoutDirection.Ltr, content = content)

/**
 * The tour on [step], [rtl] or not, its dots octagons while [octagon]: at rest, or [p] of the way
 * there from the step before it, [from], as Carry on or a back gesture shows it.
 */
@Composable
internal fun Tour(
    step: OnboardingStep,
    network: Permit = Permit.UNASKED,
    microphone: Permit = Permit.UNASKED,
    rtl: Boolean = false,
    octagon: Boolean = false,
    from: OnboardingStep = step,
    p: Float = 0f,
) = DsTheme {
    Directed(rtl) {
        CompositionLocalProvider(LocalStepDot provides if (octagon) octagonDot else LocalStepDot.current) {
            val at = tour.indexOf(step)
            TourPage(tour, at, tour.indexOf(from), at, { p }, from == step, network, microphone, NoTour, {}, null)
        }
    }
}

/**
 * An octagon dot, for the owner's comparison with the round ones only: the bevel the small
 * controls morph to on focus and press (`--shape-bevel-small`, the checkbox's), at its full morph.
 */
private val octagonDot: StepDot = { at, size, filled, fill, ring, stroke ->
    val hair = stroke.width
    val octagon = MorphShape(DsShape.radiusPressed, DsShape.shapeBevelSmall, 1f)
    if (filled < 1f) {
        translate(at.x + hair / 2, at.y + hair / 2) {
            drawOutline(octagon.createOutline(Size(size.width - hair, size.height - hair), layoutDirection, this), ring, 1 - filled, stroke)
        }
    }
    if (filled > 0f) translate(at.x, at.y) { drawOutline(octagon.createOutline(size, layoutDirection, this), fill, filled) }
}

@Preview(name = "largest", widthDp = 360, heightDp = 800, fontScale = 2f)
annotation class LargeText

/** The narrowest phone at twice the font size, where a title wraps and Ready scrolls. */
@Preview(name = "smallest largest", widthDp = 320, heightDp = 640, fontScale = 2f)
annotation class SmallestLargeText

@Screen @Narrow @LargeText @Composable fun TourWelcome() = Tour(OnboardingStep.WELCOME)
@Screen @Narrow @Composable fun TourNetwork() = Tour(OnboardingStep.NETWORK)
@Screen @Composable fun TourNetworkRefused() = Tour(OnboardingStep.NETWORK, network = Permit.REFUSED)
@Screen @Narrow @LargeText @Composable fun TourSound() = Tour(OnboardingStep.SOUND, network = Permit.ALLOWED)
@Screen @Composable fun TourSoundForGood() = Tour(OnboardingStep.SOUND, network = Permit.ALLOWED, microphone = Permit.REFUSED_FOR_GOOD)
@Screen @Narrow @Composable fun TourReady() = Tour(OnboardingStep.READY, network = Permit.ALLOWED, microphone = Permit.ALLOWED)
@Screen @Composable fun TourReadyMissing() = Tour(OnboardingStep.READY, network = Permit.ALLOWED, microphone = Permit.REFUSED)
@Screen @SmallestLargeText @Composable fun TourReadyBothMissing() = Tour(OnboardingStep.READY, network = Permit.REFUSED, microphone = Permit.REFUSED)
@Screen @Composable fun TourNetworkRtl() = Tour(OnboardingStep.NETWORK, rtl = true)
@Screen @Composable fun TourReadyMissingRtl() = Tour(OnboardingStep.READY, network = Permit.ALLOWED, microphone = Permit.REFUSED, rtl = true)

// Round dots (built) and octagon dots (the owner's comparison only), on the same step.
@Screen @Composable fun TourDotsRound() = Tour(OnboardingStep.SOUND, network = Permit.ALLOWED)
@Screen @Composable fun TourDotsOctagon() = Tour(OnboardingStep.SOUND, network = Permit.ALLOWED, octagon = true)

/** The settings, with a speaker added by hand. */
@Screen @Narrow @LargeText @Composable fun SettingsPage() = DsTheme {
    SettingsScreen(AppSettings(), "0.1.0", listOf("192.168.1.40"), null, {}, {}, {}, onIntroduction = {})
}

/** Speaker head start changed while a cast plays. */
@Screen @Narrow @Composable fun SettingsHeadStartWaits() = DsTheme {
    SettingsScreen(AppSettings(headStartMs = 1000), "0.1.0", emptyList(), null, {}, {}, {}, castHeadStartMs = 500)
}
