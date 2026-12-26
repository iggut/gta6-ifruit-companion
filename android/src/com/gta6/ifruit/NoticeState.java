package com.gta6.ifruit;

/** Remember only the lifetime of the current standby alert, never its contents. */
final class NoticeState {
    enum Change { HIDE, SHOW, RESTORE, KEEP, IGNORE }

    private int id;
    private long until, lastReceipt;
    private boolean dismissed, disconnected;

    void dismiss() { dismissed = true; }

    void waking() {
        dismiss();
        // The same socket may serve the next live and standby session.
        lastReceipt = CompanionClient.Status.latestReceipt();
    }

    void disconnected() { disconnected = true; }

    long remaining(long now) { return until - now; }

    Change update(CompanionClient.Status status, long now) {
        if (status.receipt <= lastReceipt) return Change.IGNORE;
        lastReceipt = status.receipt;
        return update(status.notice, status.receivedAt, now);
    }

    Change update(CompanionClient.Notice notice, long received, long now) {
        if (notice == null) {
            // An actionable call can temporarily suppress its plain preview.
            // Do not revive a local dismissal when the controls disappear.
            if (!dismissed || until <= now) id = 0;
            return Change.HIDE;
        }
        boolean fresh = id != notice.id;
        long deadline = received + notice.remainingMs;
        until = fresh ? deadline : Math.min(until, deadline);
        if (fresh) dismissed = false;
        id = notice.id;
        if (dismissed || until <= now) return Change.HIDE;
        boolean restore = disconnected;
        disconnected = false;
        return fresh ? Change.SHOW : restore ? Change.RESTORE : Change.KEEP;
    }
}
