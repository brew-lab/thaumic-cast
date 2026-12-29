package com.thaumiccast.android.ui

import android.content.res.Configuration
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.LayoutDirection
import com.thaumiccast.android.cast.CastLevel
import com.thaumiccast.android.cast.CastLevels
import com.thaumiccast.android.cast.CastPhase
import com.thaumiccast.android.cast.CastState
import com.thaumiccast.android.cast.StartLevels
import com.thaumiccast.android.rooms.ChosenRoom
import com.thaumiccast.android.rooms.Room
import com.thaumiccast.android.rooms.RoomSets
import com.thaumiccast.android.ui.theme.DsTheme

// The room rows (M-roomrow), for review without a phone: `android preview render` in
// apps/android/app. A picker's row in every state, not chosen, chosen and with its start level
// open; the same rooms quiet and busy at each width and text size, where no row may differ in
// place or height; then the screens a cast goes through, from choosing a room to adding one.

/** Light and dark, a list at a phone's width. */
@Preview(name = "light", widthDp = 412)
@Preview(name = "dark", widthDp = 412, uiMode = Configuration.UI_MODE_NIGHT_YES)
annotation class RowList

/** The two common widths at 100 % and up to Android's 200 % text, where the narrowest phone has "In use" on a line of its own. */
@Preview(name = "412", widthDp = 412)
@Preview(name = "360", widthDp = 360, uiMode = Configuration.UI_MODE_NIGHT_YES)
@Preview(name = "360 at 1.3", widthDp = 360, fontScale = 1.3f, uiMode = Configuration.UI_MODE_NIGHT_YES)
@Preview(name = "360 at 2", widthDp = 360, fontScale = 2f, uiMode = Configuration.UI_MODE_NIGHT_YES)
@Preview(name = "412 at 2", widthDp = 412, fontScale = 2f)
@Preview(name = "320 at 2", widthDp = 320, fontScale = 2f)
annotation class RowSizes

/** Each state a row can be in, by the name of its room. */
private val states = listOf(
    Room("quiet", "Quiet", "1", volume = 14),
    Room("loud", "Louder than the limit", "2", volume = 62),
    Room("set", "Set by hand", "3", volume = 14),
    Room("set-unknown", "Set by hand, level not known", "4"),
    Room("unknown", "Level not known yet", "5"),
    Room("fixed", "Fixed output", "6", volume = 100, fixed = true),
    Room("use", "In use", "7", volume = 14, playing = true),
    Room("use-loud", "In use and loud", "8", volume = 62, playing = true),
    Room("use-unknown", "In use, leading its group", "9", playing = true, groupedWith = listOf("Patio")),
    Room("use-fixed", "In use, fixed output", "10", fixed = true, playing = true),
    Room("grouped", "Grouped, nothing playing", "11", volume = 14, groupedWith = listOf("Patio")),
    Room("long", "The Old Conservatory at the Back of the House Beside the Kitchen", "12", volume = 9, playing = true),
)

@Composable
private fun States(chosen: Boolean, open: Boolean = false, limit: Int? = 30) = DsTheme {
    val ids = states.map { it.id }
    DsCard { RoomPicker(states, if (chosen) ids else emptyList(), limit, StartLevels(mapOf("set" to 40, "set-unknown" to 40), if (open) ids else emptyList()), {}) }
}

@RowList @Composable fun RowsNotChosen() = States(chosen = false)
@RowList @Composable fun RowsChosen() = States(chosen = true)
@RowList @Composable fun RowsOpen() = States(chosen = true, open = true)

/** With no limit a level that is not known gives the slider nowhere to start: it waits, "…". */
@RowList @Composable fun RowsOpenNoLimit() = States(chosen = true, open = true, limit = null)

private val quiet = listOf(
    Room("B", "Bathroom Upstairs Left", "1", volume = 14),
    Room("K", "Kitchen", "2", volume = 2),
    Room("L", "Living Room", "3", volume = 6),
    Room("O", "Office", "4", volume = 3),
    Room("U", "Upstairs Bathroom and Landing", "5", volume = 22),
    Room("X", "The Old Conservatory at the Back of the House Beside the Kitchen", "6", volume = 9),
)
private val busy = quiet.map {
    it.copy(playing = true, volume = if (it.id == "K") null else 100, groupedWith = listOf("Garden", "Patio"))
}

/** Rooms nobody uses, none chosen: every row at its place. */
@RowSizes @Composable fun RowsQuiet() = DsTheme { DsCard { RoomPicker(quiet, emptyList(), 30, StartLevels(), {}) } }

/** The same rooms, chosen, loud, grouped and in use: every row still there. */
@RowSizes @Composable fun RowsBusy() = DsTheme { DsCard { RoomPicker(busy, busy.map { it.id }, 30, StartLevels(), {}) } }

/** Right to left: the line's parts and its arrow turn. */
@RowList @Composable fun RowsBusyRtl() = DsTheme {
    CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Rtl) {
        DsCard { RoomPicker(busy, busy.map { it.id }, 30, StartLevels(open = listOf("L")), {}) }
    }
}

