package com.gta6.ifruit;

import android.os.SystemClock;
import org.json.JSONObject;
import java.io.IOException;
import java.util.List;

/** One wake through stow. Never read replacement pairing settings from a queued task. */
final class PhoneSession {
    private static final long TOUCH_MAX_AGE_MS = 350;
    private static final long VIDEO_TIMEOUT_MS = 1800;
    static final long VIEW_ONLY_MS = 1300;
    private static final long STATUS_TIMEOUT_MS = 3500; // WS heartbeat polls every two seconds.
    final CompanionClient client;
    enum Origin { HANDSET, CALL_RETURN, GAME }
    final Origin origin;

    /** Consume a hidden-to-visible transition once, even if another viewer or call blocks it. */
    static final class Follow {
        private boolean hidden;

        void clear() { hidden = false; }

        boolean update(CompanionClient.Status s, long now, boolean focused) {
            boolean armed = hidden;
            hidden = false;
            long age = now - s.receivedAt;
            if (!s.followCapable || !s.gameHooked || s.stowing || s.callHandoff || s.promptPresent
                    || s.phonePrompt != null || s.gameCall != null || (s.notice != null && s.notice.call)
                    || age < 0 || age > 500 || s.deliveryDelay > 500 - age) return false;
            // A close can arrive while our old MJPEG connection is still draining.
            hidden = !s.phoneVisible;
            return focused && armed && s.phoneVisible && !s.viewer && !s.viewOnly;
        }
    }
    // UI thread. A quick refresh during a request is folded into its successor.
    boolean polling, refreshPending;
    long pushedStatus;
    // Only the serialized command executor advances this flag.
    private boolean pressed;
    private long pressedAt;
    private long pressedRoute;
    private boolean touchOverHttp;
    private long httpCleanupRoute = -1;
    private WsClient touchSocket;
    private float lastHttpX, lastHttpY;
    volatile boolean active = true;
    volatile long lastFrame;
    volatile CompanionClient.Status status;
    private volatile long inputBarrier = -1;
    private long stagedRoute; // UI thread, most recent accepted video
    private long polledRoute, readyUptime = -1;
    private volatile long lastStatusAt;
    private long viewOnlySince;
    private volatile boolean sawViewOnlyPhone;
    private volatile long drawnRoute;
    boolean wakeSent;
    private volatile long fruitBowlRetryAt;
    private boolean fruitBowlAimActive; // command executor only
    private long stillSince;
    private long missingViewerSince, previousDriveDeadline;
    private boolean waitingForMap;
    private long controlsReadySince = -1;
    private int lastCounter = -1;
    private boolean fruitBowlFramesAdvancing;

    PhoneSession(String base, String token, String pin) {
        this(new CompanionClient(base, token, pin, false));
    }

    PhoneSession(CompanionClient client) {
        this(client, Origin.HANDSET);
    }

    PhoneSession(CompanionClient client, Origin origin) {
        this.client = client;
        this.origin = origin;
    }

    CompanionClient.Status poll() throws Exception { return client.status(); }

    boolean viewOnly() {
        CompanionClient.Status s = status;
        return s != null && s.viewOnly;
    }

    // Presentation only. A transient read-only status often precedes the
    // actionable picture of a submenu. Never use a timer to enable input.
    enum ControlPhase {
        LOADING("Loading…", "Loading. Phone controls", "Loading… Wait for the new screen."),
        BACK_ONLY("Loading… · Back", "Loading. Back available. Phone controls", "Loading… Only Back is available."),
        KEY_CAPTURE("Back to cancel", "Waiting for a key or button. Back cancels. Phone controls",
                "Press a key or controller button in the game. Back cancels without changing the binding."),
        GAME_CONTROLS("Use game controls", "Use game controls. Phone controls",
                "Use the game keyboard or controller. Touch is unavailable on this screen."),
        VIEW_ONLY("View only", "View only. Phone controls", "View only. Use the game controls for this app."),
        TEXT("Type", "Text input. Phone controls", "Insert adds text to the current field. Check the screen before you press Confirm."),
        READY("", "Phone controls", "");

        final String label, description, hint;
        ControlPhase(String label, String description, String hint) {
            this.label = label;
            this.description = description;
            this.hint = hint;
        }
    }

