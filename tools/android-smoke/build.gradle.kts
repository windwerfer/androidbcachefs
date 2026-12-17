// SPDX-License-Identifier: GPL-2.0-only
// Every dependency, the plugins' included, is locked to the versions in the lockfiles and checked
// against gradle/verification-metadata.xml (sha256). Rewrite both with
// scripts/android-build.sh --write-locks (docs/android-build.md).
buildscript {
    configurations.classpath {
        resolutionStrategy.activateDependencyLocking()
    }
}

plugins {
    id("com.android.application") version "9.5.3" apply false
    // The Kotlin the plugin's built-in Kotlin support compiles with.
    id("org.jetbrains.kotlin.android") version "2.5.0" apply false
}

// Everything built goes below -PabfsOut (scripts/android-smoke.sh), not into the repository.
val abfsOut = providers.gradleProperty("abfsOut").orNull
    ?: throw GradleException("give -PabfsOut=DIR, as scripts/android-smoke.sh does")
allprojects {
    layout.buildDirectory.set(file("$abfsOut/gradle/${project.name}"))
    dependencyLocking {
        lockAllConfigurations()
    }
}
