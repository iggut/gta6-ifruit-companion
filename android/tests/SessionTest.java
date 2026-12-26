package com.gta6.ifruit;

import java.util.List;

public class SessionTest {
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
        if (session.acceptTouch(true, 146, 147)) throw new AssertionError("managed app received raw touch");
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
        long expected = first.managedRoute();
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
        if (home.managedRoute() != 0) throw new AssertionError("native controls got managed route");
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
        if (!session.acceptTouch(true, 130, 130)) throw new AssertionError("home contact");
        menu.phoneVisible = true;
        session.updateStatus(menu, 140);
        if (!session.acceptsFrame()) throw new AssertionError("missing menu video");
        if (session.acceptTouch(true, 139, 145) || session.allowsKeys(List.of("A"), 140, 0))
            throw new AssertionError("home input crossed into menu");
        if (!session.acceptTouch(false, 145, 145) || !session.cancelLift(145))
            throw new AssertionError("home release selected menu item");
        for (String key : List.of("A", "B", "LB", "RB")) {
            if (!session.allowsKeys(List.of(key), 150, 0)) throw new AssertionError("blocked menu key " + key);
        }
        if (session.allowsKeys(List.of("X"), 150, 0) || session.allowsKeys(List.of("Y"), 150, 0)
                || session.allowsKeys(List.of("LEFT", "A"), 150, 0)) throw new AssertionError("unsupported keys");
        if (!session.acceptTouch(true, 160, 160)) throw new AssertionError("menu tap");
        session.updateStatus(menu, 165);
        if (!session.acceptTouch(false, 170, 170) || session.cancelLift(170))
            throw new AssertionError("same-menu refresh interrupted tap");
        session.stow(); // no lock request on pause
        if (!session.acceptTouch(true, 180, 180)) throw new AssertionError("menu drag");
        session.updateStatus(home, 190);
        if (session.allowsKeys(List.of("B"), 185, 0) || session.acceptTouch(true, 185, 195)
                || !session.acceptTouch(false, 188, 195) || !session.cancelLift(188))
            throw new AssertionError("menu input crossed into home");
        if (!home.nativeControls() || !session.allowsKeys(List.of("X"), 200, 0)
                || !session.acceptTouch(true, 200, 200) || !session.acceptTouch(false, 205, 205)
                || session.cancelLift(205)) throw new AssertionError("native controls not restored");
    }

    public static void main(String[] args) throws Exception {
        managedInput();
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
        if (!paired.acceptTouch(true, 101, 102)) throw new AssertionError("initial press");
        CompanionClient.Status mirror = new CompanionClient.Status();
        mirror.batchInput = mirror.phoneVisible = mirror.viewOnly = true;
        paired.updateStatus(mirror, 105);
        if (!paired.acceptsFrame() || !paired.live(110)) throw new AssertionError("passive frame");
        if (paired.allowsInput(104) || paired.allowsInput(108)) throw new AssertionError("passive keys");
        if (paired.acceptTouch(true, 105, 110)) throw new AssertionError("passive drag");
        if (!paired.acceptTouch(false, 105, 110)) throw new AssertionError("previous press cleanup");
        if (paired.acceptTouch(true, 120, 120)) throw new AssertionError("passive tap");
        paired.stow(); // no network contact, even if the activity is paused
        paired.updateStatus(game, 125);
        if (paired.allowsInput(104) || paired.allowsInput(120)) throw new AssertionError("stale key");
        if (!paired.acceptTouch(true, 130, 130)) throw new AssertionError("native input restored");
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
        if (session.acceptTouch(true, 4000, 4700)) throw new AssertionError("late movement");
        if (session.acceptTouch(false, 4000, 4700)) throw new AssertionError("orphan lift");
        if (!session.acceptTouch(true, 4700, 4700)) throw new AssertionError("fresh press");
        if (session.acceptTouch(true, 7000, 7000)) throw new AssertionError("stale video move");
        if (!session.acceptTouch(false, 4700, 7000)) throw new AssertionError("lost stall cleanup");
        if (session.acceptTouch(false, 4700, 7001)) throw new AssertionError("duplicate lift");
        session.lastFrame = 7050;
        if (!session.acceptTouch(true, 7050, 7050)) throw new AssertionError("press after resume");
        if (!session.acceptTouch(false, 7050, 7700)) throw new AssertionError("lost finger lift");
        if (!session.acceptTouch(true, 7700, 7700)) throw new AssertionError("press before teardown");
        session.active = false;
        if (session.acceptTouch(false, 4700, 4701)) throw new AssertionError("old session lift");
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
