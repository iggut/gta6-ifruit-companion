package com.gta6.ifruit;

/** Main-thread only. A new request always starts at the Activity's consent result. */
final class SharePrivacy {
    private enum Phase { IDLE, STARTING, RUNNING, STOPPING }
    private Phase phase = Phase.IDLE;
    private Runnable stop, listener;

    // Keep the existing secure cover up until the service has released its resources.
    boolean busy() { return phase != Phase.IDLE; }
    boolean canStop() { return phase == Phase.STARTING || phase == Phase.RUNNING; }

    void watch(Runnable update) {
        listener = update;
        update.run();
    }

    void unwatch(Runnable update) {
        if (listener == update) listener = null;
    }

    private void publish() {
        if (listener != null) listener.run();
    }

    void requested() {
        if (busy()) return;
        phase = Phase.STARTING;
        publish();
    }

    boolean attach(Runnable finish) {
        if (phase != Phase.STARTING) return false;
        phase = Phase.RUNNING;
        stop = finish;
        return true;
    }

    void requestStop() {
        // If the service hasn't received its grant yet, attach() will now reject it.
        Runnable owner = stop;
        if (!detach()) return;
        if (owner != null) owner.run();
        publish();
    }

    private boolean detach() {
        if (!canStop()) return false;
        phase = Phase.STOPPING;
        stop = null;
        return true;
    }

    void stopping() {
        if (detach()) publish();
    }

    void released() {
        boolean visible = canStop();
        stop = null;
        phase = Phase.IDLE;
        if (visible) publish();
    }
}
