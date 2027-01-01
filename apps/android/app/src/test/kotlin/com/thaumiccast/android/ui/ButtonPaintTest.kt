package com.thaumiccast.android.ui

import androidx.compose.ui.graphics.Color
import com.thaumiccast.android.ui.theme.DarkDsColors
import com.thaumiccast.android.ui.theme.LightDsColors
import org.junit.Assert.assertEquals
import org.junit.Test

class ButtonPaintTest {
    private val c = LightDsColors
    private val none = Color.Transparent

    private fun paint(
        kind: ButtonKind,
        danger: Boolean = false,
        status: ButtonStatus = ButtonStatus.IDLE,
        enabled: Boolean = true,
        onInk: Color? = null,
    ) = buttonPaint(kind, danger, status, enabled, c, onInk)

    @Test
    fun `tonal danger is Stop's danger container, its glyph in the tone's glyph colour`() {
        assertEquals(
            ButtonPaint(c.dangerContainer, c.onDangerContainer, c.dangerGlyph, none),
            paint(ButtonKind.TONAL, danger = true),
        )
        val dark = buttonPaint(ButtonKind.TONAL, true, ButtonStatus.IDLE, true, DarkDsColors)
        assertEquals(DarkDsColors.dangerInk, dark.lead)
    }

    @Test
    fun `filled danger is the danger ink with on-danger`() {
        assertEquals(ButtonPaint(c.dangerInk, c.onDanger, c.onDanger, none), paint(ButtonKind.FILLED, danger = true))
    }

    @Test
    fun `danger holds for filled and tonal only`() {
        assertEquals(paint(ButtonKind.QUIET), paint(ButtonKind.QUIET, danger = true))
        assertEquals(paint(ButtonKind.OUTLINE), paint(ButtonKind.OUTLINE, danger = true))
    }

    @Test
    fun `failed is the danger container on every kind`() {
        val failed = ButtonPaint(c.dangerContainer, c.onDangerContainer, c.dangerGlyph, none)
        for (kind in ButtonKind.entries) assertEquals(kind.name, failed, paint(kind, status = ButtonStatus.FAILED))
    }

    @Test
    fun `busy keeps the idle colours`() {
        for (kind in ButtonKind.entries) {
            for (danger in listOf(false, true)) {
                assertEquals(paint(kind, danger), paint(kind, danger, ButtonStatus.BUSY))
            }
        }
    }

    @Test
    fun `disabled wins over danger and failed, with a fill only where the kind has one`() {
        val ink = c.onSurface.copy(alpha = 0.38f)
        val faint = c.onSurface.copy(alpha = 0.12f)
        assertEquals(ButtonPaint(faint, ink, ink, none), paint(ButtonKind.TONAL, true, ButtonStatus.FAILED, false))
        assertEquals(ButtonPaint(faint, ink, ink, none), paint(ButtonKind.FILLED, enabled = false))
        assertEquals(ButtonPaint(none, ink, ink, none), paint(ButtonKind.QUIET, enabled = false))
        assertEquals(ButtonPaint(none, ink, ink, faint), paint(ButtonKind.OUTLINE, enabled = false))
    }

    @Test
    fun `outline and quiet take a notice's ink, and outline its edge too`() {
        val on = c.onWarningContainer
        assertEquals(ButtonPaint(none, c.primary, c.primary, c.outline), paint(ButtonKind.OUTLINE))
        assertEquals(ButtonPaint(none, on, on, on), paint(ButtonKind.OUTLINE, onInk = on))
        assertEquals(ButtonPaint(none, on, on, none), paint(ButtonKind.QUIET, onInk = on))
        assertEquals(paint(ButtonKind.FILLED), paint(ButtonKind.FILLED, onInk = on))
    }

    @Test
    fun `the bolt has Cast's fill while it is on, a quieter one while it is off, and Cast's grey with no room`() {
        assertEquals(paint(ButtonKind.FILLED), lowDelayPaint(on = true, enabled = true, c))
        assertEquals(ButtonPaint(c.containerHigh, c.onSurfaceVariant, c.onSurfaceVariant, none), lowDelayPaint(on = false, enabled = true, c))
        for (on in listOf(true, false)) assertEquals(paint(ButtonKind.FILLED, enabled = false), lowDelayPaint(on, enabled = false, c))
    }
}
