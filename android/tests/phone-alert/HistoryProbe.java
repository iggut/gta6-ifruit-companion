package com.gta6.ifruit.testalerts;

import android.app.Notification;
import android.service.notification.NotificationListenerService;
import android.service.notification.StatusBarNotification;
import android.util.Log;

/** Disposable AVD only. Report matches against synthetic fixtures, never notification contents. */
public final class HistoryProbe extends NotificationListenerService {
    private static final String TAG = "HistoryProbe";

    @Override public void onListenerConnected() {
        Log.i(TAG, "ready");
    }

    @Override public void onNotificationPosted(StatusBarNotification card) {
        if (!"com.gta6.ifruit".equals(card.getPackageName()) || card.getId() != 803) return;
        Notification n = card.getNotification();
        if (n.visibility != Notification.VISIBILITY_PRIVATE || card.getTag() == null) return;
        Notification.Style style = Notification.Builder.recoverBuilder(this, n).getStyle();
        if (!(style instanceof Notification.MessagingStyle)) return;
        StringBuilder content = new StringBuilder();
        for (Notification.MessagingStyle.Message m : ((Notification.MessagingStyle) style).getMessages()) {
            if (m.getSenderPerson() == null) return;
            content.append(m.getSenderPerson().getName()).append(':').append(m.getText()).append('|');
        }
        switch (content.toString()) {
            case "Sender:Still here|Sender:Another reply|":
                Log.i(TAG, "ordered pair");
                break;
            case "Other:Hello|":
                Log.i(TAG, "separate contact");
                break;
            case "Sender:Still here|Sender:Another reply|Sender:Dismiss fixture|":
                cancelNotification(card.getKey());
                Log.i(TAG, "dismissed");
                break;
            case "Sender:Fresh start|":
                Log.i(TAG, "clean restart");
                break;
            case "Other:Hello|Other:Uninterrupted|":
                Log.i(TAG, "other preserved");
                break;
        }
    }
}