    // The title can draw a rising or closing phone for over a second.
    // Block controls immediately but let this animation finish without
    // a loading badge. A blocked tap can still reveal feedback at once.
    long feedbackDelay() {
        CompanionClient.Status s = status;
        return s != null && s.frameRoutes && s.nativeWaiting && s.viewOnly ? VIDEO_TIMEOUT_MS : 220;
    }

    ControlPhase controlPhase(long elapsed) {
        if (!routePresented()) return ControlPhase.LOADING;
        if (status.textInput) return ControlPhase.TEXT;
        if (status.backOnly) return status.keyCapture ? ControlPhase.KEY_CAPTURE : ControlPhase.BACK_ONLY;
        if (!status.viewOnly) return ControlPhase.READY;
        if (status.frameRoutes && status.gameControls) return ControlPhase.GAME_CONTROLS;
        return status.frameRoutes && elapsed < VIEW_ONLY_MS
                ? ControlPhase.LOADING : ControlPhase.VIEW_ONLY;
    }

    // Keep old commands from crossing an app boundary, even on a fast return home.
    boolean updateStatus(CompanionClient.Status next, long now) {
        if (staleStatus(next)) return false;
        CompanionClient.Status prev = status;
        lastStatusAt = now;
        if (next.batchInput && next.phoneVisible && next.viewOnly) {
            if (prev == null || !prev.phoneVisible || !prev.viewOnly) viewOnlySince = now;
            sawViewOnlyPhone = true;
        }
        boolean changed = prev == null || prev.viewOnly != next.viewOnly || prev.touch != next.touch
                || prev.nativeWaiting != next.nativeWaiting
                || prev.menuTouch != next.menuTouch || prev.managedApp != next.managedApp
                || prev.gallery != next.gallery
                || prev.tapSelect != next.tapSelect || prev.swipePages != next.swipePages
                || prev.backOnly != next.backOnly || prev.keyCapture != next.keyCapture || prev.textInput != next.textInput
                || (prev.catalogSearch == null) != (next.catalogSearch == null)
                || prev.textClear != next.textClear
                || prev.landscape != next.landscape || prev.appControls != next.appControls
                || prev.scopedInput != next.scopedInput
                || prev.frameRoutes != next.frameRoutes || prev.camera != next.camera || prev.routeId != next.routeId;
        if (changed) inputBarrier = now;
        if (!next.frameRoutes || !next.phoneVisible || next.stowing) {
            polledRoute = stagedRoute = drawnRoute = 0;
        }
        status = next;
        return changed;
    }

    boolean showsPreview(long route, long now) {
        CompanionClient.Status s = status;
        return s != null && s.ws && s.frameRoutes && s.scopedInput && s.batchInput
                && s.gameHooked && s.phoneVisible && s.viewer && !s.stowing && s.nativeControls()
                && !s.gallery && !s.camera && !s.landscape && !s.promptPresent && !s.textInput
                && route > 0 && route == s.routeId && routePresented() && live(now);
    }

    boolean canSearch(long route, long now) {
        CompanionClient.Status s = status;
        return s != null && s.catalogSearch != null && route != 0 && s.routeId == route
                && allowsInput(now) && live(now) && now - lastStatusAt < STATUS_TIMEOUT_MS;
    }

    static boolean validSearch(String draft) {
        return draft != null && draft.length() <= 20 && draft.matches("[A-Za-z0-9 -]*");
    }

    boolean canEdit(long route, long now) {
        CompanionClient.Status s = status;
        return s != null && s.textInput && s.routeId == route && drawnRoute == route
                && live(now) && now - lastStatusAt < STATUS_TIMEOUT_MS;
    }

    boolean acceptsEdit(long downUptime) {
        return readyUptime >= 0 && downUptime > readyUptime;
    }

