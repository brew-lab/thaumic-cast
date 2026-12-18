package com.thaumiccast.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.Glyph
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.ui.theme.arrival
import com.thaumiccast.android.ui.theme.rememberArrival
import com.thaumiccast.android.words

/**
 * Says what happened when the control that caused it has gone (DESIGN.md M-toast): "Kitchen left
 * this cast", with Undo after a removal. It has no tones: the inverse surface, the info glyph in
 * `--outline-variant`, the [text] (which wraps, never cut off), a quiet [action] in
 * `--primary-container` and the X; those two tokens read as the other theme's inks on it, and
 * the focus ring takes `--primary-container` too. It lives in flow (a bar, never an overlay), so
 * it has no shadow. One at a time and never on a timer: the caller clears it on the next action,
 * on X ([onDismiss]) or on leaving. It arrives as a Notice does, and TalkBack hears the text once,
 * politely; it never takes focus. The action's name carries the text ("Undo: Kitchen left this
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
    val bg = c.inverseSurface
    CompositionLocalProvider(LocalDsColors provides c.copy(focus = c.primaryContainer)) {
        Row(
            modifier
                .fillMaxWidth()
                .arrival(rememberArrival())
                .background(bg, RoundedCornerShape(DsShape.radiusNotice))
                .heightIn(min = DsSize.controlSm)
                .padding(start = DsSpace.s4, end = DsSpace.s1, top = DsSpace.s1, bottom = DsSpace.s1),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(DsSpace.s3),
        ) {
            Glyph(DsGlyphs.info, c.outlineVariant, DsSize.iconSm)
            BasicText(
                text,
                Modifier
                    .weight(1f)
                    .padding(vertical = DsSpace.s1)
                    .semantics { liveRegion = LiveRegionMode.Polite },
                style = body(DsType.text3, c.onInverseSurface),
            )
            action?.let {
                DsButton(
                    it.label,
                    it.onClick,
                    Modifier.semantics { contentDescription = "${it.label}: $text" },
                    kind = ButtonKind.QUIET,
                    small = true,
                    onInk = c.primaryContainer,
                    ringGap = bg,
                )
            }
            DismissX(onDismiss, dismissLabel, c.onInverseSurface, bg, DsSpace.s3)
        }
    }
}
