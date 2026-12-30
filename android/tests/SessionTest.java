package com.gta6.ifruit;

import java.util.List;

public class SessionTest {
    private static void callHandoff() {
        PhoneSession passive = new PhoneSession(new CompanionClient("", "", "", false), PhoneSession.Origin.CALL_RETURN);
        CompanionClient.Status hidden = new CompanionClient.Status();
        hidden.batchInput = hidden.gameHooked = hidden.viewer = true;
        if (!passive.phoneWasOpen() || passive.needsWake(hidden, 200))
            throw new AssertionError("resubscribing must never wake the game");
        for (int condition = 0; condition <= 12; condition++) {
            PhonePrompt.ReturnToVideo resume = new PhonePrompt.ReturnToVideo();
            CompanionClient.Status s = new CompanionClient.Status();
            s.gameHooked = s.phoneVisible = s.batchInput = s.viewOnly = true;
            s.frameRoutes = s.scopedInput = s.standbyNotices = s.ws = s.headerAuth = true;
            s.viewer = false;
            s.routeId = 15;
            s.receivedAt = 100;
            s.promptPresent = true;
            s.phonePrompt = new PhonePrompt.Stream().refresh(
                    PhonePrompt.call(22, 1, "ringing", "Marina", 1300), 100, 0);
            if (condition != 1) resume.start(90);
            if (resume.update(s, 100)) throw new AssertionError("still ringing");
            if (condition == 2) resume.clear();
            s.phonePrompt = null;
            s.viewOnly = s.promptPresent = false;
            s.routeId++;
            s.receivedAt = 250;
            s.endedCallId = 22;
            switch (condition) {
                case 3: s.viewer = true; break;
                case 4: s.camera = true; break;
                case 5: s.endedCallId = 23; break;
                case 6: s.endedCallId = 0; break;
                case 7: s.phoneVisible = false; break;
                case 8: s.stowing = true; break;
                case 9: s.promptPresent = true; break;
                case 10: s.routeId++; break;
                case 11: s.receivedAt = 1500; break;
                case 12: s.managedApp = true; break;
            }
            if (resume.update(s, s.receivedAt) != (condition == 0) || resume.update(s, s.receivedAt))
                throw new AssertionError("unexpected return " + condition);
        }
        for (int condition = 0; condition <= 12; condition++) {
            CompanionClient.Status s = new CompanionClient.Status();
            s.gameHooked = s.viewer = s.phoneVisible = s.batchInput = s.viewOnly = true;
            s.frameRoutes = s.scopedInput = s.standbyNotices = s.ws = s.headerAuth = true;
            s.routeId = 14;
            s.callHandoff = true;
            switch (condition) {
                case 1: s.camera = true; break;
                case 2: s.stowing = true; break;
                case 3: s.headerAuth = false; break;
                case 4: s.scopedInput = false; break;
                case 5: s.promptPresent = true; break;
                case 6: s.textInput = true; break;
                case 7: s.managedApp = true; break;
                case 8: s.touch = true; break;
                case 9: s.viewOnly = false; break;
                case 10: s.routeId = 0; break;
                case 11: s.viewer = false; break;
                case 12: s.callHandoff = false; break;
            }
            s.normalizeControls();
            if (s.callHandoff != (condition == 0))
                throw new AssertionError("unexpected call handoff " + condition);
        }
    }

    private static void cameraRoutes() {
        PhoneSession session = new PhoneSession("", "", "");
        CompanionClient.Status first = new CompanionClient.Status();
        first.batchInput = first.camera = first.phoneVisible = true;
        first.scopedInput = first.frameRoutes = true;
        first.routeId = 50;
        session.updateStatus(first, 100);
        session.stageFrame(50, 110);
        if (session.allowsCamera(50, 111, 112, 600)) throw new AssertionError("unseen camera");
        session.presented(50, 113);
        if (!session.allowsCamera(50, 115, 116, 600)) throw new AssertionError("fresh aim");
        if (session.allowsCamera(50, 115, 716, 600)) throw new AssertionError("expired aim");
        CompanionClient.Status reopened = new CompanionClient.Status();
        reopened.batchInput = reopened.camera = reopened.phoneVisible = true;
        reopened.scopedInput = reopened.frameRoutes = true;
        reopened.routeId = 52;
        session.updateStatus(reopened, 120);
        session.stageFrame(52, 125);
        session.presented(52, 130);
        if (session.allowsCamera(50, 131, 132, 1200) || session.allowsCamera(52, 115, 132, 1200))
            throw new AssertionError("old camera command");
        if (!session.allowsCamera(52, 131, 132, 1200)) throw new AssertionError("new camera");
        reopened.stowing = true;
        if (session.allowsCamera(52, 131, 132, 600)) throw new AssertionError("stowing camera");
    }

    private static void managedInput() throws Exception {
        CompanionClient.Status controller = new CompanionClient.Status();
        controller.batchInput = controller.phoneVisible = true;
        CompanionClient.Status managed = new CompanionClient.Status();
        managed.batchInput = managed.managedApp = managed.gameHooked = true;
        PhoneSession session = new PhoneSession("", "", "");
        session.updateStatus(controller, 100);
        if (!session.allowsKeys(List.of("X"), 110, 0)) throw new AssertionError("legacy controller");
        if (!session.updateStatus(managed, 120) || session.needsWake(managed, 125))
            throw new AssertionError("missed managed mode");
        session.wake(controller); // stale wake must not contact the server
        managed.phoneVisible = true;
        session.lastFrame = 130;
        session.stow(); // no global lock request, even when paused
        if (!session.acceptsFrame() || session.allowsKeys(List.of("A"), 119, 0))
            throw new AssertionError("old controller key crossed to managed app");
        if (session.updateStatus(managed, 145)) throw new AssertionError("spurious mode change");
        if (session.acceptTouch(true, 146, 147, 0)) throw new AssertionError("managed app received raw touch");
        for (String key : List.of("A", "B", "LEFT", "RIGHT", "UP", "DOWN")) {
            if (!session.allowsKeys(List.of(key), 140, 0)) throw new AssertionError("blocked managed key " + key);
        }
        for (String key : List.of("X", "Y", "LB", "RB")) {
            if (session.allowsKeys(List.of(key), 150, 0)) throw new AssertionError("unsupported managed key " + key);
        }
        if (session.allowsKeys(List.of("RIGHT", "A"), 150, 0)) throw new AssertionError("managed grid walk");
        session.updateStatus(controller, 160);
        if (session.allowsKeys(List.of("B"), 159, 0) || !session.allowsKeys(List.of("X"), 170, 0))
            throw new AssertionError("managed exit");
    }

