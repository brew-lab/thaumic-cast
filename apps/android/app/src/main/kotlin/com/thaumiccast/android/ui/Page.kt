package com.thaumiccast.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.scale
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsTextStep
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.words

/**
 * One screen of the app: the ground, and on it a header and [content]'s Cards, which scroll
 * together. The header is the [title], after Back when there is an [onBack] and before Settings
 * (the tonal IconButton, A-iconbtn) when there is an [onSettings]. TalkBack reads the title when
 * the screen changes, or [pane] where the title says the screen's state rather than its name.
 * A [live] title is drawn in the live gradient, at the same step, so nothing under it moves when
 * it turns live. A [toast] or [bar] goes in the bar at the end ([ActionBar]), outside the scroll,
 * so the action it holds never scrolls out of reach.
 */
@Composable
fun Page(
    title: String,
    pane: String = title,
    live: Boolean = false,
    onBack: (() -> Unit)? = null,
    onSettings: (() -> Unit)? = null,
    toast: (@Composable () -> Unit)? = null,
    bar: (@Composable () -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val words = words()
    val ground = LocalDsColors.current.ground
    val scroll = rememberScrollState()
    val pinned = toast != null || bar != null
    // The bar takes the bottom inset while there is one; else the scroll does.
    val sides = if (pinned) WindowInsetsSides.Top else WindowInsetsSides.Vertical
    Column(
        Modifier
            .fillMaxSize()
            .background(ground)
            .semantics { paneTitle = pane }
            // Outside the scroll, so a field can scroll clear of the keyboard.
            .imePadding(),
    ) {
        Column(
            Modifier
                .weight(1f)
                .verticalScroll(scroll)
                .windowInsetsPadding(WindowInsets.safeDrawing.only(sides + WindowInsetsSides.Horizontal))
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
                Heading(title, DsType.text6, Modifier.weight(1f), live)
                onSettings?.let { DsIconButton(DsGlyphs.settings, words.settingsTitle, it, kind = IconButtonKind.TONAL, ringGap = ground) }
            }
            content()
        }
        if (pinned) ActionBar(scroll.canScrollForward, toast, bar)
    }
}

/**
 * The StickyActionBar (DESIGN.md L-bar), at the end of the screen: the [toast], then the [bar]'s
 * actions, `--space-2` apart, padded `--space-3` in the block and on the page's inline edges.
 * With actions it is on `--surface`; holding only a Toast it draws no surface, and the Toast sits
 * on the ground. Its `--line-hair` `--divider` hairline shows only while content runs on past it
 * ([under]). It takes the navigation bar's inset, so its actions sit above it.
 */
@Composable
private fun ActionBar(under: Boolean, toast: (@Composable () -> Unit)?, bar: (@Composable () -> Unit)?) {
    val c = LocalDsColors.current
    val rule = c.divider
    Column(
        Modifier
            .fillMaxWidth()
            .background(if (bar != null) c.surface else c.ground)
            .drawBehind { if (under) drawRect(rule, size = Size(size.width, DsShape.lineHair.toPx())) }
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom + WindowInsetsSides.Horizontal))
            .padding(horizontal = DsSpace.s5, vertical = DsSpace.s3),
        verticalArrangement = Arrangement.spacedBy(DsSpace.s2),
    ) {
        toast?.invoke()
        bar?.invoke()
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

/**
 * A heading in Geist at [step]; a [live] one in the live gradient, which spans the words alone
 * (they sit in a box that takes [modifier]), so a short title still runs from purple to pink.
 */
@Composable
private fun Heading(text: String, step: DsTextStep, modifier: Modifier = Modifier, live: Boolean = false) {
    if (!live) {
        BasicText(text, modifier.semantics { heading() }, style = heading(step))
        return
    }
    val c = LocalDsColors.current
    val drift = rememberDrift()
    Box(modifier) {
        BasicText(text, Modifier.semantics { heading() }.liveGradient(c.liveFrom, c.liveTo, drift), style = heading(step))
    }
}
