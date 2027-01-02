package com.gta6.ifruit;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.graphics.drawable.Icon;
import android.os.Build;
import android.os.Bundle;
import android.provider.Settings;
import android.util.Log;

import java.lang.reflect.Constructor;
import java.lang.reflect.Method;

/**
 * Publishes Android 16/17 promoted Live Updates (ProgressStyle + shortCriticalText + Wear OS
 * actions) via reflection so compilation stays clean against android-35/android.jar (P3).
 * Falls back gracefully to standard ongoing progress/chronometer cards on API 29–35.
 */
final class LiveUpdatePublisher {
    static final String TAG = "iFruitLive";
    static final String CHANNEL_LIVE = "handset.live";
    static final int LIVE_ID = 805;
    static final String EXTRA_REQUEST_PROMOTED_ONGOING = "android.requestPromotedOngoing";
    static final String ACTION_PROMOTION_SETTINGS = "android.settings.APP_NOTIFICATION_PROMOTION_SETTINGS";

    private static final int COLOR_DRIVE = 0xFF986BFF;
    private static final int COLOR_OFFER = 0xFFFFB74D;

    private final LiveActivityState.Throttle throttle = new LiveActivityState.Throttle();

    static void ensureChannel(NotificationManager nm) {
        if (nm == null) return;
        // Promoted Live Updates require IMPORTANCE_DEFAULT or higher; keep silent & non-buzzing.
        NotificationChannel ch = new NotificationChannel(
                CHANNEL_LIVE, "Live updates", NotificationManager.IMPORTANCE_DEFAULT);
        ch.setSound(null, null);
        ch.enableVibration(false);
        ch.setShowBadge(false);
        nm.createNotificationChannel(ch);
    }

    static boolean canPostPromoted(Context ctx) {
        if (ctx == null || !LiveActivityState.supportsNativeLiveUpdates(Build.VERSION.SDK_INT)) {
            return false;
        }
        try {
            NotificationManager nm = ctx.getSystemService(NotificationManager.class);
            if (nm == null) return false;
            Method m = NotificationManager.class.getMethod("canPostPromotedNotifications");
            Object res = m.invoke(nm);
            return Boolean.TRUE.equals(res);
        } catch (ReflectiveOperationException | RuntimeException e) {
            return false;
        }
    }

    static Intent promotionSettingsIntent(Context ctx) {
        return new Intent(ACTION_PROMOTION_SETTINGS)
                .putExtra(Settings.EXTRA_APP_PACKAGE, ctx.getPackageName());
    }

    static boolean hasPromotableCharacteristics(Notification n) {
        if (n == null || !LiveActivityState.supportsNativeLiveUpdates(Build.VERSION.SDK_INT)) {
            return false;
        }
        try {
            Method m = Notification.class.getMethod("hasPromotableCharacteristics");
            Object res = m.invoke(n);
            return Boolean.TRUE.equals(res);
        } catch (ReflectiveOperationException | RuntimeException e) {
            return false;
        }
    }

    static void applyPromotedExtras(Notification.Builder b, String chipText) {
        b.setOngoing(true).setOnlyAlertOnce(true);
        if (!LiveActivityState.supportsNativeLiveUpdates(Build.VERSION.SDK_INT)) return;
        Bundle extras = new Bundle();
        extras.putBoolean(EXTRA_REQUEST_PROMOTED_ONGOING, true);
        b.addExtras(extras);
        if (chipText != null && !chipText.isEmpty()) {
            try {
                Method m = Notification.Builder.class.getMethod("setShortCriticalText", String.class);
                m.invoke(b, chipText);
            } catch (ReflectiveOperationException | RuntimeException ignored) {}
        }
    }

