package com.thaumiccast.android.ui

import android.content.res.Configuration
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.LayoutDirection
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsTheme
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.LocalDsColors

// The atoms in each of their states, light and dark, at a phone's width (and, where the atom
// changes its layout from 25rem, a tablet's), for review without a phone:
// `android preview render` in apps/android/app.

private const val PHONE = 360
private const val TABLET = 600

/** Light and dark at a phone's width. */
@Preview(name = "light", widthDp = PHONE)
@Preview(name = "dark", widthDp = PHONE, uiMode = Configuration.UI_MODE_NIGHT_YES)
annotation class LightDark

/** Light and dark at a tablet's width, past 25rem. */
@Preview(name = "wide light", widthDp = TABLET)
@Preview(name = "wide dark", widthDp = TABLET, uiMode = Configuration.UI_MODE_NIGHT_YES)
annotation class WideLightDark

/** A Card's surface with its padding, each item `--space-4` apart, as the screens hold atoms. */
@Composable
private fun Surface(content: @Composable ColumnScope.() -> Unit) = DsTheme {
    Column(
        Modifier
            .fillMaxWidth()
            .background(LocalDsColors.current.surface)
            .padding(DsSpace.s4),
        verticalArrangement = Arrangement.spacedBy(DsSpace.s4),
        content = content,
    )
}

/** A caption naming the state under it. */
@Composable
private fun Caption(text: String) = BasicText(text, style = body(DsType.text2, LocalDsColors.current.onSurfaceVariant))

private val none = {}

@LightDark
@Composable
fun ButtonKindsPreview() = Surface {
    Caption("filled · tonal · outline · quiet; each disabled under it")
    for (enabled in listOf(true, false)) {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(DsSpace.s3), verticalArrangement = Arrangement.spacedBy(DsSpace.s3)) {
            for (kind in ButtonKind.entries) DsButton(kind.name.lowercase(), none, kind = kind, enabled = enabled)
        }
    }
    Caption("sm, with a glyph")
    Row(horizontalArrangement = Arrangement.spacedBy(DsSpace.s3)) {
        DsButton("Undo", none, kind = ButtonKind.QUIET, small = true)
        DsButton("Add", none, kind = ButtonKind.TONAL, small = true, glyph = DsGlyphs.plus)
    }
}

@LightDark
@Composable
fun ButtonStatesPreview() = Surface {
    Caption("tonal danger (Stop) · filled danger (Stop all)")
    DsButton("Stop", none, Modifier.fillMaxWidth(), kind = ButtonKind.TONAL, danger = true, glyph = DsGlyphs.stop)
    DsButton("Stop all casts", none, kind = ButtonKind.FILLED, danger = true)
    Caption("busy (the Clacks in the glyph slot, its colours kept) · failed")
    DsButton("Knocking politely…", none, Modifier.fillMaxWidth(), kind = ButtonKind.TONAL, status = ButtonStatus.BUSY)
    DsButton("Try again", none, Modifier.fillMaxWidth(), kind = ButtonKind.TONAL, status = ButtonStatus.FAILED)
    Caption("expanded: shut, open")
    DsButton("Add a room", none, kind = ButtonKind.QUIET, glyph = DsGlyphs.plus, expanded = false)
    DsButton("Add a room", none, kind = ButtonKind.QUIET, glyph = DsGlyphs.plus, expanded = true)
    Caption("flush: its glyph lines up with this caption's edge")
    DsButton("Add a room", none, kind = ButtonKind.QUIET, glyph = DsGlyphs.plus, expanded = false, flush = true)
}

@LightDark
@Composable
fun IconButtonPreview() = Surface {
    Caption("quiet md · tonal md (Settings) · quiet md filled (Remove) · quiet sm (X)")
    Row(horizontalArrangement = Arrangement.spacedBy(gapTarget)) {
        DsIconButton(DsGlyphs.volume, "Mute", none)
        DsIconButton(DsGlyphs.settings, "Settings", none, kind = IconButtonKind.TONAL)
        DsIconButton(DsGlyphs.stop, "Remove Kitchen", none, filled = true)
        DsIconButton(DsGlyphs.x, "Dismiss", none, small = true)
    }
}

@LightDark
@Composable
fun ClacksPreview() = Surface {
    val ink = LocalDsColors.current.onSurfaceVariant
    for (small in listOf(true, false)) {
        for (reduced in listOf(false, true)) {
            Caption("${if (small) "sm" else "md"}, steps 0 to 7${if (reduced) ", animations removed" else ""}")
            Row(horizontalArrangement = Arrangement.spacedBy(DsSpace.s4)) {
                for (step in 0 until 8) ClacksFrame(small, ink, { step }, { reduced })
            }
        }
    }
}

/**
 * Two Clacks on one clock: an sm one shown from 0 ms and an md one that appears at 400 ms, a
 * frame every 67 ms (4 at 60 Hz). The one that appears joins the walk at the step the other is
 * on, and they step together from then on.
 */
