// SPDX-License-Identifier: GPL-2.0-only
package org.androidbcachefs;

import android.annotation.SuppressLint;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.IBinder;
import android.util.Log;

/**
 * The app's two notifications (plan-damage D9), whose words and times are the native library's. The
 * one of the open disks belongs to this service, which keeps the app running as long as it is there.
 * If Android does not let it start, as with the app in the background, that one is not shown and all
 * else goes on; the library gives it again when the app comes to the front.
 */
public final class DiskService extends Service {
    /**
     * Waits until a notification is to be shown, changed or removed: {id, the name of its channel,
     * title, text, then for each button its name and the root it opens}, or {id} if it goes. Null:
     * never again.
     */
    private static native String[] notice();

    /** Whether the app's activity is on the screen. */
    static native void front(boolean inFront);

    /** The user has answered whether the app may show notifications. */
    static native void answered();

    /** The first element of {@link #notice} for the disks; anything else is of a refused file. */
    private static final String DISKS = "disks";

    private static final int DISKS_ID = 1;
    private static final int REFUSED_ID = 2;

    /** What the service shows when it starts; set before it is asked to. */
    private static volatile Notification first;

    @SuppressLint("StaticFieldLeak") // null once it is destroyed
    private static volatile DiskService service;

    /**
     * Whether the service has its notification, so that a newer one only takes its place. Android is
     * asked: with the battery use "Restricted" it ignores startForeground without an exception.
     */
    private static boolean running() {
        DiskService now = service;
        return now != null && now.getForegroundServiceType() != 0;
    }

    /** Shows what the library says from now on, on a thread of its own; once per process. */
    static void init(Context app) {
        NotificationManager manager = app.getSystemService(NotificationManager.class);
        if (manager == null) {
            return;
        }
        new Thread(() -> {
            UsbVolumes.load();
            UsbVolumes.tellFront();
            // What a process that Android ended has left.
            manager.cancelAll();
            try {
                for (String[] now = notice(); now != null; now = notice()) {
                    show(app, manager, now);
                }
            } finally {
                app.stopService(new Intent(app, DiskService.class));
                manager.cancelAll();
            }
        }, "abfs-notices").start();
    }

    private static void show(Context app, NotificationManager manager, String[] notice) {
        try {
            give(app, manager, notice);
        } catch (RuntimeException e) {
            // Of startService, if the app is in the background, or of anything else Android refuses.
            Log.w("abfs", "a notification is not shown", e);
        }
    }

    private static void give(Context app, NotificationManager manager, String[] notice) {
        boolean disks = DISKS.equals(notice[0]);
        int id = disks ? DISKS_ID : REFUSED_ID;
        if (notice.length == 1) {
            if (disks) {
                app.stopService(new Intent(app, DiskService.class));
            }
            manager.cancel(id);
            return;
        }
        Notification made = build(app, manager, notice, disks);
        if (!disks || running()) {
            manager.notify(id, made);
            return;
        }
        first = made;
        // Not startForegroundService: that ends the app if the disk goes before the service runs.
        app.startService(new Intent(app, DiskService.class));
    }

    private static Notification build(
            Context app, NotificationManager manager, String[] notice, boolean disks) {
        NotificationChannel channel = new NotificationChannel(notice[0], notice[1],
                disks ? NotificationManager.IMPORTANCE_LOW : NotificationManager.IMPORTANCE_DEFAULT);
        channel.setSound(null, null);
        manager.createNotificationChannel(channel);
        Notification.Builder builder = new Notification.Builder(app, notice[0])
                .setSmallIcon(disks ? android.R.drawable.stat_notify_sdcard_usb
                        : android.R.drawable.stat_notify_error)
                .setContentTitle(notice[2])
                .setContentText(notice[3])
                .setStyle(new Notification.BigTextStyle().bigText(notice[3]))
                .setContentIntent(opens(app, new Intent(app, MainActivity.class)))
                .setOnlyAlertOnce(true)
                .setOngoing(disks)
                .setAutoCancel(!disks);
        for (int i = 4; i + 1 < notice.length; i += 2) {
            PendingIntent files = opens(app, MainActivity.files(notice[i + 1]));
            builder.addAction(new Notification.Action.Builder(null, notice[i], files).build());
        }
        return builder.build();
    }

    private static PendingIntent opens(Context app, Intent intent) {
        return PendingIntent.getActivity(app, 0, intent.setFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                PendingIntent.FLAG_IMMUTABLE);
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        service = this;
        try {
            startForeground(DISKS_ID, first, ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE);
        } catch (RuntimeException e) {
            // From the background (Android 12), or without a USB device (Android 14).
            Log.w("abfs", "Android refuses the service for the disk", e);
        }
        if (!running()) {
            Log.w("abfs", "the disk has no service and no notification");
            stopSelf();
        }
        return START_NOT_STICKY;
    }

    @Override
    public void onDestroy() {
        service = null;
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
