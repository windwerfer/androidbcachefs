// SPDX-License-Identifier: GPL-2.0-only
package org.androidbcachefs.smoke

import android.app.Activity
import android.os.Bundle
import android.os.ParcelFileDescriptor
import android.util.Log
import android.widget.TextView
import java.io.File
import java.io.IOException
import kotlin.concurrent.thread

private const val TAG = "abfs-smoke"
private const val IMAGE = "smoke.img"
private const val RESULT = "result.manifest"
private const val ERROR = "result.error"

/**
 * The Android smoke test (roadmap goal 3). Opens [IMAGE] in the app's files directory read-only,
 * has the engine read it, and writes what the engine returned to [RESULT], or the error to
 * [ERROR], and to logcat under [TAG]. scripts/android-smoke.sh puts the image there, starts this
 * activity and compares the result with the image's manifest; nothing is judged here.
 */
class SmokeActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val status = TextView(this)
        status.text = getString(R.string.reading, IMAGE)
        setContentView(status)
        thread(name = TAG) {
            val shown = readImage(filesDir)
            runOnUiThread { status.text = shown }
        }
    }
}

/** Reads [IMAGE] in [dir] and writes the outcome; returns it as text for the screen. */
private fun readImage(dir: File): String {
    val (name, bytes) = try {
        val manifest = ParcelFileDescriptor.open(File(dir, IMAGE), ParcelFileDescriptor.MODE_READ_ONLY)
            .use { Engine.readTree(it.fd) }
        RESULT to manifest
    } catch (e: EngineException) {
        ERROR to "engine: ${e.message}\n".toByteArray()
    } catch (e: IOException) {
        ERROR to "opening $IMAGE: ${e.message}\n".toByteArray()
    } catch (e: LinkageError) {
        ERROR to "loading the native library: $e\n".toByteArray()
    } catch (e: Throwable) {
        ERROR to "unexpected: $e\n".toByteArray()
    }

    val text = String(bytes, Charsets.UTF_8)
    text.lineSequence().filter { it.isNotEmpty() }.forEach { Log.i(TAG, "$name: $it") }

    // Written whole, then renamed: the script never sees half a result.
    val tmp = File(dir, "$name.tmp")
    try {
        tmp.writeBytes(bytes)
    } catch (e: IOException) {
        Log.e(TAG, "writing $tmp", e)
        return "writing $tmp: ${e.message}"
    }
    if (!tmp.renameTo(File(dir, name))) {
        Log.e(TAG, "renaming $tmp to $name failed")
        return "renaming $tmp to $name failed"
    }
    Log.i(TAG, "done: $name, ${bytes.size} bytes")
    return "$name\n\n$text"
}
