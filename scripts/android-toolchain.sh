# shellcheck shell=bash
# shellcheck disable=SC2034 # the variables set here are for the scripts that source this file
# SPDX-License-Identifier: GPL-2.0-only
# The toolchain for the Android layer's Gradle build; source it, after lib.sh. Downloads, each at a
# pinned sha256, into $ABFS: a JDK, Gradle, and the SDK's build-tools and platform, laid
# out as an SDK directory for the Android Gradle plugin. Nothing is installed on the host; Gradle
# and the plugin keep their files under $ABFS. The pins: docs/android-build.md.
# usage: . scripts/android-toolchain.sh   (sets JAVA_HOME, ANDROID_HOME, GRADLE and Gradle's homes,
#   ANDROID_COMPILE_SDK and ANDROID_BUILD_TOOLS)

TOOLCHAIN=$ABFS/toolchain
need_linux_x86_64

# The SDK platform (the apps' compileSdk and targetSdk) and build-tools: the one place they are set;
# android-build.sh passes them to Gradle. Each zip below is the download of that version.
ANDROID_COMPILE_SDK=36
ANDROID_BUILD_TOOLS=36.0.0

fetch https://github.com/adoptium/temurin21-binaries/releases/download/jdk-21.0.13.1%2B2/OpenJDK21U-jdk_x64_linux_hotspot_21.0.13.1_2.tar.gz \
  bb8a93f9ae6e7a693b2b721e85dbeff26ae1a77447985a8d7afcdd9c7cf6222e "$TOOLCHAIN/jdk-21.0.13.1"
fetch https://services.gradle.org/distributions/gradle-9.9.4-bin.zip \
  b2e9488498a2495d12f499d55c9a16fc48b1961ef051d384e13276e333de9f9b "$TOOLCHAIN/gradle-9.9.4"
fetch https://dl.google.com/android/repository/build-tools_r36_linux.zip \
  5d9ac77fb6ff43d9da518a337b4fcf8f9097113df531d99ccefe80ef7ce8250b "$TOOLCHAIN/build-tools-$ANDROID_BUILD_TOOLS"
fetch "https://dl.google.com/android/repository/platform-${ANDROID_COMPILE_SDK}_r02.zip" \
  37607369a28c5b640b3a7998868d45898ebcb777565a0e85f9acf36f29631d2e "$TOOLCHAIN/platform-$ANDROID_COMPILE_SDK"

export JAVA_HOME
JAVA_HOME=$(echo "$TOOLCHAIN"/jdk-21.0.13.1/jdk-*)
GRADLE=$TOOLCHAIN/gradle-9.9.4/gradle-9.9.4/bin/gradle

# The SDK as the plugin looks for it: the zips' single top directories, under their SDK names.
export ANDROID_HOME=$TOOLCHAIN/sdk
# A runner's own SDK (GitHub's sets ANDROID_SDK_ROOT) must not compete with ours: Gradle refuses two.
unset ANDROID_SDK_ROOT
mkdir -p "$ANDROID_HOME/build-tools" "$ANDROID_HOME/platforms"
ln -sfn "$TOOLCHAIN/build-tools-$ANDROID_BUILD_TOOLS/android-16" "$ANDROID_HOME/build-tools/$ANDROID_BUILD_TOOLS"
ln -sfn "$TOOLCHAIN/platform-$ANDROID_COMPILE_SDK/android-$ANDROID_COMPILE_SDK" \
  "$ANDROID_HOME/platforms/android-$ANDROID_COMPILE_SDK"

# Where Gradle and the plugin (its debug key, its analytics settings) would otherwise
# write in the home directory.
export GRADLE_USER_HOME=$TOOLCHAIN/gradle-home ANDROID_USER_HOME=$TOOLCHAIN/android-user-home