    private static void managedHandoff() throws Exception {
        CompanionClient.Status first = new CompanionClient.Status();
        first.managedApp = first.camera = first.phoneVisible = first.batchInput = true;
        first.routeId = 0xffff_ffffL;
        first.normalizeControls();
        if (first.camera || !first.managedApp) throw new AssertionError("stale camera masked managed page");
        PhoneSession session = new PhoneSession("", "", "");
        session.updateStatus(first, 100);
        session.lastFrame = 110;
        long expected = first.inputRoute();
        if (expected != 4294967295L || session.updateStatus(first, 120))
            throw new AssertionError("managed route truncated or reset");
        CompanionClient.Status second = new CompanionClient.Status();
        second.managedApp = second.phoneVisible = second.batchInput = true;
        second.routeId = 1;
        if (!session.updateStatus(second, 130)) throw new AssertionError("missed managed handoff");
        for (String button : List.of("LEFT", "RIGHT", "UP", "DOWN", "A", "B")) {
            List<String> key = List.of(button);
            if (session.allowsKeys(key, 110, expected) || session.allowsKeys(key, 140, expected)
                    || session.allowsKeys(key, 140, 0) || !session.allowsKeys(key, 140, 1))
                throw new AssertionError("wrong managed recipient for " + button);
            session.input(key, 110, expected); // delayed HTTP fallback must stop before transport
        }
        session.updateStatus(first, 150);
        if (session.allowsKeys(List.of("A"), 110, expected)) throw new AssertionError("old input replayed");
        CompanionClient.Status home = new CompanionClient.Status();
        home.routeId = 2;
        if (home.inputRoute() != 0) throw new AssertionError("native controls got managed route");
    }

    private static void menuInput() throws Exception {
        CompanionClient.Status home = new CompanionClient.Status();
        home.batchInput = home.phoneVisible = home.touch = true;
        CompanionClient.Status menu = new CompanionClient.Status();
        menu.batchInput = menu.gameHooked = menu.menuTouch = menu.touch = true;
        PhoneSession session = new PhoneSession("", "", "");
        session.updateStatus(menu, 100);
        if (session.needsWake(menu, 110)) throw new AssertionError("global wake in menu");
        session.wake(home); // queued before menu opened, must not contact the server
        session.updateStatus(home, 120);
        session.lastFrame = 125;
        if (!session.acceptTouch(true, 130, 130, 0)) throw new AssertionError("home contact");
        menu.phoneVisible = true;
        session.updateStatus(menu, 140);
        if (!session.acceptsFrame()) throw new AssertionError("missing menu video");
        if (session.acceptTouch(true, 139, 145, 0) || session.allowsKeys(List.of("A"), 140, 0))
            throw new AssertionError("home input crossed into menu");
        if (!session.acceptTouch(false, 145, 145, 0) || !session.cancelLift(145, 145))
            throw new AssertionError("home release selected menu item");
        for (String key : List.of("A", "B", "LB", "RB")) {
            if (!session.allowsKeys(List.of(key), 150, 0)) throw new AssertionError("blocked menu key " + key);
        }
        if (session.allowsKeys(List.of("X"), 150, 0) || session.allowsKeys(List.of("Y"), 150, 0)
                || session.allowsKeys(List.of("LEFT", "A"), 150, 0)) throw new AssertionError("unsupported keys");
        if (!session.acceptTouch(true, 160, 160, 0)) throw new AssertionError("menu tap");
        session.updateStatus(menu, 165);
        if (!session.acceptTouch(false, 170, 170, 0) || session.cancelLift(170, 170))
            throw new AssertionError("same-menu refresh interrupted tap");
        session.stow(); // no lock request on pause
        if (!session.acceptTouch(true, 180, 180, 0)) throw new AssertionError("menu drag");
        session.updateStatus(home, 190);
        if (session.allowsKeys(List.of("B"), 185, 0) || session.acceptTouch(true, 185, 195, 0)
                || !session.acceptTouch(false, 188, 195, 0) || !session.cancelLift(188, 195))
            throw new AssertionError("menu input crossed into home");
        if (!home.nativeControls() || !session.allowsKeys(List.of("X"), 200, 0)
                || !session.acceptTouch(true, 200, 200, 0) || !session.acceptTouch(false, 205, 205, 0)
                || session.cancelLift(205, 205)) throw new AssertionError("native controls not restored");
    }

    private static void scopedRoutes() throws Exception {
        long route = 0xffff_ffffL;
        CompanionClient.Status nativePage = new CompanionClient.Status();
        nativePage.routeId = route;
        nativePage.scopedInput = nativePage.batchInput = nativePage.touch = nativePage.phoneVisible = true;
        nativePage.normalizeControls();
        PhoneSession session = new PhoneSession("", "", "");
        session.lastFrame = 100;
        session.updateStatus(nativePage, 100);
        List<String> steps = List.of("RIGHT", "A");
        if (nativePage.inputRoute() != route || !session.allowsKeys(steps, 105, route)
                || session.allowsKeys(steps, 105, 0) || session.acceptTouch(true, 105, 106, 0))
            throw new AssertionError("unscoped native controls");
        session.input(steps, 105, 2); // wrong recipient is rejected before transport
        if (!session.acceptTouch(true, 110, 111, route)
                || !session.acceptTouch(true, 112, 113, route)) throw new AssertionError("native drag");

        CompanionClient.Status menu = new CompanionClient.Status();
        menu.scopedInput = menu.batchInput = menu.touch = menu.menuTouch = menu.phoneVisible = true;
        menu.routeId = 1;
        menu.normalizeControls();
        if (!session.updateStatus(menu, 120) || session.allowsKeys(steps, 113, route)
                || session.acceptTouch(true, 125, 125, route) || session.acceptTouch(true, 125, 125, 1)
                || session.acceptTouch(false, 126, 126, 1)
                || !session.acceptTouch(false, 126, 126, route) || session.touchRoute() != route
                || !session.cancelLift(126, 126)) throw new AssertionError("old lift changed route");
        if (!session.allowsKeys(List.of("LB"), 130, 1) || !session.acceptTouch(true, 130, 130, 1))
            throw new AssertionError("menu input rejected");

        CompanionClient.Status another = new CompanionClient.Status();
        another.scopedInput = another.batchInput = another.touch = another.menuTouch = another.phoneVisible = true;
        another.routeId = 2;
        if (!session.updateStatus(another, 135) || session.allowsKeys(List.of("A"), 140, 1)
                || session.acceptTouch(true, 140, 140, 1)
                || !session.acceptTouch(false, 145, 145, 1) || !session.cancelLift(145, 145)
                || session.touchRoute() != 1) throw new AssertionError("same-mode VISE handoff");

        CompanionClient.Status directional = new CompanionClient.Status();
        directional.scopedInput = directional.batchInput = directional.menuTouch = directional.touch = true;
        directional.tapSelect = true;
        directional.routeId = 2;
        directional.normalizeControls();
        if (!session.updateStatus(directional, 150) || !directional.directional()
                || session.allowsKeys(List.of("LB"), 155, 2) || session.allowsKeys(List.of("RB"), 155, 2)
                || !session.allowsKeys(List.of("UP"), 155, 2) || !session.allowsKeys(List.of("A"), 155, 2)
                || !session.acceptTouch(true, 155, 155, 2) || !session.acceptTouch(false, 158, 158, 2)
                || session.cancelLift(158, 158) || session.touchRoute() != 2)
            throw new AssertionError("highlight mode lost raw input or advertised tabs");

        for (long invalid : new long[] {-1, 0, 0x1_0000_0000L}) {
            CompanionClient.Status bad = new CompanionClient.Status();
            bad.scopedInput = bad.touch = true;
            bad.routeId = invalid;
            bad.normalizeControls();
            if (!bad.viewOnly || bad.touch || bad.nativeControls())
                throw new AssertionError("accepted malformed scoped route");
        }
        CompanionClient.Status legacy = new CompanionClient.Status();
        legacy.menuTouch = legacy.touch = true;
        legacy.routeId = 17;
        legacy.normalizeControls();
        session.updateStatus(legacy, 160);
        if (legacy.inputRoute() != 0 || !session.acceptTouch(true, 165, 165, 0)
                || !session.acceptTouch(false, 170, 170, 0) || session.touchRoute() != 0)
            throw new AssertionError("legacy VISE unexpectedly scoped");
    }

