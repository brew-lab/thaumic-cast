package com.thaumiccast.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.words

/**
 * Says what happened when the control that caused it has gone (DESIGN.md M-toast): "Kitchen left
 * this cast", with Undo after a removal, or the one-time Quick Settings tile offer. It has no
 * tones: the inverse surface, the info glyph in `--outline-variant`, the [text] at the desktop
 * density's `--text-4-fixed` (which wraps, balanced, never cut off), the Notice's [action] (an
 * outline Button sm in the toast's ink) and the X; the focus ring takes `--primary-container`,
 * which reads as the other theme's purple on it. The glyph and the X sit on the words' first
 * line. The action ends that line when the words fit on one line beside it; otherwise it starts
 * the next line, flush with the words (ToastBody). It lives in flow (a bar, never an overlay), so
 * it has no shadow. One at a time and never on a timer: the caller clears it on the next action,
 * on X ([onDismiss]) or on leaving. It comes and goes in its caller's [Present] slot, the only
 * arrival that also rises (T-motion). TalkBack hears the text once, politely, through the app's
 * announcers; it never takes focus. The action's name carries the text ("Undo: Kitchen left this
 * cast"), so it makes sense on its own.
 */
@Composable
fun DsToast(
    text: String,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier,
    action: NoticeAction? = null,
    dismissLabel: String = words().dismiss,
) {
    val c = LocalDsColors.current
    val words = words()
    val bg = c.inverseSurface
    val ink = c.onInverseSurface
    // One line of words fills a control-sm row; the glyph and the X sit in a cell that tall,
    // which grows with the line at a large font scale, so both stay on line 1.
    val line = lineHeight(DsType.text4Fixed)
    val pad = maxOf(DsSpace.s1, (DsSize.controlSm - line) / 2)
    SayOnArrival(text)
    CompositionLocalProvider(LocalDsColors provides c.copy(focus = c.primaryContainer)) {
        Row(
            modifier
                .fillMaxWidth()
                .background(bg, RoundedCornerShape(DsShape.radiusNotice))
                // --space-2-5 above and below: room for the action's outline from the edge and the corner.
                .padding(start = DsSpace.s4, end = DsSpace.s1, top = DsSpace.s2_5, bottom = DsSpace.s2_5),
            verticalAlignment = Alignment.Top,
            horizontalArrangement = Arrangement.spacedBy(DsSpace.s3),
        ) {
            LineGlyph(DsGlyphs.info, c.outlineVariant, DsType.text4Fixed, DsSize.iconSm, Modifier.padding(vertical = pad))
            ToastBody(
                Modifier.weight(1f),
                pad = pad,
                words = {
                    BasicText(
                        text,
                        Modifier.padding(vertical = pad),
                        style = body(DsType.text4Fixed, ink).copy(lineBreak = BalancedLines),
                    )
                },
                action = action?.let {
                    {
                        DsButton(
                            it.label,
                            it.onClick,
                            Modifier.semantics { contentDescription = words.actionSaid(action = it.label, text = text) },
                            kind = ButtonKind.OUTLINE,
                            small = true,
                            onInk = ink,
                            ringGap = bg,
                        )
                    }
                },
            )
            Box(Modifier.height(line + pad * 2), contentAlignment = Alignment.Center) {
                DismissX(onDismiss, dismissLabel, ink, bg, DsSpace.s3)
            }
        }
    }
}

// Even line lengths, so a wrap never leaves one word alone (the web's `text-wrap: pretty`).
private val BalancedLines = LineBreak(
    strategy = LineBreak.Strategy.Balanced,
    strictness = LineBreak.Strictness.Strict,
    wordBreak = LineBreak.WordBreak.Default,
)

/**
 * A toast's words, then its action (the web's wrapping flex row). The action ends the words'
 * line, centred on it, when the words fit on one line beside it, `--space-3` apart; otherwise it
 * starts the next line, flush with the words, its edge `--space-3` under their last line box
 * (below their [pad]). The test is the browser's: the words' max-content, the gap and
 * the action against the body. Both places mirror right to left.
 */
@Composable
private fun ToastBody(
    modifier: Modifier,
    pad: Dp,
    words: @Composable () -> Unit,
    action: (@Composable () -> Unit)?,
) = Layout({ words(); action?.invoke() }, modifier) { m, c ->
    val gap = DsSpace.s3.roundToPx()
    val loose = c.copy(minWidth = 0, minHeight = 0)
    val a = m.getOrNull(1)?.measure(loose)
    val beside = a != null && m[0].maxIntrinsicWidth(Constraints.Infinity) + gap + a.width <= c.maxWidth
    val t = m[0].measure(if (beside) loose.copy(maxWidth = c.maxWidth - gap - a!!.width) else loose)
    when {
        a == null -> layout(c.maxWidth, t.height) { t.placeRelative(0, 0) }
        beside -> {
            val h = maxOf(t.height, a.height)
            layout(c.maxWidth, h) {
                t.placeRelative(0, (h - t.height) / 2)
                a.placeRelative(c.maxWidth - a.width, (h - a.height) / 2)
            }
        }
        else -> {
            val y = t.height + (DsSpace.s3 - pad).coerceAtLeast(0.dp).roundToPx()
            layout(c.maxWidth, y + a.height) {
                t.placeRelative(0, 0)
                a.placeRelative(0, y)
            }
        }
    }
}
