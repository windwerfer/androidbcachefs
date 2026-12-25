// SPDX-License-Identifier: GPL-2.0-only
package org.androidbcachefs;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.Bundle;
import android.provider.DocumentsContract;
import android.util.Log;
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

    /** The type of a root's address, as the system's file browser declares it. */
    private static final String ROOT_TYPE = "vnd.android.document/root";

    /** The packages of that browser, with Google's apps and without; as in the manifest's queries. */
    private static final String[] FILE_BROWSERS = {
        "com.google.android.documentsui", "com.android.documentsui"
    };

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

    /**
     * What the user pressed on a screen that needs Android: its kind, what to tell the user if no
     * app takes it, and what it is about.
     */
    void act(String[] action) {
        boolean taken = switch (action[0]) {
            case "files" -> start(files(this, action[2]));
            case "permission" -> ask(action[2]);
            case "share" -> start(Intent.createChooser(new Intent(Intent.ACTION_SEND)
                    .setType("text/plain").putExtra(Intent.EXTRA_TEXT, action[2]), null));
            default -> false;
        };
        if (!taken) {
            Toast.makeText(this, action[1], Toast.LENGTH_LONG).show();
        }
    }

    /**
     * Opens the root rootId in the system's file browser; without one in any app that takes it. Other apps
     * say that they take a root too, and Android would ask which one.
     */
    static Intent files(Context app, String rootId) {
        Intent open = new Intent(Intent.ACTION_VIEW).setDataAndType(
                DocumentsContract.buildRootUri(Provider.AUTHORITY, rootId), ROOT_TYPE);
        for (String browser : FILE_BROWSERS) {
            if (open.setPackage(browser).resolveActivity(app.getPackageManager()) != null) {
                return open;
            }
        }
        return open.setPackage(null);
    }

    /** Asks for permission, one that exists from Android 13 on, unless the app has it; true. */
    private boolean ask(String permission) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU
                && checkSelfPermission(permission) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[] {permission}, 0);
        }
        return true;
    }

    /**
     * What could not be shown before the answer is given again, as when the app comes to the front.
     * Without results the question was closed unanswered.
     */
    @Override
    public void onRequestPermissionsResult(int code, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(code, permissions, results);
        if (results.length > 0) {
            UsbVolumes.work(DiskService::answered);
        }
        UsbVolumes.watch(this::refresh);
    }

    /** Whether an app took intent: there may be none, or none that lets us, or intent is too large. */
    private boolean start(Intent intent) {
        try {
            startActivity(intent);
            return true;
        } catch (RuntimeException e) {
            Log.w("abfs", "no app took " + intent.getAction(), e);
            return false;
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
