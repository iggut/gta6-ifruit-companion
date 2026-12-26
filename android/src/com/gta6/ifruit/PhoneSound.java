package com.gta6.ifruit;

/** A transient phone event. The server can only select a built-in effect. */
final class PhoneSound {
    enum Channel { NAVIGATION, OUTGOING, ALERT }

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

    static PhoneSound from(Object id, Object cue, long startedMs) {
        if (!(id instanceof Integer) || (int)id < 1 || !(cue instanceof String)) return null;
        switch ((String)cue) {
            case "move": case "select": case "back":
                return new PhoneSound((int)id, (String)cue, Channel.NAVIGATION, startedMs);
            case "ringback": case "pickup": case "hangup":
                return new PhoneSound((int)id, (String)cue, Channel.OUTGOING, startedMs);
            case "message": case "ring": case "end":
                return new PhoneSound((int)id, (String)cue, Channel.ALERT, startedMs);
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

        void listen(Object socket, boolean onStandby) {
            owner = socket;
            standby = onStandby;
        }

        boolean stop(Object socket) {
            if (socket == null || socket != owner) return false;
            owner = null;
            return true;
        }

        boolean accept(Object socket, PhoneSound event, long nowMs, boolean audible) {
            if (owner == null || socket != owner) return false;
            // Keep recent IDs through wake and reconnect. A muted event is
            // consumed too, so it can never be queued for later playback.
            for (int id : recent) if (id == event.id) return false;
            recent[next] = event.id;
            next = (next + 1) % recent.length;
            long ageMs = nowMs - event.startedMs;
            return audible && (!standby || event.channel == Channel.ALERT) && ageMs >= 0 && ageMs <= 250;
        }
    }
}
