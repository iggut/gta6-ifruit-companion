// SPDX-License-Identifier: GPL-3.0-or-later
package com.gta6.ifruit;

import java.util.Arrays;
import java.util.Collections;
import java.util.List;

public final class PermissionOnboardingTest {
    private static void check(boolean ok, String msg) {
        if (!ok) throw new AssertionError(msg);
    }

    public static void main(String[] args) {
        // API 29-32: only CAMERA when hardware exists.
        check(PermissionOnboarding.pendingSteps(
                new PermissionOnboarding.Status(29, false, false, false, true, false))
                .equals(Collections.singletonList(PermissionOnboarding.Step.CAMERA)), "API 29");
        check(PermissionOnboarding.pendingSteps(
                new PermissionOnboarding.Status(32, false, false, false, false, false)).isEmpty(), "API 32 no camera");

        // API 33: NOTIFICATIONS + CAMERA.
        check(PermissionOnboarding.pendingSteps(
                new PermissionOnboarding.Status(33, false, false, false, true, false))
                .equals(Arrays.asList(
                        PermissionOnboarding.Step.NOTIFICATIONS,
                        PermissionOnboarding.Step.CAMERA)), "API 33");

        // API 34-35: NOTIFICATIONS + FULL_SCREEN_CALLS + CAMERA.
        check(PermissionOnboarding.pendingSteps(
                new PermissionOnboarding.Status(35, false, false, false, true, false))
                .equals(Arrays.asList(
                        PermissionOnboarding.Step.NOTIFICATIONS,
                        PermissionOnboarding.Step.FULL_SCREEN_CALLS,
                        PermissionOnboarding.Step.CAMERA)), "API 35");

        // API 36+: all 4 steps in exact order.
        List<PermissionOnboarding.Step> api37 = PermissionOnboarding.pendingSteps(
                new PermissionOnboarding.Status(37, false, false, false, true, false));
        check(api37.equals(Arrays.asList(
                PermissionOnboarding.Step.NOTIFICATIONS,
                PermissionOnboarding.Step.FULL_SCREEN_CALLS,
                PermissionOnboarding.Step.LIVE_UPDATES,
                PermissionOnboarding.Step.CAMERA)), "API 37 order");

        // Granted items are skipped.
        check(PermissionOnboarding.pendingSteps(
                new PermissionOnboarding.Status(37, true, false, true, true, true))
                .equals(Collections.singletonList(PermissionOnboarding.Step.FULL_SCREEN_CALLS)), "skip granted");
        check(PermissionOnboarding.pendingSteps(
                new PermissionOnboarding.Status(37, true, true, true, true, true)).isEmpty(), "all granted");

        // Reassuring copy for every step.
        for (int i = 0; i < api37.size(); i++) {
            PermissionOnboarding.Copy c = PermissionOnboarding.copyFor(api37.get(i), i + 1, api37.size());
            check(c.title != null && !c.title.isEmpty(), "title non-empty");
            check(c.message != null && c.message.startsWith("Step " + (i + 1) + " of 4"), "step prefix");
            check(c.positiveLabel != null && !c.positiveLabel.isEmpty(), "positive label");
            check("Not now".equals(c.negativeLabel), "negative label");
        }
        System.out.println("PermissionOnboardingTest passed");
    }
}
