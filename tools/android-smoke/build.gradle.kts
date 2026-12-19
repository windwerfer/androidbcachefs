// SPDX-License-Identifier: GPL-2.0-only
// Every dependency, the plugins' included, is locked to the versions in the lockfiles and checked
// against gradle/verification-metadata.xml (sha256). Rewrite both with
// scripts/android-build.sh --write-locks (docs/android-build.md).
buildscript {
    configurations.classpath {
        resolutionStrategy.activateDependencyLocking()
    }
    // The plugin needs the Kotlin Gradle plugin on its own classpath even with no Kotlin to build
    // (android.builtInKotlin=false); held at the version locked and verified before (docs/android-build.md).
    dependencies {
        constraints {
            classpath("org.jetbrains.kotlin:kotlin-gradle-plugin:2.5.0")
        }
    }
}

plugins {
    id("com.android.application") version "9.5.3" apply false
}

// Everything built goes below -PabfsOut (scripts/android-build.sh), not into the repository.
val abfsOut = providers.gradleProperty("abfsOut").orNull
    ?: throw GradleException("give -PabfsOut=DIR, as scripts/android-build.sh does")
allprojects {
    layout.buildDirectory.set(file("$abfsOut/gradle/${project.name}"))
    dependencyLocking {
        lockAllConfigurations()
    }
}
