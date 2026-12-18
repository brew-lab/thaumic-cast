package com.thaumiccast.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.max
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.ui.theme.arrival
import com.thaumiccast.android.ui.theme.rememberArrival
import com.thaumiccast.android.words

/**
 * One item, one row (DESIGN.md M-noticeline): a message at its source when a Notice would be too
 * much, such as why a cast ended. The [tone]'s glyph, then the [lead] in 600 and the [text] in
 * 400 on the same line, which wrap and are never cut off; then the [action] and the X
 * ([onDismiss], only when dismissing has no consequence, P-x), `--gap-target` apart. The glyph,
 * the action and the X sit centred on the first line in a `--control-sm` band, so a lead that
 * wraps grows downwards and nothing floats to its middle. It is on the tone's container, and
 * its action and X take the on-container ink.
 *
 * It arrives in flow as a Notice does. TalkBack hears the lead and the text once, politely, or
 * at once when [urgent] (a room's or the cast's failure), through the app's announcers.
 */
@Composable
fun DsNoticeLine(
    tone: Tone,
    lead: String,
    modifier: Modifier = Modifier,
    text: String? = null,
    action: NoticeAction? = null,
    onDismiss: (() -> Unit)? = null,
    urgent: Boolean = false,
    dismissLabel: String = words().dismiss,
) {
    val colors = toneColors(tone, LocalDsColors.current)
    SayOnArrival(noticeSaid(lead, text), urgent)
    val padStart = DsSpace.s3_5
    // With something at its end, the row draws in to it; else both sides match.
    val padEnd = if (action != null || onDismiss != null) DsSpace.s1 else padStart
    // The band the glyph, the action and the X centre in: --control-sm, or the words' first
    // line when large text makes that taller, so the padding that centres them is never negative.
    val line = lineHeight(DsType.text3)
    val bandHeight = max(DsSize.controlSm, line)
    val band = (bandHeight - line) / 2
    Row(
        modifier
            .fillMaxWidth()
            .arrival(rememberArrival())
            .background(colors.container, RoundedCornerShape(DsShape.radiusNotice))
            .heightIn(min = DsSize.controlMd)
            .padding(start = padStart, end = padEnd, top = DsSpace.s2, bottom = DsSpace.s2),
        horizontalArrangement = Arrangement.spacedBy(DsSpace.s2_5),
    ) {
        LineGlyph(toneGlyph(tone), colors.glyph, DsType.text3, DsSize.iconSm, Modifier.padding(top = band))
        BasicText(
            buildAnnotatedString {
                withStyle(SpanStyle(fontWeight = FontWeight(DsType.WEIGHT_STRONG))) { append(lead) }
                text?.let { append(" $it") }
            },
            Modifier
                .weight(1f)
                .padding(vertical = band)
                .clearAndSetSemantics { said(noticeSaid(lead, text)) },
            style = body(DsType.text3, colors.onContainer),
        )
        action?.let {
            Box(Modifier.heightIn(min = bandHeight), contentAlignment = Alignment.Center) {
                DsButton(it.label, it.onClick, kind = ButtonKind.OUTLINE, small = true, onInk = colors.onContainer, ringGap = colors.container)
            }
        }
        onDismiss?.let {
            Box(Modifier.heightIn(min = bandHeight), contentAlignment = Alignment.Center) {
                DismissX(it, dismissLabel, colors.onContainer, colors.container, DsSpace.s2_5)
            }
        }
    }
}
