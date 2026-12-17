// SPDX-License-Identifier: GPL-2.0-only
package org.androidbcachefs.smoke

/** The engine, through the native library built from tools/android-smoke/rust. */
object Engine {
    init {
        System.loadLibrary("abfs_android_smoke")
    }

    /**
     * The manifest, in the format of scripts/tree-manifest.py, of the bcachefs image open read-only
     * on [fd], as the engine reads it. [fd] stays the caller's: Rust neither keeps nor closes it.
     * Blocks for as long as the read takes: never call it on the main thread.
     *
     * @throws EngineException when the engine cannot open or read the image.
     */
    @JvmStatic
    external fun readTree(fd: Int): ByteArray
}

/** A failure of the engine, with its message; thrown by the native library. */
class EngineException(message: String) : Exception(message)
