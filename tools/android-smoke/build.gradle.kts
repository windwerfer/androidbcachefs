// SPDX-License-Identifier: GPL-2.0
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
}
