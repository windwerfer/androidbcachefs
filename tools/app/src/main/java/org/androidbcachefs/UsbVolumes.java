// SPDX-License-Identifier: GPL-2.0-only
package org.androidbcachefs;

import android.annotation.SuppressLint;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.hardware.usb.UsbConstants;
import android.hardware.usb.UsbDevice;
import android.hardware.usb.UsbDeviceConnection;
import android.hardware.usb.UsbManager;
import android.os.Build;
import android.provider.DocumentsContract;
import java.io.IOException;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * USB permission and the device's lifetime (plan-goal5 1.6), for the whole process: a USB
 * mass-storage device the user allows is opened ({@code UsbManager.openDevice}), its connection's
 * descriptor handed to the native library, which finds the interface, reads the disk and registers
 * its filesystem as a root; when the device is detached, the root is closed, then the connection.
 * Every native call of the app's own runs on one worker thread, in order (gaps.md G21: one owner of
 * the work, outliving any activity); the provider's run on the binder threads that call it.
 */
final class UsbVolumes {
    /** The USB device open on fd, named device, opened and registered; its root id. */
    private static native String open(int fd, String device) throws IOException;

    /** The volume rootId closed and its root removed. */
    private static native void close(String rootId) throws IOException;

    /** device is there but not opened: not allowed, or allowed and without a connection. */
    private static native void notOpened(String device, boolean allowed);

    private static final String ACTION_PERMISSION = "org.androidbcachefs.USB_PERMISSION";

    /** The one thread for every native call but the provider's. */
    private static final ExecutorService WORK =
            Executors.newSingleThreadExecutor(r -> new Thread(r, "abfs-work"));

    /** An open device: its connection, closed after its root. */
    private static final class Opened {
        final UsbDeviceConnection connection;
        final String rootId;

        Opened(UsbDeviceConnection connection, String rootId) {
            this.connection = connection;
            this.rootId = rootId;
        }
    }

    /** Open devices by name; used on {@link #WORK} only. */
    private static final Map<String, Opened> OPEN = new HashMap<>();

    /** Devices whose permission question is showing, by name; used on the main thread only. */
    private static final Set<String> ASKED = new HashSet<>();

    private static boolean registered;

    private UsbVolumes() {}

    /** The native library, loaded once; the first call of every thread that calls into it. */
    static void load() {
        System.loadLibrary("abfs_app");
    }

    /** job on the worker thread, the library loaded first. */
    static void work(Runnable job) {
        WORK.execute(() -> {
            load();
            job.run();
        });
    }

    /** The receivers for the user's answer and for detached devices, once per process. */
    static synchronized void init(Context context) {
        if (registered) {
            return;
        }
        registered = true;
        Context app = context.getApplicationContext();
        BroadcastReceiver receiver = new BroadcastReceiver() {
            @Override
            public void onReceive(Context c, Intent intent) {
                UsbDevice device = deviceOf(intent);
                if (device == null) {
                    return;
                }
                if (ACTION_PERMISSION.equals(intent.getAction())) {
                    ASKED.remove(device.getDeviceName());
                    if (intent.getBooleanExtra(UsbManager.EXTRA_PERMISSION_GRANTED, false)) {
                        openDevice(app, device);
                    } else {
                        work(() -> notOpened(device.getDeviceName(), false));
                    }
                } else {
                    detached(app, device.getDeviceName());
                }
            }
        };
        IntentFilter filter = new IntentFilter(ACTION_PERMISSION);
        filter.addAction(UsbManager.ACTION_USB_DEVICE_DETACHED);
        register(app, receiver, filter);
    }

    /** receiver for filter, not exported where Android has the flag (API 33). */
    @SuppressLint("UnspecifiedRegisterReceiverFlag") // the call without it runs below API 33 only
    private static void register(Context app, BroadcastReceiver receiver, IntentFilter filter) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            app.registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED);
        } else {
            app.registerReceiver(receiver, filter);
        }
    }

    /**
     * Every attached mass-storage device opened: at once if allowed, else after the user's answer.
     * Main thread; done runs on the worker thread after the opens it started.
     */
    static void openAll(Context context, Runnable done) {
        Context app = context.getApplicationContext();
        UsbManager manager = app.getSystemService(UsbManager.class);
        if (manager == null) {
            work(done);
            return;
        }
        for (UsbDevice device : manager.getDeviceList().values()) {
            if (!isMassStorage(device)) {
                continue;
            }
            if (manager.hasPermission(device)) {
                openDevice(app, device);
            } else if (ASKED.add(device.getDeviceName())) {
                // Mutable: the system adds the answer to it. Explicit, as Android 14 asks of a
                // mutable one.
                Intent ask = new Intent(ACTION_PERMISSION).setPackage(app.getPackageName());
                manager.requestPermission(
                        device, PendingIntent.getBroadcast(app, 0, ask, PendingIntent.FLAG_MUTABLE));
            }
        }
        work(done);
    }

    /** device opened and registered on the worker thread, unless it is open. */
    private static void openDevice(Context app, UsbDevice device) {
        UsbManager manager = app.getSystemService(UsbManager.class);
        String name = device.getDeviceName();
        work(() -> {
            if (manager == null || OPEN.containsKey(name)) {
                return;
            }
            UsbDeviceConnection connection = manager.openDevice(device);
            if (connection == null) {
                notOpened(name, true);
                return;
            }
            boolean stored = false;
            try {
                OPEN.put(name, new Opened(connection, open(connection.getFileDescriptor(), name)));
                stored = true;
                notifyRoots(app);
            } catch (IOException e) {
                // The library logged it and shows it in the status text.
            } finally {
                if (!stored) {
                    connection.close();
                }
            }
        });
    }

    /** The device named name gone: its root closed, then its connection. */
    private static void detached(Context app, String name) {
        work(() -> {
            Opened opened = OPEN.remove(name);
            if (opened == null) {
                return;
            }
            try {
                close(opened.rootId);
            } catch (IOException e) {
                // The library logged it.
            } finally {
                opened.connection.close();
                notifyRoots(app);
            }
        });
    }

    /** The roots changed: the system's file picker reads them again. */
    static void notifyRoots(Context app) {
        app.getContentResolver()
                .notifyChange(DocumentsContract.buildRootsUri(Provider.AUTHORITY), null);
    }

    private static boolean isMassStorage(UsbDevice device) {
        for (int i = 0; i < device.getInterfaceCount(); i++) {
            if (device.getInterface(i).getInterfaceClass() == UsbConstants.USB_CLASS_MASS_STORAGE) {
                return true;
            }
        }
        return false;
    }

    @SuppressWarnings("deprecation") // the typed getParcelableExtra is API 33; minSdk is 29
    private static UsbDevice deviceOf(Intent intent) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            return intent.getParcelableExtra(UsbManager.EXTRA_DEVICE, UsbDevice.class);
        }
        return intent.getParcelableExtra(UsbManager.EXTRA_DEVICE);
    }
}
