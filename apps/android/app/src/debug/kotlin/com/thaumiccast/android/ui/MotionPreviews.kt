package com.thaumiccast.android.ui

import android.content.res.Configuration
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import com.thaumiccast.android.cast.CastLevel
import com.thaumiccast.android.cast.CastLevels
import com.thaumiccast.android.cast.CastNote
import com.thaumiccast.android.cast.CastPhase
import com.thaumiccast.android.cast.CastState
import com.thaumiccast.android.cast.StartLevels
import com.thaumiccast.android.core.ConnectionProblem
import com.thaumiccast.android.rooms.ChosenRoom
import com.thaumiccast.android.rooms.Room
import com.thaumiccast.android.settings.AppSettings
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsTheme
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.words
import kotlin.math.exp
import kotlin.math.sqrt

// Still frames of the app's motion, light and dark, for review without a phone:
// `android preview render` in apps/android/app. Each strip holds a change at 0, .25, .5, .75, 1.

private val frames = listOf(0f, 0.25f, 0.5f, 0.75f, 1f)

/** Light and dark, a strip of a phone's width. */
@Preview(name = "light", widthDp = 412)
@Preview(name = "dark", widthDp = 412, uiMode = Configuration.UI_MODE_NIGHT_YES)
annotation class Strip

/** Light and dark on a phone. */
@Preview(name = "light", widthDp = 412, heightDp = 915)
@Preview(name = "dark", widthDp = 412, heightDp = 915, uiMode = Configuration.UI_MODE_NIGHT_YES)
annotation class Phone

/** Each frame of a change, captioned with how far through it is. */
@Composable
private fun Frames(frame: @Composable (Float) -> Unit) = DsTheme {
    Column(Modifier.background(LocalDsColors.current.ground).padding(vertical = DsSpace.s3), verticalArrangement = Arrangement.spacedBy(DsSpace.s2)) {
        for (t in frames) {
            BasicText("t = $t", Modifier.padding(horizontal = DsSpace.s5), style = body(DsType.text2, LocalDsColors.current.onSurfaceVariant))
            frame(t)
        }
    }
}

/** Cast going busy as a cast starts: its words take turns, and it keeps its size. */
@Strip @Composable fun CastGoesBusy() = Frames { t ->
    CompositionLocalProvider(LocalTurnStill provides TurnStill(ButtonFace("Cast to 2 rooms", ButtonStatus.IDLE, null), t)) {
        Box(Modifier.background(LocalDsColors.current.surface).padding(DsSpace.s5)) {
            DsButton("Starting…", {}, Modifier.fillMaxWidth(), status = ButtonStatus.BUSY)
        }
    }
}

private val rooms = listOf(
    Room("K", "Kitchen", "10.0.0.2", volume = 12),
    Room("O", "Office", "10.0.0.3", volume = 44),
    Room("L", "Living Room", "10.0.0.4", volume = 60),
)

/** The main screen and Settings [p] of the way to Settings, as opening it or a back gesture shows them. */
@Composable
private fun Swap(p: Float, open: Boolean = true, rtl: Boolean = false) = DsTheme {
    Directed(rtl) {
        ScreenSwap(
            progress = { p },
            open = open,
            main = { CastScreen(rooms, listOf("K", "O"), CastState(), CastLevels(), Permit.ALLOWED, Permit.ALLOWED, null, false, 30, false, null, None) },
            settings = { SettingsScreen(AppSettings(), "0.1.0", listOf("192.168.1.40"), null, {}, {}, {}) },
            arrived = false,
        )
    }
}

@Phone @Composable fun SwapAt25() = Swap(0.25f)
@Phone @Composable fun SwapAt50() = Swap(0.5f)
@Phone @Composable fun SwapAt75() = Swap(0.75f)
@Phone @Composable fun SwapAt50Rtl() = Swap(0.5f, rtl = true)

/** A back gesture 30 % of the way: Settings follows the finger, the main screen shows behind. */
@Phone @Composable fun SwapBack30() = Swap(0.7f)

/**
 * The tour [p] of the way from Sound to Ready, as Carry on or a back gesture shows it: the header,
 * the Card's frame and the bar stay; the step, the pill and Skip move.
 */
@Composable
private fun TourSwap(p: Float, rtl: Boolean = false) =
    Tour(OnboardingStep.READY, Permit.ALLOWED, Permit.REFUSED, rtl, from = OnboardingStep.SOUND, p = p)

@Phone @Composable fun TourSwapAt20() = TourSwap(0.2f)
@Phone @Composable fun TourSwapAt50() = TourSwap(0.5f)
@Phone @Composable fun TourSwapAt80() = TourSwap(0.8f)
@Phone @Composable fun TourSwapAt50Rtl() = TourSwap(0.5f, rtl = true)

private val playing = CastState(
    CastPhase.PLAYING,
    listOf(ChosenRoom("K", "Kitchen", "10.0.0.2"), ChosenRoom("O", "Office", "10.0.0.3")),
    heard = true,
)

