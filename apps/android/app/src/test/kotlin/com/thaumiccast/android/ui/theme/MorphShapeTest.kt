package com.thaumiccast.android.ui.theme

import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * A control's shape at rest is a round rect, not a path, so the GPU fills and clips it without
 * a stencil (a Button clips its words to it on every frame it draws).
 */
class MorphShapeTest {
    private val density = Density(2f)

    private fun rest(size: Size, spread: Float = 0f): Outline.Rounded {
        val outline = MorphShape(8.dp, 6.dp, 0f).spread(spread.dp).createOutline(size, LayoutDirection.Ltr, density)
        assertTrue("at rest the outline is $outline", outline is Outline.Rounded)
        return outline as Outline.Rounded
    }

    @Test
    fun `at rest it is the control's box with the rest radius on every corner`() {
        val r = rest(Size(200f, 88f)).roundRect
        assertEquals(0f, r.left, 0f)
        assertEquals(0f, r.top, 0f)
        assertEquals(200f, r.right, 0f)
        assertEquals(88f, r.bottom, 0f)
        for (corner in listOf(r.topLeftCornerRadius, r.topRightCornerRadius, r.bottomRightCornerRadius, r.bottomLeftCornerRadius)) {
            assertEquals(16f, corner.x, 0f)
            assertEquals(16f, corner.y, 0f)
        }
    }

    @Test
    fun `the focus ring's spread grows a round corner by the spread`() {
        assertEquals(16f + 6f, rest(Size(200f, 88f), spread = 3f).roundRect.topLeftCornerRadius.x, 1e-4f)
    }

    @Test
    fun `a corner is never more than half the short side`() {
        assertEquals(10f, rest(Size(200f, 20f)).roundRect.bottomRightCornerRadius.y, 0f)
    }
}
