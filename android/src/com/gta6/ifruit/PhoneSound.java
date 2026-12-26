package com.gta6.ifruit;

/** A transient phone event. The server can only select a built-in effect. */
final class PhoneSound {
    // A new clip replaces only the last sound on its own channel. A call
    // ending should interrupt its ring even when a text arrived in between.
    enum Channel {
        NAVIGATION, OUTGOING, INCOMING, MESSAGE;

        boolean alert() {
            return this == INCOMING || this == MESSAGE;
        }
    }

    final int id;
    final String cue;
    final Channel channel;
    private final long startedMs;

    private PhoneSound(int id, String cue, Channel channel, long startedMs) {
        this.id = id;
        this.cue = cue;
        this.channel = channel;
        this.startedMs = startedMs;
    }

    static long nowMs() { return System.nanoTime() / 1_000_000L; }

    // A release references an earlier ring. It has no playable clip and
    // cannot be requested by passing a cue name to phone_sound.
    static PhoneSound stopRing(Object id, long startedMs) {
        return id instanceof Integer && (int)id > 0
                ? new PhoneSound((int)id, null, Channel.INCOMING, startedMs) : null;
    }

    boolean stopsRing() { return cue == null; }

    static PhoneSound from(Object id, Object cue, long startedMs) {
        if (!(id instanceof Integer) || (int)id < 1 || !(cue instanceof String)) return null;
        switch ((String)cue) {
            case "move": case "select": case "back":
                return new PhoneSound((int)id, (String)cue, Channel.NAVIGATION, startedMs);
            case "ringback": case "pickup": case "hangup":
                return new PhoneSound((int)id, (String)cue, Channel.OUTGOING, startedMs);
            case "ring": case "end":
                return new PhoneSound((int)id, (String)cue, Channel.INCOMING, startedMs);
            case "message":
                return new PhoneSound((int)id, (String)cue, Channel.MESSAGE, startedMs);
            default:
                return null;
        }
    }

    /** Main-thread ownership follows the single active live or standby socket. */
    static final class Gate {
        private Object owner;
        private boolean standby;
        private final int[] recent = new int[16];
        private int next;
        private int ringing;

        void listen(Object socket, boolean onStandby) {
            if (socket != owner) ringing = 0;
            owner = socket;
            standby = onStandby;
        }

        boolean stop(Object socket) {
            if (socket == null || socket != owner) return false;
            owner = null;
            ringing = 0;
            return true;
        }

        boolean accept(Object socket, PhoneSound event, long nowMs, boolean audible) {
            if (owner == null || socket != owner) return false;
            long ageMs = nowMs - event.startedMs;
            boolean current = ageMs >= 0 && ageMs <= 250;
            if (event.stopsRing()) {
                if (event.id != ringing || !current) return false;
                ringing = 0;
                return true;
            }
            // Keep recent IDs through wake and reconnect. A muted event is
            // consumed too, so it can never be queued for later playback.
            for (int id : recent) if (id == event.id) return false;
            recent[next] = event.id;
            next = (next + 1) % recent.length;
            if (!audible || (standby && !event.channel.alert()) || !current) return false;
            if (event.channel == Channel.INCOMING) ringing = "ring".equals(event.cue) ? event.id : 0;
            return true;
        }
    }
}
