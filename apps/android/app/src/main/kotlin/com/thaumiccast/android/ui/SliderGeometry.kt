package com.thaumiccast.android.ui

import kotlin.math.roundToInt

/**
 * Where values sit along a Slider and which value a touch picks, as packages/ui Slider's
 * `geometry.ts` and the native range it wraps: the handle's centre runs from half its width
 * in from one end of the track to half its width in from the other.
 */
internal object SliderGeometry {
    /** Where [value] sits along [min] to [max], from 0 to 1 (`percentOf`, as a fraction). */
    fun fractionOf(value: Int, min: Int, max: Int): Float =
        if (max <= min) 0f else ((value - min).toFloat() / (max - min)).coerceIn(0f, 1f)

    /** The handle's centre for [fraction] on a track [width] long with a [handle]-wide handle. */
    fun centreAt(fraction: Float, width: Float, handle: Float): Float = fraction * (width - handle) + handle / 2

    /**
     * The value a touch at [x] picks on a track [width] long with a [handle]-wide handle: the
     * nearest [step] from [min], kept in range.
     */
    fun valueAt(x: Float, width: Float, handle: Float, min: Int, max: Int, step: Int): Int {
        val span = width - handle
        val fraction = if (span <= 0f) 0f else ((x - handle / 2) / span).coerceIn(0f, 1f)
        val steps = ((fraction * (max - min)) / step).roundToInt()
        return (min + steps * step).coerceIn(min, max)
    }

    /** The value after Page Up ([up]) or Page Down: ten steps, kept in range (`pageStep`). */
    fun pageStep(value: Int, step: Int, up: Boolean, min: Int, max: Int): Int =
        (value + (if (up) 1 else -1) * step * PAGE).coerceIn(min, max)

    /** The value after an arrow key: one step, kept in range. */
    fun keyStep(value: Int, step: Int, up: Boolean, min: Int, max: Int): Int =
        (value + if (up) step else -step).coerceIn(min, max)

    /** Steps a Page Up or Page Down moves (DESIGN.md A-slider). */
    const val PAGE = 10
}