    private static CompanionClient.Status stamped(long id) {
        CompanionClient.Status s = new CompanionClient.Status();
        s.batchInput = s.frameRoutes = s.scopedInput = s.phoneVisible = s.menuTouch = s.touch = true;
        s.routeId = id;
        s.normalizeControls();
        return s;
    }

    private static void folderToApp() {
        // The folder can release its texture a tick before the app attaches.
        // A transient native status has no corresponding picture on Android.
        PhoneSession s = new PhoneSession("", "", "");
        s.updateStatus(stamped(4), 1);
        if (!s.stageFrame(4, 2)) throw new AssertionError("folder image");
        s.presented(4, 3);
        if (!s.acceptTouch(true, 4, 4, 4)) throw new AssertionError("folder contact");
        CompanionClient.Status leaving = stamped(5);
        leaving.viewOnly = true;
        leaving.normalizeControls();
        s.updateStatus(leaving, 415);
        CompanionClient.Status home = stamped(6);
        home.menuTouch = false;
        s.updateStatus(home, 443);
        if (!s.acceptTouch(false, 444, 444, 4) || !s.cancelLift(444, 444)
                || s.acceptTouch(true, 445, 445, 6) || s.allowsKeys(List.of("B"), 446, 6)
                || s.controlPhase(447) != PhoneSession.ControlPhase.LOADING)
            throw new AssertionError("brief native status exposed the home screen");
        s.updateStatus(stamped(9), 692);
        if (s.stageFrame(6, 693) || !s.stageFrame(9, 747)
                || s.acceptTouch(true, 748, 748, 9))
            throw new AssertionError("undrawn app received input");
        s.presented(9, 749);
        if (s.allowsKeys(List.of("B"), 446, 6) || s.acceptTouch(true, 748, 750, 9)
                || !s.acceptTouch(true, 751, 751, 9) || !s.acceptTouch(false, 752, 752, 9)
                || s.cancelLift(752, 752) || !s.allowsKeys(List.of("B"), 753, 9))
            throw new AssertionError("app must receive only gestures started after its paint");
    }

    private static void unavailableApp() {
        PhoneSession s = new PhoneSession("", "", "");
        CompanionClient.Status app = stamped(5);
        app.gameHooked = app.viewOnly = true;
        app.normalizeControls();
        s.updateStatus(app, 100);
        s.updateStatus(app, 500);
        if (!s.phoneWasOpen() || s.useGamePhone(1899) || !s.useGamePhone(1900)
                || s.useGamePhone(4000) || s.needsWake(app, 1900))
            throw new AssertionError("unreadable app requires fresh status and time for the first paint");
        s.updateStatus(app, 4100);
        if (!s.useGamePhone(4100) || !s.stageFrame(5, 4200) || s.useGamePhone(4201))
            throw new AssertionError("view-only video did not recover");
        s.presented(5, 4202);
        if (s.allowsInput(4203) || !s.useGamePhone(6000))
            throw new AssertionError("view-only app changed controls on stall");
        CompanionClient.Status nativePhone = stamped(6);
        nativePhone.menuTouch = false;
        nativePhone.gameHooked = true;
        s.updateStatus(nativePhone, 6100);
        if (s.useGamePhone(6101) || s.allowsInput(6101) || !s.stageFrame(6, 6102))
            throw new AssertionError("native handoff activated before its image");
        s.presented(6, 6103);
        if (!s.allowsInput(6104)) throw new AssertionError("native control did not resume");
        PhoneSession unseen = new PhoneSession("", "", "");
        unseen.updateStatus(app, 100);
        nativePhone.phoneVisible = false;
        unseen.updateStatus(nativePhone, 2200);
        if (unseen.useGamePhone(2201) || unseen.needsWake(nativePhone, 2201))
            throw new AssertionError("closing an unreadable app woke the phone");
    }

    private static void interruptedHttpTouch() throws Exception {
        // An invalid endpoint deterministically fails both the press and its
        // cancellation before any network access. No later move may retry.
        PhoneSession s = new PhoneSession("", "", "");
        s.updateStatus(stamped(7), 1);
        s.stageFrame(7, 2);
        s.presented(7, 3);
        if (!s.acceptTouch(true, 4, 4, 7)) throw new AssertionError("first press");
        try {
            s.deliverTouch(null, true, .5f, .2f, true, false, 0);
            throw new AssertionError("invalid endpoint accepted a press");
        } catch (java.io.IOException expected) {}
        if (!s.touching() || !s.acceptTouch(true, 5, 5, 7))
            throw new AssertionError("move could become a new press");
        s.deliverTouch(null, false, .5f, .6f, true, false, 0);
        if (!s.acceptTouch(false, 6, 6, 7)) throw new AssertionError("lost local lift");
        s.deliverTouch(null, false, .5f, .6f, false, false, 0);
        // An unresolved cancellation cannot be reinterpreted as a new press.
        if (!s.acceptTouch(true, 7, 7, 7)) throw new AssertionError("next contact");
        s.deliverTouch(null, true, .5f, .5f, true, false, 0);
        if (!s.acceptTouch(false, 8, 8, 7)) throw new AssertionError("lost cleanup lift");
        s.deliverTouch(null, false, .5f, .5f, false, false, 0);
    }

    private static void delayedLifts() {
        PhoneSession s = new PhoneSession("", "", "");
        s.updateStatus(stamped(7), 100);
        if (!s.stageFrame(7, 110)) throw new AssertionError("missing menu image");
        s.presented(7, 120);
        // The HTTP press was delivered immediately, but its response held
        // the command queue. Video and ownership are still current.
        if (!s.acceptTouch(true, 130, 130, 7) || !s.acceptTouch(false, 140, 491, 7)
                || !s.cancelLift(140, 491) || s.touchRoute() != 7 || s.touching()
                || s.acceptTouch(false, 140, 492, 7))
            throw new AssertionError("late tap must send exactly one cancellation");
        if (!s.acceptTouch(true, 500, 500, 7) || !s.acceptTouch(false, 520, 870, 7)
                || s.cancelLift(520, 870))
            throw new AssertionError("fresh lift lost after cancellation");
        if (!s.acceptTouch(true, 900, 900, 7) || !s.acceptTouch(false, 1800, 1801, 7)
                || s.cancelLift(1800, 1801))
            throw new AssertionError("a deliberate hold is not a delayed lift");
        if (!s.acceptTouch(true, 1810, 1810, 7) || !s.acceptTouch(false, 1910, 1910, 7)
                || !s.cancelLift(1910, 1910))
            throw new AssertionError("fresh lift activated a frozen screen");
    }

