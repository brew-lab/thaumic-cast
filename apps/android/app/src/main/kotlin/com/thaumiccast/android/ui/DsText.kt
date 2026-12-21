package com.thaumiccast.android.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.unit.Dp
import com.thaumiccast.android.ui.theme.DsTextStep
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.Geist
import com.thaumiccast.android.ui.theme.LocalDsColors

/**
 * CSS's line box, for every style the app sets a line height on. Compose's default
 * (Proportional, Trim.Both) drops the half-leading above a block's first line and below its
 * last, so a lead sits closer to its text than the text's own lines do, and every padding reads
 * tighter than the web's. CSS keeps whole line boxes, the leading split evenly above and below.
 */
private val CssLineBox = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None)

/** The body face (system, as `--font-body`) at a type step, 400 or 600. */
internal fun body(step: DsTextStep, color: Color, strong: Boolean = false, tabular: Boolean = false) = TextStyle(
    color = color,
    fontFamily = FontFamily.Default,
    fontWeight = if (strong) FontWeight(DsType.WEIGHT_STRONG) else FontWeight(DsType.WEIGHT_BODY),
    fontSize = step.size,
    lineHeight = step.lineHeight,
    lineHeightStyle = CssLineBox,
    fontFeatureSettings = if (tabular) "tnum" else null,
)

/** A heading (`--font-head`, Geist 600) at [step], in `--title-ink`: a page's, a card's, an empty state's (a Badge re-inks it). */
@Composable
internal fun heading(step: DsTextStep) = heading(step, LocalDsColors.current.titleInk)

/** A heading (`--font-head`, Geist 600) at [step] in [color], for use outside composition. */
internal fun heading(step: DsTextStep, color: Color) = TextStyle(
    color = color,
    fontFamily = Geist,
    fontWeight = FontWeight.SemiBold,
    fontSize = step.size,
    lineHeight = step.lineHeight,
    lineHeightStyle = CssLineBox,
    letterSpacing = step.tracking,
)

/** `n ch` in [style]: the width of n zeros (`--ch-volume` is 3ch). */
@Composable
internal fun chWidth(n: Int, style: TextStyle): Dp {
    val measurer = rememberTextMeasurer()
    val px = remember(style) { measurer.measure("0".repeat(n), style).size.width }
    return with(LocalDensity.current) { px.toDp() }
}

/** One line of [step] as a height: a glyph beside words sits in a box this tall (`block-size: 1lh`). */
@Composable
internal fun lineHeight(step: DsTextStep): Dp = with(LocalDensity.current) { step.lineHeight.toDp() }
