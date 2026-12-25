// SPDX-License-Identifier: GPL-2.0-only
package org.androidbcachefs;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.net.Uri;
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
            case "files" -> browse(action[2], action[3]);
            case "share" -> start(Intent.createChooser(new Intent(Intent.ACTION_SEND)
                    .setType("text/plain").putExtra(Intent.EXTRA_TEXT, action[2]), null));
            default -> false;
        };
        if (!taken) {
            Toast.makeText(this, action[1], Toast.LENGTH_LONG).show();
        }
    }

    /** The root in the system's file browser, else its top folder in any app that shows folders. */
    private boolean browse(String rootId, String documentId) {
        return show(DocumentsContract.buildRootUri(Provider.AUTHORITY, rootId), ROOT_TYPE)
                || show(DocumentsContract.buildDocumentUri(Provider.AUTHORITY, documentId),
                        DocumentsContract.Document.MIME_TYPE_DIR);
    }

    private boolean show(Uri uri, String type) {
        return start(new Intent(Intent.ACTION_VIEW).setDataAndType(uri, type)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION));
    }

    /** Whether an app took intent. */
    private boolean start(Intent intent) {
        try {
            startActivity(intent);
            return true;
        } catch (ActivityNotFoundException | SecurityException e) {
            Log.w("abfs", "no app for " + intent.getAction(), e);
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
