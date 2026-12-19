package com.thaumiccast.android.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.style.TextAlign
import com.thaumiccast.android.R
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.LocalDsColors

/** What an EmptyState stands for (M-empty). Every word is the caller's. */
enum class EmptyKind {
    /** Nothing to show: the idle mark. */
    EMPTY,

    /** Still asking: the Clacks in place of the mark. */
    SEARCHING,

    /** Nothing connected: the idle mark. */
    OFFLINE,
}

/**
 * What a list shows when it has nothing in it (DESIGN.md M-empty, P-states): the idle mark
 * (never lit), or the Clacks while [kind] is searching, in `--on-surface-variant` beside the
 * [title] (Geist, `--text-5`) and the [body], then the [action]. Under 25rem of its own width the
 * art sits beside the words at `--size-art-md`, start-aligned, in `--text-3`; from 25rem art,
 * words and action stack and centre, the art at `--size-art-lg` and the body at `--text-4` on
 * the `--track-card` measure. [stacked] stacks and centres it at any width: in a Card that fills
 * the room down to the bar (§11 call 109). It takes no focus when it appears, and its words are
 * never a live region: what changed is said by what changed it.
 */
@Composable
fun DsEmptyState(
    body: String?,
    modifier: Modifier = Modifier,
    kind: EmptyKind = EmptyKind.EMPTY,
    title: String? = null,
    stacked: Boolean = false,
    action: (@Composable () -> Unit)? = null,
) {
    val ink = LocalDsColors.current.onSurfaceVariant
    BoxWithConstraints(modifier.fillMaxWidth()) {
        val wide = stacked || maxWidth >= WIDE
        val art = @Composable {
            Box(Modifier.size(if (wide) DsSize.sizeArtLg else DsSize.sizeArtMd), contentAlignment = Alignment.Center) {
                if (kind == EmptyKind.SEARCHING) {
                    Clacks(small = false, ink)
                } else {
                    Image(painterResource(R.drawable.ic_mark), null, Modifier.fillMaxSize(), colorFilter = ColorFilter.tint(ink))
                }
            }
        }
        val align = if (wide) TextAlign.Center else TextAlign.Start
        val words = @Composable { m: Modifier ->
            Column(m, verticalArrangement = Arrangement.spacedBy(DsSpace.s1)) {
                title?.let { BasicText(it, Modifier.fillMaxWidth(), style = heading(DsType.text5).copy(textAlign = align)) }
                body?.let {
                    BasicText(it, Modifier.fillMaxWidth(), style = body(if (wide) DsType.text4 else DsType.text3, ink).copy(textAlign = align))
                }
            }
        }
        if (wide) {
            Column(
                Modifier.fillMaxWidth().padding(DsSpace.s6),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(DsSpace.s4),
            ) {
                art()
                words(Modifier.widthIn(max = DsSize.trackCard))
                action?.invoke()
            }
        } else {
            Column(Modifier.padding(DsSpace.s3), verticalArrangement = Arrangement.spacedBy(DsSpace.s3)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DsSpace.s3)) {
                    art()
                    words(Modifier.weight(1f))
                }
                // Under the words, on their edge: the art's column and the gap stay empty.
                action?.let { Box(Modifier.padding(start = DsSize.sizeArtMd + DsSpace.s3)) { it() } }
            }
        }
    }
}
