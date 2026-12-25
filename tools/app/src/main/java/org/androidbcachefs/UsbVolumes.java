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
import android.net.Uri;
import android.os.Build;
import android.provider.DocumentsContract;
import java.io.File;
import java.io.IOException;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.function.Supplier;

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

    /** The app's files directory, where the settings are; read before this returns. */
    private static native void filesDir(String path);

    /** Waits until other apps are to be told more of a disk's damage; false: never again. */
    private static native boolean worse();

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

    /** Devices the user refused, by name, until they are detached; used on the main thread only. */
    private static final Set<String> REFUSED = new HashSet<>();

    /** Run after every open, refusal and close, on the worker thread; null while no one looks. */
    private static volatile Runnable watcher;

    private static boolean registered;

    /** Gives the app's files directory; set by {@link #init}, before the library is loaded. */
    private static volatile Supplier<File> files;

    /** Held while the library is loaded; never on the main thread. */
    private static final Object LOADING = new Object();

    private static volatile boolean loaded;

    private UsbVolumes() {}

    /**
     * The native library loaded and the settings read, once; the first call of every thread that
     * calls into it, so that no file opens before, whichever part of the app Android started.
     */
    static void load() {
        synchronized (LOADING) {
            if (!loaded) {
                System.loadLibrary("abfs_app");
                filesDir(files.get().getPath());
                loaded = true;
            }
        }
    }

    /** job on the worker thread, the library loaded first. */
    static void work(Runnable job) {
        WORK.execute(() -> {
            load();
            job.run();
        });
    }

    /**
     * now run after every open, refusal and close from here on, not the one before; or null, if the
     * activity is not on the screen.
     */
    static void watch(Runnable now) {
        watcher = now;
        tellFront();
    }

    /**
     * Tells the library whether the activity is on the screen: from the main thread too, as that
     * waits for nothing, where {@link #WORK} may be opening a slow disk. Before the library is
     * loaded nothing; the thread of {@link DiskService} calls this once it is.
     */
    static void tellFront() {
        // The last one to call it has the last word.
        synchronized (DiskService.class) {
            if (loaded) {
                DiskService.front(watcher != null);
            }
        }
    }

    /** As {@link #work}, for a job after which the disks may be others. */
    private static void change(Runnable job) {
        work(() -> {
            job.run();
            Runnable now = watcher;
            if (now != null) {
                now.run();
            }
        });
    }

    /** The receivers for the user's answer and for detached devices, once per process. */
    static synchronized void init(Context context) {
        if (registered) {
            return;
        }
        registered = true;
        Context app = context.getApplicationContext();
        files = app::getFilesDir;
        BroadcastReceiver receiver = new BroadcastReceiver() {
            @Override
            public void onReceive(Context c, Intent intent) {
                UsbDevice device = deviceOf(intent);
                if (device == null) {
                    return;
                }
                String name = device.getDeviceName();
                ASKED.remove(name);
                if (ACTION_PERMISSION.equals(intent.getAction())) {
                    if (intent.getBooleanExtra(UsbManager.EXTRA_PERMISSION_GRANTED, false)) {
                        openDevice(app, device);
                    } else if (isAttached(app, name)) {
                        REFUSED.add(name);
                        change(() -> notOpened(name, false));
                    }
                } else {
                    REFUSED.remove(name);
                    detached(app, name);
                }
            }
        };
        IntentFilter filter = new IntentFilter(ACTION_PERMISSION);
        filter.addAction(UsbManager.ACTION_USB_DEVICE_DETACHED);
        register(app, receiver, filter);
        // The addresses of all folders (Provider.queryChildDocuments) are below it.
        Uri folders = Uri.parse("content://" + Provider.AUTHORITY + "/document");
        new Thread(() -> {
            load();
            while (worse()) {
                notifyRoots(app);
                app.getContentResolver().notifyChange(folders, null);
            }
        }, "abfs-news").start();
        DiskService.init(app);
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
     * For one that was refused there is no second question unless again. Main thread.
     */
    static void openAll(Context context, boolean again) {
        Context app = context.getApplicationContext();
        UsbManager manager = app.getSystemService(UsbManager.class);
        if (manager == null) {
            return;
        }
        if (again) {
            REFUSED.clear();
        }
        for (UsbDevice device : manager.getDeviceList().values()) {
            if (!isMassStorage(device)) {
                continue;
            }
            if (manager.hasPermission(device)) {
                openDevice(app, device);
            } else if (!REFUSED.contains(device.getDeviceName())
                    && ASKED.add(device.getDeviceName())) {
                // Mutable: the system adds the answer to it. Explicit, as Android 14 asks of a
                // mutable one.
                Intent ask = new Intent(ACTION_PERMISSION).setPackage(app.getPackageName());
                manager.requestPermission(
                        device, PendingIntent.getBroadcast(app, 0, ask, PendingIntent.FLAG_MUTABLE));
            }
        }
    }

    /** Whether the device named name is still there: one pulled out is no news of a refusal. */
    private static boolean isAttached(Context app, String name) {
        UsbManager manager = app.getSystemService(UsbManager.class);
        return manager != null && manager.getDeviceList().containsKey(name);
    }

    /** device opened and registered on the worker thread, unless it is open. */
    private static void openDevice(Context app, UsbDevice device) {
        UsbManager manager = app.getSystemService(UsbManager.class);
        String name = device.getDeviceName();
        change(() -> {
            if (manager == null || OPEN.containsKey(name)) {
                return;
            }
            UsbDeviceConnection connection = manager.openDevice(device);
            if (connection == null) {
                if (isAttached(app, name)) {
                    notOpened(name, true);
                }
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
        change(() -> {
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