    private static void displayedRoutes() {
        PhoneSession s = new PhoneSession("", "", "");
        List<String> select = List.of("A");
        s.updateStatus(stamped(0xffff_ffffL), 1);
        if (s.stageFrame(0, 2) || s.stageFrame(0xffff_fffeL, 3)
                || !s.stageFrame(0xffff_ffffL, 4) || s.routePresented()
                || s.acceptTouch(true, 5, 5, 0xffff_ffffL))
            throw new AssertionError("missing, late or undrawn image was interactive");
        s.presented(0xffff_ffffL, 6);
        if (!s.routePresented() || !s.acceptTouch(true, 7, 7, 0xffff_ffffL))
            throw new AssertionError("current paint did not unlock touch");
        s.updateStatus(stamped(1), 8);
        if (s.routePresented() || s.allowsKeys(select, 9, 1)
                || s.stageFrame(0xffff_ffffL, 9)
                || !s.acceptTouch(false, 10, 10, 0xffff_ffffL) || !s.cancelLift(10, 10))
            throw new AssertionError("status first accepted old video or stranded the original press");
        if (!s.stageFrame(1, 11) || s.acceptTouch(true, 12, 12, 1))
            throw new AssertionError("controls activated before draw");
        s.presented(1, 13);
        if (s.allowsKeys(select, 12, 1) || !s.allowsKeys(select, 14, 1))
            throw new AssertionError("delayed key crossed the paint");
        if (!s.stageFrame(2, 15) || s.routePresented() || s.allowsKeys(select, 16, 1))
            throw new AssertionError("video first delivered old controls");
        s.presented(2, 17);
        if (s.routePresented() || s.stageFrame(1, 18)) throw new AssertionError("image rollback");
        s.updateStatus(stamped(2), 19);
        if (!s.allowsKeys(select, 20, 2) || !s.stageFrame(2, 21)
                || !s.allowsKeys(select, 20, 2)) throw new AssertionError("duplicate frame interrupted input");
        s.stageFrame(3, 22);
        s.stageFrame(4, 23);
        s.presented(3, 24);
        s.updateStatus(stamped(3), 25);
        if (s.routePresented() || s.stageFrame(3, 26)) throw new AssertionError("superseded render");
        s.updateStatus(stamped(4), 27);
        s.presented(4, 28);
        if (!s.routePresented() || !s.acceptTouch(true, 29, 29, 4))
            throw new AssertionError("current render");
        s.videoLost(30);
        if (s.routePresented() || !s.acceptTouch(false, 31, 31, 4) || !s.cancelLift(31, 31))
            throw new AssertionError("contact survived loss of video");
        s.presented(4, 32);
        if (s.routePresented() || !s.stageFrame(4, 33)) throw new AssertionError("pre-reconnect draw");
        s.presented(4, 34);
        if (!s.routePresented()) throw new AssertionError("reconnected video");
        CompanionClient.Status legacy = stamped(5);
        legacy.frameRoutes = false;
        s.updateStatus(legacy, 35);
        if (!s.stageFrame(0, 36) || !s.allowsKeys(select, 37, 5)) throw new AssertionError("legacy route");
    }

    private static void controlFeedback() {
        PhoneSession s = new PhoneSession("", "", "");
        CompanionClient.Status home = stamped(58);
        home.menuTouch = false;
        CompanionClient.Status moving = stamped(58);
        moving.menuTouch = moving.touch = false;
        moving.viewOnly = moving.nativeWaiting = true;
        s.updateStatus(moving, 1);
        s.stageFrame(58, 2);
        s.presented(58, 3);
        if (s.feedbackDelay() < PhoneSession.VIEW_ONLY_MS || s.allowsKeys(List.of("B"), 4, 58))
            throw new AssertionError("Back during wake must not reach Pause");
        s.updateStatus(home, 4);
        s.updateStatus(moving, 5);
        if (s.feedbackDelay() < PhoneSession.VIEW_ONLY_MS
                || s.acceptTouch(true, 6, 6, 58) || s.allowsKeys(List.of("B"), 6, 58))
            throw new AssertionError("block input quietly during native stow");
        s.updateStatus(home, 7);
        if (s.feedbackDelay() != 220 || s.acceptTouch(true, 6, 8, 58))
            throw new AssertionError("recovery must discard old touches");
        s.updateStatus(moving, 8);
        s.updateStatus(stamped(59), 9);
        if (s.feedbackDelay() != 220) throw new AssertionError("new menu loading delay");
        s = new PhoneSession("", "", "");
        CompanionClient.Status loading = stamped(60);
        loading.menuTouch = loading.touch = false;
        loading.viewOnly = true;
        s.updateStatus(loading, 1);
        s.stageFrame(60, 2);
        if (s.controlPhase(2000) != PhoneSession.ControlPhase.LOADING)
            throw new AssertionError("not drawn");
        s.presented(60, 3);
        if (s.controlPhase(800) != PhoneSession.ControlPhase.LOADING
                || s.controlPhase(1299) != PhoneSession.ControlPhase.LOADING
                || s.controlPhase(1300) != PhoneSession.ControlPhase.VIEW_ONLY
                || s.allowsKeys(List.of("B"), 4, 60))
            throw new AssertionError("temporary and persistent view only");
        loading.gameControls = true;
        loading.viewer = true;
        loading.normalizeControls();
        if (s.controlPhase(0) != PhoneSession.ControlPhase.GAME_CONTROLS
                || s.controlPhase(2000) != PhoneSession.ControlPhase.GAME_CONTROLS
                || s.allowsKeys(List.of("B"), 4, 60) || s.allowsInput(4))
            throw new AssertionError("a protected screen belongs to the game immediately");
        CompanionClient.Status submenu = stamped(61);
        submenu.backOnly = true;
        s.updateStatus(submenu, 5);
        s.stageFrame(61, 6);
        if (s.controlPhase(900) != PhoneSession.ControlPhase.LOADING)
            throw new AssertionError("Back advertised before matching frame");
        s.presented(61, 7);
        if (s.controlPhase(0) != PhoneSession.ControlPhase.BACK_ONLY
                || s.controlPhase(2000) != PhoneSession.ControlPhase.BACK_ONLY
                || !s.allowsKeys(List.of("B"), 8, 61))
            throw new AssertionError("Back availability");
        CompanionClient.Status capture = stamped(61);
        capture.backOnly = capture.keyCapture = true;
        capture.normalizeControls();
        s.updateStatus(capture, 8);
        if (s.controlPhase(0) != PhoneSession.ControlPhase.KEY_CAPTURE
                || s.allowsKeys(List.of("B"), 8, 61) || !s.allowsKeys(List.of("B"), 9, 61)
                || s.allowsKeys(List.of("A"), 9, 61) || s.acceptTouch(true, 9, 9, 61))
            throw new AssertionError("only a new Back may cancel key capture");
        CompanionClient.Status ordinary = stamped(61);
        ordinary.keyCapture = true;
        ordinary.normalizeControls();
        if (ordinary.keyCapture) throw new AssertionError("non-restricted capture hint");
        s.updateStatus(stamped(61), 9);
        if (s.controlPhase(2000) != PhoneSession.ControlPhase.READY
                || s.allowsKeys(List.of("B"), 8, 61))
            throw new AssertionError("same-route menu ready with no replay");
        loading.frameRoutes = false;
        s.updateStatus(loading, 10);
        if (s.controlPhase(0) != PhoneSession.ControlPhase.VIEW_ONLY)
            throw new AssertionError("legacy read-only page");
    }

