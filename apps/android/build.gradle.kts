plugins {
    id("com.android.application") version "9.5.3" apply false
    // The Compose compiler matches the Kotlin AGP 9.5.3 builds with (KGP 2.2.10); declaring it
    // here also aligns KGP to the same version.
    id("org.jetbrains.kotlin.plugin.compose") version "2.2.10" apply false
}