private val home = listOf(
    Room("B", "Bedroom", "1", volume = 14),
    Room("D", "Den", "2", volume = 9),
    Room("K", "Kitchen", "3", volume = 2),
    Room("L", "Living Room", "4", volume = 22),
    Room("O", "Office", "5", volume = 6),
)

/** Someone plays in the Living Room. */
private val taken = home.map { if (it.id == "L") it.copy(playing = true, volume = 41) else it }

/** And in the Kitchen, together with the Den. */
private val evening = taken.map {
    when (it.id) {
        "K" -> it.copy(playing = true, volume = null, groupedWith = listOf("Den"))
        "D" -> it.copy(playing = true, volume = 45, groupedWith = listOf("Kitchen"), coordinatorId = "K")
        else -> it
    }
}
private val living = ChosenRoom("L", "Living Room", "4")
private val kitchen = ChosenRoom("K", "Kitchen", "3")
private val one = CastLevels(listOf(CastLevel("4", 30)), CastLevel("4", 30))
private val two = CastLevels(listOf(CastLevel("4", 30), CastLevel("3", 30)), CastLevel(volume = 30))

/** The picker with [chosen] ticked, each room set by hand in [starts]. */
@Composable
private fun Choosing(rooms: List<Room>, chosen: List<String>, starts: StartLevels = StartLevels(), cast: CastState = CastState()) = DsTheme {
    CastScreen(
        rooms, chosen, cast, CastLevels(), Permit.ALLOWED, Permit.ALLOWED, null, false, 30, false, null, None,
        roomSets = RoomSets(listOf(living)), starts = starts,
    )
}

/** The live card for [cast], its add list open with the room [toAdd] ticked when there is one. */
@Composable
private fun Casting(cast: CastState, levels: CastLevels, expanded: Boolean = true, toAdd: String? = null, rooms: List<Room> = home) = DsTheme {
    val others = rooms.filter { !cast.has(it.id) }
    val add = if (toAdd != null) adding(others, toAdd) else AddRooms(false, others, emptyList(), null)
    CastScreen(rooms, emptyList(), cast, levels, Permit.ALLOWED, Permit.ALLOWED, null, false, 30, expanded, add, None)
}

@Screen @Narrow @Composable fun ChooseReady() = Choosing(home, listOf("L"))
@Screen @Narrow @Composable fun ChooseTaken() = Choosing(taken, listOf("L"))
@Screen @Narrow @LargeText @Composable fun ChooseTwo() = Choosing(evening, listOf("L", "K"))
@Screen @Composable fun ChooseEverywhere() = Choosing(home, home.map { it.id })
@Screen @Narrow @Composable fun ChooseLevel() = Choosing(taken, listOf("L"), StartLevels(open = listOf("L")))
@Screen @Narrow @LargeText @Composable fun ChooseLevelSet() = Choosing(taken, listOf("L"), StartLevels(mapOf("L" to 18), listOf("L")))
@Screen @Composable fun ChooseStarting() =
    Choosing(evening, listOf("L", "K"), StartLevels(mapOf("L" to 24), listOf("L")), CastState(CastPhase.STARTING, joining = listOf(living, kitchen)))

@Screen @Narrow @Composable fun CastJoining() = Casting(CastState(CastPhase.PLAYING, listOf(living), joining = listOf(kitchen), heard = true), one)
@Screen @Narrow @Composable fun CastBoth() = Casting(CastState(CastPhase.PLAYING, listOf(living, kitchen), heard = true), two)
@Screen @Composable fun CastBothShut() = Casting(CastState(CastPhase.PLAYING, listOf(living, kitchen), heard = true), two, expanded = false)
@Screen @Narrow @Composable fun CastAddFree() = Casting(CastState(CastPhase.PLAYING, listOf(living), heard = true), one, toAdd = "B", rooms = evening)
@Screen @Narrow @LargeText @Composable fun CastAddTaken() = Casting(CastState(CastPhase.PLAYING, listOf(living), heard = true), one, toAdd = "K", rooms = evening)

private val landing = ChosenRoom("U", "Upstairs Bathroom and Landing", "5")
private val conservatory = ChosenRoom("X", "The Old Conservatory at the Back of the House", "6")

/** Long names in a cast of the [playing] rooms, with those [joining] it. */
@Composable
private fun LongNames(playing: List<ChosenRoom>, joining: List<ChosenRoom>) = Casting(
    CastState(CastPhase.PLAYING, listOf(living) + playing, joining, heard = true),
    CastLevels((listOf(living) + playing).map { CastLevel(it.ip, 22) }, CastLevel(volume = 22)),
    rooms = quiet,
)

/** Long names, whole, joining: "Joining…" beside those that leave it room, and under the others. */
@Screen @Narrow @LargeText @Composable fun CastLongJoining() = LongNames(emptyList(), listOf(landing, conservatory))

/** The same rooms once they play: every row still there. */
@Screen @Narrow @LargeText @Composable fun CastLongPlaying() = LongNames(listOf(landing, conservatory), emptyList())
