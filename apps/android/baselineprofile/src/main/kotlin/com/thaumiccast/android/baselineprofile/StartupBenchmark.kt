package com.thaumiccast.android.baselineprofile

import androidx.benchmark.macro.BaselineProfileMode
import androidx.benchmark.macro.CompilationMode
import androidx.benchmark.macro.StartupMode
import androidx.benchmark.macro.StartupTimingMetric
import androidx.benchmark.macro.junit4.MacrobenchmarkRule
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The app's cold start to its main screen drawn, on the R8 build, with no ahead-of-time
 * compilation ([none], a fresh install with no profile) and with the Baseline Profile
 * ([baselineProfile], a fresh install from the Play Store or with the .dm).
 * Each prints its `timeToInitialDisplayMs` (min, median, max); how to run it is in build.gradle.kts.
 */
@RunWith(AndroidJUnit4::class)
class StartupBenchmark {
    @get:Rule
    val rule = MacrobenchmarkRule()

    /** No AOT compilation: every method interpreted or JIT-compiled as it runs. */
    @Test
    fun none() = startup(CompilationMode.None())

    /** Compiled from the Baseline Profile the APK carries; fails if it carries none. */
    @Test
    fun baselineProfile() = startup(CompilationMode.Partial(BaselineProfileMode.Require))

    private fun startup(compilation: CompilationMode) = rule.measureRepeated(
        packageName = targetPackage,
        metrics = listOf(StartupTimingMetric()),
        compilationMode = compilation,
        startupMode = StartupMode.COLD,
        iterations = 10,
        setupBlock = {
            pressHome()
            allowNetwork()
        },
    ) {
        startActivityAndWait()
        awaitMainScreen()
    }
}