    private static void startupControls() {
        PhoneSession s = new PhoneSession("", "", "");
        CompanionClient.Status splash = stamped(50);
        splash.backOnly = true;
        splash.normalizeControls();
        s.updateStatus(splash, 1);
        s.stageFrame(50, 2);
        if (s.allowsKeys(List.of("B"), 3, 50)) throw new AssertionError("unseen splash");
        s.presented(50, 4);
        if (!s.allowsKeys(List.of("B"), 5, 50) || s.allowsKeys(List.of("B", "B"), 5, 50)
                || s.allowsKeys(List.of("B"), 5, 49) || s.acceptTouch(true, 5, 5, 50))
            throw new AssertionError("only scoped Back during startup");
        for (String key : List.of("A", "LB", "RB", "UP", "DOWN", "X", "Y"))
            if (s.allowsKeys(List.of(key), 6, 50)) throw new AssertionError("allowed startup " + key);
        s.updateStatus(stamped(51), 7);
        s.stageFrame(51, 8);
        s.presented(51, 9);
        if (s.allowsKeys(List.of("B"), 6, 50) || !s.allowsKeys(List.of("A"), 10, 51)
                || !s.acceptTouch(true, 10, 10, 51)) throw new AssertionError("startup handoff");
        CompanionClient.Status invalid = stamped(52);
        invalid.menuTouch = false;
        invalid.backOnly = true;
        invalid.normalizeControls();
        if (!invalid.viewOnly || invalid.nativeControls()) throw new AssertionError("unowned startup");
    }

    private static void transitionTiming() {
        PhoneSession s = new PhoneSession("", "", "");
        CompanionClient.Status a = stamped(0xffff_ffffL), b = stamped(1);
        s.updateStatus(a, 5000);
        s.stageFrame(a.routeId, 5010);
        s.presented(a.routeId, 5011);
        // Touch timestamps use uptime. The session clock includes time spent asleep.
        s.controlsChanged(33);
        if (s.acceptsGesture(32) || s.acceptsGesture(33) || !s.acceptsGesture(34)
                || s.requestFramePoll()) throw new AssertionError("first real contact");
        if (!s.stageFrame(1, 5040) || !s.requestFramePoll() || s.requestFramePoll())
            throw new AssertionError("one refresh per new route");
        s.presented(1, 5041);
        if (!s.awaitingStatus() || s.acceptsGesture(65) || !s.stageFrame(1, 5042)
                || s.requestFramePoll()) throw new AssertionError("video ahead");
        if (s.staleStatus(b) || !s.updateStatus(b, 5050) || s.awaitingStatus())
            throw new AssertionError("wrapped route rejected");
        s.controlsChanged(70);
        if (s.acceptsGesture(68) || !s.acceptsGesture(71)
                || !s.acceptTouch(true, 5051, 5051, 1)) throw new AssertionError("delayed DOWN");
        if (!s.staleStatus(a) || s.updateStatus(a, 5053) || s.status != b
                || !s.routePresented() || !s.acceptTouch(false, 5054, 5054, 1)
                || s.cancelLift(5054, 5054)) throw new AssertionError("late push interrupted current tap");
        CompanionClient.Status invalid = stamped(0);
        if (s.staleStatus(invalid) || s.staleStatus(stamped(1))) throw new AssertionError("bad route filter");
        a.stowing = true;
        if (s.staleStatus(a)) throw new AssertionError("ignored stow");
        a.stowing = false;
        a.phoneVisible = false;
        if (s.staleStatus(a)) throw new AssertionError("ignored close");
        s.updateStatus(stamped(2), 5100);
        if (s.awaitingStatus() || s.requestFramePoll() || s.acceptsGesture(90))
            throw new AssertionError("polling for missing video");
        s.stageFrame(3, 5110);
        if (!s.requestFramePoll()) throw new AssertionError("new handoff");
        s.videoLost(5111);
        if (s.awaitingStatus() || s.requestFramePoll()) throw new AssertionError("poll after disconnect");
    }

    private static void transientNotices() {
        CompanionClient.Notice note = CompanionClient.Notice.from(
                17, 4000, "notice", "  Harbor\nClub\u202e", "  🛥 Dock 9  ");
        if (note == null || note.call || note.id != 17 || note.remainingMs != 4000
                || !note.name.equals("Harbor Club") || !note.body.equals("🛥 Dock 9"))
            throw new AssertionError("plain text notification");
        CompanionClient.Notice call = CompanionClient.Notice.from(
                18, 10000, "call", "Marina", "custom action");
        if (call == null || !call.call || !call.body.equals("Incoming call"))
            throw new AssertionError("incoming call label");
        for (Object invalid : new Object[]{0, -1, 1.5, "2", null, 0x1_0000_0001L}) {
            if (CompanionClient.Notice.from(invalid, 1000, "notice", "Hi", "Test") != null
                    || CompanionClient.Notice.from(2, invalid, "call", "Hi", "") != null)
                throw new AssertionError("invalid notice metadata");
        }
        if (CompanionClient.Notice.from(1, 10001, "call", "Hi", "") != null
                || CompanionClient.Notice.from(1, 1000, "dial", "Hi", "Call") != null
                || CompanionClient.Notice.from(1, 1000, "call", "\u200b", "") != null
                || CompanionClient.Notice.from(1, 1000, "notice", "Hi", "a".repeat(513)) != null
                || CompanionClient.Notice.from(1, 1000, "notice", "Hi", 42) != null)
            throw new AssertionError("unsafe or unsupported notice");
    }

