// SPDX-License-Identifier: GPL-2.0-only
// The Android smoke test app (roadmap goal 3). Built by scripts/android-smoke.sh; pins and layout in
// docs/android-build.md.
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

rootProject.name = "abfs-android-smoke"
include(":app")