/** The main screen [p] of the way through the cast change, [starting] or stopping (one light phone). */
@Composable
private fun Change(p: Float, starting: Boolean = true) = DsTheme {
    CompositionLocalProvider(LocalCastStill provides CastStill(p, starting)) {
        CastScreen(rooms, listOf("K", "O"), playing, CastLevels(), Permit.ALLOWED, Permit.ALLOWED, null, false, 30, false, null, None)
    }
}

/** One phone, light. */
@Preview(name = "light", widthDp = 412, heightDp = 760)
annotation class Still

@Still @Composable fun CastStart00() = Change(0f)
@Still @Composable fun CastStart15() = Change(0.15f)
@Still @Composable fun CastStart30() = Change(0.30f)
@Still @Composable fun CastStart50() = Change(0.50f)
@Still @Composable fun CastStart70() = Change(0.70f)
@Still @Composable fun CastStart90() = Change(0.90f)
@Still @Composable fun CastStart100() = Change(1f)
@Still @Composable fun CastStop85() = Change(0.85f, starting = false)
@Still @Composable fun CastStop60() = Change(0.60f, starting = false)
@Still @Composable fun CastStop35() = Change(0.35f, starting = false)
@Still @Composable fun CastStop10() = Change(0.10f, starting = false)

private val more = rooms + listOf("Bathroom", "Bedroom", "Patio").mapIndexed { i, name -> Room("R$i", name, "10.0.1.$i", volume = 20 + i * 5) }
private val kitchen = ChosenRoom("K", "Kitchen", "10.0.0.2")
private val office = ChosenRoom("O", "Office", "10.0.0.3")

/**
 * The live card with one room, its add list [p] of the way open ([open]) or shut: the list, the
 * chevron and the bar at the end move on the one progress.
 */
@Composable
private fun AddFold(p: Float, open: Boolean = true) = DsTheme {
    CompositionLocalProvider(LocalFoldStill provides FoldStill(ADD_FOLD, p)) {
        CastScreen(
            more, listOf("K"), CastState(CastPhase.PLAYING, listOf(kitchen), heard = true),
            CastLevels(listOf(CastLevel("10.0.0.2", 12)), CastLevel("10.0.0.2", 12)),
            Permit.ALLOWED, Permit.ALLOWED, null, false, 30, false, if (open) adding(more.drop(1), "O") else AddRooms(false, more.drop(1), emptyList(), null), None,
        )
    }
}

@Still @Composable fun AddOpen00() = AddFold(0f)
@Still @Composable fun AddOpen25() = AddFold(0.25f)
@Still @Composable fun AddOpen50() = AddFold(0.5f)
@Still @Composable fun AddOpen75() = AddFold(0.75f)
@Still @Composable fun AddOpen100() = AddFold(1f)
@Still @Composable fun AddShut85() = AddFold(0.85f, open = false)
@Still @Composable fun AddShut50() = AddFold(0.5f, open = false)

/** The live card with two rooms, its rooms fold [p] of the way open ([open]) or shut. */
@Composable
private fun RoomsFold(p: Float, open: Boolean = true) = DsTheme {
    CompositionLocalProvider(LocalFoldStill provides FoldStill(ROOMS_FOLD, p)) {
        CastScreen(
            more, listOf("K", "O"), CastState(CastPhase.PLAYING, listOf(kitchen, office), heard = true),
            CastLevels(listOf(CastLevel("10.0.0.2", 12), CastLevel("10.0.0.3", 44)), CastLevel(volume = 28)),
            Permit.ALLOWED, Permit.ALLOWED, null, false, 30, open, AddRooms(false, more.drop(2), emptyList(), null), None,
        )
    }
}

@Still @Composable fun RoomsOpen00() = RoomsFold(0f)
@Still @Composable fun RoomsOpen25() = RoomsFold(0.25f)
@Still @Composable fun RoomsOpen50() = RoomsFold(0.5f)
@Still @Composable fun RoomsOpen75() = RoomsFold(0.75f)
@Still @Composable fun RoomsOpen100() = RoomsFold(1f)
@Still @Composable fun RoomsShut85() = RoomsFold(0.85f, open = false)
@Still @Composable fun RoomsShut50() = RoomsFold(0.5f, open = false)

/**
 * A room's start level [p] of the way open ([open]) or shut: the slider's room, its fade and the
 * arrow move on the one progress. One room, as the frame holds every row's fold.
 */
@Composable
private fun StartFold(p: Float, open: Boolean = true) = DsTheme {
    CompositionLocalProvider(LocalFoldStill provides FoldStill(START_FOLD, p)) {
        CastScreen(
            rooms.takeLast(1), listOf("L"), CastState(), CastLevels(), Permit.ALLOWED, Permit.ALLOWED, null, false, 30, false, null, None,
            starts = StartLevels(open = if (open) listOf("L") else emptyList()),
        )
    }
}