    private static void appButtons() {
        for (Object raw : new Object[]{null, "7", 1.0, 1.2, -1, 8, 0x1_0000_0007L, true})
            if (CompanionClient.Status.parseAppControls(raw) != 0)
                throw new AssertionError("invalid capabilities " + raw);
        for (int mask = 0; mask <= 7; mask++) {
            if (CompanionClient.Status.parseAppControls(mask) != mask
                    || CompanionClient.Status.parseAppControls((long) mask) != mask)
                throw new AssertionError("valid capabilities " + mask);
            for (boolean managed : new boolean[]{false, true}) {
                CompanionClient.Status page = stamped(98);
                page.managedApp = managed;
                page.menuTouch = page.touch = !managed;
                page.appControls = mask;
                page.normalizeControls();
                PhoneSession s = new PhoneSession("", "", "");
                s.updateStatus(page, 1);
                s.stageFrame(98, 2);
                if (s.allowsKeys(List.of("APP_FIRST"), 3, 98)) throw new AssertionError("before draw");
                s.presented(98, 4);
                for (String key : List.of("APP_FIRST", "APP_SECOND", "APP_WHEEL_UP", "APP_WHEEL_DOWN",
                        "APP_LANDSCAPE", "APP_PORTRAIT", "APP_UNKNOWN", "X", "Y", "LB", "RB")) {
                    boolean expected;
                    switch (key) {
                        case "APP_FIRST": case "APP_SECOND": expected = (mask & 1) != 0; break;
                        case "APP_WHEEL_UP": case "APP_WHEEL_DOWN": expected = (mask & 2) != 0; break;
                        case "APP_LANDSCAPE": expected = (mask & 4) != 0; break;
                        case "LB": case "RB": expected = mask == 0 && !managed; break;
                        default: expected = false;
                    }
                    if (s.allowsKeys(List.of(key), 5, 98) != expected || s.allowsKeys(List.of(key), 5, 0)
                            || s.allowsKeys(List.of(key), 5, 97) || s.allowsKeys(List.of(key, "A"), 5, 98))
                        throw new AssertionError("app button " + key + " mask " + mask + " managed " + managed);
                }
            }
        }
        for (int i = 0; i < 12; i++) {
            CompanionClient.Status page = stamped(100);
            page.appControls = 7;
            if (i == 0) page.frameRoutes = false;
            if (i == 1) page.scopedInput = false;
            if (i == 2) page.phoneVisible = false;
            if (i == 3) page.menuTouch = false;
            if (i == 4) page.routeId = 0;
            if (i == 5) page.camera = true;
            if (i == 6) page.backOnly = true;
            if (i == 7) page.viewOnly = true;
            if (i == 8) page.stowing = true;
            if (i == 9) page.tapSelect = true;
            if (i == 10) page.viewer = false;
            if (i == 11) page.touch = false;
            page.normalizeControls();
            if (page.appControls != 0) throw new AssertionError("unsafe buttons " + i);
        }
        PhoneSession s = new PhoneSession("", "", "");
        CompanionClient.Status app = stamped(81);
        app.appControls = 7;
        app.landscape = true;
        s.updateStatus(app, 1);
        s.stageFrame(81, 2);
        s.presented(81, 3);
        if (!s.allowsKeys(List.of("APP_PORTRAIT"), 4, 81)
                || s.allowsKeys(List.of("APP_LANDSCAPE"), 4, 81))
            throw new AssertionError("absolute rotate");
        if (!s.updateStatus(stamped(81), 5) || !s.updateStatus(app, 6)
                || s.allowsKeys(List.of("APP_FIRST"), 4, 81))
            throw new AssertionError("button replay after mask change");
        s.stageFrame(81, 5000);
        if (s.allowsKeys(List.of("APP_FIRST"), 5001, 81)) throw new AssertionError("stale status");
        s.updateStatus(app, 5002);
        if (s.allowsKeys(List.of("APP_FIRST"), 7000, 81)) throw new AssertionError("stale video");
        CompanionClient.Status home = stamped(82);
        home.menuTouch = false;
        s.updateStatus(home, 7010);
        s.stageFrame(82, 7011);
        s.presented(82, 7012);
        if (s.allowsKeys(List.of("APP_FIRST"), 7013, 82)
                || s.allowsKeys(List.of("A", "APP_SECOND"), 7013, 82))
            throw new AssertionError("app button leaked into native controls");
    }

    private static void swipePages() {
        if (stamped(3).swipePages) throw new AssertionError("older host advertised paging");
        for (int i = 0; i < 15; i++) {
            CompanionClient.Status page = stamped(3);
            page.swipePages = true;
            if (i == 0) page.frameRoutes = false;
            if (i == 1) page.scopedInput = false;
            if (i == 2) page.phoneVisible = false;
            if (i == 3) page.viewer = false;
            if (i == 4) page.stowing = true;
            if (i == 5) page.camera = true;
            if (i == 6) page.viewOnly = true;
            if (i == 7) page.backOnly = true;
            if (i == 8) page.menuTouch = false;
            if (i == 9) page.touch = false;
            if (i == 10) page.managedApp = true;
            if (i == 11) page.routeId = 0;
            if (i == 12) page.routeId = 0x1_0000_0000L;
            if (i == 13) page.appControls = 1;
            if (i == 14) {
                page.tapSelect = true;
                page.appControls = 4;
            }
            page.normalizeControls();
            if (page.swipePages) throw new AssertionError("paging on incompatible page " + i);
        }
        for (boolean highlighted : new boolean[]{false, true}) {
            CompanionClient.Status base = stamped(3), paged = stamped(3);
            base.tapSelect = paged.tapSelect = highlighted;
            paged.swipePages = true;
            paged.normalizeControls();
            if (!paged.swipePages || paged.directional() != highlighted)
                throw new AssertionError("paging changed tap semantics");
            PhoneSession s = new PhoneSession("", "", "");
            s.updateStatus(base, 1);
            s.stageFrame(3, 2);
            s.presented(3, 3);
            if (!s.acceptTouch(true, 4, 4, 3) || !s.updateStatus(paged, 5))
                throw new AssertionError("missed paging change on a held menu");
            s.controlsChanged(5);
            if (s.acceptsGesture(4) || s.allowsInput(4) || s.acceptTouch(true, 6, 6, 3)
                    || !s.acceptTouch(false, 7, 7, 3) || !s.cancelLift(7, 7))
                throw new AssertionError("gesture crossed paging change");
            if (s.updateStatus(paged, 8) || s.updateStatus(stamped(2), 9)
                    || s.status != paged || !s.acceptsGesture(10) || !s.acceptTouch(true, 10, 10, 3))
                throw new AssertionError("duplicate or stale status disabled paging");
            if (s.allowsKeys(List.of("LB"), 11, 3) == highlighted
                    || s.allowsKeys(List.of("LEFT"), 11, 3) != highlighted
                    || s.allowsKeys(List.of("APP_FIRST"), 11, 3))
                throw new AssertionError("paging changed input authority");
            if (!s.updateStatus(base, 12) || !s.acceptTouch(false, 13, 13, 3) || !s.cancelLift(13, 13))
                throw new AssertionError("live swipe survived paging withdrawal");
        }
    }

    private static void landscapeStatus() {
        CompanionClient.Status wide = stamped(78);
        wide.landscape = true;
        wide.normalizeControls();
        if (!wide.landscape) throw new AssertionError("landscape menu");
        PhoneSession s = new PhoneSession("", "", "");
        s.updateStatus(wide, 1);
        s.stageFrame(78, 2);
        s.presented(78, 3);
        if (!s.routePresented() || !s.updateStatus(stamped(79), 4) || s.routePresented()
                || s.allowsInput(5)) throw new AssertionError("landscape handoff");
        for (int i = 0; i < 5; i++) {
            CompanionClient.Status invalid = stamped(90);
            invalid.landscape = true;
            if (i == 0) invalid.frameRoutes = false;
            if (i == 1) invalid.scopedInput = false;
            if (i == 2) invalid.phoneVisible = false;
            if (i == 3) invalid.menuTouch = false;
            if (i == 4) invalid.routeId = 0;
            invalid.normalizeControls();
            if (invalid.landscape) throw new AssertionError("invalid orientation " + i);
        }
    }

