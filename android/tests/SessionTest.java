package com.gta6.ifruit;

public class SessionTest {
    public static void main(String[] args) {
        CompanionClient.Status game = new CompanionClient.Status();
        game.batchInput = true;
        game.gameHooked = true;
        PhoneSession session = new PhoneSession("", "", "");
        if (!session.needsWake(game,1000)) throw new AssertionError("hidden native phone");
        session.wakeSent = true;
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
        if (!session.acceptTouch(false, 4000, 4700)) throw new AssertionError("lost finger lift");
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
