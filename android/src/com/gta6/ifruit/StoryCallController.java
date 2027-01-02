package com.gta6.ifruit;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.media.AudioDeviceInfo;
import android.os.Handler;
import android.os.Looper;
import android.os.PowerManager;
import android.os.SystemClock;
import android.util.Log;

import java.util.UUID;
import java.util.concurrent.CopyOnWriteArraySet;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** One story call per app. State changes and UI notifications run on the main thread. */
final class StoryCallController implements StoryCallAudio.Listener {
    private static final String TAG = "iFruitStoryCall";
    private static final long ACK_INTERVAL_MS = 350;
    private static final StoryCallController INSTANCE = new StoryCallController();
    static StoryCallController get() { return INSTANCE; }

    interface Listener {
        void onStoryCallChanged(Snapshot snap);
    }

    static final class Snapshot {
        final CompanionClient.StoryCall call;
        final String ticket;
        final Bitmap portrait;
        final boolean speaker, onPhone, service, busy, declining;
        final long connectedAtMs, expiresAtMs;
        final String route;

        Snapshot(StoryCallController owner) {
            call = owner.current;
            ticket = owner.ticket;
            portrait = owner.portrait;
            speaker = owner.speaker;
            service = owner.service;
            busy = owner.pending != null;
            declining = "decline".equals(owner.pending);
            connectedAtMs = owner.connectedAtMs;
            expiresAtMs = owner.expiresAtMs;
            onPhone = owner.audio != null;
            if (owner.failed) route = call != null && call.ringing()
                    ? "Output unavailable. Try another speaker." : "Phone audio unavailable";
            else if (call == null) route = "";
            else if (call.ringing()) route = busy ? "Waiting for the game…" : "Incoming call";
            else if (!onPhone) route = call.audioRouted ? "On another phone" : "PC audio";
            else if (!call.audioOwned || !owner.playing()) route = "Connecting audio…";
            else route = speaker ? "Speakerphone" : "Earpiece";
        }

        boolean matches(String expected) {
            return call != null && ticket.equals(expected) && SystemClock.elapsedRealtime() < expiresAtMs;
        }

        boolean mayAnswer() { return !busy && call != null && call.permits("answer"); }
        boolean mayRoute() { return !busy && call != null && call.permits(onPhone ? "pc_audio" : "audio_claim"); }
    }

    private final Handler ui = new Handler(Looper.getMainLooper());
    // An HTTP portrait request can take longer than an entire audio lease.
    private final ExecutorService writer = Executors.newSingleThreadExecutor();
    private final ExecutorService media = Executors.newSingleThreadExecutor();
    private final CopyOnWriteArraySet<Listener> listeners = new CopyOnWriteArraySet<>();

    private Context appContext;
    private WsClient socket;
    private CompanionClient client;
    private volatile Object connection;
    private volatile StoryCallAudio audio;
    private PowerManager.WakeLock proximity;
    private CompanionClient.StoryCall current;
    private String ticket;
    private volatile long expiresAtMs;
    private long connectedAtMs, lastProgressMs;
    private boolean service, speaker, failed, leased;
    private String pending;
    private Bitmap portrait;
    private String portraitKey = "";
    private int portraitAttempts;

    private final Runnable expireTask = () -> {
        if (current != null && now() >= expiresAtMs) clearCall();
    };
    private final Runnable commandTimeout = () -> {
        if (pending != null) commandFailed("No confirmation from game");
    };
    private final Runnable ackTask = new Runnable() {
        @Override public void run() {
            if (current == null || !current.connected() || audio == null) return;
            long time = now();
            if (time >= expiresAtMs || !socket.isOpen()) {
                clearCall();
                return;
            }
            if (current.audioOwned && audio.advanced(time)) {
                lastProgressMs = time;
                send("audio_ack");
            } else if (time - lastProgressMs >= 1000) {
                fail("No playback progress");
                return;
            }
            ui.postDelayed(this, ACK_INTERVAL_MS);
        }
    };

    private StoryCallController() {}

    private static long now() { return SystemClock.elapsedRealtime(); }

    void init(Context context) {
        if (appContext != null) return;
        appContext = context.getApplicationContext();
        PowerManager pm = appContext.getSystemService(PowerManager.class);
        if (pm != null && pm.isWakeLockLevelSupported(PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK)) {
            proximity = pm.newWakeLock(PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK, "iFruit:StoryCallProximity");
            proximity.setReferenceCounted(false);
        }
    }

    void addListener(Listener l) {
        listeners.add(l);
        l.onStoryCallChanged(snapshot());
    }
    void removeListener(Listener l) { listeners.remove(l); }
    Snapshot snapshot() { return new Snapshot(this); }