    private static void previewRequiresNativePicture() {
        PhoneSession s = new PhoneSession("", "", "");
        CompanionClient.Status page = stamped(0xffff_ffffL);
        page.menuTouch = false;
        page.gameHooked = page.ws = true;
        s.updateStatus(page, 1);
        s.stageFrame(page.routeId, 2);
        if (s.showsPreview(page.routeId, 3)) throw new AssertionError("undrawn preview");
        s.presented(page.routeId, 4);
        if (!s.showsPreview(page.routeId, 5) || s.showsPreview(1, 5))
            throw new AssertionError("preview on wrong route");
        page.menuTouch = true;
        if (s.showsPreview(page.routeId, 5)) throw new AssertionError("preview over menu");
        page.menuTouch = false;
        page.camera = true;
        if (s.showsPreview(page.routeId, 5)) throw new AssertionError("preview over camera");
        page.camera = false;
        page.gallery = true;
        if (s.showsPreview(page.routeId, 5)) throw new AssertionError("preview over gallery");
        page.gallery = false;
        s.videoLost(6);
        if (s.showsPreview(page.routeId, 7)) throw new AssertionError("preview after video loss");
    }

    private static void dashboardExpiry() {
        CompanionClient.Status status = new CompanionClient.Status();
        status.receivedAt = 12000;
        if (status.driveDeadline() != 0) throw new AssertionError("no vehicle");
        status.deliveryDelay = 350;
        status.drive = new Handset.Drive(90, -45, 12, 3000);
        if (status.driveDeadline() != 14650) throw new AssertionError("wire time counted twice");
        status.drive = new Handset.Drive(90, -45, 12, 240);
        if (status.driveDeadline() >= status.receivedAt) throw new AssertionError("expired in transit");
    }

    private static CompanionClient.Status driving(long at) {
        CompanionClient.Status s = new CompanionClient.Status();
        s.driveCapable = s.followCapable = s.batchInput = s.gameHooked = true;
        s.viewer = s.phoneVisible = false;
        s.ws = s.headerAuth = true;
        s.receivedAt = at;
        s.drive = new Handset.Drive(300, 30, 15, 3000);
        return s;
    }

    private static void missingViewer() {
        PhoneSession paused = new PhoneSession("", "", "");
        CompanionClient.Status map = driving(10);
        map.gameHooked = false;
        map.viewer = true;
        if (paused.needsWake(map, 10)) throw new AssertionError("wake while paused");
        CompanionClient.Status ready = driving(400);
        ready.viewer = true;
        if (paused.needsWake(ready, 400) || paused.needsWake(ready, 850))
            throw new AssertionError("first ready snapshot or repeated stale status spent wake");
        map = driving(900);
        map.gameHooked = false;
        if (paused.needsWake(map, 900)) throw new AssertionError("map transition");
        ready.receivedAt = 1600;
        if (paused.needsWake(ready, 1600)) throw new AssertionError("readiness did not reset");
        ready.receivedAt = 1950;
        if (!paused.needsWake(ready, 1950)) throw new AssertionError("controls did not recover");
        paused.wakeSent = true;
        ready.receivedAt = 2450;
        if (paused.needsWake(ready, 2450)) throw new AssertionError("duplicate wake after map");

        // Case 15 uses a legacy client against a host that also supports headers.
        for (int i = 0; i < 16; i++) {
            PhoneSession session = new PhoneSession(new CompanionClient("", "", "", i == 15),
                    i == 1 ? PhoneSession.Origin.GAME : PhoneSession.Origin.HANDSET);
            if (session.returnToDashboard(driving(10), 10)
                    || session.returnToDashboard(driving(2010), 2010)
                    || session.returnToDashboard(driving(3509), 3509))
                throw new AssertionError("initial video wait was cut short");
            CompanionClient.Status s = driving(3510);
            switch (i) {
                case 2: session.wakeSent = true; break;
                case 3: s.viewer = true; break;
                case 4: s.phoneVisible = true; break;
                case 5: s.drive = null; break;
                case 6: s.driveCapable = false; break;
                case 7: s.followCapable = false; break;
                case 8: s.stowing = true; break;
                case 9: s.gameHooked = false; break;
                case 10: s.deliveryDelay = 3000; break;
                case 11: s.viewOnly = true; break;
                case 12: session.lastFrame = 1; break;
                case 13: session.active = false; break;
                case 14: s.promptPresent = true; break;
            }
            if (session.returnToDashboard(s, 3510) != (i == 0))
                throw new AssertionError("incorrect return to dashboard " + i);
            if (session.returnToDashboard(driving(7511), 7511))
                throw new AssertionError("silence counted as time with a missing viewer");
        }
    }

