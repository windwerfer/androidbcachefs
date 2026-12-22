// SPDX-License-Identifier: GPL-2.0-only
package org.androidbcachefs;

import android.app.Activity;
import android.content.ContentResolver;
import android.os.Bundle;
import android.widget.TextView;
import java.io.File;

/**
 * Debug builds only (decision E11, owner decision 2026-12-20): an image file in the app's files
 * directory, named by the extra {@code image}, opened as a root, so the provider is tested on the
 * tablet without a USB stick; or, with the extra {@code check} naming an open root (the image's or
 * a USB stick's), that root checked through the provider ({@link ProviderCheck}, owner decision
 * 2026-12-20, option A), or with {@code held} too, that root's file of this name held open over an
 * unplug and a replug. Started over adb ({@code am start}); the release APK has neither these
 * classes nor the native call (docs/android-build.md).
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
        String check = getIntent().getStringExtra("check");
        if (check != null) {
            String held = getIntent().getStringExtra("held");
            ContentResolver resolver = getContentResolver();
            File dir = getFilesDir();
            new Thread(() -> {
                String shown = ProviderCheck.run(resolver, dir, check, held);
                runOnUiThread(() -> text.setText(shown));
            }, "abfs-check").start();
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
