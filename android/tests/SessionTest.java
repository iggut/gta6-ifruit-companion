package com.gta6.ifruit;

public class SessionTest {
    public static void main(String[] args) {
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