@Still @Composable fun StartOpen00() = StartFold(0f)
@Still @Composable fun StartOpen25() = StartFold(0.25f)
@Still @Composable fun StartOpen50() = StartFold(0.5f)
@Still @Composable fun StartOpen75() = StartFold(0.75f)
@Still @Composable fun StartOpen100() = StartFold(1f)
@Still @Composable fun StartShut85() = StartFold(0.85f, open = false)
@Still @Composable fun StartShut50() = StartFold(0.5f, open = false)

/** How far a critically damped spring of [stiffness] has come [ms] after it starts, from rest. */
private fun springAt(stiffness: Float, ms: Int): Float {
    val wt = sqrt(stiffness) * ms / 1000f
    return 1 - (1 + wt) * exp(-wt)
}

/** An arrival's progress [ms] in (`SPRING_SPATIAL`). */
private fun arrivalAt(ms: Int) = springAt(DsMotion.SPRING_SPATIAL, ms)

/**
 * The idle screen with three rooms, with arrivals timed as [name] [ms] into their change from
 * [before]; with [unfills], the Card's fill eases from filling to fitting on the cast change's
 * spring over the same time.
 */
@Composable
private fun Arriving(
    name: String,
    ms: Int,
    before: List<Any>,
    found: List<Room> = rooms,
    problem: ConnectionProblem? = null,
    unfills: Boolean = false,
) = DsTheme {
    CompositionLocalProvider(
        LocalPresenceStill provides PresenceStill(name, arrivalAt(ms), before),
        LocalFillStill provides (1 - springAt(DsMotion.SPRING_CHANGE, ms)).takeIf { unfills },
    ) {
        CastScreen(found, listOf("K", "O"), CastState(), CastLevels(), Permit.ALLOWED, Permit.ALLOWED, problem, false, 30, false, null, None)
    }
}

/** "No reply from the speakers" arriving over the picker's Card, which glides down. */
@Composable
private fun BannerIn(ms: Int) = Arriving(BANNER, ms, emptyList(), problem = ConnectionProblem.NOT_RESPONDING)

@Still @Composable fun BannerIn000() = BannerIn(0)
@Still @Composable fun BannerIn033() = BannerIn(33)
@Still @Composable fun BannerIn067() = BannerIn(67)
@Still @Composable fun BannerIn100() = BannerIn(100)
@Still @Composable fun BannerIn150() = BannerIn(150)
@Still @Composable fun BannerIn300() = BannerIn(300)

/** Three rooms found while the picker searched: the EmptyState gives way, and the filled Card shrinks to the rows. */
@Composable
private fun RoomsIn(ms: Int) =
    Arriving(ROOM_ROWS, ms, listOf(PickerItem.Wait(PickerWait(EmptyKind.SEARCHING, words().roomsLooking))), unfills = true)

@Still @Composable fun RoomsIn000() = RoomsIn(0)
@Still @Composable fun RoomsIn033() = RoomsIn(33)
@Still @Composable fun RoomsIn067() = RoomsIn(67)
@Still @Composable fun RoomsIn100() = RoomsIn(100)
@Still @Composable fun RoomsIn150() = RoomsIn(150)
@Still @Composable fun RoomsIn300() = RoomsIn(300)

/** Office going from the picker: its row closes and the row under it glides up. */
@Composable
private fun RoomOut(ms: Int) = Arriving(
    ROOM_ROWS, ms, rooms.map(PickerItem::Row), found = rooms.filter { it.id != "O" },
)

@Still @Composable fun RoomOut000() = RoomOut(0)
@Still @Composable fun RoomOut033() = RoomOut(33)
@Still @Composable fun RoomOut067() = RoomOut(67)
@Still @Composable fun RoomOut100() = RoomOut(100)
@Still @Composable fun RoomOut150() = RoomOut(150)
@Still @Composable fun RoomOut300() = RoomOut(300)

/** The Toast after Office is removed: it rises in as its room opens at the end of the screen. */
@Composable
private fun ToastIn(ms: Int) = DsTheme {
    CompositionLocalProvider(LocalPresenceStill provides PresenceStill(TOAST, arrivalAt(ms), emptyList())) {
        CastScreen(
            more, listOf("K"), CastState(CastPhase.PLAYING, listOf(kitchen), heard = true, note = CastNote.Removed(office, 44)),
            CastLevels(listOf(CastLevel("10.0.0.2", 12)), CastLevel("10.0.0.2", 12)),
            Permit.ALLOWED, Permit.ALLOWED, null, false, 30, false, AddRooms(false, more.drop(1), emptyList(), null), None,
        )
    }
}

@Still @Composable fun ToastIn000() = ToastIn(0)
@Still @Composable fun ToastIn033() = ToastIn(33)
@Still @Composable fun ToastIn067() = ToastIn(67)
@Still @Composable fun ToastIn100() = ToastIn(100)
@Still @Composable fun ToastIn150() = ToastIn(150)
@Still @Composable fun ToastIn300() = ToastIn(300)
