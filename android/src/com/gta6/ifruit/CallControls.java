package com.gta6.ifruit;

import android.os.SystemClock;
import android.view.MotionEvent;
import android.view.View;
import android.widget.TextView;

import java.util.concurrent.Executor;

/** A call on the standby surface never opens a video session or sends a game key. */
final class CallControls {
    private final View card, answer, decline, hangup, wakeHint;
    private final TextView name, phase;
    private final WsClient.Listener standby;
    private final Executor sender;
    private final Runnable changed;
    private final Runnable expire = this::checkExpiry;
    private volatile Binding shown;
    private long readyAt;

    private static final class Binding {
        final WsClient socket;
        final PhoneCall call;

        Binding(WsClient socket, PhoneCall call) {
            this.socket = socket;
            this.call = call;
        }
    }

    CallControls(View root, WsClient.Listener standby, Executor sender, Runnable changed) {
        this.standby = standby;
        this.sender = sender;
        this.changed = changed;
        wakeHint = root.findViewById(R.id.status);
        card = root.findViewById(R.id.callCard);
        name = root.findViewById(R.id.callName);
        phase = root.findViewById(R.id.callPhase);
        answer = bind(R.id.callAnswer, PhoneCall.Action.ANSWER);
        decline = bind(R.id.callDecline, PhoneCall.Action.DECLINE);
        hangup = bind(R.id.callHangup, PhoneCall.Action.HANGUP);
    }

    private View bind(int id, PhoneCall.Action action) {
        View button = card.findViewById(id);
        button.setOnTouchListener((v, e) -> {
            if (e.getActionMasked() == MotionEvent.ACTION_DOWN)
                v.setTag(e.getDownTime() > readyAt ? shown : null);
            if (shown == null || v.getTag() != shown || e.getPointerCount() != 1) {
                cancel(v);
                return true;
            }
            return false; // Normal tap bounds, cancellation, click and accessibility.
        });
        button.setOnClickListener(v -> {
            Binding target = shown;
            if (target == null || !v.isShown() || !v.hasWindowFocus()
                    || !target.socket.offers(standby, target.call)) return;
            long start = SystemClock.elapsedRealtime();
            long remaining = target.call.remaining(start);
            if (remaining <= 0) return;
            // Check the exact same foreground binding after the writer lock.
            // A later heartbeat cannot make an old queued tap valid again.
            long deadline = start + Math.min(remaining, 450);
            PhoneCall.Tap tap = target.call.tap(action);
            sender.execute(() -> target.socket.sendCall(standby, tap, () -> {
                long now = SystemClock.elapsedRealtime();
                return shown == target && now < deadline && target.call.remaining(now) > 0;
            }));
        });
        return button;
    }

    private static void cancel(View button) {
        button.setTag(null);
        button.cancelPendingInputEvents();
        button.setPressed(false);
    }

    void interrupt() {
        // Retire a tap already waiting for the writer, including on a
        // system shade or orientation change which need not pause Android.
        Binding target = shown;
        if (target != null) shown = new Binding(target.socket, target.call);
        readyAt = SystemClock.uptimeMillis();
        cancel(answer);
        cancel(decline);
        cancel(hangup);
    }

    void resize(int width) {
        interrupt();
        android.view.ViewGroup.LayoutParams params = card.getLayoutParams();
        params.width = width;
        card.setLayoutParams(params);
    }

    boolean visible() { return shown != null; }

    void update(WsClient owner, PhoneCall offer, long now) {
        if (!owner.offers(standby, offer) || offer.remaining(now) <= 0) {
            clear();
            return;
        }
        if (shown == null || shown.call != offer || shown.socket != owner) {
            shown = new Binding(owner, offer);
            name.setText(offer.name);
            phase.setText(offer.connected ? "Connected" : "Incoming call");
            answer.setVisibility(offer.connected ? View.GONE : View.VISIBLE);
            decline.setVisibility(offer.connected ? View.GONE : View.VISIBLE);
            hangup.setVisibility(offer.connected ? View.VISIBLE : View.GONE);
            wakeHint.setVisibility(View.INVISIBLE);
            card.setVisibility(View.VISIBLE);
            changed.run();
        }
        checkExpiry();
    }

    private void checkExpiry() {
        card.removeCallbacks(expire);
        Binding target = shown;
        if (target == null) return;
        long remaining = target.call.remaining(SystemClock.elapsedRealtime());
        if (remaining > 0 && target.socket.offers(standby, target.call))
            card.postDelayed(expire, remaining);
        else clear();
    }

    void clear() {
        if (shown == null) return;
        shown = null;
        card.removeCallbacks(expire);
        card.setVisibility(View.GONE);
        wakeHint.setVisibility(View.VISIBLE);
        name.setText("");
        phase.setText("");
        changed.run();
    }
}
