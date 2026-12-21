package com.thaumiccast.android.baselineprofile

import androidx.benchmark.macro.junit4.BaselineProfileRule
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Records the app's Baseline Profile from a real run on a connected phone: a cold start, the
 * rooms found, and Settings opened and left ([browse]), repeated until the profile holds still.
 * The same rules also make the startup profile, which lays out the release dex for a cold start.
 * Run it through the plugin, never on its own: see build.gradle.kts.
 */
@RunWith(AndroidJUnit4::class)
class BaselineProfileGenerator {
    @get:Rule
    val rule = BaselineProfileRule()

    @Test
    fun generate() = rule.collect(packageName = targetPackage, includeInStartupProfile = true) {
        pressHome()
        allowNetwork()
        startActivityAndWait()
        awaitMainScreen()
        browse()
    }
}
