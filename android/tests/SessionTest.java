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
        if (session.needsWake(game,1200)) throw new AssertionError("immediate toggle");
        game.frames = 11;
        if (session.needsWake(game,2700)) throw new AssertionError("slow stream, game producing frames");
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
        System.out.println("Session tests passed");
    }
}
