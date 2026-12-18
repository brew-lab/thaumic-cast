package com.thaumiccast.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalLocale
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import com.thaumiccast.android.ui.theme.DsColors
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.Geist
import com.thaumiccast.android.ui.theme.Glyph
import com.thaumiccast.android.ui.theme.LocalDsColors

/** The Badge tones (A-badge). The count tone is retired, as on the web. */
enum class BadgeTone {
    /** Filled `--cast-badge`: casting. */
    CASTING,

    /** Outlined, no mark. */
    NEUTRAL,

    /** The warning container and glyph ("In use"). */
    WARNING,

    /** The danger container and glyph. */
    DANGER,

    /** Outlined, led by the Clacks ("Joining…"). */
    BUSY,
}

/**
 * How a Badge tone draws (Badge.module.css's `--badge-*`).
 *
 * @property fill the fill, transparent for the outlined tones.
 * @property ink the word.
 * @property edge the `--line-hair` edge, transparent for the filled tones.
 * @property glyph the leading glyph and its colour, so the tone is never colour alone; null when
 *   there is none (busy leads with the Clacks instead).
 */
data class BadgePaint(val fill: Color, val ink: Color, val edge: Color, val glyph: Pair<List<String>, Color>?)

/** The colours and mark of [tone] in [c] (packages/ui Badge `badgeMark` and its CSS). */
fun badgePaint(tone: BadgeTone, c: DsColors): BadgePaint = when (tone) {
    BadgeTone.CASTING -> BadgePaint(c.castBadge, c.onCastBadge, Color.Transparent, null)
    BadgeTone.NEUTRAL, BadgeTone.BUSY -> BadgePaint(Color.Transparent, c.onSurfaceVariant, c.outline, null)
    BadgeTone.WARNING, BadgeTone.DANGER -> {
        val t = if (tone == BadgeTone.WARNING) Tone.WARNING else Tone.DANGER
        toneColors(t, c).let { BadgePaint(it.container, it.onContainer, Color.Transparent, toneGlyph(t) to it.glyph) }
    }
}

/**
 * A status word (A-badge): the [label] in Geist 600 caps at `--text-1`, `--size-badge` tall,
 * fully round, `--space-3` inline padding inside a `--line-hair` edge (transparent when filled).
 * A leading glyph (`--icon-sm` × .75) sits `--space-2` from the start and from the word; busy's
 * Clacks, which fills its box to the corners, sits `--space-2-5` from both. It is never focusable
 * and never truncated, and it never announces itself: the row it sits in says it.
 */
@Composable
fun DsBadge(label: String, tone: BadgeTone) {
    val paint = badgePaint(tone, LocalDsColors.current)
    val shape = RoundedCornerShape(50)
    val lead = when {
        tone == BadgeTone.BUSY -> DsSpace.s2_5
        paint.glyph != null -> DsSpace.s2
        else -> DsSpace.s3
    }
    Row(
        Modifier
            .height(DsSize.sizeBadge)
            .background(paint.fill, shape)
            .border(DsShape.lineHair, paint.edge, shape)
            .padding(horizontal = DsShape.lineHair)
            .padding(start = lead, end = DsSpace.s3),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(if (tone == BadgeTone.BUSY) DsSpace.s2_5 else DsSpace.s2),
    ) {
        if (tone == BadgeTone.BUSY) Clacks(small = true, paint.ink)
        paint.glyph?.let { (glyph, ink) -> Glyph(glyph, ink, DsSize.iconSm * 0.75f) }
        BasicText(
            label.uppercase(LocalLocale.current.platformLocale),
            style = TextStyle(
                color = paint.ink,
                fontFamily = Geist,
                fontWeight = FontWeight.SemiBold,
                fontSize = DsType.text1.size,
                lineHeight = DsType.text1.lineHeight,
                letterSpacing = DsType.text1.tracking,
            ),
        )
    }
}