    public static void main(String[] args) throws Exception {
        dashboardExpiry();
        missingViewer();
        previewRequiresNativePicture();
        callHandoff();
        folderToApp();
        appButtons();
        swipePages();
        CompanionClient.CatalogBox box = CompanionClient.CatalogBox.parse(45, 145, 955, 220);
        if (!box.contains(.045f, .145f) || box.contains(.955f, .16f) || box.contains(.5f, .22f)
                || box.contains(Float.NaN, .18f) || CompanionClient.CatalogBox.parse(1, 1, 1, 1) != null
                || CompanionClient.CatalogBox.parse(0, 10, 1001, 999) != null
                || CompanionClient.CatalogBox.parse("1", 10, 20, 30) != null)
            throw new AssertionError("catalog search bounds");
        for (int i = 0; i < 7; i++) {
            CompanionClient.Status search = stamped(3);
            search.catalogSearch = box;
            search.gameHooked = search.ws = search.confirmTouch = true;
            if (i == 1) search.landscape = true;
            if (i == 2) search.confirmTouch = false;
            if (i == 3) search.swipePages = true;
            if (i == 4) search.gameHooked = false;
            if (i == 5) search.tapSelect = true;
            if (i == 6) search.viewOnly = true;
            search.normalizeControls();
            PhoneSession catalog = new PhoneSession("", "", "");
            catalog.updateStatus(search, 1);
            catalog.stageFrame(3, 2);
            if (catalog.canSearch(3, 3)) throw new AssertionError("search on hidden page");
            catalog.presented(3, 4);
            if (catalog.canSearch(3, 5) != (i == 0) || catalog.canSearch(4, 5) || catalog.canSearch(3, 8000))
                throw new AssertionError("search route " + i);
            catalog.updateStatus(stamped(4), 6);
            if (catalog.canSearch(3, 7)) throw new AssertionError("old search");
        }
        if (stamped(3).confirmTouch) throw new AssertionError("legacy host");
        for (int i = 0; i < 7; i++) {
            CompanionClient.Status page = stamped(3);
            page.ws = page.confirmTouch = true;
            if (i == 1) page.batchInput = false;
            if (i == 2) page.ws = false;
            if (i == 3) page.backOnly = true;
            if (i == 4) page.menuTouch = false;
            if (i == 5) page.frameRoutes = false;
            if (i == 6) page.viewer = false;
            page.normalizeControls();
            if (page.confirmTouch != (i == 0)) throw new AssertionError("touch receipts " + i);
        }
        for (int i = 0; i < 9; i++) {
            CompanionClient.Status photo = stamped(9);
            photo.menuTouch = false;
            photo.gallery = photo.ws = photo.confirmTouch = true;
            if (i == 1) photo.camera = true;
            if (i == 2) photo.viewOnly = true;
            if (i == 3) photo.stowing = true;
            if (i == 4) photo.viewer = false;
            if (i == 5) photo.touch = false;
            if (i == 6) photo.managedApp = true;
            if (i == 7) photo.frameRoutes = false;
            if (i == 8) photo.scopedInput = false;
            photo.normalizeControls();
            if (photo.confirmTouch != (i == 0) || photo.gallery != (i == 0))
                throw new AssertionError("gallery receipts " + i);
        }
        landscapeStatus();
        transientNotices();
        unavailableApp();
        interruptedHttpTouch();
        delayedLifts();
        displayedRoutes();
        transitionTiming();
        controlFeedback();
        startupControls();
        scopedRoutes();
        managedInput();
        cameraRoutes();
        managedHandoff();
        menuInput();
        CompanionClient.Status game = new CompanionClient.Status();
        game.batchInput = true;
        // The first MJPEG part and the initial WebSocket snapshot race on
        // different sockets. A hidden snapshot must not become a live session.
        PhoneSession paired = new PhoneSession("", "", "");
        paired.status = game;
        if (paired.acceptsFrame()) throw new AssertionError("frame before visible status");
        game.phoneVisible = true;
        game.stowing = true;
        if (paired.acceptsFrame()) throw new AssertionError("frame from previous stow");
        game.stowing = false;
        if (!paired.acceptsFrame()) throw new AssertionError("confirmed native frame");
        // A passive app may open mid-gesture. Its video stays live while input,
        // including commands queued just before the transition, stays blocked.
        paired.lastFrame = 100;
        if (!paired.acceptTouch(true, 101, 102, 0)) throw new AssertionError("initial press");
        CompanionClient.Status mirror = new CompanionClient.Status();
        mirror.batchInput = mirror.phoneVisible = mirror.viewOnly = true;
        paired.updateStatus(mirror, 105);
        if (!paired.acceptsFrame() || !paired.live(110)) throw new AssertionError("passive frame");
        if (paired.allowsInput(104) || paired.allowsInput(108)) throw new AssertionError("passive keys");
        if (paired.acceptTouch(true, 105, 110, 0)) throw new AssertionError("passive drag");
        if (!paired.acceptTouch(false, 105, 110, 0)) throw new AssertionError("previous press cleanup");
        if (paired.acceptTouch(true, 120, 120, 0)) throw new AssertionError("passive tap");
        paired.stow(); // no network contact, even if the activity is paused
        paired.updateStatus(game, 125);
        if (paired.allowsInput(104) || paired.allowsInput(120)) throw new AssertionError("stale key");
        if (!paired.acceptTouch(true, 130, 130, 0)) throw new AssertionError("native input restored");
        game.phoneVisible = false;
        PhoneSession session = new PhoneSession("", "", "");
        if (session.needsWake(game, 500)) throw new AssertionError("wake during loading");
        game.gameHooked = true;
        game.viewer = false;
        if (session.needsWake(game, 900)) throw new AssertionError("wake while stream reconnecting");
        game.viewer = true;
        if (!session.needsWake(game,1000)) throw new AssertionError("hidden native phone");
        session.wakeSent = true;
        game.gameHooked = false;
        if (session.needsWake(game, 3000)) throw new AssertionError("wake during transition");
        game.gameHooked = true;
        if (session.needsWake(game,6000)) throw new AssertionError("duplicate wake");
        session = new PhoneSession("", "", "");
        game.phoneVisible = true;
        if (session.needsWake(game,1000)) throw new AssertionError("already visible");
        game.batchInput = false;
        game.unlocked = true;
        game.frames = 10;
        session.status = game;
        if (session.needsWake(game,1200)) throw new AssertionError("immediate toggle");
        if (session.acceptsFrame()) throw new AssertionError("cached FruitBowl frame");
        game.frames = 11;
        if (session.needsWake(game,2700)) throw new AssertionError("slow stream, game producing frames");
        if (!session.acceptsFrame()) throw new AssertionError("new FruitBowl frame");
        if (!session.needsWake(game,4600)) throw new AssertionError("stale Vodka visible flag");
        session.lastFrame = 4601;
        if (session.needsWake(game,12000)) throw new AssertionError("never toggle to recover video");
        if (session.live(12000)) throw new AssertionError("no input on frozen screen");
        if (!session.live(4700)) throw new AssertionError("fresh input");
        if (session.acceptTouch(true, 4000, 4700, 0)) throw new AssertionError("late movement");
        if (session.acceptTouch(false, 4000, 4700, 0)) throw new AssertionError("orphan lift");
        if (!session.acceptTouch(true, 4700, 4700, 0)) throw new AssertionError("fresh press");
        if (session.acceptTouch(true, 7000, 7000, 0)) throw new AssertionError("stale video move");
        if (!session.acceptTouch(false, 4700, 7000, 0)) throw new AssertionError("lost stall cleanup");
        if (session.acceptTouch(false, 4700, 7001, 0)) throw new AssertionError("duplicate lift");
        session.lastFrame = 7050;
        if (!session.acceptTouch(true, 7050, 7050, 0)) throw new AssertionError("press after resume");
        if (!session.acceptTouch(false, 7050, 7700, 0)) throw new AssertionError("lost finger lift");
        if (!session.acceptTouch(true, 7700, 7700, 0)) throw new AssertionError("press before teardown");
        session.active = false;
        if (session.acceptTouch(false, 4700, 4701, 0)) throw new AssertionError("old session lift");
        if (session.live(4701)) throw new AssertionError("discard old session");
        session = new PhoneSession("", "", "");
        session.wakeSent = true;
        game.phoneVisible = false;
        game.unlocked = false;
        if (session.needsWake(game, 3100)) throw new AssertionError("ambiguous unlock must not retry");
        session.fruitBowlUnlockAcknowledged(1000);
        if (session.needsWake(game, 3400)) throw new AssertionError("unlock retry too early");
        game.unlocked = true;
        if (session.needsWake(game, 3500)) throw new AssertionError("unlock still pending");
        game.unlocked = false;
        if (!session.needsWake(game, 3600)) throw new AssertionError("FruitBowl is locked again");
        if (session.needsWake(game, 3700)) throw new AssertionError("duplicate retry in flight");
        System.out.println("Session tests passed");
    }
}
