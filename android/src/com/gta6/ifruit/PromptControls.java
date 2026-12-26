package com.gta6.ifruit;

import android.os.SystemClock;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.widget.TextView;

import java.util.concurrent.Executor;

/** A standby action never opens a video session or sends a game key. */
final class PromptControls {
    private final View root, callCard, answer, decline, hangup, wakeHint, offerCard, offerScroll;
    private final View[] buttons;
    private final TextView name, phase, offerApp, offerName, offerBody, offerTime;
    private final WsClient.Listener standby;
    private final Executor sender;
    private final Runnable changed;
    private final Runnable expire = this::checkExpiry;
    private volatile Binding shown;
    private long readyAt;

    private static final class Binding {
        final WsClient socket;
        final PhonePrompt prompt;

        Binding(WsClient socket, PhonePrompt prompt) {
            this.socket = socket;
            this.prompt = prompt;
        }
    }

    PromptControls(View root, WsClient.Listener standby, Executor sender, Runnable changed) {
        this.root = root;
        this.standby = standby;
        this.sender = sender;
        this.changed = changed;
        wakeHint = root.findViewById(R.id.status);
        callCard = root.findViewById(R.id.callCard);
        name = root.findViewById(R.id.callName);
        phase = root.findViewById(R.id.callPhase);
        offerCard = root.findViewById(R.id.offerCard);
        offerApp = root.findViewById(R.id.offerApp);
        offerName = root.findViewById(R.id.offerName);
        offerBody = root.findViewById(R.id.offerBody);
        offerTime = root.findViewById(R.id.offerTime);
        offerScroll = root.findViewById(R.id.offerScroll);
        answer = bind(R.id.callAnswer, PhonePrompt.Action.ANSWER);
        decline = bind(R.id.callDecline, PhonePrompt.Action.DECLINE);
        hangup = bind(R.id.callHangup, PhonePrompt.Action.HANGUP);
        buttons = new View[]{answer, decline, hangup,
                bind(R.id.offerDecline, PhonePrompt.Action.DECLINE),
                bind(R.id.offerLater, PhonePrompt.Action.LATER),
                bind(R.id.offerAccept, PhonePrompt.Action.ACCEPT)};
    }

    private View bind(int id, PhonePrompt.Action action) {
        View button = root.findViewById(id);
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
                    || !target.socket.offers(standby, target.prompt)) return;
            long start = SystemClock.elapsedRealtime();
            long remaining = target.prompt.remaining(start);
            if (remaining <= 0) return;
            // Check the exact same foreground binding after the writer lock.
            // A later heartbeat cannot make an old queued tap valid again.
            long deadline = start + Math.min(remaining, 450);
            PhonePrompt.Tap tap = target.prompt.tap(action);
            sender.execute(() -> target.socket.sendPrompt(standby, tap, () -> {
                long now = SystemClock.elapsedRealtime();
                return shown == target && now < deadline && target.prompt.remaining(now) > 0;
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
        if (target != null) shown = new Binding(target.socket, target.prompt);
        readyAt = SystemClock.uptimeMillis();
        for (View button : buttons) cancel(button);
    }

    void resize(int width) {
        interrupt();
        for (View card : new View[]{callCard, offerCard}) {
            ViewGroup.LayoutParams params = card.getLayoutParams();
            params.width = width;
            card.setLayoutParams(params);
        }
    }

    boolean visible() { return shown != null; }
    boolean hasCall() { return shown != null && !shown.prompt.isOffer(); }

    void update(WsClient owner, PhonePrompt prompt, long now) {
        if (!owner.offers(standby, prompt) || prompt.remaining(now) <= 0) {
            clear();
            return;
        }
        if (shown == null || shown.prompt != prompt || shown.socket != owner) {
            shown = new Binding(owner, prompt);
            resetCards();
            if (prompt.isOffer()) {
                offerApp.setText(prompt.app);
                offerName.setText(prompt.name);
                offerBody.setText(prompt.body);
                offerScroll.scrollTo(0, 0);
                offerCard.setVisibility(View.VISIBLE);
            } else {
                name.setText(prompt.name);
                phase.setText(prompt.connected ? "Connected" : "Incoming call");
                answer.setVisibility(prompt.connected ? View.GONE : View.VISIBLE);
                decline.setVisibility(prompt.connected ? View.GONE : View.VISIBLE);
                hangup.setVisibility(prompt.connected ? View.VISIBLE : View.GONE);
                wakeHint.setVisibility(View.INVISIBLE);
                callCard.setVisibility(View.VISIBLE);
            }
            changed.run();
        }
        if (prompt.isOffer()) {
            String time = prompt.seconds() + "s left";
            if (!time.contentEquals(offerTime.getText())) offerTime.setText(time);
        }
        checkExpiry();
    }

    private void checkExpiry() {
        root.removeCallbacks(expire);
        Binding target = shown;
        if (target == null) return;
        long remaining = target.prompt.remaining(SystemClock.elapsedRealtime());
        if (remaining > 0 && target.socket.offers(standby, target.prompt))
            root.postDelayed(expire, remaining);
        else clear();
    }

    private void resetCards() {
        callCard.setVisibility(View.GONE);
        offerCard.setVisibility(View.GONE);
        wakeHint.setVisibility(View.VISIBLE);
        name.setText("");
        phase.setText("");
        offerApp.setText("");
        offerName.setText("");
        offerBody.setText("");
        offerTime.setText("");
    }

    void clear() {
        if (shown == null) return;
        shown = null;
        root.removeCallbacks(expire);
        resetCards();
        changed.run();
    }
}
