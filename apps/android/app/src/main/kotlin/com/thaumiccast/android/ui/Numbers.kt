package com.thaumiccast.android.ui

import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalLocale
import java.util.Locale

/**
 * This number as [locale] writes it, in its own digits ("٣٠" in Arabic, "30" in English), for a
 * number shown on its own rather than through a word's `%d`. It goes through the same formatter
 * as a word's `%1$d`, so the two always agree, without grouping.
 */
fun Int.shown(locale: Locale): String = "%d".format(locale, this)

/** This number in the app's locale's digits, as [shown] with a locale writes it. */
@Composable
fun Int.shown(): String = shown(LocalLocale.current.platformLocale)