    static boolean validInsert(String value) {
        if (value.isEmpty() || value.codePointCount(0, value.length()) > 64) return false;
        for (int i = 0; i < value.length();) {
            int c = value.codePointAt(i);
            if (Character.isISOControl(c) || c == 0x2028 || c == 0x2029
                    || Character.getType(c) == Character.SURROGATE) return false;
            i += Character.charCount(c);
        }
        return true;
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

    // An initial socket snapshot can lag an HTTP reply. A hidden phone,
    // a stow and an invalid stamp must still disable the controls.
    private static boolean stampedPage(CompanionClient.Status s) {
        return s != null && s.frameRoutes && s.scopedInput && s.phoneVisible
                && !s.stowing && s.routeId > 0 && s.routeId <= 0xffff_ffffL;
    }

    boolean staleStatus(CompanionClient.Status next) {
        CompanionClient.Status prev = status;
        return stampedPage(prev) && stampedPage(next) && older(next.routeId, prev.routeId);
    }

    boolean awaitingStatus() {
        CompanionClient.Status s = status;
        return active && stampedPage(s) && stagedRoute != 0 && older(s.routeId, stagedRoute);
    }

    boolean requestFramePoll() {
        if (!awaitingStatus() || polledRoute == stagedRoute) return false;
        polledRoute = stagedRoute;
        return true;
    }

    // MotionEvent downTime uses uptime, unlike the network timeout clock.
    // Test the start of the entire contact, including later fingers and lifts.
    void controlsChanged(long uptime) { readyUptime = uptime; }

    boolean acceptsGesture(long downUptime) {
        CompanionClient.Status s = status;
        return active && s != null && !s.viewOnly && routePresented()
                && (!s.frameRoutes || (readyUptime >= 0 && downUptime > readyUptime));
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
            polledRoute = stagedRoute = drawnRoute = 0;
            inputBarrier = now;
        }
    }

    boolean allowsKeys(List<String> keys, long queuedAt, long expectedRoute) {
        CompanionClient.Status s = status;
        if (s == null || s.inputRoute() != expectedRoute || !allowsInput(queuedAt)) return false;
        for (String key : keys) {
            if (key.startsWith("APP_"))
                return keys.size() == 1 && expectedRoute != 0 && stampedPage(s) && !s.nativeControls()
                        && live(queuedAt) && queuedAt - lastStatusAt < STATUS_TIMEOUT_MS && s.supportsAppKey(key);
        }
        if (s.nativeControls()) return true;
        if (keys.size() != 1) return false;
        if (s.backOnly) return "B".equals(keys.get(0));
        switch (keys.get(0)) {
            case "A": case "B": return true;
            case "LB": case "RB": return s.menuTouch && !s.tapSelect && s.appControls == 0;
            case "LEFT": case "RIGHT": case "UP": case "DOWN": return s.directional();
            default: return false;
        }
    }

    boolean live(long now) {
        return active && lastFrame != 0 && now - lastFrame < VIDEO_TIMEOUT_MS;
    }

    // Some private apps deliberately withhold video to protect the native
    // controls underneath. Keep listening so the next readable page appears.
    boolean useGamePhone(long now) {
        CompanionClient.Status s = status;
        return active && s != null && s.batchInput && s.viewOnly && s.phoneVisible
                && s.gameHooked && !s.stowing && now - lastStatusAt < STATUS_TIMEOUT_MS
                && !live(now) && (lastFrame != 0 || now - viewOnlySince >= VIDEO_TIMEOUT_MS);
    }

