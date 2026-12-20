// SPDX-License-Identifier: GPL-2.0-only
package org.androidbcachefs;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.widget.TextView;

/**
 * The app's one screen: the status text the native library writes (plugged disks, open volumes,
 * the last failure; decision E9, no egui yet). Started from the launcher or by the system when a
 * USB mass-storage device is attached; either way it asks {@link UsbVolumes} to open every such
 * device. The opened volumes outlive the activity: a configuration change only shows the text again.
 */
public final class MainActivity extends Activity {
    /** The text for the screen. Throws nothing. */
    private static native String status();

    private TextView text;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        text = new TextView(this);
        text.setText(R.string.starting);
        setContentView(text);
        UsbVolumes.init(this);
        UsbVolumes.openAll(this, this::refresh);
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        UsbVolumes.openAll(this, this::refresh);
    }

    @Override
    protected void onResume() {
        super.onResume();
        refresh();
    }

    /** The status text read off the main thread and shown. */
    private void refresh() {
        UsbVolumes.work(() -> {
            String shown = status();
            runOnUiThread(() -> text.setText(shown));
        });
    }
}
