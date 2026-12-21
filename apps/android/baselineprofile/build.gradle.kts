// Records the app's Baseline Profile from a real run on a connected phone, and measures what it
// buys at startup. Nothing here runs in a build or in CI: both need a device.
//
// With the phone plugged in, USB debugging on and no other device attached, from apps/android:
//
//   ./gradlew :app:generateBaselineProfile
//
// installs the app without R8 (nonMinifiedRelease, as com.thaumiccast.android.profile), runs
// BaselineProfileGenerator until the profile is stable, and writes
// app/src/release/generated/baselineProfiles/baseline-prof.txt, which the release and benchmark
// builds package. Commit that file (and delete the hand-written app/src/main/baseline-prof.txt
// with the first one).
//
//   ./gradlew :baselineprofile:connectedBenchmarkReleaseAndroidTest
//
// runs StartupBenchmark on the R8 build (benchmarkRelease): cold starts with no AOT compilation
// against the Baseline Profile. The timings print in the test output and land as JSON in
// baselineprofile/build/outputs/connected_android_test_additional_output/benchmarkRelease/.
//
// Connected devices must run Android 13 (API 33) or later, or be rooted.
plugins {
    id("com.android.test")
    id("androidx.baselineprofile")
}

android {
    namespace = "com.thaumiccast.android.baselineprofile"
    compileSdk {
        version = release(37) {
            minorApiLevel = 1
        }
    }

    defaultConfig {
        // Match :app.
        minSdk = 29
        targetSdk = 37
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    targetProjectPath = ":app"

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

kotlin {
    compilerOptions {
        allWarningsAsErrors = true
    }
}

// The plugged-in phone, not a Gradle managed device.
baselineProfile {
    useConnectedDevices = true
}

dependencies {
    implementation("androidx.benchmark:benchmark-macro-junit4:1.5.0")
    implementation("androidx.test.ext:junit:1.3.0")
    implementation("androidx.test.uiautomator:uiautomator:2.4.1")
}
