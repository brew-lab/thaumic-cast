package com.thaumiccast.android.baselineprofile

import androidx.benchmark.macro.MacrobenchmarkScope
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.Direction
import androidx.test.uiautomator.Until
import java.util.regex.Pattern

/**
 * The app under test's application id, which the Baseline Profile plugin passes to the run
 * (`com.thaumiccast.android.profile`, the build types it records and measures against).
 */
internal val targetPackage: String
    get() = requireNotNull(InstrumentationRegistry.getArguments().getString("androidx.benchmark.targetPackageName")) {
        "No target package: run through the Baseline Profile plugin's tasks (see build.gradle.kts)."
    }

// The app's test tags (Page's SETTINGS_TAG, RoomPicker's ROOM_TAG and ROOMS_WAIT_TAG,
// Onboarding's SKIP_TAG), which ScreenSwap shows UI Automator as resource ids.
private const val SETTINGS = "settings"
private const val SKIP = "skip"
private const val ROOM = "room"
private const val ROOMS_WAIT = "rooms-wait"

/** How long the main screen has to show after a start. */
private const val SCREEN_MS = 10_000L

/** How long the rooms have to be found: none on this Wi-Fi is no failure, only a shorter journey. */
private const val ROOMS_MS = 8_000L

/** How long a screen change or a row's tap has to settle. */
private const val SETTLE_MS = 2_000L

/**
 * Grants the Local network permission (Android 17 and later), so the app finds rooms rather
 * than asking for it. On earlier versions there is no such permission and the grant does nothing.
 */
internal fun MacrobenchmarkScope.allowNetwork() {
    device.executeShellCommand("pm grant $packageName android.permission.ACCESS_LOCAL_NETWORK")
}

/**
 * Waits until the main screen is drawn, past the first-run tour: its Settings button, and a room's row or the
 * EmptyState in their place ("Looking for rooms…", or why none can be found).
 */
internal fun MacrobenchmarkScope.awaitMainScreen() {
    // A fresh install opens on the first-run tour: Skip it, once, and the main screen follows.
    check(device.wait(Until.hasObject(By.res(Pattern.compile("$SETTINGS|$SKIP"))), SCREEN_MS)) { "No screen showed." }
    device.findObject(By.res(SKIP))?.click()
    check(device.wait(Until.hasObject(By.res(SETTINGS)), SCREEN_MS)) { "The main screen did not show." }
    // Checked, so a tag renamed in the app fails the run rather than thinning the profile.
    check(device.wait(Until.hasObject(By.res(Pattern.compile("$ROOM|$ROOMS_WAIT"))), SCREEN_MS)) { "No room row or EmptyState showed." }
}

/**
 * The journey the Baseline Profile is recorded from, after a cold start: the rooms found (if
 * any, within [ROOMS_MS]), the first chosen and let go again, then Settings opened, scrolled
 * through and left by Back. The cast itself needs Android's capture consent, so it is not part
 * of it; nor, then, are the cast's fold and add list.
 */
internal fun MacrobenchmarkScope.browse() {
    if (device.wait(Until.hasObject(By.res(ROOM)), ROOMS_MS)) {
        repeat(2) {
            device.findObject(By.res(ROOM))?.click()
            device.waitForIdle(SETTLE_MS)
        }
    }
    device.findObject(By.res(SETTINGS)).click()
    // The main screen leaves the accessibility tree as Settings comes in (ScreenSwap).
    check(device.wait(Until.gone(By.res(SETTINGS)), SETTLE_MS)) { "Settings did not open." }
    device.findObject(By.scrollable(true))?.let { page ->
        page.setGestureMargin(device.displayWidth / 10)
        page.fling(Direction.DOWN)
        page.fling(Direction.UP)
    }
    device.pressBack()
    check(device.wait(Until.hasObject(By.res(SETTINGS)), SETTLE_MS)) { "Back did not leave Settings." }
    device.waitForIdle(SETTLE_MS)
}
