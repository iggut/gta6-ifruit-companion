// SPDX-License-Identifier: GPL-3.0-or-later
package com.gta6.ifruit;

import android.Manifest;
import android.app.Activity;
import android.app.Instrumentation;
import android.content.Context;
import android.content.pm.PackageManager;
import android.os.Bundle;
import android.os.SystemClock;

import com.google.ar.core.ArCoreApk;

/** Check the installed preview and AR service without requesting camera access. */
public final class ArSupportCheck extends Instrumentation {
    @Override public void onCreate(Bundle arguments) {
        super.onCreate(arguments);
        start();
    }

    private void requireCameraOff(Context context) {
        if (context.checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_DENIED)
            throw new IllegalStateException("Use a fresh preview without camera access");
    }

    @Override public void onStart() {
        Bundle result = new Bundle();
        int code = Activity.RESULT_CANCELED;
        try {
            Context app = getTargetContext().getApplicationContext();
            requireCameraOff(app);
            if (!(app instanceof ArApplication)) throw new IllegalStateException("Preview missing");
            long deadline = SystemClock.elapsedRealtime() + 10000;
            ArCoreApk.Availability state;
            do {
                state = ArCoreApk.getInstance().checkAvailability(app);
                if (!state.isTransient()) break;
                SystemClock.sleep(250);
            } while (SystemClock.elapsedRealtime() < deadline);
            result.putString("availability", state.name());
            requireCameraOff(app);
            if (state == ArCoreApk.Availability.SUPPORTED_INSTALLED) code = Activity.RESULT_OK;
        } catch (RuntimeException | LinkageError error) {
            result.putString("failure", error.toString());
        } finally {
            finish(code, result);
        }
    }
}