    boolean phoneWasOpen() {
        return origin != Origin.HANDSET || lastFrame != 0 || sawViewOnlyPhone;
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

    // The host can keep sending fresh vehicle status while never attaching
    // a video viewer. Give it the normal reconnect interval before handing
    // its authenticated socket back to standby. Never cancel a sent wake.
    boolean returnToDashboard(CompanionClient.Status s, long now) {
        long deadline = s.driveDeadline();
        if (!active || client.authHeader == null || phoneWasOpen() || wakeSent
                || s.viewer || s.phoneVisible || s.stowing
                || !s.followCapable || !s.driveCapable || !s.gameHooked || !s.nativeControls()
                || s.promptPresent || s.callHandoff || deadline <= now) {
            previousDriveDeadline = 0;
            return false;
        }
        if (now >= previousDriveDeadline) missingViewerSince = now;
        previousDriveDeadline = deadline;
        return now - missingViewerSince >= STATUS_TIMEOUT_MS;
    }

    // Called on the UI thread. A video timeout after the first frame is never a wake command.
    boolean needsWake(CompanionClient.Status s, long now) {
        if (!active || phoneWasOpen()) return false;
        // The map can report a brief ready state between its two closing
        // transitions. Confirm recovery before spending the single wake.
        if (s.batchInput && !s.gameHooked && s.waitingDrive() && s.driveDeadline() > now)
            waitingForMap = true;
        if (s.stowing || !s.nativeControls() || !s.gameHooked) {
            controlsReadySince = -1;
            return false;
        }
        if (waitingForMap && s.batchInput) {
            if (controlsReadySince < 0) controlsReadySince = s.receivedAt;
            if (s.receivedAt - controlsReadySince < 350) return false;
        }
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
        if (!active || phoneWasOpen() || !s.nativeControls()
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
        if (down && (s == null || s.managedApp || s.backOnly || s.inputRoute() != expectedRoute
                || !allowsInput(queuedAt) || (pressed && !allowsInput(pressedAt))
                || !live(now) || now - queuedAt > TOUCH_MAX_AGE_MS)) return false;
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

    boolean cancelLift(long queuedAt, long now) {
        CompanionClient.Status s = status;
        // A queued lift can outlive the video or wait behind a slow HTTP
        // press. Send cleanup on the original route without selecting.
        return !live(now) || now - queuedAt > TOUCH_MAX_AGE_MS || s == null
                || s.inputRoute() != pressedRoute || !allowsInput(pressedAt) || !allowsInput(queuedAt);
    }

    // Pin every move and lift to the original press. After a disconnect
    // a move sent as a new HTTP press could turn a drag into a selection.
    void deliverTouch(WsClient available, boolean initial, float x, float y,
                      boolean down, boolean cancel, long heldMs) throws Exception {
        if (initial && httpCleanupRoute >= 0) {
            // An earlier HTTP cancellation was itself interrupted. Never
            // turn this press into a move on that contact or replay it later.
            cancelHttpTouch();
            return;
        }
        if (initial) touchSocket = available;
        WsClient socket = touchSocket;
        if (!down) touchSocket = null;
        if (socket != null) {
            String json = CompanionClient.touchJson(x, y, down, cancel, heldMs, pressedRoute);
            if (socket.dispatchTouch(json, initial)) return;
            touchSocket = null;
        }
        if (!initial && !touchOverHttp) return;
        // Only a confirmed HTTP down can authorize another move. Keep the
        // local finger until UP, even on failure, to swallow its entire tail.
        touchOverHttp = false;
        httpCleanupRoute = pressedRoute;
        lastHttpX = x;
        lastHttpY = y;
        try {
            JSONObject reply = check(client.touch(x, y, down, cancel, heldMs, pressedRoute));
            if (down && !reply.optBoolean("touch", true)) {
                cancelHttpTouch();
                return;
            }
            touchOverHttp = down;
            if (!down) httpCleanupRoute = -1;
        } catch (Exception failure) {
            if (!cancel) cancelHttpTouch();
            throw failure;
        }
    }

    // On the serialized command queue, before stow or any replacement
    // session. A standby handoff keeps the socket open, so an unfinished
    // touch needs an explicit cancel on its original connection and route.
    void cancelSocketTouch() {
        WsClient socket = touchSocket;
        touchSocket = null;
        if (socket != null)
            socket.dispatchTouch(CompanionClient.touchJson(0, 0, false, true, 0, pressedRoute), false);
    }

    // Teardown invalidates queued moves/lifts immediately. Close only this session's
    // unfinished HTTP contact before stow.
    void cancelHttpTouch() {
        touchOverHttp = false;
        if (httpCleanupRoute < 0) return;
        try {
            check(client.touch(lastHttpX, lastHttpY, false, true, 0, httpCleanupRoute));
            httpCleanupRoute = -1;
        } catch (Exception ignored) {}
    }

    boolean allowsCamera(long route, long queuedAt, long now, long maxAge) {
        CompanionClient.Status s = status;
        return s != null && s.inputRoute() == route && s.nativeControls()
                && s.camera && s.phoneVisible && !s.stowing
                && allowsInput(queuedAt) && live(now) && now - queuedAt <= maxAge;
    }

    /** One gyro look step while the original viewfinder is visible. */
    void look(float dx, float dy, long queuedAt, long route) throws Exception {
        CompanionClient.Status s = status;
        if (s == null || !allowsCamera(route, queuedAt, SystemClock.elapsedRealtime(), 600)) return;
        if (s.batchInput) {
            check(client.look(dx, dy, route));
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
    void cameraAction(String action, long queuedAt, long route) throws Exception {
        CompanionClient.Status s = status;
        if (s == null || !allowsCamera(route, queuedAt, SystemClock.elapsedRealtime(), 1200)) return;
        if (s.batchInput) {
            check(client.cameraAction(action, route));
        } else {
            stopLook();
            check(client.fruitBowlCameraAction(action, route));
        }
    }

    void stow() throws Exception {
        if (origin != Origin.HANDSET && lastFrame == 0) return;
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