    // Registered before the reader starts. The viewer can transfer its socket
    // between video and standby without handing off an active audio lease.
    void watch(WsClient ws, CompanionClient peer, boolean background) {
        ws.storyEvents = new WsClient.StoryEvents() {
            public void status(Object source, CompanionClient.Status status) {
                ui.post(() -> accept(ws, peer, background, source, status));
            }
            public void packet(Object source, byte[] bytes) {
                StoryCallAudio sink = audio;
                if (source == connection && sink != null && ws.isOpen()) sink.enqueue(bytes);
            }
            public void rejected(Object source, String reason) {
                ui.post(() -> {
                    if (source != connection || current == null) return;
                    if ("call_unavailable".equals(reason)) {
                        if (pending != null) commandFailed(reason);
                    } else if (audio != null) {
                        fail(reason);
                    }
                });
            }
            public void closed(Object source) {
                ui.post(() -> {
                    if (source == connection) detach();
                });
            }
        };
    }

    private void detach() {
        clearCall();
        connection = null;
        socket = null;
        client = null;
        service = false;
    }

    void onPreferenceChanged() {
        if (socket == null || Config.storyCallPhoneEnabled(appContext)) return;
        send("disabled");
        detach();
    }

    private void accept(WsClient ws, CompanionClient peer, boolean background, Object source,
                        CompanionClient.Status s) {
        if (source == null || !ws.currentStatus(s)) return;
        if (!Config.storyCallPhoneEnabled(appContext) || !s.storyCallAudioSupported) {
            if (source == connection) {
                send("disabled");
                detach();
            }
            return;
        }
        if (source != connection) {
            // Prefer the persistent alert socket. Never move a user's pending
            // action or claim between the service and foreground viewer.
            if (socket != null && socket.isOpen() && (service || !background || pending != null || audio != null))
                return;
            if (socket != null) {
                send("disabled");
                detach();
            }
            socket = ws;
            client = peer;
            service = background;
            connection = source;
            send("ready");
        }
        CompanionClient.StoryCall next = s.storyCall;
        long time = now();
        long deadline = s.receivedAt - s.deliveryDelay + (next == null ? 0 : next.remainingMs);
        if (next == null || !next.audioReady || deadline <= time || time < s.receivedAt) {
            clearCall();
            return;
        }
        if (current != null && current.id != next.id) clearCall();

        CompanionClient.StoryCall previous = current;
        current = next;
        expiresAtMs = deadline;
        ui.removeCallbacks(expireTask);
        ui.postDelayed(expireTask, deadline - time);
        if (previous == null) {
            ticket = UUID.randomUUID().toString();
            speaker = Config.storyCallSpeakerDefault(appContext);
            failed = false;
            if (next.ringing() && HandsetService.foreground)
                HapticPlayer.get(appContext).play(HapticPattern.Cue.CALL_PULSE);
        }
        fetchPortraitIfNeeded(next.icon);

        if (next.connected() && (previous == null || previous.ringing())) {
            connectedAtMs = time - next.elapsedS * 1000L;
            // A call picked up on the PC or another device is never a claim.
            if (!"answer".equals(pending) || next.audioRouted && !next.audioOwned) {
                stopAudio(false);
                finishCommand();
            } else if (!next.audioOwned) {
                // Status may get ahead of the first game tick enabling the
                // reserved lease. Wait briefly, without claiming it again.
                ui.removeCallbacks(commandTimeout);
                ui.postDelayed(commandTimeout, 1050);
            }
        }
        if (next.connected() && audio != null) {
            if (next.audioOwned && !leased) {
                leased = true;
                finishCommand();
                lastProgressMs = time;
                ui.postDelayed(ackTask, ACK_INTERVAL_MS);
            } else if (!next.audioOwned && leased) {
                stopAudio(false);
            }
        }
        notifyListeners();
    }

    private void send(String action) {
        WsClient ws = socket;
        Object source = connection;
        boolean hello = "ready".equals(action) || "disabled".equals(action);
        boolean release = "audio_release".equals(action) || "pc_audio".equals(action);
        CompanionClient.StoryCall call = hello ? null : current;
        StoryCallAudio sink = audio;
        long deadline = expiresAtMs;
        writer.execute(() -> {
            boolean sent = ws.sendStoryCall(source, call, action, () ->
                    hello || release || (connection == source && now() < deadline
                            && (sink == null || sink == audio)));
            if (!sent && !hello && !release) ui.post(() -> {
                if (source != connection || current == null || call == null || current.id != call.id || sink != audio)
                    return;
                if (action.equals(pending)) commandFailed("Call command expired");
                // A concurrent status can overtake a queued ACK. The next fresh
                // write can still renew a valid lease before the stall timeout.
            });
        });
    }

    private boolean allowed(String expected, String action) {
        return snapshot().matches(expected) && pending == null && socket.isOpen() && current.permits(action);
    }

    void answer(String expected) {
        answer(expected, speaker);
    }

    void answer(String expected, boolean useSpeaker) {
        if (!allowed(expected, "answer")) return;
        speaker = useSpeaker;
        prepare("answer");
    }

