package com.thaumiccast.android.ui

import android.content.res.Configuration
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.LayoutDirection
import com.thaumiccast.android.cast.CastLevel
import com.thaumiccast.android.cast.CastLevels
import com.thaumiccast.android.cast.CastPhase
import com.thaumiccast.android.cast.CastState
import com.thaumiccast.android.rooms.ChosenRoom
import com.thaumiccast.android.rooms.Room
import com.thaumiccast.android.settings.AppSettings
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsTheme
import com.thaumiccast.android.ui.theme.LocalDsColors

// The platform's side of the screens, light and dark, for review without a phone: a tablet held
// upright, Android's largest font size and a right-to-left language. The system bars' insets
// cannot be shown here: the renderer draws no bars and gives the view no insets, so the page
// under the status bar is checked on a phone. `android preview render` in apps/android/app.

/** A tablet held upright (portrait only), light and dark. */
@Preview(name = "light", widthDp = 800, heightDp = 1280)
@Preview(name = "dark", widthDp = 800, heightDp = 1280, uiMode = Configuration.UI_MODE_NIGHT_YES)
annotation class Tablet

/** A phone at Android's largest font size, 200 %. */
@Preview(name = "light", widthDp = 412, heightDp = 915, fontScale = 2f)
@Preview(name = "dark", widthDp = 412, heightDp = 915, fontScale = 2f, uiMode = Configuration.UI_MODE_NIGHT_YES)
annotation class Huge

private val rooms = listOf(
    Room("K", "Kitchen", "10.0.0.2", volume = 12),
    Room("O", "Office", "10.0.0.3", volume = 44, playing = true, groupedWith = listOf("Study")),
    Room("L", "Living Room", "10.0.0.4", volume = 60),
)
private val many = rooms + listOf("Bathroom", "Bedroom", "Dining Room", "Garage", "Hall", "Patio", "Study")
    .mapIndexed { i, name -> Room("R$i", name, "10.0.1.$i", volume = 20 + i * 5) }
private val k = ChosenRoom("K", "Kitchen", "10.0.0.2")
private val o = ChosenRoom("O", "Office", "10.0.0.3")
private val l = ChosenRoom("L", "Living Room", "10.0.0.4")
private val live = CastState(CastPhase.PLAYING, listOf(k, o), joining = listOf(l))
private val levels = CastLevels(listOf(CastLevel("10.0.0.2", 12), CastLevel("10.0.0.3", 44)), CastLevel(volume = 28))

@Composable
private fun Idle() =
    CastScreen(rooms, listOf("K", "O"), CastState(), CastLevels(), true, null, false, 30, false, null, None)

@Composable
private fun Live() = CastScreen(
    rooms,
    emptyList(),
    live,
    levels,
    true,
    null,
    false,
    30,
    true,
    AddRooms(true, many.drop(3).take(3), listOf("R0"), null),
    None,
)

@Tablet @Composable fun TabletIdle() = DsTheme { Idle() }
@Tablet @Composable fun TabletLive() = DsTheme { Live() }
@Tablet @Composable fun TabletSettings() = DsTheme {
    SettingsScreen(AppSettings(), "0.1.0", listOf("192.168.1.40"), null, {}, {}, {})
}

/** Pick rows with an "In use" Badge and a level sub line, at 200 %. */
@Huge @Composable fun HugeIdle() = DsTheme { Idle() }

/** Cast rows with the "Joining…" Badge, and the add list's pick rows, at 200 %. */
@Huge @Composable fun HugeLive() = DsTheme { Live() }

/** Each Badge tone at 200 %, on a Card's surface. */
@Preview(name = "light", widthDp = 412, fontScale = 2f)
@Preview(name = "dark", widthDp = 412, fontScale = 2f, uiMode = Configuration.UI_MODE_NIGHT_YES)
@Composable
fun HugeBadges() = DsTheme {
    Column(
        Modifier.fillMaxWidth().background(LocalDsColors.current.surface).padding(DsSpace.s4),
        verticalArrangement = Arrangement.spacedBy(DsSpace.s3),
    ) {
        for (tone in BadgeTone.entries) DsBadge(if (tone == BadgeTone.BUSY) "Joining…" else tone.name.lowercase(), tone)
    }
}

/** Right to left. */
@Composable
private fun Rtl(content: @Composable () -> Unit) = DsTheme {
    CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Rtl, content = content)
}

/** Right to left: the main screen. */
@Phone412 @Composable fun RtlIdle() = Rtl { Idle() }

/** Right to left: Settings, with an address added. */
@Phone412 @Composable fun RtlSettings() = Rtl {
    SettingsScreen(AppSettings(), "0.1.0", listOf("192.168.1.40"), null, {}, {}, {})
}

/** Right to left: the address field with an address typed. */
@Preview(name = "light", widthDp = 412)
@Preview(name = "dark", widthDp = 412, uiMode = Configuration.UI_MODE_NIGHT_YES)
@Composable
fun RtlAddressTyped() = Rtl {
    Column(Modifier.fillMaxWidth().background(LocalDsColors.current.surface).padding(DsSpace.s5)) {
        DsTextField(
            "Add speaker",
            rememberTextFieldState("192.168.1.40"),
            "192.168.1.100",
            readOnly = false,
            error = null,
            keyboard = KeyboardOptions.Default,
            input = InputTransformation { },
            onDone = {},
        )
    }
}

/** Light and dark on a phone, right to left. */
@Preview(name = "light", widthDp = 412, heightDp = 915)
@Preview(name = "dark", widthDp = 412, heightDp = 915, uiMode = Configuration.UI_MODE_NIGHT_YES)
annotation class Phone412
