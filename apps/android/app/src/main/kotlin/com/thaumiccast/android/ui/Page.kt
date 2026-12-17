package com.thaumiccast.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.scale
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsTextStep
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.Geist
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.words

/**
 * One screen of the app: the ground, and on it a header and [content]'s Cards, which scroll
 * together. The header is the [title], after Back when there is an [onBack] and before Settings
 * when there is an [onSettings]. TalkBack reads the title when the screen changes.
 */
@Composable
fun Page(
    title: String,
    onBack: (() -> Unit)? = null,
    onSettings: (() -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val words = words()
    val ground = LocalDsColors.current.ground
    Column(
        Modifier
            .fillMaxSize()
            .background(ground)
            .semantics { paneTitle = title }
            // Outside the scroll, so a field can scroll clear of the keyboard.
            .imePadding()
            .verticalScroll(rememberScrollState())
            .safeDrawingPadding()
            .padding(DsSpace.s5),
        verticalArrangement = Arrangement.spacedBy(DsSpace.s4),
    ) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = DsSize.controlMd),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(DsSpace.s3),
        ) {
            onBack?.let {
                // The chevron points back, so it mirrors under right-to-left text.
                val mirror = if (LocalLayoutDirection.current == LayoutDirection.Rtl) -1f else 1f
                DsIconButton(DsGlyphs.chevronStart, words.onboardingBack, it, Modifier.scale(mirror, 1f), ringGap = ground)
            }
            Heading(title, DsType.text6, Modifier.weight(1f))
            onSettings?.let { DsIconButton(DsGlyphs.settings, words.settingsTitle, it, ringGap = ground) }
        }
        content()
    }
}

/**
 * A Card on the ground (C-card), its [content] `--space-4` apart. With a [title] (C-section) the
 * heading and the content share the text edge of the room rows.
 */
@Composable
fun DsCard(title: String? = null, content: @Composable ColumnScope.() -> Unit) {
    val c = LocalDsColors.current
    val card = RoundedCornerShape(DsShape.radiusCard)
    Column(
        Modifier
            .fillMaxWidth()
            .background(c.surface, card)
            .border(DsShape.lineHair, c.cardEdge, card)
            // The Card's popup padding: --space-4, and --space-1 + --space-3 inline.
            .padding(horizontal = DsSpace.s1 + DsSpace.s3, vertical = DsSpace.s4)
            .padding(horizontal = if (title == null) 0.dp else DsSpace.s3),
        verticalArrangement = Arrangement.spacedBy(DsSpace.s4),
    ) {
        title?.let { Heading(it, DsType.text5) }
        content()
    }
}

/** A heading in Geist at [step]. */
@Composable
private fun Heading(text: String, step: DsTextStep, modifier: Modifier = Modifier) {
    BasicText(
        text,
        modifier.semantics { heading() },
        style = TextStyle(
            color = LocalDsColors.current.titleInk,
            fontFamily = Geist,
            fontWeight = FontWeight.SemiBold,
            fontSize = step.size,
            lineHeight = step.lineHeight,
            letterSpacing = step.tracking,
        ),
    )
}
