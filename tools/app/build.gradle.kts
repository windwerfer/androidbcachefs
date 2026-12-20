// SPDX-License-Identifier: GPL-2.0-only
// Every dependency, the plugins' included, is locked to the versions in the lockfiles and checked
// against gradle/verification-metadata.xml (sha256). Rewrite both with
// scripts/android-build.sh --write-locks (docs/android-build.md).
buildscript {
    configurations.classpath {
        resolutionStrategy.activateDependencyLocking()
    }
    // As tools/android-smoke/build.gradle.kts: the plugin needs the Kotlin Gradle plugin on its
    // classpath even with no Kotlin to build; held at the version locked and verified there.
    dependencies {
        constraints {
            classpath("org.jetbrains.kotlin:kotlin-gradle-plugin:2.5.0")
        }
    }
}

plugins {
    id("com.android.application") version "9.5.3"
}

// Everything built goes below -PabfsOut (scripts/android-build.sh), not into the repository.
val abfsOut = providers.gradleProperty("abfsOut").orNull
    ?: throw GradleException("give -PabfsOut=DIR, as scripts/android-build.sh does")
layout.buildDirectory.set(file("$abfsOut/gradle"))
dependencyLocking {
    lockAllConfigurations()
}

// The SDK pins, set in scripts/android-ndk.sh (minSdk) and scripts/android-toolchain.sh and given
// by scripts/android-build.sh (docs/android-build.md).
fun pin(name: String): String = providers.gradleProperty(name).orNull
    ?: throw GradleException("give -P$name, as scripts/android-build.sh does")

android {
    namespace = "org.androidbcachefs"
    compileSdk = pin("abfsCompileSdk").toInt()
    buildToolsVersion = pin("abfsBuildTools")

    defaultConfig {
        applicationId = "org.androidbcachefs"
        minSdk = pin("abfsMinSdk").toInt()
        targetSdk = pin("abfsCompileSdk").toInt()
        versionCode = 1
        versionName = "1"
        ndk {
            abiFilters += "arm64-v8a"
        }
    }

    // The native library, built by scripts/android-build.sh from tools/app/rust: the debug one
    // with the feature debug-image (the image root, decision E11), the release one without.
    sourceSets.getByName("debug").jniLibs.directories.add("$abfsOut/jniLibs/debug")
    sourceSets.getByName("release").jniLibs.directories.add("$abfsOut/jniLibs/release")

    buildTypes {
        // Unsigned and not shrunk: built and checked, not distributed (nothing is, yet).
        getByName("release") {
            isMinifyEnabled = false
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    // Android lint (gaps.md G16), run by scripts/android-build.sh: every warning fails.
    lint {
        abortOnError = true
        warningsAsErrors = true
        checkReleaseBuilds = true
        textReport = true
        textOutput = file("$abfsOut/lint.txt")
        // The app is for arm64 Android devices only (docs/android-build.md, ABI).
        disable += "ChromeOsAbiSupport"
    }
}
