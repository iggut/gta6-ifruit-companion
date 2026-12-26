package com.gta6.ifruit;

public final class PhoneSoundTest {
    private static void require(boolean ok, String description) {
        if (!ok) throw new AssertionError(description);
    }

    private static PhoneSound event(Object id, Object cue) {
        return PhoneSound.from(id, cue, 0);
    }

    private static void overlappingAlerts() {
        Object owner = new Object();
        PhoneSound.Gate gate = new PhoneSound.Gate();
        int id = 30;
        for (boolean standby : new boolean[] {false, true}) {
            gate.listen(owner, standby);
            PhoneSound ring = event(id++, "ring");
            PhoneSound text = event(id++, "message");
            PhoneSound end = event(id++, "end");
            require(gate.accept(owner, ring, 1, true), "incoming ring");
            require(gate.accept(owner, text, 15, true), "text during ring");
            require(gate.accept(owner, end, 29, true), "end during text");
            require(ring.channel == end.channel, "ending the call must stop its ring");
            require(text.channel != ring.channel, "call transitions must leave texts playing");
            require(text.channel != event(1, "move").channel
                    && text.channel != event(2, "pickup").channel, "independent message stream");
            require(!gate.accept(owner, text, 32, true), "no replay after call");
        }
    }

    private static void stopRinging() {
        Object socket = new Object(), stale = new Object();
        PhoneSound.Gate gate = new PhoneSound.Gate();
        gate.listen(socket, false);
        require(PhoneSound.stopRing(0, 0) == null && PhoneSound.stopRing("2", 0) == null,
                "only valid sound IDs");
        require(gate.accept(socket, event(1, "ring"), 10, true), "first ring");
        require(gate.accept(socket, event(2, "message"), 18, true), "overlapping text");
        gate.listen(socket, true);
        PhoneSound stop = PhoneSound.stopRing(1, 30);
        require(!gate.accept(stale, stop, 40, true), "wrong socket");
        require(!gate.accept(socket, PhoneSound.stopRing(2, 30), 40, true), "wrong id");
        require(gate.accept(socket, stop, 40, true), "same socket handoff");
        require(!gate.accept(socket, stop, 41, true), "repeat stop");
        require(!gate.accept(socket, event(1, "ring"), 42, true), "no ring replay");
        require(gate.accept(socket, event(3, "ring"), 50, true), "later ring");
        require(gate.accept(socket, event(4, "ring"), 60, true), "next ring");
        require(!gate.accept(socket, PhoneSound.stopRing(3, 61), 62, true), "replaced ring");
        require(gate.accept(socket, event(5, "end"), 70, true), "call ended");
        require(!gate.accept(socket, PhoneSound.stopRing(4, 71), 72, true), "preserve end");
        require(gate.accept(socket, event(6, "ring"), 81, true), "last ring");
        gate.listen(stale, true);
        require(!gate.accept(stale, PhoneSound.stopRing(6, 82), 83, true), "new connection");
    }

    private static void outgoingCalls() {
        Object socket = new Object(), old = new Object();
        PhoneSound.Gate gate = new PhoneSound.Gate();
        gate.listen(old, false);
        gate.listen(socket, false);
        require(!gate.stop(old) && !gate.stop(null), "stale close must not silence new playback");
        int id = 100;
        for (String cue : new String[] {"ringback", "pickup", "hangup"}) {
            PhoneSound call = event(id++, cue);
            require(call != null && cue.equals(call.cue) && call.channel == PhoneSound.Channel.OUTGOING, cue);
            require(call.channel != event(1, "back").channel && call.channel != event(2, "select").channel
                    && call.channel != event(3, "end").channel, "independent call playback " + cue);
            require(!gate.accept(old, call, 1, true), "old socket " + cue);
            require(gate.accept(socket, call, 2, true), "live " + cue);
            require(!gate.accept(socket, call, 3, true), "duplicate " + cue);
            PhoneSound muted = event(id++, cue);
            require(!gate.accept(socket, muted, 1, false), "muted " + cue);
            require(!gate.accept(socket, muted, 2, true), "unmute replay " + cue);
            require(!gate.accept(socket, event(id++, cue), 251, true), "stalled " + cue);
            gate.listen(socket, true);
            PhoneSound sleeping = event(id++, cue);
            require(!gate.accept(socket, sleeping, 1, true), "standby " + cue);
            gate.listen(socket, false);
            require(!gate.accept(socket, sleeping, 2, true), "wake replay " + cue);
        }
        require(gate.stop(socket), "current socket close stops all playback");
        require(!gate.accept(socket, event(id, "pickup"), 0, true), "disconnected pickup");
    }

