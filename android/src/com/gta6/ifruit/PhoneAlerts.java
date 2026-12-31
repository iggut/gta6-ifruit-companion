package com.gta6.ifruit;

import android.app.AlertDialog;
import android.app.KeyguardManager;
import android.app.Notification;
import android.app.NotificationManager;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.os.PowerManager;
import android.os.Process;
import android.os.SystemClock;
import android.provider.Settings;
import android.service.notification.NotificationListenerService;
import android.service.notification.StatusBarNotification;
import android.view.View;
import android.widget.Button;
import android.widget.Toast;

import java.util.TreeMap;
import java.util.concurrent.Executor;

/** One way, one app, one foreground standby connection. Never read notification extras. */
public final class PhoneAlerts {
    // Android delivers listener callbacks on the main thread. No access to active history.
    public static final class Listener extends NotificationListenerService {
        private static volatile Listener bound;
        private PhoneAlerts target;

        @Override public void onListenerConnected() {
            if (bound != null && bound != this) bound.detach();
            bound = this;
        }

        private void detach() {
            if (target != null) target.disarm();
            target = null;
            if (bound == this) bound = null;
        }

        @Override public void onListenerDisconnected() { detach(); }

        @Override public void onDestroy() {
            detach();
            super.onDestroy();
        }

        @Override public void onNotificationPosted(StatusBarNotification notice) {
            if (target != null && notice != null && Process.myUserHandle().equals(notice.getUser()))
                target.posted(this, notice);
        }

        @Override public void onNotificationRemoved(StatusBarNotification notice) {
            if (target != null && notice != null && Process.myUserHandle().equals(notice.getUser()))
                target.selection.removed(notice.getPackageName(), notice.getId());
        }
    }

    private final Button button;
    private final Context context;
    private final ComponentName listener;
    private final WsClient.Listener standby;
    private final Executor sender;
    private WsClient socket;
    private Object connection;
    private AlertDialog dialog;
    private PhoneAlertPolicy selection;
    private volatile Object foreground;
    private volatile Object consent;

    PhoneAlerts(Button button, WsClient.Listener standby, Executor sender) {
        this.button = button;
        this.standby = standby;
        this.sender = sender;
        context = button.getContext();
        listener = new ComponentName(context, Listener.class);
        button.setOnClickListener(v -> {
            if (selection != null) disarm();
            else explain();
        });
    }

    void focus(boolean focused) { foreground = focused ? new Object() : null; }

    void status(WsClient owner) {
        socket = owner;
        // A delayed status can withdraw the offer between aiming at GPS and tapping.
        // Once shown, keep its space until standby ends. Older hosts need no gap.
        if (selection != null || owner.alertOffer(standby) != null) {
            button.setVisibility(View.VISIBLE);
        } else if (button.getVisibility() == View.VISIBLE) {
            button.setVisibility(View.INVISIBLE);
        }
    }

    void stop() {
        socket = null;
        disarm();
        if (dialog != null) dialog.dismiss();
        dialog = null;
        button.setVisibility(View.GONE);
    }

    private void disarm() {
        consent = null;
        Listener service = Listener.bound;
        if (service != null && service.target == this) service.target = null;
        connection = null;
        selection = null;
        button.setText("Alerts");
        button.setContentDescription("Send phone alerts to game");
        if (socket != null) status(socket);
    }

    private boolean unlocked() {
        KeyguardManager keyguard = context.getSystemService(KeyguardManager.class);
        PowerManager power = context.getSystemService(PowerManager.class);
        return power != null && power.isInteractive() && keyguard != null
                && !keyguard.isKeyguardLocked() && !keyguard.isDeviceLocked();
    }

    private boolean granted() {
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        try { return manager != null && manager.isNotificationListenerAccessGranted(listener); }
        catch (SecurityException denied) { return false; }
    }

