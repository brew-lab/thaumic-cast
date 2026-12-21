plugins {
    id("com.android.application") version "9.5.3" apply false
    id("com.android.test") version "9.5.3" apply false
    // Records the Baseline Profile from a real run of the app (:baselineprofile) and packages it.
    id("androidx.baselineprofile") version "1.5.0" apply false
    // The Compose compiler matches the Kotlin AGP 9.5.3 builds with (KGP 2.2.10); declaring it
    // here also aligns KGP to the same version.
    id("org.jetbrains.kotlin.plugin.compose") version "2.2.10" apply false
}