    void end(String expected, boolean ringing) {
        String action = ringing ? "decline" : "hangup";
        if (!allowed(expected, action)) return;
        // Only a later status confirms that the call actually ended. A mission
        // may require the dialogue to continue even after the input is sent.
        pending = action;
        send(action);
        ui.postDelayed(commandTimeout, ringing ? 8000 : 1500);
        notifyListeners();
    }

    void toggleSpeaker(String expected) {
        if (!snapshot().matches(expected) || pending != null || (current.connected() && audio == null)) return;
        speaker = !speaker;
        failed = false;
        if (audio != null) audio.setSpeaker(speaker);
        notifyListeners();
    }

    void togglePcAudio(String expected) {
        if (audio == null) {
            if (allowed(expected, "audio_claim")) prepare("audio_claim");
        } else if (allowed(expected, "pc_audio")) {
            send("pc_audio");
            stopAudio(false);
            notifyListeners();
        }
    }

    private void prepare(String action) {
        pending = action;
        failed = false;
        audio = new StoryCallAudio(appContext, current.id, speaker, this);
        audio.start();
        ui.postDelayed(commandTimeout, 1800);
        notifyListeners();
    }

    @Override public void selected(StoryCallAudio source) {
        ui.post(() -> {
            if (audio != source) return;
            if ("answer".equals(pending) || "audio_claim".equals(pending)) {
                if (!current.permits(pending) || now() >= expiresAtMs) {
                    fail("Call changed while preparing the output");
                    return;
                }
                // No input or claim until silent priming proved the requested
                // built-in device is actually receiving playback.
                send(pending);
                ui.removeCallbacks(commandTimeout);
                ui.postDelayed(commandTimeout, "answer".equals(pending) ? 8000 : 1200);
            }
            notifyListeners();
        });
    }

    @Override public void failed(StoryCallAudio source, String reason) {
        ui.post(() -> {
            if (audio == source) fail(reason);
        });
    }

    private void commandFailed(String reason) {
        if ("hangup".equals(pending) || "decline".equals(pending)) {
            // Re-enable controls for an explicit retry. No automatic replay,
            // route change or interruption to playback and its ACK timer.
            finishCommand();
            notifyListeners();
        } else {
            fail(reason);
        }
    }

    private void fail(String reason) {
        Log.w(TAG, "Releasing phone audio: " + reason);
        failed = audio != null;
        finishCommand();
        stopAudio(true);
        notifyListeners();
    }

    private void finishCommand() {
        pending = null;
        ui.removeCallbacks(commandTimeout);
    }

    private void stopAudio(boolean release) {
        ui.removeCallbacks(ackTask);
        leased = false;
        if (audio == null) return;
        if (release && socket.isOpen()) send("audio_release");
        audio.stop();
        audio = null;
    }

    private void clearCall() {
        if (current == null) return;
        finishCommand();
        ui.removeCallbacks(expireTask);
        stopAudio(true);
        current = null;
        ticket = null;
        connectedAtMs = expiresAtMs = 0;
        portraitKey = "";
        portrait = null;
        portraitAttempts = 0;
        failed = false;
        notifyListeners();
    }

    private void fetchPortraitIfNeeded(String icon) {
        if (!Handset.validIcon(icon) || icon.equals(portraitKey) && (portrait != null || portraitAttempts >= 2)) return;
        if (!icon.equals(portraitKey)) {
            portraitKey = icon;
            portrait = null;
            portraitAttempts = 0;
        }
        portraitAttempts++;
        String id = ticket;
        CompanionClient peer = client;
        media.execute(() -> {
            try {
                byte[] png = peer.handsetMedia(icon);
                BitmapFactory.Options o = new BitmapFactory.Options();
                o.inJustDecodeBounds = true;
                BitmapFactory.decodeByteArray(png, 0, png.length, o);
                if (o.outWidth <= 0 || o.outHeight <= 0 || o.outWidth > 512 || o.outHeight > 512) return;
                Bitmap bmp = BitmapFactory.decodeByteArray(png, 0, png.length);
                if (bmp != null) ui.post(() -> {
                    if (id.equals(ticket) && icon.equals(portraitKey)) {
                        portrait = bmp;
                        notifyListeners();
                    }
                });
            } catch (Exception ignored) {}
        });
    }

    private boolean playing() {
        if (audio == null) return false;
        return audio.routedType() == (speaker ? AudioDeviceInfo.TYPE_BUILTIN_SPEAKER
                                             : AudioDeviceInfo.TYPE_BUILTIN_EARPIECE);
    }

    private void notifyListeners() {
        boolean want = leased && !speaker && playing();
        try {
            if (proximity != null && want && !proximity.isHeld()) proximity.acquire(30 * 60_000L);
            else if (proximity != null && !want && proximity.isHeld()) proximity.release();
        } catch (RuntimeException ignored) {}
        Snapshot s = snapshot();
        for (Listener listener : listeners) listener.onStoryCallChanged(s);
    }
}
