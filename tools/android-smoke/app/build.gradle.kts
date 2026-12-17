// SPDX-License-Identifier: GPL-2.0-only
plugins {
    id("com.android.application")
}

// Checked in the root build.gradle.kts.
val abfsOut = providers.gradleProperty("abfsOut").get()

android {
    namespace = "org.androidbcachefs.smoke"
    compileSdk = 36
    buildToolsVersion = "36.0.0"

    defaultConfig {
        applicationId = "org.androidbcachefs.smoke"
        minSdk = 29
        targetSdk = 36
        versionCode = 1
        versionName = "1"
        ndk {
            abiFilters += "arm64-v8a"
        }
    }

    // The native library, built by scripts/android-smoke.sh from tools/android-smoke/rust.
    sourceSets.getByName("main").jniLibs.directories.add("$abfsOut/jniLibs")

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}
