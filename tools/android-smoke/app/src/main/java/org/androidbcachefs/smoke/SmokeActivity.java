// SPDX-License-Identifier: GPL-2.0-only
package org.androidbcachefs.smoke;

import android.app.Activity;
import android.os.Bundle;
import android.widget.TextView;

/**
 * The Android smoke test (roadmap goal 3), Android's side only: the test itself, from opening the
 * image to writing the result and logging it, is the native library's runSmoke
 * (tools/android-smoke/rust). This runs it off the main thread and shows the text it returns. A
 * failure the library cannot report itself (it does not load) is not caught: the app crashes, and
 * scripts/android-smoke.sh reports the crash.
 */
public final class SmokeActivity extends Activity {
    private static final String TAG = "abfs-smoke";
    private static final String IMAGE = "smoke.img";

    /** The smoke test in filesDir; returns the text for the screen. Blocks for the whole read. */
    private static native String runSmoke(String filesDir);

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        TextView status = new TextView(this);
        status.setText(getString(R.string.reading, IMAGE));
        setContentView(status);
        String filesDir = getFilesDir().getPath();
        new Thread(() -> {
            System.loadLibrary("abfs_android_smoke");
            String shown = runSmoke(filesDir);
            runOnUiThread(() -> status.setText(shown));
        }, TAG).start();
    }
}
