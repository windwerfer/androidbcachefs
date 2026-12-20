// SPDX-License-Identifier: GPL-2.0-only
// The app (roadmap goal 5, plan-goal5 S8): one project, package org.androidbcachefs. Built by
// scripts/android-build.sh; pins and layout in docs/android-build.md.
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

rootProject.name = "abfs-app"
