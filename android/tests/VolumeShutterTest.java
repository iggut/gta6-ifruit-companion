package com.gta6.ifruit;

import static android.view.KeyEvent.*;
import static com.gta6.ifruit.VolumeShutter.Result.*;

public class VolumeShutterTest {
    private static void expect(VolumeShutter.Result actual, VolumeShutter.Result expected) {
        if (actual != expected) throw new AssertionError("expected " + expected + ", got " + actual);
    }

    public static void main(String[] args) {
        VolumeShutter keys = new VolumeShutter();
        int up = KEYCODE_VOLUME_UP, down = KEYCODE_VOLUME_DOWN;
        // A held volume key that started outside the camera must stay a volume key.
        expect(keys.key(up, ACTION_DOWN, 10, 0, false), PASS);
        expect(keys.key(up, ACTION_DOWN, 10, 1, true), PASS);
        expect(keys.key(up, ACTION_UP, 10, 0, true), PASS);
        expect(keys.key(KEYCODE_VOLUME_MUTE, ACTION_DOWN, 11, 0, true), PASS);

        for (int key : new int[]{up, down}) {
            expect(keys.key(key, ACTION_DOWN, 20, 0, true), TAKE);
            expect(keys.key(key, ACTION_DOWN, 20, 1, true), CONSUME);
            // The Save / Retake prompt or a closed viewfinder now covers the picture.
            expect(keys.key(key, ACTION_DOWN, 20, 2, false), CONSUME);
            expect(keys.key(key, ACTION_UP, 20, 0, false), CONSUME);
            expect(keys.key(key, ACTION_UP, 20, 0, true), PASS);
        }

        // Losing focus may lose the release. A later press must not inherit it.
        expect(keys.key(up, ACTION_DOWN, 30, 0, true), TAKE);
        expect(keys.key(down, ACTION_UP, 30, 0, false), PASS);
        expect(keys.key(up, ACTION_DOWN, 40, 0, false), PASS);
        expect(keys.key(up, ACTION_UP, 40, 0, false), PASS);
        expect(keys.key(down, ACTION_DOWN, 50, 0, true), TAKE);
        expect(keys.key(down, ACTION_UP, 50, 0, true), CONSUME);

        PhoneSession session = new PhoneSession("", "", "");
        CompanionClient.Status status = new CompanionClient.Status();
        status.batchInput = status.camera = status.phoneVisible = true;
        status.frameRoutes = status.scopedInput = true;
        status.routeId = 44;
        session.updateStatus(status, 100);
        session.stageFrame(44, 110);
        session.controlsChanged(80);
        if (VolumeShutter.ready(session, 44, 90, 120)) throw new AssertionError("unseen frame");
        session.presented(44, 120);
        if (!VolumeShutter.ready(session, 44, 90, 125)) throw new AssertionError("live camera");
        if (VolumeShutter.ready(session, 43, 90, 125)) throw new AssertionError("old route");
        if (VolumeShutter.ready(session, 44, 79, 125)) throw new AssertionError("old press");
        if (VolumeShutter.ready(session, 44, 90, 2500)) throw new AssertionError("expired frame");
        // The layout changed after the press. Stop must stay local to the
        // original clip even if a new gesture would have been rejected.
        session.controlsChanged(200);
        if (VolumeShutter.ready(session, 44, 190, 210)) throw new AssertionError("stale capture");
        if (!VolumeShutter.readyToStop(session, 44, 44, 140, 190)) throw new AssertionError("queued stop");
        if (VolumeShutter.readyToStop(session, 44, 44, 190, 190)
                || VolumeShutter.readyToStop(session, 44, 44, 191, 190))
            throw new AssertionError("stop from a previous recording");
        if (VolumeShutter.readyToStop(session, 44, 45, 140, 190)
                || VolumeShutter.readyToStop(session, 43, 43, 140, 190))
            throw new AssertionError("wrong camera");
        session.controlsChanged(80);
        status.viewOnly = true;
        if (VolumeShutter.readyToStop(session, 44, 44, 140, 190)) throw new AssertionError("view only stop");
        if (VolumeShutter.ready(session, 44, 90, 125)) throw new AssertionError("view only");
        status.viewOnly = false;
        status.camera = false;
        if (VolumeShutter.ready(session, 44, 90, 125)) throw new AssertionError("left camera");
        status.camera = true;
        status.stowing = true;
        if (VolumeShutter.ready(session, 44, 90, 125)) throw new AssertionError("stowing");
        if (VolumeShutter.readyToStop(session, 44, 44, 140, 190)) throw new AssertionError("stowing stop");
        status.stowing = false;
        status.scopedInput = false;
        if (!VolumeShutter.readyToStop(session, 44, 44, 140, 190)) throw new AssertionError("legacy input");
        session.active = false;
        if (VolumeShutter.readyToStop(session, 44, 44, 140, 190)) throw new AssertionError("detached");
        session.active = true;
        session.videoLost(220);
        if (VolumeShutter.readyToStop(session, 44, 44, 140, 190)) throw new AssertionError("video lost");
        System.out.println("Volume shutter tests passed");
    }
}
