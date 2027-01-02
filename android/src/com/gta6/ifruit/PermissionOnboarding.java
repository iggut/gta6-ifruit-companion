// SPDX-License-Identifier: GPL-3.0-or-later
package com.gta6.ifruit;

import java.util.ArrayList;
import java.util.List;

/**
 * Pure policy for the calm first-launch permission walkthrough.
 * Zero Android UI dependencies so it compiles and tests directly on the JVM.
 */
final class PermissionOnboarding {
    enum Step {
        NOTIFICATIONS,
        FULL_SCREEN_CALLS,
        LIVE_UPDATES,
        CAMERA
    }

    static final class Status {
        final int sdkInt;
        final boolean notificationsGranted;
        final boolean fullScreenAllowed;
        final boolean liveUpdatesAllowed;
        final boolean hasCamera;
        final boolean cameraGranted;

        Status(int sdkInt, boolean notificationsGranted, boolean fullScreenAllowed,
               boolean liveUpdatesAllowed, boolean hasCamera, boolean cameraGranted) {
            this.sdkInt = sdkInt;
            this.notificationsGranted = notificationsGranted;
            this.fullScreenAllowed = fullScreenAllowed;
            this.liveUpdatesAllowed = liveUpdatesAllowed;
            this.hasCamera = hasCamera;
            this.cameraGranted = cameraGranted;
        }
    }

    static final class Copy {
        final String title;
        final String message;
        final String positiveLabel;
        final String negativeLabel;

        Copy(String title, String message, String positiveLabel, String negativeLabel) {
            this.title = title;
            this.message = message;
            this.positiveLabel = positiveLabel;
            this.negativeLabel = negativeLabel;
        }
    }

    private PermissionOnboarding() {}

    static List<Step> pendingSteps(Status s) {
        List<Step> out = new ArrayList<>();
        if (s == null) return out;
        if (s.sdkInt >= 33 && !s.notificationsGranted) {
            out.add(Step.NOTIFICATIONS);
        }
        if (s.sdkInt >= 34 && !s.fullScreenAllowed) {
            out.add(Step.FULL_SCREEN_CALLS);
        }
        if (LiveActivityState.supportsNativeLiveUpdates(s.sdkInt) && !s.liveUpdatesAllowed) {
            out.add(Step.LIVE_UPDATES);
        }
        if (s.hasCamera && !s.cameraGranted) {
            out.add(Step.CAMERA);
        }
        return out;
    }

    static Copy copyFor(Step step, int index, int total) {
        String prefix = total > 1 ? "Step " + index + " of " + total + "\n\n" : "";
        switch (step) {
            case NOTIFICATIONS:
                return new Copy(
                        "Calls, texts & driving alerts",
                        prefix + "Shows incoming in-game phone calls, text messages, turn-by-turn directions, and Live Updates on your lock screen.\n\nNo ads or tracking — alerts only run while connected to your PC.",
                        "Allow notifications",
                        "Not now");
            case FULL_SCREEN_CALLS:
                return new Copy(
                        "Wake screen for game calls",
                        prefix + "Android hides lock-screen call screens unless you enable this switch.\n\nYou'll see a single Android setting — turn it on and tap Back to return here.",
                        "Open setting",
                        "Not now");
            case LIVE_UPDATES:
                return new Copy(
                        "Live Updates in status bar",
                        prefix + "Lets iFruit show compact live chips for GPS turns, timed offers, and active game calls on Android 16+.\n\nTurn on the switch on the next screen and tap Back.",
                        "Open setting",
                        "Not now");
            case CAMERA:
                return new Copy(
                        "Camera for instant QR pairing",
                        prefix + "Lets you scan your PC's setup QR code right inside iFruit without needing another scanner app.\n\nThe camera is only used while the scanner is open and never records or runs in the background.",
                        "Allow camera",
                        "Not now");
            default:
                throw new IllegalArgumentException("Unknown onboarding step: " + step);
        }
    }
}
