package com.thaumiccast.android.ui

import android.content.Context
import android.util.Log
import android.view.View
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.font.createFontFamilyResolver
import androidx.compose.ui.text.intl.LocaleList
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import com.thaumiccast.android.Words
import com.thaumiccast.android.core.TAG
import com.thaumiccast.android.motion.MotionTrace
import com.thaumiccast.android.ui.theme.DsType
import kotlin.concurrent.thread

/**
 * Lays out a sample in every text style once on a background thread, so the fonts, ICU and the
 * text code are paged in before the main thread's first measure. Never waited on; a failure is
 * logged and dropped. Once per process, from the main thread.
 *
 * Called from MainActivity.onCreate, not Application.onCreate: the process also starts with no
 * UI (the route provider, the tile, a service restart), and those starts have no text.
 */
internal fun warmText(app: Context) {
    if (warmed) return
    warmed = true
    thread(name = "TextWarmup", isDaemon = true) {
        try {
            MotionTrace.section("TextWarmup") { measureStyles(app) }
        } catch (t: Throwable) {
            Log.w(TAG, "text warmup failed", t)
        }
    }
}

/** Set on the main thread once the warmup has started. */
private var warmed = false

/** Measures a sample in each step's body (400, 600) and heading (Geist 600) styles. */
private fun measureStyles(context: Context) {
    val config = context.resources.configuration
    val direction = if (config.layoutDirection == View.LAYOUT_DIRECTION_RTL) LayoutDirection.Rtl else LayoutDirection.Ltr
    val locales = LocaleList(config.locales.toLanguageTags())
    val measurer = TextMeasurer(createFontFamilyResolver(context), locales, Density(context), direction)
    // In the app's language, so its script's font and shaping are the ones paged in.
    val sample = "${Words(context.resources).startCasting} ${12.shown(config.locales[0])}"
    for (step in DsType.steps) {
        for (style in listOf(body(step, Color.Black), body(step, Color.Black, strong = true), heading(step, Color.Black))) {
            measurer.measure(sample, style)
        }
    }
}
