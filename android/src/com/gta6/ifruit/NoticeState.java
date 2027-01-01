package com.gta6.ifruit;

/** One deadline and dismissal across the live viewer and standby. No message history. */
final class NoticeState {
    enum Change { HIDE, SHOW, RESTORE, KEEP, IGNORE }

    final NoticeInbox inbox = new NoticeInbox();
    private int id, ringingCall;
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

    // The title can start ringing before the contact is known. The ring
    // packet itself supplies no identity. Only use a fresh game call from
    // this snapshot, and never transfer a banner to the next call.
    private static boolean freshContact(CompanionClient.Status status, long now) {
        return status.notice != null && status.notice.titleRing && status.gameCall != null
                && now >= status.receivedAt && status.deliveryDelay >= 0 && status.deliveryDelay <= 500
                && now - status.receivedAt < status.gameCall.remainingMs - status.deliveryDelay;
    }

    String previewName(CompanionClient.Status status, long now) {
        if (visible(status, now) && freshContact(status, now) && ringingCall == status.gameCall.id)
            return status.gameCall.name;
        return status.notice.name;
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
        Change change = update(status.notice, status.receivedAt, now);
        if (change == Change.SHOW) inbox.add(status.notice);
        if (change != Change.HIDE && ringingCall == 0 && freshContact(status, now))
            ringingCall = status.gameCall.id;
        return change;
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
        if (fresh) {
            dismissed = false;
            ringingCall = 0;
        }
        id = notice.id;
        if (dismissed || until <= now) return Change.HIDE;
        boolean restore = disconnected;
        disconnected = false;
        return fresh ? Change.SHOW : restore ? Change.RESTORE : Change.KEEP;
    }
}