    public static void main(String[] args) {
        overlappingAlerts();
        stopRinging();
        outgoingCalls();
        for (String cue : new String[] {"move", "select", "back", "message", "ring", "end"}) {
            PhoneSound event = event(Integer.MAX_VALUE, cue);
            require(event != null && event.id == Integer.MAX_VALUE && cue.equals(event.cue), cue);
        }
        for (Object id : new Object[] {0, -1, "1", true, 1.0, 2147483648L, null})
            require(event(id, "move") == null, "bad ID");
        for (Object cue : new Object[] {"", "RING", "move ", "play", "file:///sound", 1, null})
            require(event(1, cue) == null, "bad cue");

        Object live = new Object(), standby = new Object(), next = new Object();
        PhoneSound.Gate gate = new PhoneSound.Gate();
        PhoneSound sms = event(1, "message");
        require(!gate.accept(live, sms, 0, true), "before first socket");
        gate.listen(live, false);
        require(gate.accept(live, sms, 4, true), "live message");
        require(!gate.accept(live, sms, 6, true), "duplicate");
        require(gate.accept(live, event(2, "move"), 4, true), "live move");
        require(!gate.accept(live, sms, 10, true), "out-of-order duplicate");
        gate.listen(standby, true);
        require(!gate.accept(standby, sms, 20, true), "stow replay");
        require(!gate.accept(live, event(3, "message"), 0, true), "old socket");
        gate.stop(live);
        require(gate.accept(standby, event(3, "ring"), 16, true), "standby call");
        require(!gate.accept(standby, event(4, "select"), 2, true), "select on standby");
        require(!gate.accept(standby, event(5, "move"), 2, true), "move on standby");
        require(!gate.accept(standby, event(6, "back"), 2, true), "back on standby");
        require(gate.accept(standby, event(7, "end"), 1, true), "call end");
        require(gate.accept(standby, event(8, "message"), 1, true), "standby message");
        gate.stop(standby);
        require(!gate.accept(standby, event(9, "message"), 1, true), "paused activity");
        gate.listen(next, false);
        require(!gate.accept(next, event(8, "message"), 1, true), "wake replay");
        require(!gate.accept(next, event(9, "message"), 1, false), "muted");
        require(!gate.accept(next, event(9, "message"), 1, true), "unmute replay");
        require(!gate.accept(next, event(10, "move"), 650, true), "late main thread");
        require(!gate.accept(next, event(11, "back"), -1, true), "invalid time");
        require(gate.accept(next, event(12, "select"), 1, true), "resumed select");
        PhoneSound stalled = PhoneSound.from(14, "ring", 1000);
        require(!gate.accept(next, stalled, 2000, true), "stalled frame on an idle UI thread");
        require(!gate.accept(next, PhoneSound.from(14, "ring", 2000), 2001, true), "late replay");
        require(gate.accept(next, PhoneSound.from(15, "message", 2001), 2251, true), "fresh after stall");
        require(!gate.accept(next, PhoneSound.from(16, "end", 2252), 2503, true), "combined read and UI delay");
        gate.listen(new Object(), false);
        require(!gate.accept(next, event(13, "end"), 1, true), "old after reconnect");

        gate = new PhoneSound.Gate();
        gate.listen(live, false);
        require(gate.accept(live, event(Integer.MAX_VALUE, "back"), 0, true), "max");
        require(gate.accept(live, sms, 0, true), "wrap");
        System.out.println("Phone sounds, standby, silence and stale event checks passed");
    }
}
