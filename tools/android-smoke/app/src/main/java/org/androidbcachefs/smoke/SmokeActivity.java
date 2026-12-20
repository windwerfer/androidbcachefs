// SPDX-License-Identifier: GPL-2.0-only
package org.androidbcachefs.smoke;

import android.app.Activity;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.hardware.usb.UsbConstants;
import android.hardware.usb.UsbDevice;
import android.hardware.usb.UsbDeviceConnection;
import android.hardware.usb.UsbInterface;
import android.hardware.usb.UsbManager;
import android.os.Build;
import android.os.Bundle;
import android.widget.TextView;
import java.util.ArrayList;
import java.util.List;
import java.util.function.Supplier;

/**
 * The Android smoke test (roadmap goal 3), Android's side only: the test itself, from opening the
 * image to writing the result and logging it, is the native library's runSmoke
 * (tools/android-smoke/rust). This runs it off the main thread and shows the text it returns. A
 * failure the library cannot report itself (it does not load) is not caught: the app crashes, and
 * scripts/android-smoke.sh reports the crash.
 *
 * <p>Started with the extra {@code mode=usb} (scripts/usb-smoke.sh, plan-goal5 S5), it reads the
 * attached USB stick instead: it asks the user's permission for the one Bulk-Only mass-storage
 * device, opens it and hands the connection's descriptor to runUsbSmoke, which walks it {@code
 * walks} times (an int extra, default 1); the connection is closed when the call returns. When no
 * stick is opened, usbNotOpened writes why.
 */
public final class SmokeActivity extends Activity {
    /** The smoke test in filesDir; returns the text for the screen. Blocks for the whole read. */
    private static native String runSmoke(String filesDir);

    /** The USB mode on fd, the open device named device; returns the text for the screen. */
    private static native String runUsbSmoke(String filesDir, int fd, String device, int walks);

    /** Why no stick was opened: devices found, and the user's answer; text for the screen. */
    private static native String usbNotOpened(String filesDir, int devices, boolean granted);

    private static final String ACTION_USB_PERMISSION = "org.androidbcachefs.smoke.USB_PERMISSION";
    /** Mass storage, SCSI transparent command set, Bulk-Only Transport (plan-goal5 2.1). */
    private static final int SUBCLASS_SCSI = 0x06;
    private static final int PROTOCOL_BULK_ONLY = 0x50;

    private TextView status;
    private String filesDir;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        status = new TextView(this);
        status.setText(R.string.reading);
        setContentView(status);
        filesDir = getFilesDir().getPath();
        // A configuration change starts a second read: accepted here only (docs/gaps.md G21).
        Intent intent = getIntent();
        if ("usb".equals(intent.getStringExtra("mode"))) {
            usb(intent.getIntExtra("walks", 1));
        } else {
            background(() -> runSmoke(filesDir));
        }
    }

    /** call on a thread of its own, the library loaded first; its text shown. */
    private void background(Supplier<String> call) {
        new Thread(() -> {
            System.loadLibrary("abfs_android_smoke");
            String shown = call.get();
            runOnUiThread(() -> status.setText(shown));
        }, "abfs-engine-call").start();
    }

    /** The USB mode: the one Bulk-Only device, once the user allows it. */
    private void usb(int walks) {
        UsbManager manager = getSystemService(UsbManager.class);
        if (manager == null) {
            background(() -> usbNotOpened(filesDir, 0, false));
            return;
        }
        List<UsbDevice> found = new ArrayList<>();
        for (UsbDevice device : manager.getDeviceList().values()) {
            if (isBulkOnlyDisk(device)) {
                found.add(device);
            }
        }
        if (found.size() != 1) {
            int devices = found.size();
            background(() -> usbNotOpened(filesDir, devices, false));
            return;
        }
        UsbDevice device = found.get(0);
        if (manager.hasPermission(device)) {
            openUsb(manager, device, walks);
            return;
        }
        BroadcastReceiver answer = new BroadcastReceiver() {
            @Override
            public void onReceive(Context context, Intent reply) {
                unregisterReceiver(this);
                if (reply.getBooleanExtra(UsbManager.EXTRA_PERMISSION_GRANTED, false)) {
                    openUsb(manager, device, walks);
                } else {
                    background(() -> usbNotOpened(filesDir, 1, false));
                }
            }
        };
        IntentFilter filter = new IntentFilter(ACTION_USB_PERMISSION);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            registerReceiver(answer, filter, Context.RECEIVER_NOT_EXPORTED);
        } else {
            registerReceiver(answer, filter);
        }
        // Mutable: the system adds the answer to it. Explicit, as Android 14 asks of a mutable one.
        Intent ask = new Intent(ACTION_USB_PERMISSION).setPackage(getPackageName());
        manager.requestPermission(
                device, PendingIntent.getBroadcast(this, 0, ask, PendingIntent.FLAG_MUTABLE));
    }

    /** The device opened, its descriptor read by the library, the connection closed after. */
    private void openUsb(UsbManager manager, UsbDevice device, int walks) {
        UsbDeviceConnection connection = manager.openDevice(device);
        if (connection == null) {
            background(() -> usbNotOpened(filesDir, 1, true));
            return;
        }
        String name = device.getDeviceName();
        background(() -> {
            try {
                return runUsbSmoke(filesDir, connection.getFileDescriptor(), name, walks);
            } finally {
                connection.close();
            }
        });
    }

    private static boolean isBulkOnlyDisk(UsbDevice device) {
        for (int i = 0; i < device.getInterfaceCount(); i++) {
            UsbInterface intf = device.getInterface(i);
            if (intf.getInterfaceClass() == UsbConstants.USB_CLASS_MASS_STORAGE
                    && intf.getInterfaceSubclass() == SUBCLASS_SCSI
                    && intf.getInterfaceProtocol() == PROTOCOL_BULK_ONLY) {
                return true;
            }
        }
        return false;
    }
}
