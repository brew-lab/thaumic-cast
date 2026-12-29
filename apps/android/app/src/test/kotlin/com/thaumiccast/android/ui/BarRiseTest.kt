package com.thaumiccast.android.ui

import androidx.compose.ui.layout.AlignmentLine
import org.junit.Assert.assertEquals
import org.junit.Test

/** How far a [Page]'s bar rises over it ([barRise]), and how much further the page then scrolls ([barReach]). */
class BarRiseTest {
    private val pad = 8

    @Test
    fun `a bar rises by every row of its words but the last`() {
        assertEquals(0, barRise(top = pad, last = pad, pad))
        assertEquals(16, barRise(top = pad, last = pad + 16, pad))
        assertEquals(32, barRise(top = pad, last = pad + 32, pad))
    }

    @Test
    fun `a bar with no words does not rise`() =
        assertEquals(0, barRise(AlignmentLine.Unspecified, AlignmentLine.Unspecified, pad))

    @Test
    fun `words under a Toast do not rise over it, and rise as it goes`() {
        val rises = listOf(56, 24, 8, 0).map { toast -> barRise(top = pad + toast, last = pad + toast + 32, pad) }
        assertEquals(listOf(0, 8, 24, 32), rises)
    }

    @Test
    fun `the page scrolls further at once for a taller bar`() =
        assertEquals(32, barReach(over = 32, had = 0, at = 75, most = 75))

    @Test
    fun `a page scrolled clear of the words stays there as they get shorter`() {
        assertEquals(32, barReach(over = 0, had = 32, at = 107, most = 107))
        assertEquals(12, barReach(over = 0, had = 32, at = 87, most = 107))
    }

    @Test
    fun `what is out of view is given back`() {
        assertEquals(0, barReach(over = 0, had = 32, at = 75, most = 107))
        assertEquals(0, barReach(over = 0, had = 32, at = 0, most = 107))
        assertEquals(16, barReach(over = 16, had = 32, at = 0, most = 107))
    }

    @Test
    fun `a page too short to scroll gives it all back`() {
        assertEquals(0, barReach(over = 0, had = 32, at = 0, most = 0))
        assertEquals(0, barReach(over = 0, had = 32, at = 0, most = 22))
    }

    @Test
    fun `a page not laid out yet scrolls no further`() = assertEquals(0, barReach(over = 0, had = 0, at = 0, most = Int.MAX_VALUE))
}