    private void explain() {
        Object offer = socket == null ? null : socket.alertOffer(standby);
        if (offer == null || !unlocked()) return;
        AlertDialog.Builder prompt = new AlertDialog.Builder(context)
                .setTitle("Phone alerts in game")
                .setMessage("Android notification access covers all apps. It stays on until revoked in Settings. "
                        + "Choose one app after granting access. Your PC gets only a generic alert and its timing. "
                        + "Leaving standby ends forwarding.")
                .setNegativeButton("Cancel", null);
        if (granted()) prompt.setPositiveButton("Choose app", (d, w) -> choose(offer));
        show(prompt.setNeutralButton("Android settings", (d, w) -> {
            try {
                context.getPackageManager().setComponentEnabledSetting(listener,
                        PackageManager.COMPONENT_ENABLED_STATE_ENABLED, PackageManager.DONT_KILL_APP);
                context.startActivity(new Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS));
            } catch (RuntimeException unavailable) {
                toast("Notification access settings unavailable");
            }
        }));
    }

    private void show(AlertDialog.Builder builder) {
        dialog = builder.setOnDismissListener(d -> { if (dialog == d) dialog = null; }).show();
    }

    private void choose(Object offer) {
        if (Listener.bound == null) {
            toast("Waiting for Android notification access. Try again in a moment.");
            return;
        }
        PackageManager packages = context.getPackageManager();
        Intent launch = new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER);
        TreeMap<String, String> apps = new TreeMap<>();
        for (ResolveInfo app : packages.queryIntentActivities(launch, 0)) {
            String source = app.activityInfo.packageName;
            if (context.getPackageName().equals(source)) continue;
            String label = app.activityInfo.applicationInfo.loadLabel(packages).toString()
                    .replaceAll("[\\p{Cc}\\p{Cf}]", " ").trim();
            apps.put(label + "\n" + source, source);
        }
        String[] names = apps.keySet().toArray(new String[0]);
        show(new AlertDialog.Builder(context).setTitle("Enable for one app this session")
                .setItems(names, (d, i) -> {
                    Listener service = Listener.bound;
                    if (socket == null || socket.alertOffer(standby) != offer || service == null
                            || !unlocked() || !granted()) {
                        toast("Alerts unavailable. Check standby and Android access.");
                        return;
                    }
                    selection = new PhoneAlertPolicy(apps.get(names[i]), System.currentTimeMillis());
                    connection = offer;
                    consent = new Object();
                    service.target = this;
                    button.setText("Stop");
                    button.setContentDescription("Stop sending phone alerts to game");
                    toast("Phone alerts on. Tap Stop to turn off.");
                }).setNegativeButton("Cancel", null));
    }

    private void toast(String message) { Toast.makeText(context, message, Toast.LENGTH_LONG).show(); }

    private void posted(Listener source, StatusBarNotification event) {
        Notification n = event.getNotification();
        long now = System.currentTimeMillis();
        if (n == null || selection == null || !selection.accept(event.getPackageName(), event.getId(),
                event.getPostTime(), n.when, !event.isClearable() || event.isOngoing()
                        || (n.flags & Notification.FLAG_FOREGROUND_SERVICE) != 0,
                event.isGroup() || (n.flags & Notification.FLAG_GROUP_SUMMARY) != 0, now)) return;
        Object focus = foreground, choice = consent, link = connection;
        WsClient owner = socket;
        if (!unlocked() || !granted()) {
            disarm();
            return;
        }
        if (focus == null || choice == null || owner == null || owner.alertOffer(standby) != link) return;
        // Only the age and revocable session references cross to the writer.
        long born = SystemClock.elapsedRealtime() - (now - event.getPostTime());
        sender.execute(() -> owner.sendPhoneAlert(standby, link,
                () -> unlocked() && granted() && Listener.bound == source && consent == choice
                        && foreground == focus && PhoneAlertPolicy.reserve(born, SystemClock.elapsedRealtime())));
    }
}
