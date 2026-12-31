package com.gta6.ifruit;

import java.util.HashSet;

/** One explicit app choice for one foreground standby connection. No notification payloads. */
final class PhoneAlertPolicy {
    private static final int FRESH_MS = 3000;
    private static long nextAttempt;
    private final String selected;
    private final long enabledAt;
    private final HashSet<Integer> seen = new HashSet<>();

    PhoneAlertPolicy(String selected, long enabledAt) {
        this.selected = selected;
        this.enabledAt = enabledAt;
    }

    boolean accept(String source, int id, long posted, long when, boolean ongoing,
                   boolean grouped, long now) {
        // Remember updates even for suppressed events. Keep only bounded numeric IDs.
        if (!selected.equals(source) || seen.size() >= 256 || !seen.add(id)) return false;
        return !ongoing && !grouped && fresh(posted, now) && (when == 0 || fresh(when, now));
    }

    private boolean fresh(long time, long now) {
        return time > enabledAt && time <= now && now - time <= FRESH_MS;
    }

    void removed(String source, int id) {
        if (selected.equals(source)) seen.remove(id);
    }

    // Called at the socket write, using elapsed realtime. Never queue a retry.
    static synchronized boolean reserve(long event, long now) {
        if (now < event || now - event > FRESH_MS || event < nextAttempt) return false;
        nextAttempt = now + 30_000;
        return true;
    }
}
