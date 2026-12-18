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
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import com.thaumiccast.android.cast.CastLevels
import com.thaumiccast.android.cast.CastState
import com.thaumiccast.android.rooms.Room
import com.thaumiccast.android.settings.AppSettings
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsTheme
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.LocalDsColors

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

/** The main screen's header [at] of the change from [from] to [to]. */
@Composable
private fun Header(from: PageTitle, to: PageTitle, at: Float) =
    CompositionLocalProvider(LocalTurnStill provides TurnStill(from, at)) {
        Box(Modifier.fillMaxWidth().height(88.dp)) { Page(to.text, live = to.live, onSettings = {}) { } }
    }

private val castTo = PageTitle("Cast to", live = false)
private val casting = PageTitle("Casting", live = true)

@Strip @Composable fun TitleToCasting() = Frames { Header(castTo, casting, it) }
@Strip @Composable fun TitleToCastTo() = Frames { Header(casting, castTo, it) }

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
    CompositionLocalProvider(LocalLayoutDirection provides if (rtl) LayoutDirection.Rtl else LayoutDirection.Ltr) {
        ScreenSwap(
            progress = { p },
            open = open,
            main = { CastScreen(rooms, listOf("K", "O"), CastState(), CastLevels(), true, null, false, 30, false, null, None) },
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
