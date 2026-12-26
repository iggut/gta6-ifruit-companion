package com.gta6.ifruit;

import android.os.SystemClock;
import org.json.JSONObject;
import java.io.IOException;
import java.util.List;

/** One wake through stow. Never read replacement pairing settings from a queued task. */
final class PhoneSession {
    final CompanionClient client;
    // UI thread. A quick refresh during a request is folded into its successor.
    boolean polling, refreshPending;
    long pushedStatus;
    // Only the serialized command executor advances this flag.
    private boolean pressed;
    private long pressedAt;
    private long pressedRoute;
    private boolean touchOverHttp;
    private WsClient touchSocket;
    private float lastHttpX, lastHttpY;
    volatile boolean active = true;
    volatile long lastFrame;
    volatile CompanionClient.Status status;
    private volatile long inputBarrier = -1;
    private long stagedRoute; // UI thread, most recent accepted video
    private volatile long drawnRoute;
    boolean wakeSent;
    private volatile long fruitBowlRetryAt;
    private boolean fruitBowlAimActive; // command executor only
    private long stillSince;
    private int lastCounter = -1;
    private boolean fruitBowlFramesAdvancing;

    PhoneSession(String base, String token, String pin) {
        this(new CompanionClient(base, token, pin, false));
    }

    PhoneSession(CompanionClient client) {
        this.client = client;
    }

    CompanionClient.Status poll() throws Exception { return client.status(); }

    boolean viewOnly() {
        CompanionClient.Status s = status;
        return s != null && s.viewOnly;
    }

    // Keep old commands from crossing an app boundary, even on a fast return home.
    boolean updateStatus(CompanionClient.Status next, long now) {
        CompanionClient.Status prev = status;
        boolean changed = prev == null || prev.viewOnly != next.viewOnly || prev.touch != next.touch
                || prev.menuTouch != next.menuTouch || prev.managedApp != next.managedApp
                || prev.tapSelect != next.tapSelect || prev.scopedInput != next.scopedInput
                || prev.frameRoutes != next.frameRoutes || prev.camera != next.camera || prev.routeId != next.routeId;
        if (changed) inputBarrier = now;
        if (!next.frameRoutes || !next.phoneVisible || next.stowing) {
            stagedRoute = drawnRoute = 0;
        }
        status = next;
        return changed;
    }

    boolean allowsInput(long queuedAt) {
        return !viewOnly() && routePresented() && queuedAt > inputBarrier;
    }

    // Status and MJPEG are independent. A newer picture may be drawn
    // first, but controls wait for both the status and a completed draw.
    boolean routePresented() {
        CompanionClient.Status s = status;
        return s != null && (!s.frameRoutes || (drawnRoute != 0 && drawnRoute == s.routeId));
    }

    private static boolean older(long candidate, long reference) {
        return reference != 0 && (int)(candidate - reference) < 0;
    }

    boolean stageFrame(long route, long now) {
        if (!acceptsFrame()) return false;
        if (status.frameRoutes) {
            if (route < 1 || route > 0xffff_ffffL || older(route, status.routeId)
                    || older(route, stagedRoute)) return false;
            if (route != stagedRoute) {
                drawnRoute = 0;
                stagedRoute = route;
                inputBarrier = now;
            }
        }
        lastFrame = now;
        return true;
    }

    void presented(long route, long now) {
        if (route != 0 && route == stagedRoute && drawnRoute != route) {
            inputBarrier = now;
            drawnRoute = route;
        }
    }

    void videoLost(long now) {
        if (status != null && status.frameRoutes) {
            stagedRoute = drawnRoute = 0;
            inputBarrier = now;
        }
    }

    boolean allowsKeys(List<String> keys, long queuedAt, long expectedRoute) {
        CompanionClient.Status s = status;
        if (s == null || s.inputRoute() != expectedRoute || !allowsInput(queuedAt)) return false;
        if (s.nativeControls()) return true;
        if (keys.size() != 1) return false;
        switch (keys.get(0)) {
            case "A": case "B": return true;
            case "LB": case "RB": return s.menuTouch && !s.tapSelect;
            case "LEFT": case "RIGHT": case "UP": case "DOWN": return s.directional();
            default: return false;
        }
    }

    boolean live(long now) {
        return active && lastFrame != 0 && now - lastFrame < 1800;
    }

