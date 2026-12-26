package com.gta6.ifruit;

public final class PhoneSoundTest {
    private static void require(boolean ok, String description) {
        if (!ok) throw new AssertionError(description);
    }

    public static void main(String[] args) {
        for (String cue : new String[] {"move", "select", "back", "message", "ring", "end"}) {
            PhoneSound event = PhoneSound.from(Integer.MAX_VALUE, cue);
            require(event != null && event.id == Integer.MAX_VALUE && cue.equals(event.cue), cue);
        }
        for (Object id : new Object[] {0, -1, "1", true, 1.0, 2147483648L, null})
            require(PhoneSound.from(id, "move") == null, "bad ID");
        for (Object cue : new Object[] {"", "RING", "move ", "play", "file:///sound", 1, null})
            require(PhoneSound.from(1, cue) == null, "bad cue");

        Object live = new Object(), standby = new Object(), next = new Object();
        PhoneSound.Gate gate = new PhoneSound.Gate();
        PhoneSound sms = PhoneSound.from(1, "message");
        require(!gate.accept(live, sms, 0, true), "before first socket");
        gate.listen(live, false);
        require(gate.accept(live, sms, 4, true), "live message");
        require(!gate.accept(live, sms, 6, true), "duplicate");
        require(gate.accept(live, PhoneSound.from(2, "move"), 4, true), "live move");
        require(!gate.accept(live, sms, 10, true), "out-of-order duplicate");
        gate.listen(standby, true);
        require(!gate.accept(standby, sms, 20, true), "stow replay");
        require(!gate.accept(live, PhoneSound.from(3, "message"), 0, true), "old socket");
        gate.stop(live);
        require(gate.accept(standby, PhoneSound.from(3, "ring"), 16, true), "standby call");
        require(!gate.accept(standby, PhoneSound.from(4, "select"), 2, true), "select on standby");
        require(!gate.accept(standby, PhoneSound.from(5, "move"), 2, true), "move on standby");
        require(!gate.accept(standby, PhoneSound.from(6, "back"), 2, true), "back on standby");
        require(gate.accept(standby, PhoneSound.from(7, "end"), 1, true), "call end");
        require(gate.accept(standby, PhoneSound.from(8, "message"), 1, true), "standby message");
        gate.stop(standby);
        require(!gate.accept(standby, PhoneSound.from(9, "message"), 1, true), "paused activity");
        gate.listen(next, false);
        require(!gate.accept(next, PhoneSound.from(8, "message"), 1, true), "wake replay");
        require(!gate.accept(next, PhoneSound.from(9, "message"), 1, false), "muted");
        require(!gate.accept(next, PhoneSound.from(9, "message"), 1, true), "unmute replay");
        require(!gate.accept(next, PhoneSound.from(10, "move"), 650, true), "late main thread");
        require(!gate.accept(next, PhoneSound.from(11, "back"), -1, true), "invalid time");
        require(gate.accept(next, PhoneSound.from(12, "select"), 1, true), "resumed select");
        gate.listen(new Object(), false);
        require(!gate.accept(next, PhoneSound.from(13, "end"), 1, true), "old after reconnect");

        gate = new PhoneSound.Gate();
        gate.listen(live, false);
        require(gate.accept(live, PhoneSound.from(Integer.MAX_VALUE, "back"), 0, true), "max");
        require(gate.accept(live, sms, 0, true), "wrap");
        System.out.println("Phone sounds, standby, silence and stale event checks passed");
    }
}
