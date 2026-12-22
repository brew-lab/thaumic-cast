import javax.inject.Inject
import org.gradle.process.ExecOperations

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
    // Packages the Baseline Profile :baselineprofile records on a phone.
    id("androidx.baselineprofile")
}

// The ABIs core is built for, and so the only ones the APK carries. Phones are arm64-v8a;
// `-Pthaumic.abis=arm64-v8a,x86_64` adds the emulator's.
val rustAbis: List<String> = providers.gradleProperty("thaumic.abis").getOrElse("arm64-v8a")
    .split(',').map(String::trim).filter(String::isNotEmpty)

// The release signing key, from an environment variable or a Gradle property of the same name
// (say in ~/.gradle/gradle.properties), never from the repository. Without a keystore the release
// build is still made, unsigned.
fun secret(name: String): String? =
    providers.environmentVariable(name).orElse(providers.gradleProperty(name)).orNull?.ifEmpty { null }
val releaseKeystore: String? = secret("THAUMIC_ANDROID_KEYSTORE")

android {
    namespace = "com.thaumiccast.android"
    // 37.1: Compose 1.13 needs it.
    compileSdk {
        version = release(37) {
            minorApiLevel = 1
        }
    }
    // Builds libthaumic_android.so through cargo-ndk (see CargoNdk below). r30 aligns LOAD
    // segments to 16 KB by default.
    ndkVersion = "30.0.16248370"

    defaultConfig {
        applicationId = "com.thaumiccast.android"
        // AudioPlaybackCapture arrived in Android 10 (API 29).
        minSdk = 29
        targetSdk = 37
        // Set at release from apps/android/package.json by scripts/sync-versions.ts (Changesets).
        versionCode = 102
        versionName = "0.1.2"
        ndk {
            abiFilters += rustAbis
        }
    }

    signingConfigs {
        if (releaseKeystore != null) {
            create("release") {
                storeFile = file(releaseKeystore)
                storePassword = secret("THAUMIC_ANDROID_KEYSTORE_PASSWORD")
                keyAlias = secret("THAUMIC_ANDROID_KEY_ALIAS")
                keyPassword = secret("THAUMIC_ANDROID_KEY_PASSWORD")
            }
        }
    }

    buildTypes {
        // The en-XA and ar-XB pseudolocales (Developer options, then Languages), which show a word
        // that skipped the resources, a string cut short when translated, and a layout that does
        // not mirror. Compose has no lint for hard-coded text, so these are the guard.
        getByName("debug") {
            isPseudoLocalesEnabled = true
        }
        // Minified and resource-shrunk with R8; signed only when a keystore is given (above). No
        // ndk.debugSymbolLevel: the android Cargo profile strips the library (strip = true), so
        // there is no symbol table to hand Play.
        getByName("release") {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.findByName("release")
        }
        // The release build as shipped (R8 and all), but signed with the debug key and with the
        // motion probe (src/probe), for measuring motion on a phone. It installs beside the debug
        // app.
        create("benchmark") {
            initWith(getByName("release"))
            applicationIdSuffix = ".benchmark"
            signingConfig = signingConfigs.getByName("debug")
            // Perfetto and simpleperf can trace it, as they can a Play build; still not debuggable.
            isProfileable = true
            matchingFallbacks += "release"
        }
        // The Baseline Profile plugin's own build types, which it fills in (no R8 for the one it
        // records from; R8 for the one the startup benchmark measures). Declared only to give
        // them their own application id: the connected test uninstalls the app it installed, so
        // under the plain id (or .benchmark) it would take that app and its rooms and sets with it.
        listOf("nonMinifiedRelease", "benchmarkRelease").forEach {
            create(it) {
                initWith(getByName("release"))
                applicationIdSuffix = ".profile"
            }
        }
    }

    sourceSets {
        // The motion probe (MotionTrace with JankStats, and MainWatch's provider in its manifest);
        // a release build has a no-op in src/release.
        named("debug") {
            kotlin.srcDir("src/probe/kotlin")
            manifest.srcFile("src/probe/AndroidManifest.xml")
        }
        named("benchmark") {
            kotlin.srcDir("src/probe/kotlin")
            manifest.srcFile("src/probe/AndroidManifest.xml")
            // The generated Baseline Profile, which the plugin gives release (and its own build
            // types) only, so traces measure the app as shipped.
            baselineProfiles.srcDir("src/release/generated/baselineProfiles")
        }
    }

    buildFeatures {
        compose = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    lint {
        warningsAsErrors = true
        abortOnError = true
        // Dependency versions are bumped by pull request, not by lint: these checks read the
        // newest releases from the network, so they would fail an unchanged build the day a
        // library ships.
        disable += setOf("GradleDependency", "AndroidGradlePluginVersion", "NewerVersionAvailable")
        // Phones are the target, and the APK carries only the ABIs core is built for (see
        // rustAbis), so it never installs where its library is missing. ChromeOS's x86_64 is a
        // `-Pthaumic.abis` away when it becomes a target.
        disable += "ChromeOsAbiSupport"
    }
}

kotlin {
    compilerOptions {
        allWarningsAsErrors = true
    }
}

dependencies {
    // The /ws client, to core on loopback.
    implementation("com.squareup.okhttp3:okhttp:5.5.1")
    implementation("androidx.core:core-ktx:1.19.1")

    // Compose without Material: the theme is generated from the design tokens.
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.activity:activity-compose:1.13.0")
    // Writes the shipped Baseline Profile on a sideloaded install (first launch), for ART to
    // compile at the next background dexopt. Compose pulls it in too; declared for that job.
    implementation("androidx.profileinstaller:profileinstaller:1.4.1")
    // @Preview and its renderer, for the atoms' previews in src/debug; never in a release.
    debugImplementation("androidx.compose.ui:ui-tooling")
    // JankStats, for the motion probe (src/probe MotionTrace) in debug and benchmark builds;
    // never in a release.
    debugImplementation("androidx.metrics:metrics-performance:1.0.0")
    "benchmarkImplementation"("androidx.metrics:metrics-performance:1.0.0")

    // The Baseline Profile, recorded on a connected phone, never in a build or CI: how to run it
    // and what to commit is in baselineprofile/build.gradle.kts.
    baselineProfile(project(":baselineprofile"))

    testImplementation("junit:junit:4.13.2")
    // android.jar's org.json is a stub in local unit tests; this is the real one.
    testImplementation("org.json:json:20261213")
}

/**
 * Builds the embedded core (the workspace crate `thaumic-android`) with cargo-ndk, one .so per
 * ABI, into [outDir]. Cargo works out what changed, so the task always runs and is a no-op when
 * nothing did. `--locked`: the build never rewrites Cargo.lock; after a dependency change, run
 * `cargo update -p <crate>` first.
 */
abstract class CargoNdk @Inject constructor(private val exec: ExecOperations) : DefaultTask() {
    /** Where cargo-ndk writes `<abi>/libthaumic_android.so`. */
    @get:OutputDirectory abstract val outDir: DirectoryProperty

    /** The Cargo profile: `android` (LTO) for release and benchmark, `android-dev` for debug. */
    @get:Input abstract val profile: Property<String>

    /** The Android ABIs to build. */
    @get:Input abstract val abis: ListProperty<String>

    /** The Cargo workspace root. */
    @get:Internal abstract val cargoDir: DirectoryProperty

    /** The NDK cargo-ndk builds with. */
    @get:Internal abstract val ndkDir: DirectoryProperty

    init {
        outputs.upToDateWhen { false }
    }

    /** Runs cargo-ndk, after clearing [outDir] so an ABI left out of this build is not packaged. */
    @TaskAction
    fun run() {
        outDir.get().asFile.listFiles()?.forEach { it.deleteRecursively() }
        exec.exec {
            workingDir = cargoDir.get().asFile
            environment("ANDROID_NDK_HOME", ndkDir.get().asFile.absolutePath)
            commandLine(
                listOf("cargo", "ndk") + abis.get().flatMap { listOf("-t", it) } +
                    listOf(
                        "-P", "29", "-o", outDir.get().asFile.absolutePath,
                        "build", "--locked", "-p", "thaumic-android", "--profile", profile.get(),
                    ),
            )
        }
    }
}

androidComponents.onVariants { variant ->
    val name = variant.name.replaceFirstChar { it.uppercase() }
    val cargo = tasks.register<CargoNdk>("cargoNdk$name") {
        cargoDir.set(rootProject.layout.projectDirectory.dir("../.."))
        ndkDir.set(androidComponents.sdkComponents.ndkDirectory)
        profile.set(if (variant.buildType == "debug") "android-dev" else "android")
        abis.set(rustAbis)
    }
    variant.sources.jniLibs?.addGeneratedSourceDirectory(cargo, CargoNdk::outDir)
}
