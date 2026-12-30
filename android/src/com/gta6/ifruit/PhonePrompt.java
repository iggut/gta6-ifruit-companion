package com.gta6.ifruit;

import java.nio.charset.StandardCharsets;

/** One live standby prompt. Call and offer IDs have independent namespaces. */
final class PhonePrompt {
    enum Phase { RINGING, DIALING, CONNECTED, OFFER }

    enum Action {
        ANSWER("answer"), DECLINE("decline"), HANGUP("hangup"), CANCEL("cancel"),
        LATER("later"), ACCEPT("accept");

        final String wire;
        Action(String wire) { this.wire = wire; }
    }

    final int id;
    final String name, app, body;
    final Phase phase;
    private final int remainingMs;
    private volatile long revision;
    private volatile long until;
    private volatile int seconds;

    private PhonePrompt(int id, long revision, String name, Phase phase, int remainingMs,
                        String app, String body, int seconds) {
        this.id = id;
        this.revision = revision;
        this.name = name;
        this.phase = phase;
        this.remainingMs = remainingMs;
        this.app = app;
        this.body = body;
        this.seconds = seconds;
    }

    private static boolean valid(Object id, Object revision, Object remaining, int maxMs) {
        if (!(id instanceof Integer) || (int)id < 1 || !(remaining instanceof Integer)
                || (int)remaining < 1 || (int)remaining > maxMs
                || !(revision instanceof Integer || revision instanceof Long)) return false;
        long rev = ((Number)revision).longValue();
        return rev >= 1 && rev <= 0xffff_ffffL;
    }

    static PhonePrompt call(Object id, Object revision, Object phase, Object name, Object remaining) {
        return call(id, revision, phase, name, remaining, null);
    }

    static PhonePrompt call(Object id, Object revision, Object phase, Object name, Object remaining,
                            Object elapsed) {
        if (!valid(id, revision, remaining, 1800)) return null;
        Phase state;
        if ("ringing".equals(phase)) state = Phase.RINGING;
        else if ("dialing".equals(phase)) state = Phase.DIALING;
        else if ("connected".equals(phase)) state = Phase.CONNECTED;
        else return null;
        int duration = elapsed instanceof Integer && (int)elapsed >= 0 && (int)elapsed < 86400
                ? (int)elapsed : -1;
        String label = CompanionClient.Notice.plain(name, 128);
        return label.isEmpty() ? null : new PhonePrompt((int)id, ((Number)revision).longValue(),
                label, state, (int)remaining, "", "", duration);
    }

    // Match the game's own clock, including pauses and late connections.
    String phaseLabel() {
        if (phase == Phase.DIALING) return "Calling…";
        if (phase == Phase.RINGING) return "Incoming call";
        int elapsed = seconds;
        return elapsed < 0 ? "Connected" : String.format(java.util.Locale.ROOT,
                "Connected · %02d:%02d", elapsed / 60, elapsed % 60);
    }

    static PhonePrompt offer(Object id, Object revision, Object app, Object name, Object body,
                             Object seconds, Object remaining) {
        if (!valid(id, revision, remaining, 1400) || !(seconds instanceof Integer)
                || (int)seconds < 1 || (int)seconds > 3600 || !(app instanceof String)
                || !((String)app).matches("[A-Za-z0-9 _-]{1,24}")) return null;
        String label = ((String)app).trim();
        String sender = CompanionClient.Notice.plain(name, 64);
        String text = CompanionClient.Notice.plain(body, 240);
        if (label.isEmpty() || sender.isEmpty() || text.isEmpty()
                || sender.getBytes(StandardCharsets.UTF_8).length > 64
                || text.getBytes(StandardCharsets.UTF_8).length > 240) return null;
        return new PhonePrompt((int)id, ((Number)revision).longValue(), sender, Phase.OFFER,
                (int)remaining, label, text, (int)seconds);
    }

    boolean isOffer() { return phase == Phase.OFFER; }

