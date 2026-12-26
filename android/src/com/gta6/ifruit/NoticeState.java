package com.gta6.ifruit;

/** One deadline and dismissal across the live viewer and standby. No message history. */
final class NoticeState {
    enum Change { HIDE, SHOW, RESTORE, KEEP, IGNORE }

    private int id;
    private long until, lastReceipt;
    private boolean dismissed, disconnected, transferring;

    void dismiss() { dismissed = true; }

    void waking() {
        transferring = false;
        dismiss();
        // The same socket may serve the next live and standby session.
        lastReceipt = CompanionClient.Status.latestReceipt();
    }

    void disconnected() { disconnected = true; }

    // A local stow can hand the very same snapshot to a second view.
    // Let that view render once, without extending the deadline or buzzing.
    void handoff() { transferring = true; }

    boolean visible(CompanionClient.Status s, long now) {
        return s.receipt == lastReceipt && s.notice != null && id == s.notice.id
                && !dismissed && now < until;
    }

    long remaining(long now) { return until - now; }

    Change update(CompanionClient.Status status, long now) {
        if (status.receipt < lastReceipt) return Change.IGNORE;
        boolean transfer = transferring;
        transferring = false;
        if (status.receipt == lastReceipt) {
            if (!transfer) return Change.IGNORE;
            return visible(status, now) ? Change.RESTORE : Change.HIDE;
        }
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
