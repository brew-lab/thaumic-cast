package com.thaumiccast.android.ui

import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import com.thaumiccast.android.ui.theme.DsShape

/**
 * Says [text] when it changes, without showing it: a polite live region the size of a hairline,
 * clipped, in no ink (packages/ui Announcer, which is visually hidden). Empty says nothing. Put it
 * over what it speaks for, in a Box, so it takes no room of its own.
 */
@Composable
fun DsAnnouncer(text: String) {
    BasicText(
        text,
        Modifier
            .size(DsShape.lineHair)
            .clipToBounds()
            .semantics { liveRegion = LiveRegionMode.Polite },
        style = TextStyle(color = Color.Transparent),
    )
}