    static boolean applyProgressStyle(Notification.Builder b, LiveActivityState.Snapshot snap, long nowMs) {
        int milli = LiveActivityState.progressMilli(snap.progressFraction);
        if (LiveActivityState.supportsNativeLiveUpdates(Build.VERSION.SDK_INT)) {
            try {
                Class<?> styleCls = Class.forName("android.app.Notification$ProgressStyle");
                Class<?> segCls = Class.forName("android.app.Notification$ProgressStyle$Segment");
                Object style = styleCls.getConstructor().newInstance();
                Constructor<?> segCtor = segCls.getConstructor(int.class);
                Object seg = segCtor.newInstance(1000);
                int color = snap.kind == LiveActivityState.Kind.OFFER ? COLOR_OFFER : COLOR_DRIVE;
                segCls.getMethod("setColor", int.class).invoke(seg, color);
                styleCls.getMethod("addProgressSegment", segCls).invoke(style, seg);
                styleCls.getMethod("setStyledByProgress", boolean.class).invoke(style, true);
                styleCls.getMethod("setProgress", int.class).invoke(style, milli);
                b.setStyle((Notification.Style) style);
                return true;
            } catch (ReflectiveOperationException | RuntimeException e) {
                Log.w(TAG, "ProgressStyle fallback: " + e.getMessage());
            }
        }
        b.setProgress(1000, milli, false);
        if (snap.kind == LiveActivityState.Kind.OFFER && snap.countdownEndMs > nowMs) {
            long leftMs = Math.max(1000L, snap.countdownEndMs - nowMs);
            b.setShowWhen(true)
                    .setUsesChronometer(true)
                    .setChronometerCountDown(true)
                    .setWhen(System.currentTimeMillis() + leftMs);
        }
        return false;
    }

    void publish(
            Context ctx,
            NotificationManager nm,
            LiveActivityState.Snapshot snap,
            long nowMs,
            PendingIntent openApp,
            PendingIntent openGps,
            PendingIntent offerAccept,
            PendingIntent offerLater) {
        publish(ctx, nm, snap, nowMs, openApp, openGps, offerAccept, offerLater, null);
    }

    void publish(
            Context ctx,
            NotificationManager nm,
            LiveActivityState.Snapshot snap,
            long nowMs,
            PendingIntent openApp,
            PendingIntent openGps,
            PendingIntent offerAccept,
            PendingIntent offerLater,
            PendingIntent clearPin) {
        if (ctx == null || nm == null || snap == null) return;
        if (!throttle.shouldPublish(snap, nowMs)) return;

        if (snap.kind == LiveActivityState.Kind.NONE || snap.kind == LiveActivityState.Kind.CALL) {
            nm.cancel(LIVE_ID);
            Log.i(TAG, "Cleared live update (kind=" + snap.kind + ")");
            return;
        }

        boolean isDrive = snap.kind == LiveActivityState.Kind.DRIVE;
        Notification.Builder b = new Notification.Builder(ctx, CHANNEL_LIVE)
                .setSmallIcon(R.drawable.ic_handset)
                .setContentIntent(isDrive && openGps != null ? openGps : openApp)
                .setContentTitle(snap.title)
                .setContentText(snap.subtitle)
                .setVisibility(Notification.VISIBILITY_PRIVATE)
                .setColor(isDrive ? COLOR_DRIVE : COLOR_OFFER)
                .setCategory(isDrive ? Notification.CATEGORY_NAVIGATION : Notification.CATEGORY_STATUS)
                .setShowWhen(false);

        applyPromotedExtras(b, snap.chipText);
        boolean nativeStyle = applyProgressStyle(b, snap, nowMs);

        Notification.WearableExtender wear = new Notification.WearableExtender();
        if (snap.kind == LiveActivityState.Kind.OFFER) {
            if (offerAccept != null && snap.actionIds.contains("accept")) {
                Notification.Action accept = new Notification.Action.Builder((Icon) null, "Accept", offerAccept).build();
                b.addAction(accept);
                wear.addAction(accept);
            }
            if (offerLater != null && snap.actionIds.contains("later")) {
                Notification.Action later = new Notification.Action.Builder((Icon) null, "Later", offerLater).build();
                b.addAction(later);
                wear.addAction(later);
            }
        } else if (isDrive) {
            if (openGps != null && snap.actionIds.contains("open_gps")) {
                Notification.Action gps = new Notification.Action.Builder((Icon) null, "Open GPS", openGps).build();
                b.addAction(gps);
                wear.addAction(gps);
            }
            if (clearPin != null && snap.actionIds.contains("clear_pin")) {
                Notification.Action clear = new Notification.Action.Builder((Icon) null, "Clear pin", clearPin).build();
                b.addAction(clear);
                wear.addAction(clear);
            }
        }
        b.extend(wear);

        Notification built = b.build();
        nm.notify(LIVE_ID, built);
        Log.i(TAG, "Posted live update kind=" + snap.kind
                + " chip=\"" + snap.chipText + "\""
                + " progress=" + LiveActivityState.progressMilli(snap.progressFraction)
                + " nativeStyle=" + nativeStyle
                + " promotable=" + hasPromotableCharacteristics(built)
                + " canPostPromoted=" + canPostPromoted(ctx));
    }

    void clear(NotificationManager nm) {
        throttle.reset();
        if (nm != null) nm.cancel(LIVE_ID);
    }
}