    // FruitBowl can replay the last JPEG after the phone has been stowed.
    // Require a moving publisher counter before displaying the first frame.
    boolean acceptsFrame() {
        CompanionClient.Status s = status;
        if (s == null || !active) return false;
        // Video can beat the opening status on a different socket. Do not
        // latch lastFrame on a hidden phone or on the previous session's stow.
        if (s.batchInput) return s.phoneVisible && !s.stowing;
        return lastFrame != 0 || (s.unlocked && s.phoneVisible && fruitBowlFramesAdvancing);
    }

    // Called on the UI thread. A video timeout after the first frame is never a wake command.
    boolean needsWake(CompanionClient.Status s, long now) {
        if (!active || lastFrame != 0 || s.stowing || !s.nativeControls() || !s.gameHooked) return false;
        if (!s.batchInput && s.frames != lastCounter) {
            fruitBowlFramesAdvancing = lastCounter >= 0 && s.frames > lastCounter;
            lastCounter = s.frames;
            stillSince = now;
        }
        if (!s.unlocked || !s.phoneVisible) fruitBowlFramesAdvancing = false;
        if (wakeSent) {
            // FruitBowl can acknowledge Unlock before Story Mode accepts input and then
            // report locked again. A fresh locked status permits another Unlock, never Up.
            if (s.batchInput || s.unlocked || s.phoneVisible
                    || fruitBowlRetryAt == 0 || now < fruitBowlRetryAt) return false;
            fruitBowlRetryAt = 0;
            return true;
        }
        // The game can become ready between MJPEG subscriptions.
        // Wait for the viewer before spending the one conditional wake.
        if (s.batchInput) return s.viewer && !s.phoneVisible;
        if (!s.unlocked || !s.phoneVisible) return true;
        return now - stillSince >= 1500;
    }

    void wake(CompanionClient.Status s) throws Exception {
        CompanionClient.Status current = status;
        if (!active || lastFrame != 0 || !s.nativeControls()
                || (current != null && (!current.nativeControls() || current.inputRoute() != s.inputRoute()))) return;
        // PengVIn's unlock is conditional. Already-unlocked FruitBowl requires one Up.
        if (s.batchInput || !s.unlocked) {
            check(client.unlock());
            if (!s.batchInput) fruitBowlUnlockAcknowledged(SystemClock.elapsedRealtime());
        } else {
            check(client.input("UP", 65, s.inputRoute()));
        }
    }

    void fruitBowlUnlockAcknowledged(long now) {
        fruitBowlRetryAt = now + 2500;
    }

    void input(List<String> keys, long queuedAt, long expectedRoute) throws Exception {
        if (!allowsKeys(keys, queuedAt, expectedRoute)) return;
        long now = SystemClock.elapsedRealtime();
        if (!live(now) || now - queuedAt > 500) return;
        if (keys.size() > 1 && status != null && status.batchInput) {
            check(client.inputSeq(keys, 55, true, expectedRoute));
            return;
        }
        for (String key : keys) {
            if (!allowsKeys(keys, queuedAt, expectedRoute) || !live(SystemClock.elapsedRealtime())) return;
            check(client.input(key, 55, expectedRoute));
            if (keys.size() > 1 && !"A".equals(key)) Thread.sleep(100);
        }
    }

    // A stalled picture must block new input but must not strand an existing press.
    boolean touching() { return pressed; }

    boolean acceptTouch(boolean down, long queuedAt, long now, long expectedRoute) {
        if (!active || (!down && !pressed)) return false;
        if (pressed && expectedRoute != pressedRoute) return false;
        CompanionClient.Status s = status;
        if (down && (s == null || s.managedApp || s.inputRoute() != expectedRoute
                || !allowsInput(queuedAt) || (pressed && !allowsInput(pressedAt))
                || !live(now) || now - queuedAt > 350)) return false;
        if (!pressed) {
            touchOverHttp = false;
            touchSocket = null;
            pressedAt = queuedAt;
            pressedRoute = expectedRoute;
        }
        pressed = down;
        return true;
    }

    // The final lift and any cancellation belong to the original press, even
    // when a new route is already visible by the time the queue drains.
    long touchRoute() { return pressedRoute; }

    boolean cancelLift(long queuedAt) {
        CompanionClient.Status s = status;
        return s == null || s.inputRoute() != pressedRoute || !allowsInput(pressedAt) || !allowsInput(queuedAt);
    }

    // Pin every move and lift to the original press. After a disconnect
    // a move sent as a new HTTP press could turn a drag into a selection.
    void deliverTouch(WsClient available, boolean initial, float x, float y,
                      boolean down, boolean cancel, long heldMs) throws Exception {
        if (initial) touchSocket = available;
        WsClient socket = touchSocket;
        if (!down) touchSocket = null;
        if (socket != null) {
            String json = CompanionClient.touchJson(x, y, down, cancel, heldMs, pressedRoute);
            if (socket.dispatchTouch(json, initial)) return;
            touchSocket = null;
        }
        if (initial || touchOverHttp) touch(x, y, down, cancel, heldMs);
    }

