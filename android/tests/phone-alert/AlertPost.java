package com.gta6.ifruit.testalerts;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/** Test-only sender for a new disposable AVD. Never reads any notification. */
public final class AlertPost extends BroadcastReceiver {
    @Override public void onReceive(Context context, Intent intent) {
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        manager.createNotificationChannel(new NotificationChannel("fixture", "Synthetic test",
                NotificationManager.IMPORTANCE_LOW));
        int id = intent.getIntExtra("id", 1);
        String mode = intent.getStringExtra("mode");
        if ("clear".equals(mode)) {
            manager.cancelAll();
        } else {
            Notification.Builder n = new Notification.Builder(context, "fixture")
                    .setSmallIcon(android.R.drawable.ic_dialog_info)
                    .setContentTitle("Synthetic test title")
                    .setContentText("Synthetic test body");
            if ("old".equals(mode)) n.setWhen(System.currentTimeMillis() - 60_000);
            if ("ongoing".equals(mode)) n.setOngoing(true);
            if ("group".equals(mode)) n.setGroup("synthetic");
            manager.notify(id, n.build());
        }
        setResultCode(42);
    }
}