    // Armed only by a foreground viewer yielding its own socket. An ordinary
    // withdrawal (lost focus, timeout, another viewer) must never wake video.
    static final class ReturnToVideo {
        private long until, route;
        private int id;

        void clear() { until = route = id = 0; }

        void start(long now) {
            clear();
            until = now + 1400;
        }

        boolean update(CompanionClient.Status s, long now) {
            if (until == 0) return false;
            boolean eligible = now < until && now >= s.receivedAt && now - s.receivedAt <= 500
                    && s.standbyNotices && s.headerAuth && s.ws && s.batchInput && s.gameHooked
                    && !s.viewer && s.phoneVisible && s.scopedInput && s.frameRoutes
                    && s.routeId > 0 && s.routeId <= 0xffff_ffffL && !s.stowing
                    && !s.camera && !s.menuTouch && !s.managedApp && !s.textInput && !s.callHandoff;
            PhonePrompt p = s.phonePrompt;
            if (eligible && s.viewOnly && s.endedCallId == 0) {
                if (p != null && !p.isOffer() && p.remaining(now) > 0) {
                    id = p.id;
                    route = s.routeId;
                    until = now + p.remaining(now);
                    return false;
                }
                // The call can disappear one tick before the native page returns.
                if (!s.promptPresent) return false;
            }
            boolean resume = eligible && !s.viewOnly && !s.promptPresent && p == null
                    && id != 0 && s.endedCallId == id && s.routeId == (route == 0xffff_ffffL ? 1 : route + 1);
            clear();
            return resume;
        }
    }
    long revision() { return revision; }
    int seconds() { return seconds; }
    long remaining(long now) { return until - now; }

    // Keep the last accepted revision through withdrawals and overlapping
    // calls, without retaining any caller or message text.
    private static final class Revision {
        int id;
        long value;
    }

    static final class Stream {
        private final Revision calls = new Revision(), offers = new Revision();
        volatile PhonePrompt current;

        PhonePrompt refresh(PhonePrompt next, long receivedAt, long frameAge) {
            if (next == null || frameAge < 0) return current = null;
            Revision last = next.isOffer() ? offers : calls;
            if (last.id == next.id && next.revision < last.value) return current = null;
            long ttl = next.isOffer() ? Math.min(next.remainingMs, next.seconds * 1000) : next.remainingMs;
            if (frameAge >= ttl) return current = null;
            PhonePrompt prior = current;
            if (prior != null && prior.isOffer() == next.isOffer() && prior.id == next.id
                    && prior.remaining(receivedAt) > 0) {
                if (prior.phase != next.phase || !prior.name.equals(next.name)
                        || !prior.app.equals(next.app) || !prior.body.equals(next.body))
                    return current = null;
                prior.revision = next.revision;
                prior.seconds = next.seconds;
                next = prior;
            }
            last.id = next.id;
            last.value = next.revision;
            next.until = receivedAt + ttl - frameAge;
            return current = next;
        }
    }

    // Freeze the revision on click. A heartbeat can renew the same target
    // while its command waits for the socket writer.
    static final class Tap {
        final PhonePrompt target;
        final String json;

        private Tap(PhonePrompt target, Action action) {
            this.target = target;
            String prefix = target.isOffer() ? "{\"t\":\"phone_offer\",\"offer_id\":"
                    : "{\"t\":\"phone_call\",\"call_id\":";
            json = prefix + target.id + ",\"revision\":" + target.revision
                    + ",\"action\":\"" + action.wire + "\"}";
        }
    }

    Tap tap(Action action) {
        switch (phase) {
            case OFFER:
                if (action != Action.ACCEPT && action != Action.LATER && action != Action.DECLINE) return null;
                break;
            case RINGING:
                if (action != Action.ANSWER && action != Action.DECLINE) return null;
                break;
            case DIALING:
                if (action != Action.CANCEL) return null;
                break;
            case CONNECTED:
                if (action != Action.HANGUP) return null;
                break;
            default:
                return null;
        }
        return new Tap(this, action);
    }
}
