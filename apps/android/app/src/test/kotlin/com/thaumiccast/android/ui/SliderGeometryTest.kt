package com.thaumiccast.android.ui

import org.junit.Assert.assertEquals
import org.junit.Test

class SliderGeometryTest {
    @Test
    fun `a value sits along the range, kept within it`() {
        assertEquals(0f, SliderGeometry.fractionOf(0, 0, 100))
        assertEquals(0.3f, SliderGeometry.fractionOf(30, 0, 100))
        assertEquals(1f, SliderGeometry.fractionOf(120, 0, 100))
        assertEquals(0f, SliderGeometry.fractionOf(5, 10, 10))
    }

    @Test
    fun `the handle's centre runs half its width in from each end`() {
        assertEquals(2f, SliderGeometry.centreAt(0f, 104f, 4f))
        assertEquals(102f, SliderGeometry.centreAt(1f, 104f, 4f))
        assertEquals(52f, SliderGeometry.centreAt(0.5f, 104f, 4f))
    }

    @Test
    fun `a touch picks the nearest step, and past the ends the end`() {
        assertEquals(50, SliderGeometry.valueAt(52f, 104f, 4f, 0, 100, 1))
        assertEquals(0, SliderGeometry.valueAt(-10f, 104f, 4f, 0, 100, 1))
        assertEquals(100, SliderGeometry.valueAt(200f, 104f, 4f, 0, 100, 1))
        assertEquals(50, SliderGeometry.valueAt(50f, 104f, 4f, 0, 100, 10))
        assertEquals(0, SliderGeometry.valueAt(3f, 4f, 4f, 0, 100, 1))
    }

    @Test
    fun `page keys move ten steps and arrows one, within the range`() {
        assertEquals(40, SliderGeometry.pageStep(30, 1, true, 0, 100))
        assertEquals(100, SliderGeometry.pageStep(95, 1, true, 0, 100))
        assertEquals(0, SliderGeometry.pageStep(5, 1, false, 0, 100))
        assertEquals(31, SliderGeometry.keyStep(30, 1, true, 0, 100))
        assertEquals(0, SliderGeometry.keyStep(0, 1, false, 0, 100))
    }
}