    void touch(float x, float y, boolean down, boolean cancel, long heldMs) throws Exception {
        touchOverHttp = down;
        lastHttpX = x;
        lastHttpY = y;
        check(client.touch(x, y, down, cancel, heldMs, pressedRoute));
    }

    // Teardown invalidates queued moves/lifts immediately. Close only this session's
    // unfinished HTTP contact before stow. WebSocket contacts end on disconnect.
    void cancelHttpTouch() {
        if (!pressed || !touchOverHttp) return;
        pressed = false;
        try { touch(lastHttpX, lastHttpY, false, true, 0); }
        catch (Exception ignored) {}
    }

    /** One gyro look step while the phone camera is up; stale steps are dropped. */
    void look(float dx, float dy, long queuedAt) throws Exception {
        long now = SystemClock.elapsedRealtime();
        if (!allowsInput(queuedAt) || !live(now) || now - queuedAt > 600) return;
        CompanionClient.Status s = status;
        if (s == null || !s.camera || !s.phoneVisible) return;
        if (s.batchInput) {
            check(client.look(dx, dy));
        } else {
            fruitBowlAimActive = true; // The position may have arrived even if its reply is lost.
            check(client.fruitBowlAim(dx, dy));
        }
    }

    void stopLook() {
        if (!fruitBowlAimActive) return;
        fruitBowlAimActive = false;
        try { client.fruitBowlAim(0, 0); }
        catch (Exception ignored) {}
    }

    /** One phone camera button press. */
    void cameraAction(String action, long queuedAt) throws Exception {
        long now = SystemClock.elapsedRealtime();
        if (!allowsInput(queuedAt) || !live(now) || now - queuedAt > 1200) return;
        CompanionClient.Status s = status;
        if (s == null || !s.camera || !s.phoneVisible) return;
        if (s.batchInput) {
            check(client.cameraAction(action));
        } else {
            stopLook();
            check(client.fruitBowlCameraAction(action, s.inputRoute()));
        }
    }

    void stow() throws Exception {
        CompanionClient.Status s = status;
        if (s == null && lastFrame == 0) return;
        if (s == null) s = poll();
        if (!s.nativeControls()) return;
        if (s.batchInput) {
            if (wakeSent || lastFrame != 0 || s.phoneVisible) {
                check(client.lock());
                awaitStow(true);
            }
            return;
        }

        // Direct FruitBowl /lock itself presses B. Check actual publication before
        // that first press as well as every further one. Keep /stream open throughout.
        CompanionClient.Status before = poll();
        if (wakeSent && lastFrame == 0 && !before.phoneVisible) {
            Thread.sleep(350);
            before = poll();
        }
        for (int level = 0; level < 8 && before.phoneVisible; level++) {
            Thread.sleep(200);
            CompanionClient.Status after = poll();
            if (after.phoneVisible && after.frames == before.frames) {
                Thread.sleep(150);
                after = poll();
            }
            if (!after.phoneVisible || after.frames <= before.frames) return;
            if (!after.nativeControls() || after.inputRoute() != s.inputRoute()) return;
            if (level == 0) {
                String response = client.lock();
                JSONObject body = check(response);
                if (body.optBoolean("stowing", false)) {
                    awaitStow(false); // relay owns all remaining levels
                    return;
                }
            } else {
                check(client.input("B", 55, s.inputRoute()));
            }
            Thread.sleep(280);
            before = poll();
        }
    }

    // An acknowledgment just queues stow. Do not let a quick resume take a closing
    // frame for a new session. Keep capture active until completion or the retry limit.
    private void awaitStow(boolean nativeMod) throws Exception {
        long deadline = SystemClock.elapsedRealtime() + 3800;
        int previous = -1;
        while (SystemClock.elapsedRealtime() < deadline) {
            Thread.sleep(nativeMod ? 100 : 210);
            CompanionClient.Status s = poll();
            if (!s.phoneVisible && !s.stowing) return;
            if (!nativeMod && s.frames <= previous) return;
            previous = s.frames;
        }
        throw new IOException("Phone did not close");
    }

    private static JSONObject check(String response) throws Exception {
        JSONObject body = new JSONObject(response);
        if (!body.optBoolean("ok", true)) throw new IOException("Command declined");
        return body;
    }
}
