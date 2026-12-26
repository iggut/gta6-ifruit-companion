package com.gta6.ifruit;

/** One short-lived PhoneComms offer. Only matching heartbeats keep a tap target alive. */
final class PhoneCall {
    enum Action {
        ANSWER("answer"), DECLINE("decline"), HANGUP("hangup");

        final String wire;
        Action(String wire) { this.wire = wire; }
    }

    final int id;
    final String name;
    final boolean connected;
    private final int remainingMs;
    private volatile long revision;
    private volatile long until;

    private PhoneCall(int id, long revision, String name, boolean connected, int remainingMs) {
        this.id = id;
        this.revision = revision;
        this.name = name;
        this.connected = connected;
        this.remainingMs = remainingMs;
    }

    static PhoneCall from(Object id, Object revision, Object phase, Object name, Object remaining) {
        if (!(id instanceof Integer) || (int)id < 1 || !(remaining instanceof Integer)
                || (int)remaining < 1 || (int)remaining > 1800
                || !(revision instanceof Integer || revision instanceof Long)
                || !("ringing".equals(phase) || "connected".equals(phase))) return null;
        long rev = ((Number)revision).longValue();
        if (rev < 1 || rev > 0xffff_ffffL) return null;
        String label = CompanionClient.Notice.plain(name, 128);
        return label.isEmpty() ? null : new PhoneCall((int)id, rev, label, "connected".equals(phase), (int)remaining);
    }

    // Per connection. Keep the last accepted revision through withdrawals
    // and malformed updates, without retaining a caller's name.
    static final class Stream {
        private int lastId;
        private long lastRevision;
        volatile PhoneCall current;

        PhoneCall refresh(PhoneCall next, long receivedAt, long frameAge) {
            PhoneCall prior = current;
            if (next == null || frameAge < 0 || frameAge >= next.remainingMs
                    || (lastId == next.id && next.revision < lastRevision))
                return current = null;
            long deadline = receivedAt + next.remainingMs - frameAge;
            if (prior != null && prior.id == next.id && prior.remaining(receivedAt) > 0) {
                if (prior.connected != next.connected || !prior.name.equals(next.name)) return current = null;
                prior.revision = next.revision;
                next = prior;
            }
            lastId = next.id;
            lastRevision = next.revision;
            next.until = deadline;
            return current = next;
        }
    }

    long remaining(long now) { return until - now; }

    // Freeze the revision on click. A heartbeat can renew the same target
    // while its command waits for the socket writer.
    static final class Tap {
        final PhoneCall target;
        final String json;

        private Tap(PhoneCall target, Action action) {
            this.target = target;
            json = "{\"t\":\"phone_call\",\"call_id\":" + target.id + ",\"revision\":" + target.revision
                    + ",\"action\":\"" + action.wire + "\"}";
        }
    }

    Tap tap(Action action) {
        if (action == null || connected != (action == Action.HANGUP)) return null;
        return new Tap(this, action);
    }
}
