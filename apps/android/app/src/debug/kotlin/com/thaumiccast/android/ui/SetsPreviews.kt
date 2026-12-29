package com.thaumiccast.android.ui

import android.content.res.Configuration
import androidx.compose.runtime.Composable
import androidx.compose.ui.tooling.preview.Preview
import com.thaumiccast.android.cast.CastLevels
import com.thaumiccast.android.cast.CastState
import com.thaumiccast.android.cast.StartLevels
import com.thaumiccast.android.rooms.ChosenRoom
import com.thaumiccast.android.rooms.RemovedSet
import com.thaumiccast.android.rooms.Room
import com.thaumiccast.android.rooms.RoomRef
import com.thaumiccast.android.rooms.RoomSets
import com.thaumiccast.android.rooms.SavedSet
import com.thaumiccast.android.rooms.canSaveSet
import com.thaumiccast.android.rooms.setViews
import com.thaumiccast.android.settings.AppSettings
import com.thaumiccast.android.ui.theme.DsTheme
import com.thaumiccast.android.words

// The picker with its sets (C-picker), light and dark: Last cast, saved sets and Everywhere over
// 2, 3 and 9 rooms, one set pressed, a set with a room not answering, and the save offer and form;
// and Settings › Saved sets (C-setlist), with sets, with none, and with a removed set's Toast.

private val kitchen = Room("K", "Kitchen", "10.0.0.2", volume = 12)
private val office = Room("O", "Office", "10.0.0.3", volume = 44)
private val living = Room("L", "Living Room", "10.0.0.4", volume = 60)
private val nine = listOf(kitchen, office, living) + listOf("Bathroom", "Bedroom", "Dining Room", "Hall", "Patio", "Study")
    .mapIndexed { i, name -> Room("R$i", name, "10.0.1.$i", volume = 20 + i * 5) }
private fun last(vararg rooms: Room) = rooms.map { ChosenRoom(it.id, it.name, it.ip) }
private fun saved(id: String, name: String, vararg rooms: Room) = SavedSet(id, name, rooms.map { RoomRef(it.id, it.name) })
private val garden = RoomRef("G", "Garden")

@Composable
private fun Sets(rooms: List<Room>, chosen: List<String>, sets: RoomSets) =
    DsTheme { CastScreen(rooms, chosen, CastState(), CastLevels(), Permit.ALLOWED, Permit.ALLOWED, null, false, 30, false, null, None, roomSets = sets) }

/** Two rooms: no Everywhere; the saved set of both is pressed, so Last cast (one room) is not. */
@Screen @Composable fun Sets2() = Sets(listOf(kitchen, office), listOf("K", "O"), RoomSets(last(kitchen), listOf(saved("a", "Downstairs", kitchen, office))))

/** Three rooms: Last cast pressed, a saved set and Everywhere. */
@Screen @Narrow @Composable fun Sets3() =
    Sets(listOf(kitchen, office, living), listOf("K", "O"), RoomSets(last(kitchen, office), listOf(saved("a", "Evenings", kitchen, living))))

/** Every room chosen: Everywhere wins over a saved set of every room. */
@Screen @Composable fun Sets3Everywhere() =
    Sets(listOf(kitchen, office, living), listOf("K", "O", "L"), RoomSets(last(kitchen), listOf(saved("a", "The whole house", kitchen, office, living))))

/** Nine rooms, two chosen that are no set: the save offer; a saved set with a room not answering. */
@Screen @Composable fun Sets9() = Sets(
    nine,
    listOf("K", "R4"),
    RoomSets(
        last(kitchen, office),
        listOf(
            SavedSet("a", "Garden party", listOf(RoomRef("R4", "Patio"), garden)),
            saved("b", "A set with a name long enough to wrap onto a second line", office, living),
        ),
    ),
)

/** The save form open, over three rooms. */
@Screen @Narrow @Composable fun SetsSaveForm() = DsTheme {
    val rooms = listOf(kitchen, office, living)
    val chosen = listOf("K", "L")
    val views = setViews(RoomSets(last(kitchen)), rooms, chosen)
    Page(words().targetSpeaker) {
        DsCard {
            RoomPicker(rooms, chosen, 30, StartLevels(), {}, sets = PickerSets(views, canSaveSet(chosen, views), {}, { true }), saveOpen = true)
        }
    }
}

/** A phone tall enough to show Settings to its end, light and dark. */
@Preview(name = "tall light", widthDp = 412, heightDp = 1700)
@Preview(name = "tall dark", widthDp = 412, heightDp = 1700, uiMode = Configuration.UI_MODE_NIGHT_YES)
@Preview(name = "tall narrow large", widthDp = 360, heightDp = 1900, fontScale = 1.3f)
annotation class TallScreen

private fun settingsSets(saved: List<SavedSet>, removed: RemovedSet? = null) = SettingsSets(saved, removed, { _, _ -> true }, {}, {}, {})

private val savedThree = listOf(
    saved("a", "Downstairs", kitchen, office),
    saved("b", "Evenings", kitchen, living),
    saved("c", "A set with a name long enough to wrap onto a second line", kitchen, office, living),
)

/** Settings › Saved sets with three sets, one with a long name. */
@TallScreen @Composable fun SettingsSets3() = DsTheme {
    SettingsScreen(AppSettings(), "0.1.0", emptyList(), null, {}, {}, {}, sets = settingsSets(savedThree))
}

/** Settings › Saved sets with none: the EmptyState. */
@TallScreen @Composable fun SettingsSetsNone() = DsTheme {
    SettingsScreen(AppSettings(), "0.1.0", emptyList(), null, {}, {}, {}, sets = settingsSets(emptyList()))
}

/** A set just removed: the Toast with Undo at the page's end. */
@Screen @Composable fun SettingsSetRemoved() = DsTheme {
    SettingsScreen(AppSettings(), "0.1.0", emptyList(), null, {}, {}, {}, sets = settingsSets(savedThree.drop(1), RemovedSet(savedThree[0], 0)))
}
