package com.thaumiccast.android.ui

import androidx.compose.ui.graphics.Color
import com.thaumiccast.android.ui.theme.DsColors
import com.thaumiccast.android.ui.theme.DsGlyphs

/**
 * The tones a message takes (DESIGN.md M-notice, M-noticeline; T-colour's status sets). There is
 * no success tone, as on the web.
 */
enum class Tone {
    /** Something failed or blocks: the danger set and the `danger` glyph. */
    DANGER,

    /** Something may go wrong: the warning set and the `warning` glyph. */
    WARNING,

    /** Worth knowing: the info set and the `info` glyph. */
    INFO,
}

/**
 * One tone's colours, as `[data-tone]` points the `--tone-*` tokens at its set.
 *
 * @property container the fill (`--tone-container`).
 * @property onContainer the words on it (`--on-tone-container`).
 * @property glyph the glyph on it (`--tone-glyph`: the on-container colour in light, the ink in dark).
 * @property ink the tone as ink on a surface (`--tone-ink`): a filled danger Button's fill.
 */
data class ToneColors(val container: Color, val onContainer: Color, val glyph: Color, val ink: Color)

/** The colours of [tone] in [c]. */
fun toneColors(tone: Tone, c: DsColors): ToneColors = when (tone) {
    Tone.DANGER -> ToneColors(c.dangerContainer, c.onDangerContainer, c.dangerGlyph, c.dangerInk)
    Tone.WARNING -> ToneColors(c.warningContainer, c.onWarningContainer, c.warningGlyph, c.warningInk)
    Tone.INFO -> ToneColors(c.infoContainer, c.onInfoContainer, c.infoGlyph, c.infoInk)
}

/** The glyph [tone] carries, so the tone is never told by colour alone. */
fun toneGlyph(tone: Tone): List<String> = when (tone) {
    Tone.DANGER -> DsGlyphs.danger
    Tone.WARNING -> DsGlyphs.warning
    Tone.INFO -> DsGlyphs.info
}

/**
 * The marks that already close a lead, so it takes no "." of its own: Latin's, the full-width
 * CJK ones, Arabic's question mark and Devanagari's danda.
 */
private const val CLOSING_MARKS = ".!?:。！？：؟।"

/**
 * What a notice says when it arrives (packages/ui Notice `noticeAnnouncement`): the lead and the
 * text as one message, with a full stop after a lead that has no closing mark of its own, so
 * TalkBack pauses between them. Null when there is nothing to say.
 */
fun noticeSaid(lead: String?, text: String?): String? {
    val head = lead.orEmpty()
    val stop = head.isNotEmpty() && !text.isNullOrEmpty() && head.last() !in CLOSING_MARKS
    return listOf(if (stop) "$head." else head, text.orEmpty()).filter { it.isNotEmpty() }.joinToString(" ")
        .ifEmpty { null }
}
