// SPDX-License-Identifier: GPL-2.0-only
plugins {
    id("com.android.application")
}

// Checked in the root build.gradle.kts.
val abfsOut = providers.gradleProperty("abfsOut").get()

// The SDK pins, set in scripts/android-ndk.sh (minSdk) and scripts/android-toolchain.sh and given
// by scripts/android-build.sh (docs/android-build.md).
fun pin(name: String): String = providers.gradleProperty(name).orNull
    ?: throw GradleException("give -P$name, as scripts/android-build.sh does")

android {
    namespace = "org.androidbcachefs.smoke"
    compileSdk = pin("abfsCompileSdk").toInt()
    buildToolsVersion = pin("abfsBuildTools")

    defaultConfig {
        applicationId = "org.androidbcachefs.smoke"
        minSdk = pin("abfsMinSdk").toInt()
        targetSdk = pin("abfsCompileSdk").toInt()
        versionCode = 1
        versionName = "1"
        ndk {
            abiFilters += "arm64-v8a"
        }
    }

    // The native library, built by scripts/android-build.sh from tools/android-smoke/rust.
    sourceSets.getByName("main").jniLibs.directories.add("$abfsOut/jniLibs")

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}
