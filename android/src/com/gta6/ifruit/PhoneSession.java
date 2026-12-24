package com.gta6.ifruit;

import android.os.SystemClock;
import org.json.JSONObject;
import java.io.IOException;
import java.util.List;

/** One wake through stow. Never read replacement pairing settings from a queued task. */
final class PhoneSession {
    private final String base, token, pin;
    volatile boolean active = true;
    volatile long lastFrame;
    volatile CompanionClient.Status status;
    boolean wakeSent;
    private volatile long fruitBowlRetryAt;
    private boolean fruitBowlAimActive; // command executor only
    private long stillSince;
    private int lastCounter = -1;
    private boolean fruitBowlFramesAdvancing;

    PhoneSession(String base, String token, String pin) {
        this.base = base;
        this.token = token;
        this.pin = pin;
    }

    String base() { return base; }
    String token() { return token; }
    String pin() { return pin; }
    String streamUrl() { return CompanionClient.streamUrl(base, token, pin); }
    CompanionClient.Status poll() throws Exception { return CompanionClient.status(base, token, pin); }

    boolean live(long now) {
        return active && lastFrame != 0 && now - lastFrame < 1800;
    }

    // FruitBowl can replay the last JPEG after the phone has been stowed.
    // Require a moving publisher counter before displaying the first frame.
    boolean acceptsFrame() {
        CompanionClient.Status s = status;
        return s != null && (s.batchInput || lastFrame != 0
                || (s.unlocked && s.phoneVisible && fruitBowlFramesAdvancing));
    }

    // Called on the UI thread. A video timeout after the first frame is never a wake command.
    boolean needsWake(CompanionClient.Status s, long now) {
        if (!active || lastFrame != 0 || s.stowing || !s.gameHooked) return false;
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
        if (s.batchInput) return !s.phoneVisible;
        if (!s.unlocked || !s.phoneVisible) return true;
        return now - stillSince >= 1500;
    }

    void wake(CompanionClient.Status s) throws Exception {
        if (!active || lastFrame != 0) return;
        // PengVIn's unlock is conditional. Already-unlocked FruitBowl requires one Up.
        if (s.batchInput || !s.unlocked) {
            check(CompanionClient.unlock(base, token, pin));
            if (!s.batchInput) fruitBowlUnlockAcknowledged(SystemClock.elapsedRealtime());
        } else {
            check(CompanionClient.input(base, token, pin, "UP", 65));
        }
    }

    void fruitBowlUnlockAcknowledged(long now) {
        fruitBowlRetryAt = now + 2500;
    }

    void input(List<String> keys, long queuedAt) throws Exception {
        long now = SystemClock.elapsedRealtime();
        if (!live(now) || now - queuedAt > 500) return;
        if (keys.size() > 1 && status != null && status.batchInput) {
            check(CompanionClient.inputSeq(base, token, pin, keys, 55, true));
            return;
        }
        for (String key : keys) {
            if (!live(SystemClock.elapsedRealtime())) return;
            check(CompanionClient.input(base, token, pin, key, 55));
            if (keys.size() > 1 && !"A".equals(key)) Thread.sleep(100);
        }
    }

    // A delayed lift must still finish the current drag. Never cross a session boundary.
    boolean acceptTouch(boolean down, long queuedAt, long now) {
        return live(now) && (!down || now - queuedAt <= 350);
    }

    void touch(float x, float y, boolean down, long queuedAt) throws Exception {
        long now = SystemClock.elapsedRealtime();
        if (!acceptTouch(down, queuedAt, now)) return;
        check(CompanionClient.touch(base, token, pin, x, y, down));
    }

    /** One gyro look step while the phone camera is up; stale steps are dropped. */
    void look(float dx, float dy, long queuedAt) throws Exception {
        long now = SystemClock.elapsedRealtime();
        if (!live(now) || now - queuedAt > 600) return;
        CompanionClient.Status s = status;
        if (s == null || !s.camera || !s.phoneVisible) return;
        if (s.batchInput) {
            check(CompanionClient.look(base, token, pin, dx, dy));
        } else {
            fruitBowlAimActive = true; // The position may have arrived even if its reply is lost.
            check(CompanionClient.fruitBowlAim(base, token, pin, dx, dy));
        }
    }

    void stopLook() {
        if (!fruitBowlAimActive) return;
        fruitBowlAimActive = false;
        try { CompanionClient.fruitBowlAim(base, token, pin, 0, 0); }
        catch (Exception ignored) {}
    }

    /** One phone camera button press. */
    void cameraAction(String action, long queuedAt) throws Exception {
        long now = SystemClock.elapsedRealtime();
        if (!live(now) || now - queuedAt > 1200) return;
        CompanionClient.Status s = status;
        if (s == null || !s.camera || !s.phoneVisible) return;
        if (s.batchInput) {
            check(CompanionClient.cameraAction(base, token, pin, action));
        } else {
            stopLook();
            check(CompanionClient.fruitBowlCameraAction(base, token, pin, action));
        }
    }

    void stow() throws Exception {
        CompanionClient.Status s = status;
        if (s == null && lastFrame == 0) return;
        if (s == null) s = poll();
        if (s.batchInput) {
            if (wakeSent || lastFrame != 0 || s.phoneVisible) {
                check(CompanionClient.lock(base, token, pin));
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
            if (level == 0) {
                String response = CompanionClient.lock(base, token, pin);
                JSONObject body = check(response);
                if (body.optBoolean("stowing", false)) {
                    awaitStow(false); // relay owns all remaining levels
                    return;
                }
            } else {
                check(CompanionClient.input(base, token, pin, "B", 55));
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