@LightDark
@Composable
fun ClacksClockPreview() = Surface {
    val ink = LocalDsColors.current.onSurfaceVariant
    val shown = 9_000_000_000L // an uptime on the frame clock, not a step boundary
    for (frame in 0 until 14) {
        val ms = frame * 67
        val step = clacksStepAt(shown + ms * 1_000_000L, DsMotion.DUR_STEP)
        Row(horizontalArrangement = Arrangement.spacedBy(DsSpace.s4), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.width(DsSpace.s8 * 3)) { Caption("$ms ms, step $step") }
            ClacksFrame(small = true, ink, { step }, { false })
            if (ms >= 400) ClacksFrame(small = false, ink, { step }, { false })
        }
    }
}

@LightDark
@Composable
fun BadgePreview() = Surface {
    Caption("casting · neutral · warning · danger · busy")
    FlowRow(horizontalArrangement = Arrangement.spacedBy(DsSpace.s2), verticalArrangement = Arrangement.spacedBy(DsSpace.s2)) {
        DsBadge("Casting", BadgeTone.CASTING)
        DsBadge("Partial", BadgeTone.NEUTRAL)
        DsBadge("In use", BadgeTone.WARNING)
        DsBadge("Cut out", BadgeTone.DANGER)
        DsBadge("Joining…", BadgeTone.BUSY)
    }
}

@LightDark
@Composable
fun CheckboxDisclosureDividerPreview() = Surface {
    Caption("checkbox: off, hovered, on, focused or pressed (bevel)")
    Row(horizontalArrangement = Arrangement.spacedBy(DsSpace.s4)) {
        DsCheckbox(checked = false, hovered = false, t = { 0f })
        DsCheckbox(checked = false, hovered = true, t = { 0f })
        DsCheckbox(checked = true, hovered = false, t = { 0f })
        DsCheckbox(checked = true, hovered = false, t = { 1f })
    }
    Caption("disclosure: shut, then open over a divider")
    DsDisclosure("3 rooms", "Kitchen 30 · Office 44 · Study muted", open = false, onOpen = {}) {}
    DsDivider()
    DsDisclosure("3 rooms", "Kitchen 30 · Office 44 · Study muted", open = true, onOpen = {}) {
        BasicText("The rooms' lines", style = body(DsType.text3, LocalDsColors.current.onSurface))
    }
}

@LightDark
@Composable
fun NoticePreview() = NoticeStates()

@WideLightDark
@Composable
fun NoticeWidePreview() = NoticeStates()

@Composable
private fun NoticeStates() = Surface {
    DsNotice(
        Tone.DANGER,
        "No speaker can be reached",
        text = "No speaker can be reached on this Wi-Fi. Check that they have power, and pause any VPN on this phone.",
        action = NoticeAction("Try again", none),
    )
    DsNotice(Tone.WARNING, "No reply from the speakers", text = "They may be busy or asleep.", onDismiss = none)
    DsNotice(Tone.INFO, "Changes apply from the next cast", action = NoticeAction("Allow", none), onDismiss = none)
}

@LightDark
@Composable
fun NoticeLinePreview() = NoticeLineStates()

/** At twice the text size, where the first line is taller than the `--control-sm` band. */
@Preview(name = "large text", widthDp = PHONE, fontScale = 2f)
@Composable
fun NoticeLineLargeTextPreview() = NoticeLineStates()

@Composable
private fun NoticeLineStates() = Surface {
    DsNoticeLine(Tone.DANGER, "The cast did not start", text = "Try again in a moment.", action = NoticeAction("Try again", none), onDismiss = none)
    DsNoticeLine(Tone.WARNING, "Office stopped answering", text = "Kitchen carries on without it.", onDismiss = none)
    DsNoticeLine(Tone.INFO, "Office left this cast")
    DsNoticeLine(
        Tone.DANGER,
        "No speaker began playing, so the cast stopped",
        action = NoticeAction("Try again", none),
        onDismiss = none,
    )
}

@Composable
private fun Toasts() = Surface {
    Caption("The action fits beside the words")
    DsToast("Kitchen left this cast", none, action = NoticeAction("Undo", none))
    Caption("It does not: it starts the next line, flush with the words")
    DsToast("Kids' Bedroom and Living Room left this cast", none, action = NoticeAction("Undo", none))
    DsToast("Next time, Quick Settings can start a cast without opening this app.", none, action = NoticeAction("Add the tile", none))
    Caption("No action")
    DsToast("Kitchen left this cast", none)
    DsToast("Cast to Bedroom ended. The cast was stopped at the companion's end.", none)
}

@LightDark
@Composable
fun ToastPreview() = Toasts()

/** A small phone, and font scale 2. */
@Preview(name = "320dp", widthDp = 320)
@Preview(name = "font scale 2", widthDp = PHONE, fontScale = 2f)
@Composable
fun ToastSizesPreview() = Toasts()

@Preview(name = "rtl", widthDp = PHONE)
@Composable
fun ToastRtlPreview() = CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Rtl) { Toasts() }

@LightDark
@Composable
fun EmptyStatePreview() = EmptyStates()

@WideLightDark
@Composable
fun EmptyStateWidePreview() = EmptyStates()

@Composable
private fun EmptyStates() = Surface {
    DsEmptyState("Looking for rooms on this Wi-Fi…", kind = EmptyKind.SEARCHING)
    DsEmptyState("No rooms found on this Wi-Fi.", title = "No rooms yet") {
        DsButton("Try again", none, kind = ButtonKind.TONAL, small = true)
    }
    DsEmptyState("This phone is not using Wi-Fi, which is where the speakers are.", kind = EmptyKind.OFFLINE)
}
