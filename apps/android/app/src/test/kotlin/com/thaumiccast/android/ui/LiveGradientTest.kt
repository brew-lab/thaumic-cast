package com.thaumiccast.android.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.colorspace.ColorSpaces
import androidx.compose.ui.graphics.toArgb
import com.thaumiccast.android.ui.theme.DarkDsColors
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.LightDsColors
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs
import kotlin.math.atan2

/** The live gradient against packages/ui's tokens and the `drift` keyframes. */
class LiveGradientTest {
    private fun hue(color: Color): Float {
        val lab = color.convert(ColorSpaces.Oklab)
        return ((Math.toDegrees(atan2(lab.blue, lab.green).toDouble()) + 360) % 360).toFloat()
    }

    private fun channels(argb: Int) = listOf(argb shr 16 and 0xFF, argb shr 8 and 0xFF, argb and 0xFF)

    @Test
    fun `unturned, the stops are the web's sRGB fallback stops`() {
        // tokens.table.ts --live-stop-1..5: the OKLCH ramp sampled at fifths and mapped to sRGB.
        val web = mapOf(
            LightDsColors to listOf(0x611BA7, 0x7B19A4, 0x93169C, 0xAB1290, 0xC20D80),
            DarkDsColors to listOf(0xB48DF4, 0xC98BEC, 0xDD8BE2, 0xEF8BD4, 0xFE8DC5),
        )
        for ((colors, stops) in web) {
            liveStops(colors.liveFrom, colors.liveTo, 0f).zip(stops).forEach { (ours, theirs) ->
                channels(ours.toArgb()).zip(channels(theirs)).forEach { (a, b) ->
                    assertTrue("#%06X against #%06X".format(ours.toArgb() and 0xFFFFFF, theirs), abs(a - b) <= 3)
                }
            }
        }
    }

    @Test
    fun `a turn moves every stop's hue by as much`() {
        val still = liveStops(LightDsColors.liveFrom, LightDsColors.liveTo, 0f)
        val turned = liveStops(LightDsColors.liveFrom, LightDsColors.liveTo, -16f)
        still.zip(turned).forEach { (a, b) -> assertEquals(-16f, hue(b) - hue(a), 1.5f) }
    }

    @Test
    fun `the drift runs from its start to 0 and back, eased both ways`() {
        val dur = DsMotion.DUR_DRIFT.toLong()
        assertEquals(DsMotion.LIVE_DRIFT_FROM, driftShift(0), 1e-4f)
        assertEquals(0f, driftShift(dur), 1e-4f)
        assertEquals(DsMotion.LIVE_DRIFT_FROM, driftShift(2 * dur), 1e-4f)
        // The way back retraces the way out, as `alternate` does.
        assertEquals(driftShift(dur / 4), driftShift(2 * dur - dur / 4), 1e-4f)
        // Eased by --ease-effects, not run at an even pace.
        assertEquals(DsMotion.LIVE_DRIFT_FROM * (1 - DsMotion.easeEffects.transform(0.25f)), driftShift(dur / 4), 1e-4f)
    }
}
