package com.gta6.ifruit;

import android.os.SystemClock;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.widget.TextView;

import java.util.concurrent.Executor;
import java.util.function.Predicate;

/** A standby action never opens a video session or sends a game key. */
final class PromptControls {
    private final View root, callCard, answer, decline, cancelCall, hangup, wakeHint, offerCard, offerScroll;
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
        cancelCall = bind(R.id.callCancel, PhonePrompt.Action.CANCEL);
        hangup = bind(R.id.callHangup, PhonePrompt.Action.HANGUP);
        buttons = new View[]{answer, decline, cancelCall, hangup,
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

    void resize(int width, boolean focusPrompt) {
        wakeHint.setVisibility(focusPrompt ? View.GONE : hasCall() ? View.INVISIBLE : View.VISIBLE);
        interrupt();
        // Density changes can retain the activity. The XML height is in
        // pixels from inflation and can fall below 48dp on the new display.
        int height = Math.round(52 * root.getResources().getDisplayMetrics().density);
        for (View button : buttons) {
            ViewGroup.LayoutParams params = button.getLayoutParams();
            if (params.height != height) {
                params.height = height;
                button.setLayoutParams(params);
            }
        }
        for (View card : new View[]{callCard, offerCard}) {
            ViewGroup.LayoutParams params = card.getLayoutParams();
            params.width = width;
            card.setLayoutParams(params);
        }
    }

    boolean visible() { return shown != null; }
    boolean hasCall() { return shown != null && !shown.prompt.isOffer(); }

    PhonePrompt activePrompt() {
        Binding target = shown;
        if (target == null) return null;
        if (target.prompt.remaining(SystemClock.elapsedRealtime()) <= 0
                || !target.socket.offers(standby, target.prompt)) {
            return null;
        }
        return target.prompt;
    }

    boolean triggerAction(PhonePrompt.Action action) {
        return triggerAction(shown, action);
    }

    private boolean triggerAction(Binding target, PhonePrompt.Action action) {
        if (target == null || target != shown || action == null || !root.hasWindowFocus()
                || !target.socket.offers(standby, target.prompt)) {
            return false;
        }
        if (!permitsAction(target.prompt, action)) return false;
        long start = SystemClock.elapsedRealtime();
        long remaining = target.prompt.remaining(start);
        if (remaining <= 0) return false;
        long deadline = start + Math.min(remaining, 450);
        PhonePrompt.Tap tap = target.prompt.tap(action);
        sender.execute(() -> target.socket.sendPrompt(standby, tap, () -> {
            long now = SystemClock.elapsedRealtime();
            return shown == target && now < deadline && target.prompt.remaining(now) > 0;
        }));
        return true;
    }

    Predicate<VoiceCommand.Kind> captureVoiceCall() {
        Binding target = shown;
        if (activePrompt() == null || target.prompt.isOffer()) return kind -> false;
        return kind -> {
            PhonePrompt.Action action;
            switch (kind) {
                case CALL_ANSWER: action = PhonePrompt.Action.ANSWER; break;
                case CALL_DECLINE: action = PhonePrompt.Action.DECLINE; break;
                case CALL_HANGUP:
                    action = target.prompt.phase == PhonePrompt.Phase.DIALING
                            ? PhonePrompt.Action.CANCEL : PhonePrompt.Action.HANGUP;
                    break;
                default: return false;
            }
            return triggerAction(target, action);
        };
    }

    private static boolean permitsAction(PhonePrompt prompt, PhonePrompt.Action action) {
        if (prompt.isOffer()) {
            return action == PhonePrompt.Action.ACCEPT
                    || action == PhonePrompt.Action.LATER
                    || action == PhonePrompt.Action.DECLINE;
        }
        switch (prompt.phase) {
            case RINGING:
                return action == PhonePrompt.Action.ANSWER || action == PhonePrompt.Action.DECLINE;
            case DIALING:
                return action == PhonePrompt.Action.CANCEL;
            case CONNECTED:
                return action == PhonePrompt.Action.HANGUP;
            default:
                return false;
        }
    }

    void update(WsClient owner, PhonePrompt prompt, long now) {
        if (!owner.offers(standby, prompt) || prompt.remaining(now) <= 0) {
            clear();
            return;
        }
        Binding previous = shown;
        if (previous == null || previous.prompt != prompt || previous.socket != owner) {
            boolean fresh = previous == null || previous.socket != owner || previous.prompt.id != prompt.id
                    || previous.prompt.isOffer() != prompt.isOffer();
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
                answer.setVisibility(prompt.phase == PhonePrompt.Phase.RINGING ? View.VISIBLE : View.GONE);
                decline.setVisibility(prompt.phase == PhonePrompt.Phase.RINGING ? View.VISIBLE : View.GONE);
                cancelCall.setVisibility(prompt.phase == PhonePrompt.Phase.DIALING ? View.VISIBLE : View.GONE);
                hangup.setVisibility(prompt.phase == PhonePrompt.Phase.CONNECTED ? View.VISIBLE : View.GONE);
                callCard.setVisibility(View.VISIBLE);
            }
            changed.run();
            if (fresh && root.hasWindowFocus()) {
                if (prompt.isOffer() && offerCard.isShown())
                    HapticPlayer.get(root.getContext()).play(HapticPattern.Cue.OFFER_URGENT);
                else if (prompt.phase == PhonePrompt.Phase.RINGING && callCard.isShown())
                    HapticPlayer.get(root.getContext()).play(HapticPattern.Cue.CALL_PULSE);
            }
        }
        if (prompt.isOffer()) {
            String time = prompt.seconds() + "s left";
            if (!time.contentEquals(offerTime.getText())) offerTime.setText(time);
        } else {
            String label = prompt.phaseLabel();
            if (!label.contentEquals(phase.getText())) phase.setText(label);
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
