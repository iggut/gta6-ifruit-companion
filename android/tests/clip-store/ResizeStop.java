package com.gta6.ifruit.cliptest;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.os.Bundle;
import android.os.SystemClock;
import android.util.Log;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.ViewTreeObserver;

/** Dispatch a queued physical key after the same recording has a newly laid out viewfinder. */
public final class ResizeStop extends Instrumentation {
    @Override public void onCreate(Bundle args) { start(); }

    @Override public void onStart() {
        Activity activity = startActivitySync(new Intent(Intent.ACTION_MAIN)
                .setClassName(getTargetContext(), "com.gta6.ifruit.MainActivity")
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        runOnMainSync(() -> arm(activity));
    }

    private static View find(Activity activity, String name) {
        return activity.findViewById(activity.getResources().getIdentifier(
                name, "id", activity.getPackageName()));
    }

    private static void arm(Activity activity) {
        View stream = find(activity, "stream");
        View record = find(activity, "camRecord");
        View prompt = find(activity, "toastRetake");
        stream.getViewTreeObserver().addOnGlobalLayoutListener(new ViewTreeObserver.OnGlobalLayoutListener() {
            @Override public void onGlobalLayout() {
                if (!record.isActivated() || !prompt.isShown()) return;
                stream.getViewTreeObserver().removeOnGlobalLayoutListener(this);
                long down = SystemClock.uptimeMillis();
                int height = stream.getHeight();
                stream.post(() -> {
                    ViewGroup.LayoutParams params = stream.getLayoutParams();
                    params.height = height - 160;
                    stream.setLayoutParams(params);
                });
                stream.postDelayed(() -> {
                    if (stream.getHeight() != height - 160 || !prompt.isShown()
                            || !record.isActivated() || !record.hasWindowFocus())
                        throw new AssertionError("Lost the active viewfinder during resize");
                    activity.dispatchKeyEvent(new KeyEvent(down, down, KeyEvent.ACTION_DOWN,
                            KeyEvent.KEYCODE_VOLUME_DOWN, 0));
                    activity.dispatchKeyEvent(new KeyEvent(down, SystemClock.uptimeMillis(),
                            KeyEvent.ACTION_UP, KeyEvent.KEYCODE_VOLUME_DOWN, 0));
                    Log.i("ResizeStop", "After delayed key: " + record.getContentDescription());
                }, 250);
            }
        });
    }
}
