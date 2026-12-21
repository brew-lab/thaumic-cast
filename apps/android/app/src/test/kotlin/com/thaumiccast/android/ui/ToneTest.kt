package com.thaumiccast.android.ui

import androidx.compose.ui.graphics.Color
import com.thaumiccast.android.ui.theme.DarkDsColors
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.LightDsColors
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ToneTest {
    @Test
    fun `each tone reads its own status set`() {
        val c = LightDsColors
        assertEquals(ToneColors(c.dangerContainer, c.onDangerContainer, c.dangerGlyph, c.dangerInk), toneColors(Tone.DANGER, c))
        assertEquals(ToneColors(c.warningContainer, c.onWarningContainer, c.warningGlyph, c.warningInk), toneColors(Tone.WARNING, c))
        assertEquals(ToneColors(c.infoContainer, c.onInfoContainer, c.infoGlyph, c.infoInk), toneColors(Tone.INFO, c))
    }

    @Test
    fun `a tone's glyph is the on-container colour in light and the ink in dark`() {
        for (tone in Tone.entries) {
            assertEquals(toneColors(tone, LightDsColors).onContainer, toneColors(tone, LightDsColors).glyph)
            assertEquals(toneColors(tone, DarkDsColors).ink, toneColors(tone, DarkDsColors).glyph)
        }
    }

    @Test
    fun `each tone carries its own glyph, so it is never colour alone`() {
        assertEquals(listOf(DsGlyphs.danger, DsGlyphs.warning, DsGlyphs.info), Tone.entries.map(::toneGlyph))
    }

    @Test
    fun `a notice says its lead and text as one message, stopped between them`() {
        assertEquals("No speaker can be reached. Check the Wi-Fi.", noticeSaid("No speaker can be reached", "Check the Wi-Fi."))
        assertEquals("Ready? Go.", noticeSaid("Ready?", "Go."))
        assertEquals("Only the lead", noticeSaid("Only the lead", null))
        assertEquals("Only the text.", noticeSaid(null, "Only the text."))
        assertEquals("Lead", noticeSaid("Lead", ""))
        assertNull(noticeSaid(null, null))
        assertNull(noticeSaid("", ""))
    }

    @Test
    fun `a lead that ends in another script's closing mark takes no Latin stop`() {
        assertEquals("准备好了？ 开始。", noticeSaid("准备好了？", "开始。"))
        assertEquals("جاهز؟ ابدأ", noticeSaid("جاهز؟", "ابدأ"))
    }

    @Test
    fun `a badge's tone is never colour alone`() {
        val c = LightDsColors
        assertEquals(BadgePaint(Color.Transparent, c.onSurfaceVariant, c.outline, null), badgePaint(BadgeTone.NEUTRAL, c))
        assertEquals(badgePaint(BadgeTone.NEUTRAL, c), badgePaint(BadgeTone.BUSY, c))
        assertEquals(BadgePaint(c.castBadge, c.onCastBadge, Color.Transparent, null), badgePaint(BadgeTone.CASTING, c))
        assertEquals(
            BadgePaint(c.warningContainer, c.onWarningContainer, Color.Transparent, DsGlyphs.warning to c.warningGlyph),
            badgePaint(BadgeTone.WARNING, c),
        )
        assertEquals(
            BadgePaint(c.dangerContainer, c.onDangerContainer, Color.Transparent, DsGlyphs.danger to c.dangerGlyph),
            badgePaint(BadgeTone.DANGER, c),
        )
    }
}
