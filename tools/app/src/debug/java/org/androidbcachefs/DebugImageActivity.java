// SPDX-License-Identifier: GPL-2.0-only
package org.androidbcachefs;

import android.app.Activity;
import android.os.Bundle;
import android.widget.TextView;

/**
 * Debug builds only (decision E11, owner decision 2026-12-20): an image file in the app's files
 * directory, named by the extra {@code image}, opened as a root, so the provider is tested on the
 * tablet without a USB stick. Started over adb ({@code am start}); the release APK has neither this
 * class nor its native call (docs/android-build.md).
 */
public final class DebugImageActivity extends Activity {
    /** The image name in filesDir opened and registered; the text for the screen. */
    private static native String openImage(String filesDir, String name);

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        TextView text = new TextView(this);
        text.setText(R.string.starting);
        setContentView(text);
        if (savedInstanceState != null) {
            return;
        }
        String filesDir = getFilesDir().getPath();
        String name = getIntent().getStringExtra("image");
        UsbVolumes.work(() -> {
            String shown = openImage(filesDir, name);
            UsbVolumes.notifyRoots(getApplicationContext());
            runOnUiThread(() -> text.setText(shown));
        });
    }
}
