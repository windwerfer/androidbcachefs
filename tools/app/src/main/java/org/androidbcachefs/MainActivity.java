// SPDX-License-Identifier: GPL-2.0-only
package org.androidbcachefs;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.Intent;
import android.os.Build;
import android.os.Bundle;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;
import android.window.OnBackInvokedDispatcher;

/**
 * The app's one activity: the screens the native library draws ({@link UiView}) or, if they cannot
 * be drawn, its status text. Started from the launcher or by the system when a USB mass-storage
 * device is attached; either way it asks {@link UsbVolumes} to open every such device. The opened
 * volumes and the state of the screens outlive the activity.
 */
public final class MainActivity extends Activity {
    /** The status text. Throws nothing. */
    private static native String status();

    private TextView text;
    /** The screens; null once they cannot be drawn. */
    private UiView view;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        text = new TextView(this);
        text.setText(R.string.starting);
        view = new UiView(this);
        setContentView(view);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.BAKLAVA) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                    OnBackInvokedDispatcher.PRIORITY_DEFAULT, this::back);
        }
        UsbVolumes.init(this);
        UsbVolumes.openAll(this, savedInstanceState == null && tapped());
    }

    /** Whether the user started the app, or came back to it, by its icon. */
    private boolean tapped() {
        return Intent.ACTION_MAIN.equals(getIntent().getAction());
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        UsbVolumes.openAll(this, tapped());
    }

    @Override
    protected void onStart() {
        super.onStart();
        UsbVolumes.watch(this::refresh);
        if (view != null) {
            view.onResume();
        }
    }

    @Override
    protected void onStop() {
        UsbVolumes.watch(null);
        if (view != null) {
            view.onPause();
        }
        super.onStop();
    }

    @Override
    protected void onResume() {
        super.onResume();
        refresh();
    }

    @Override
    @SuppressLint("GestureBackNavigation") // below Android 16; from there on the callback above
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        back();
    }

    private void back() {
        if (view == null) {
            leave();
        } else {
            view.back();
        }
    }

    /** To the launcher, as Back does from an app's first screen; the disks stay open. */
    void leave() {
        moveTaskToBack(true);
    }

    /** The text in place of the screens, for good. */
    void showText() {
        if (view != null) {
            view = null;
            ScrollView scroll = new ScrollView(this);
            scroll.setFitsSystemWindows(true);
            scroll.addView(text);
            setContentView(scroll);
            refresh();
        }
    }

    /** What the user pressed on a screen that needs Android: its kind and what it is about. */
    void act(String[] action) {
        if ("say".equals(action[0])) {
            Toast.makeText(this, action[1], Toast.LENGTH_LONG).show();
        }
    }

    /** The status text read off the main thread and shown; screen readers get it for the view. */
    private void refresh() {
        UsbVolumes.work(() -> {
            String shown = status();
            runOnUiThread(() -> {
                text.setText(shown);
                if (view != null) {
                    view.setContentDescription(shown);
                }
            });
        });
    }
}
