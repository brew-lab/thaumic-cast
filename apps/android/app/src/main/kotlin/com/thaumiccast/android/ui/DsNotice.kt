package com.thaumiccast.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.HorizontalAlignmentLine
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.SemanticsPropertyReceiver
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.min
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsTextStep
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.Glyph
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.ui.theme.arrival
import com.thaumiccast.android.ui.theme.rememberArrival
import com.thaumiccast.android.words

/** `25rem`: from this width of its own, a Notice puts its action beside its words and an EmptyState stacks. */
internal val WIDE = 400.dp

/**
 * A notice's one action (Notice, NoticeLine): an outline Button sm, re-pointed to the notice's
 * ink, such as "Try again" or "Allow".
 */
class NoticeAction(val label: String, val onClick: () -> Unit)

/**
 * A message bigger than a line (DESIGN.md M-notice): the [tone]'s glyph, the [lead] in 600 and
 * the [text] in 400, on the tone's container at `--radius-notice`. The tone is the container, the
 * glyph and the lead's words together, never colour alone. It takes the desktop density's
 * padding, `--icon-md` glyph and `--text-4-fixed` words. Under 25rem of its own width the
 * [action] goes under the words; from 25rem it sits beside them. The X ([onDismiss]) is only for
 * a dismiss with no consequence (P-x): a danger notice that blocks has none. Its action and X
 * take the on-container ink, and the fill as their ring gap.
 *
 * It arrives in flow, fading and rising `--space-2`, so nothing around it moves (F-shift).
 * TalkBack hears the lead and the text as one message, politely, or at once when [urgent] (a
 * danger banner), through the app's announcers (DsAnnouncerHost), since a live region that has
 * only just appeared is often not read.
 */
@Composable
fun DsNotice(
    tone: Tone,
    lead: String?,
    modifier: Modifier = Modifier,
    text: String? = null,
    action: NoticeAction? = null,
    onDismiss: (() -> Unit)? = null,
    urgent: Boolean = false,
    dismissLabel: String = words().dismiss,
) {
    val colors = toneColors(tone, LocalDsColors.current)
    SayOnArrival(noticeSaid(lead, text), urgent)
    val padStart = DsSpace.s4 + DsSpace.s2
    // A dismissible notice draws its X in towards the end.
    val padEnd = if (onDismiss != null) DsSpace.s2 else padStart
    BoxWithConstraints(
        modifier
            .fillMaxWidth()
            .arrival(rememberArrival())
            .background(colors.container, RoundedCornerShape(DsShape.radiusNotice))
            .padding(start = padStart, end = padEnd, top = DsSpace.s3_5, bottom = DsSpace.s3_5),
    ) {
        val wide = maxWidth >= WIDE
        // The glyph and the X line up on the middle of the words' first line, wherever the words
        // sit: at the top, or (from 25rem, one short line) centred on the taller action.
        val half = with(LocalDensity.current) { (lineHeight(DsType.text4Fixed) / 2).roundToPx() }
        Row(horizontalArrangement = Arrangement.spacedBy(DsSpace.s3)) {
            LineGlyph(toneGlyph(tone), colors.glyph, DsType.text4Fixed, DsSize.iconMd, Modifier.alignBy { half })
            val words = @Composable { m: Modifier ->
                Column(m.firstLineAt(half).clearAndSetSemantics { said(noticeSaid(lead, text)) }) {
                    lead?.let { BasicText(it, style = body(DsType.text4Fixed, colors.onContainer, strong = true)) }
                    text?.let { BasicText(it, style = body(DsType.text4Fixed, colors.onContainer)) }
                }
            }
            val button = @Composable {
                action?.let {
                    DsButton(
                        it.label,
                        it.onClick,
                        kind = ButtonKind.OUTLINE,
                        small = true,
                        onInk = colors.onContainer,
                        ringGap = colors.container,
                    )
                }
            }
            if (wide) {
                Row(
                    Modifier.weight(1f).alignBy(FirstLine),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(DsSpace.s4),
                ) {
                    words(Modifier.weight(1f))
                    button()
                }
            } else {
                Column(
                    Modifier.weight(1f).alignBy(FirstLine),
                    verticalArrangement = Arrangement.spacedBy(DsSpace.s3),
                ) {
                    words(Modifier)
                    button()
                }
            }
            onDismiss?.let {
                DismissX(
                    it,
                    dismissLabel,
                    colors.onContainer,
                    colors.container,
                    DsSpace.s3,
                    // Its box starts where the first line does, as on the web.
                    Modifier.marginBlock(-DsSpace.s1).alignBy { half },
                )
            }
        }
    }
}

/** The middle of a notice's first line of words, in the words' box and in the boxes around it. */
private val FirstLine = HorizontalAlignmentLine(::min)

/** Puts [FirstLine] [px] down this box. */
private fun Modifier.firstLineAt(px: Int): Modifier = layout { measurable, constraints ->
    val placeable = measurable.measure(constraints)
    layout(placeable.width, placeable.height, mapOf(FirstLine to px)) { placeable.place(0, 0) }
}

/** A message's glyph at [size], centred in a box one [step] line tall, so it sits on the words' first line. */
@Composable
internal fun LineGlyph(glyph: List<String>, color: Color, step: DsTextStep, size: Dp, modifier: Modifier = Modifier) {
    Box(modifier.height(lineHeight(step)), contentAlignment = Alignment.Center) {
        Glyph(glyph, color, size)
    }
}

/**
 * A message's X (IconButton sm, the `x` glyph) in its [ink], ringed on its [fill]. Its hit area
 * reaches past its box, so it keeps `--gap-target` from what comes before it, which is already
 * [gap] away.
 */
@Composable
internal fun DismissX(onDismiss: () -> Unit, label: String, ink: Color, fill: Color, gap: Dp, modifier: Modifier = Modifier) {
    DsIconButton(
        DsGlyphs.x,
        label,
        onDismiss,
        modifier.padding(start = (gapTarget - gap).coerceAtLeast(0.dp)),
        small = true,
        onInk = ink,
        ringGap = fill,
    )
}

/** A message's words as one ([noticeSaid]), for TalkBack's focus; arriving, they are said by [SayOnArrival]. */
internal fun SemanticsPropertyReceiver.said(message: String?) {
    message?.let { contentDescription = it }
}

/** A block margin of [by] on both sides (negative pulls it into its neighbours' room), as CSS's `margin-block`. */
private fun Modifier.marginBlock(by: Dp): Modifier = layout { measurable, constraints ->
    val px = by.roundToPx()
    val placeable = measurable.measure(constraints)
    layout(placeable.width, (placeable.height + 2 * px).coerceAtLeast(0)) { placeable.placeRelative(0, px) }
}
