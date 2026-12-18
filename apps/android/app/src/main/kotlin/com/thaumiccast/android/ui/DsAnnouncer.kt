package com.thaumiccast.android.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import com.thaumiccast.android.ui.theme.DsShape

/**
 * Says [text] when it changes, without showing it: a live region the size of a hairline,
 * clipped, in no ink (packages/ui Announcer, which is visually hidden), polite or, when
 * [urgent], at once. Empty says nothing. Put it over what it speaks for, in a Box, so it takes
 * no room of its own.
 */
@Composable
fun DsAnnouncer(text: String, modifier: Modifier = Modifier, urgent: Boolean = false) {
    BasicText(
        text,
        modifier
            .size(DsShape.lineHair)
            .clipToBounds()
            .semantics { liveRegion = if (urgent) LiveRegionMode.Assertive else LiveRegionMode.Polite },
        style = TextStyle(color = Color.Transparent),
    )
}

/**
 * What the messages that arrive in a node of their own (a Notice, a NoticeLine, a Toast) ask to
 * have said. TalkBack reads a live region when one it already knows changes, and often misses
 * one that has just appeared, so [DsAnnouncerHost] keeps a polite and an urgent [DsAnnouncer]
 * for the whole app and these set their words. One message a mode: the last to arrive is said.
 */
@Stable
class Announcements {
    /** What the polite announcer says. */
    var polite by mutableStateOf("")
        private set

    /** What the urgent announcer says. */
    var urgent by mutableStateOf("")
        private set

    /** Has [message] said, at once when [urgent]. */
    fun say(message: String, urgent: Boolean) {
        if (urgent) this.urgent = message else polite = message
    }

    /**
     * Takes [message] back when what said it goes, so it is said again if it comes back. A
     * message that arrived after it stays.
     */
    fun unsay(message: String, urgent: Boolean) {
        if (urgent && this.urgent == message) this.urgent = ""
        if (!urgent && polite == message) polite = ""
    }
}

/** The app's [Announcements]; without a [DsAnnouncerHost] (a preview) nothing is said. */
val LocalAnnouncements = staticCompositionLocalOf { Announcements() }

/**
 * Holds the app's two announcers after [content], which keeps the constraints it had, so they
 * stay composed for as long as the app is and only their words change.
 */
@Composable
fun DsAnnouncerHost(content: @Composable () -> Unit) {
    val announcements = remember { Announcements() }
    CompositionLocalProvider(LocalAnnouncements provides announcements) {
        Box(propagateMinConstraints = true) {
            content()
            // Unbound by the content's minimum, so each stays a hairline.
            DsAnnouncer(announcements.polite, Modifier.wrapContentSize(Alignment.TopStart))
            DsAnnouncer(announcements.urgent, Modifier.wrapContentSize(Alignment.TopStart), urgent = true)
        }
    }
}

/**
 * Whether the screen around is settled on screen, not moving in or out ([ScreenSwap]): its
 * notices are said only then, so a screen shown for a moment says nothing.
 */
internal val LocalOnScreen = compositionLocalOf { true }

/**
 * Has [message] said by the app's announcers when it arrives or changes, politely or, when
 * [urgent], at once, and takes it back when it goes. A screen still moving ([LocalOnScreen])
 * says it once it has settled.
 */
@Composable
internal fun SayOnArrival(message: String?, urgent: Boolean = false) {
    val announcements = LocalAnnouncements.current
    val now = message?.takeIf { LocalOnScreen.current }
    DisposableEffect(announcements, now, urgent) {
        now?.let { announcements.say(it, urgent) }
        onDispose { now?.let { announcements.unsay(it, urgent) } }
    }
}
