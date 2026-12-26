package com.gta6.ifruit;

/** A transient phone event. The server can only select a built-in effect. */
final class PhoneSound {
    final int id;
    final String cue;
    final boolean alert;

    private PhoneSound(int id, String cue, boolean alert) {
        this.id = id;
        this.cue = cue;
        this.alert = alert;
    }

    static PhoneSound from(Object id, Object cue) {
        if (!(id instanceof Integer) || (int)id < 1 || !(cue instanceof String)) return null;
        switch ((String)cue) {
            case "move": case "select": case "back":
                return new PhoneSound((int)id, (String)cue, false);
            case "message": case "ring": case "end":
                return new PhoneSound((int)id, (String)cue, true);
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

        void stop(Object socket) {
            if (socket == owner) owner = null;
        }

        boolean accept(Object socket, PhoneSound event, long ageMs, boolean audible) {
            if (owner == null || socket != owner) return false;
            // Keep recent IDs through wake and reconnect. A muted event is
            // consumed too, so it can never be queued for later playback.
            for (int id : recent) if (id == event.id) return false;
            recent[next] = event.id;
            next = (next + 1) % recent.length;
            return audible && (!standby || event.alert) && ageMs >= 0 && ageMs <= 250;
        }
    }
}
