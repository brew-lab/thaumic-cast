pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
    }
}

rootProject.name = "thaumic-cast-android"
include(":app")
// Records the app's Baseline Profile on a connected phone (see baselineprofile/build.gradle.kts).
include(":baselineprofile")
