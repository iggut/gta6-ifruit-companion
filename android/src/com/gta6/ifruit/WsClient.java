package com.gta6.ifruit;

import org.json.JSONObject;

import java.io.BufferedInputStream;
import java.io.EOFException;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.util.Arrays;
import java.util.Base64;
import java.util.concurrent.atomic.AtomicLong;
import java.util.function.BooleanSupplier;

/**
 * Pure-Java RFC 6455 WebSocket client for zero-RTT touch, gyro look, camera controls,
 * live config updates, and instant server-pushed status snapshots.
 */
final class WsClient implements Runnable {
    enum Delivery { NOT_SENT, SENT, UNKNOWN }

    interface Listener {
        default boolean wantsPreview() { return true; }
        default void onConnectFailed(WsClient owner) {}
        default void onError(WsClient owner, String reason) {}
        default void onGps(WsClient owner, JSONObject map, long startedMs) {}
        default void onStaleTouch(WsClient owner) {}
        default void onSound(WsClient owner, PhoneSound sound) {}
        default void onPreview(WsClient owner, byte[] packet) {}
        default void onWeaponHit(WsClient owner, float strength) {}
        void onStatus(WsClient owner, CompanionClient.Status status);
        void onState(WsClient owner, boolean open);
    }

    // A live/standby handoff changes Listener without changing the audio connection.
    interface StoryEvents {
        void status(Object connection, CompanionClient.Status status);
        void packet(Object connection, byte[] pcm);
        void rejected(Object connection, String reason);
        void closed(Object connection);
    }
    StoryEvents storyEvents;
    private volatile Object storyConnection;
    private volatile CompanionClient.StoryCall storyOffer;
    private CompanionClient.StoryCall.Sequence storySequence = new CompanionClient.StoryCall.Sequence();

    private static final String WS_GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
    private static final int MAX_FRAME_LEN = 64 * 1024;
    private static final int DEFAULT_IDLE_TIMEOUT_MS = 8_000;

    private final String url;
    private final String authHeader;
    private final boolean hasToken;
    private volatile Object alertConnection;
    private volatile boolean alertReady;
    private final int idleTimeoutMs;
    private volatile Listener listener;
    private final SecureRandom rng = new SecureRandom();
    private final AtomicLong maskSeed;
    private final Object writeLock = new Object();

    private volatile boolean running = true;
    private volatile boolean open;
    private volatile long openedAfter;
    private volatile long editorRoute, searchRoute;
    private volatile PhonePrompt.Stream prompts = new PhonePrompt.Stream();
    private volatile Socket activeSocket;
    private volatile OutputStream activeOut;
    private OutputStream touchOut; // guarded by writeLock

    WsClient(String baseUrl, String token, String pin, Listener listener) {
        this(baseUrl, token, pin, DEFAULT_IDLE_TIMEOUT_MS, listener);
    }

    WsClient(String baseUrl, String token, String pin, int idleTimeoutMs, Listener listener) {
        this.url = baseUrl + "/api/ws";
        this.authHeader = CompanionClient.bearerHeader(token, pin);
        this.hasToken = token != null && !token.isEmpty();
        this.idleTimeoutMs = idleTimeoutMs;
        this.listener = listener;
        this.maskSeed = new AtomicLong(rng.nextLong());
    }

    boolean isOpen() {
        return open && running;
    }

    // A reconnect retains the WsClient object but not the old reader's queued snapshots.
    boolean currentStatus(CompanionClient.Status status) {
        return isOpen() && status.receipt > openedAfter;
    }

    void receiveStatus(CompanionClient.Status status, long frameAge) {
        alertReady = status.phoneAlert && frameAge >= 0 && frameAge <= 500;
        if (frameAge < 0 || frameAge > 500) {
            status.endedCallId = 0;
            status.gameCall = null;
            status.storyCall = null;
            status.gameMessages.clear();
            status.drive = null;
        }
        status.deliveryDelay = Math.max(0, frameAge);
        searchRoute = status.catalogSearch != null ? status.routeId : 0;
        editorRoute = status.textInput ? status.routeId : 0;
        status.phonePrompt = prompts.refresh(status.phonePrompt, status.receivedAt, frameAge);
        // A delayed frame is not an authoritative end. A regressive update
        // must not arm old controls, retire a live ACK or extend the deadline.
        if (frameAge < 0 || frameAge > 500) {
            storyOffer = null;
        } else if (!storySequence.accept(status.storyCall)) {
            status.storyCall = null;
            status.gameCall = null;
        } else {
            storyOffer = status.storyCall;
            if (storyEvents != null && isOpen()) storyEvents.status(storyConnection, status);
        }
        listener.onStatus(this, status);
    }

    boolean offers(Listener standby, PhonePrompt prompt) {
        return prompt != null && prompt == prompts.current && listener == standby && isOpen();
    }

    // Status changes retire the offer on the reader, before the UI queue.
    // A new socket must never inherit consent from a previous connection.
    Object alertOffer(Listener standby) {
        return isOpen() && listener == standby && alertReady ? alertConnection : null;
    }

    boolean sendPhoneAlert(Listener standby, Object connection, BooleanSupplier consent) {
        synchronized (writeLock) {
            if (connection == null || alertOffer(standby) != connection || !consent.getAsBoolean()
                    || alertOffer(standby) != connection) return false;
            return sendFrame(0x1, "{\"t\":\"phone_alert\"}".getBytes(StandardCharsets.US_ASCII)) == Delivery.SENT;
        }
    }

    // The reader retires the old offer before posting its UI callback.
    // Check again after waiting for any other writer. Never retry or fall back.
    boolean sendPrompt(Listener standby, PhonePrompt.Tap tap, BooleanSupplier active) {
        synchronized (writeLock) {
            if (tap == null || !offers(standby, tap.target) || !active.getAsBoolean()) return false;
            return sendFrame(0x1, tap.json.getBytes(StandardCharsets.UTF_8)) == Delivery.SENT;
        }
    }

    // A foreground change of mode can retain this subscription only for
    // the same authenticated host. Never transfer a legacy connection.
    boolean handoff(CompanionClient next, Listener target) {
        if (!running || next.authHeader == null || !next.authHeader.equals(authHeader)
                || !url.equals(next.base + "/api/ws")) return false;
        listener = target;
        return true;
    }

    void stop() {
        running = false;
        open = false;
        prompts.current = null;
        Socket s = activeSocket;
        if (s != null) {
            try { s.close(); } catch (IOException ignored) {}
        }
        synchronized (this) { notifyAll(); }
    }

    Delivery sendText(String json) {
        if (!open || !running) return Delivery.NOT_SENT;
        Delivery result = sendFrame(0x1, json.getBytes(StandardCharsets.UTF_8));
        if (result == Delivery.UNKNOWN) listener.onError(this, "delivery_unknown");
        return result;
    }

    // Check the reader's current offer under the write lock. A queued answer
    // or ACK must never reach a replacement socket or a newer call.
    boolean sendStoryCall(Object connection, CompanionClient.StoryCall call, String action,
                          BooleanSupplier fresh) {
        synchronized (writeLock) {
            if (connection == null || storyConnection != connection || !isOpen() || !fresh.getAsBoolean()) return false;
            String json;
            if (call == null) {
                if (!"ready".equals(action) && !"disabled".equals(action)) return false;
                json = "{\"t\":\"story_call\",\"action\":\"ready\",\"enabled\":" + "ready".equals(action) + "}";
            } else {
                CompanionClient.StoryCall offer = storyOffer;
                if (offer == null || offer.id != call.id) return false;
                if (!"audio_release".equals(action) && (!offer.matches(call) || !offer.permits(action))) return false;
                json = call.command(action);
                if (json == null) return false;
            }
            return sendFrame(0x1, json.getBytes(StandardCharsets.UTF_8)) == Delivery.SENT;
        }
    }

    // Replace a single filter. Never forward IME keystrokes or retry on a new socket.
    boolean sendSearch(CompanionClient.Status page, String draft, BooleanSupplier active) {
        if (!PhoneSession.validSearch(draft)) return false;
        synchronized (writeLock) {
            if (page.catalogSearch == null || page.routeId == 0 || !currentStatus(page)
                    || searchRoute != page.routeId || !active.getAsBoolean()) return false;
            String json = "{\"t\":\"catalog_search\",\"route_id\":" + page.routeId
                    + ",\"text\":\"" + draft.toUpperCase(java.util.Locale.ROOT) + "\"}";
            return sendFrame(0x1, json.getBytes(StandardCharsets.UTF_8)) == Delivery.SENT;
        }
    }

    // The server checks this exact card again on the title tick. Never
    // translate a delayed step into an unscoped Up/Down or retry it.
    void sendPreviewStep(CompanionClient.Status page, long ticket, boolean next, BooleanSupplier active) {
        synchronized (writeLock) {
            if (!currentStatus(page) || !active.getAsBoolean()) return;
            String json = "{\"t\":\"preview_step\",\"route_id\":" + page.routeId
                    + ",\"revision\":" + ticket + ",\"action\":\"" + (next ? "next" : "previous") + "\"}";
            sendFrame(0x1, json.getBytes(StandardCharsets.UTF_8));
        }
    }

    // Field edits belong to this connection and never fall back to HTTP.
    boolean sendEdit(long route, CompanionClient.Status previous, String json, BooleanSupplier active) {
        synchronized (writeLock) {
            if (route == 0 || !previous.textInput || previous.routeId != route
                    || !currentStatus(previous) || editorRoute != route || !active.getAsBoolean()) return false;
            return sendFrame(0x1, json.getBytes(StandardCharsets.UTF_8)) == Delivery.SENT;
        }
    }

    // Only a command known to have never reached write() may fall back to HTTP.
    boolean dispatch(String json) {
        return sendText(json) != Delivery.NOT_SENT;
    }

    boolean sendPhoneMotion(String json) {
        return open && running && dispatch(json);
    }

    // A reconnect keeps this WsClient but creates a new server-side pointer.
    // Only an unsent initial press may start an HTTP contact instead.
    boolean dispatchTouch(String json, boolean initial) {
        Delivery result;
        synchronized (writeLock) {
            if (!initial && (touchOut == null || touchOut != activeOut)) return true;
            result = sendFrame(0x1, json.getBytes(StandardCharsets.UTF_8));
            touchOut = result == Delivery.SENT ? activeOut : null;
        }
        if (result == Delivery.UNKNOWN) listener.onError(this, "delivery_unknown");
        return !initial || result != Delivery.NOT_SENT;
    }

    private int nextMask() {
        long z = maskSeed.addAndGet(0x9e3779b97f4a7c15L);
        z = (z ^ (z >>> 30)) * 0xbf58476d1ce4e5b9L;
        z = (z ^ (z >>> 27)) * 0x94d049bb133111ebL;
        return (int) (z ^ (z >>> 31));
    }

    private Delivery sendFrame(int opcode, byte[] payload) {
        if (payload.length > 8192) return Delivery.NOT_SENT;
        int m = nextMask();
        byte m0 = (byte) (m >>> 24);
        byte m1 = (byte) (m >>> 16);
        byte m2 = (byte) (m >>> 8);
        byte m3 = (byte) m;
        int headerLen = payload.length < 126 ? 6 : 8;
        byte[] frame = new byte[headerLen + payload.length];
        frame[0] = (byte) (0x80 | (opcode & 0x0F));
        int off;
        if (payload.length < 126) {
            frame[1] = (byte) (0x80 | payload.length);
            off = 2;
        } else {
            frame[1] = (byte) (0x80 | 126);
            frame[2] = (byte) ((payload.length >> 8) & 0xFF);
            frame[3] = (byte) (payload.length & 0xFF);
            off = 4;
        }
        frame[off] = m0;
        frame[off + 1] = m1;
        frame[off + 2] = m2;
        frame[off + 3] = m3;
        off += 4;
        for (int i = 0; i < payload.length; i++) {
            byte maskByte = (i & 3) == 0 ? m0 : (i & 3) == 1 ? m1 : (i & 3) == 2 ? m2 : m3;
            frame[off + i] = (byte) (payload[i] ^ maskByte);
        }
        synchronized (writeLock) {
            OutputStream out = activeOut;
            if (out == null || !open || !running) return Delivery.NOT_SENT;
            try {
                out.write(frame);
                out.flush();
                return Delivery.SENT;
            } catch (IOException e) {
                closeSocket();
                return Delivery.UNKNOWN;
            }
        }
    }

    private void closeSocket() {
        open = false;
        synchronized (writeLock) { activeOut = touchOut = null; }
        Socket s = activeSocket;
        if (s != null) {
            try { s.close(); } catch (IOException ignored) {}
        }
    }

    static String acceptKey(String clientKey) throws Exception {
        MessageDigest sha1 = MessageDigest.getInstance("SHA-1");
        byte[] digest = sha1.digest((clientKey + WS_GUID).getBytes(StandardCharsets.US_ASCII));
        return Base64.getEncoder().encodeToString(digest);
    }

    // A phone on Wi-Fi may receive several host updates together. Send at
    // most three empty pings around the next 400 ms PhoneComms heartbeat.
    // Pongs never renew a card, rewrite a tap or clear a driving probe.
    static final class CallProbe {
        private PhonePrompt watched;
        private long revision, next, stop;

        boolean tick(PhonePrompt call, long now) {
            if (call == null || call.isOffer() || call.remaining(now) <= 0) {
                watched = null;
                next = 0;
            } else if (watched != call || revision != call.revision()) {
                watched = call;
                revision = call.revision();
                next = now + 270;
                stop = now + 450;
            }
            if (next == 0 || now < next) return false;
            next = now + 65 > stop ? 0 : now + 65;
            return now <= stop;
        }

        int timeout(long now, int normal) {
            return next == 0 ? normal : (int) Math.max(1, Math.min(normal, next - now));
        }
    }

    // TCP can release entire old snapshots at once. Timing a frame from
    // its first byte cannot see that delay. After a driving gap, the game
    // echoes our ping in order, after snapshots it had already sent.
    static final class DriveProbe {
        private long deadline;
        private byte[] pending;

        int timeout(long now, int normal) {
            return deadline == 0 ? normal : (int) Math.max(1, Math.min(normal, deadline - now));
        }

        byte[] tick(long now, SecureRandom random) throws IOException {
            if (deadline == 0 || now < deadline) return null;
            if (pending != null) throw new IOException("Driving status ping timeout");
            pending = new byte[8];
            random.nextBytes(pending);
            deadline = now + 2000;
            return pending;
        }

        void pong(byte[] payload) {
            if (pending != null && Arrays.equals(payload, pending)) {
                pending = null;
                deadline = 0;
            }
        }

        void status(CompanionClient.Status status, long startedMs) {
            if (pending != null) {
                status.drive = null;
                return;
            }
            deadline = status.drive == null ? 0 : startedMs + status.drive.lifetime;
        }
    }

    private void checkDrive(DriveProbe drive, long now) throws IOException {
        byte[] ping = drive.tick(now, rng);
        if (ping != null && sendFrame(0x9, ping) != Delivery.SENT)
            throw new IOException("Driving status ping failed");
    }

    // A successful upgrade followed by an immediate close is still a failed session.
    static int reconnectDelay(int previous, long connectedMs) {
        if (connectedMs >= 5000) return 250;
        return Math.min(3000, Math.max(400, previous * 2));
    }

    @Override
    public void run() {
        int backoffMs = 0;
        while (running) {
            boolean announced = false;
            long connectedAt = 0;
            Socket connected = null;
            try (Socket raw = new Socket()) {
                activeSocket = raw;
                if (!running) return;
                HttpWire.Endpoint endpoint = new HttpWire.Endpoint(url);
                connected = endpoint.connect(raw);
                // Keep the raw socket for UI cancellation. Closing TLS can write close_notify.
                // Keep Endpoint.connect's 3500ms timeout active through the HTTP 101 handshake.
                byte[] nonce = new byte[16];
                rng.nextBytes(nonce);
                String wsKey = Base64.getEncoder().encodeToString(nonce);
                String expectedAccept = acceptKey(wsKey);

                OutputStream out = connected.getOutputStream();
                String handshake = "GET " + endpoint.path + " HTTP/1.1\r\n"
                        + "Host: " + endpoint.authority + "\r\n"
                        + "Upgrade: websocket\r\n"
                        + "Connection: Upgrade\r\n"
                        + (listener.wantsPreview() ? "X-iFruit-Preview: 1\r\n" : "")
                        + "Sec-WebSocket-Version: 13\r\n"
                        + "Sec-WebSocket-Key: " + wsKey + "\r\n"
                        + "Authorization: " + authHeader + "\r\n\r\n";
                out.write(handshake.getBytes(StandardCharsets.US_ASCII));
                out.flush();

                InputStream in = new BufferedInputStream(connected.getInputStream(), 8192);
                String status = HttpWire.readLineAscii(in);
                if (status == null || !status.startsWith("HTTP/1.1 101")) {
                    throw new IOException("WebSocket rejected");
                }
                String accept = null;
                String line;
                int total = status.length();
                while ((line = HttpWire.readLineAscii(in)) != null && !line.isEmpty()) {
                    total += line.length() + 2;
                    if (total > HttpWire.MAX_HEADERS) throw new IOException("Headers too large");
                    int colon = line.indexOf(':');
                    if (colon > 0 && "sec-websocket-accept".equalsIgnoreCase(line.substring(0, colon).trim())) {
                        accept = line.substring(colon + 1).trim();
                    }
                }
                if (line == null || !expectedAccept.equals(accept)) {
                    throw new IOException("Invalid WebSocket accept key");
                }

                synchronized (writeLock) { activeOut = out; }
                storyConnection = new Object();
                alertReady = false;
                alertConnection = endpoint.pinned() && hasToken ? new Object() : null;
                editorRoute = searchRoute = 0;
                openedAfter = CompanionClient.Status.latestReceipt();
                open = true;
                connectedAt = PhoneSound.nowMs();
                announced = true;
                listener.onState(this, true);

                boolean awaitingPong = false;
                DriveProbe drive = new DriveProbe();
                CallProbe calls = new CallProbe();
                while (running) {
                    long now = PhoneSound.nowMs();
                    checkDrive(drive, now);
                    int idleLimit = awaitingPong ? Math.min(5_000, idleTimeoutMs) : idleTimeoutMs;
                    // Call leases use elapsedRealtime, including time asleep.
                    // Drive deadlines use the frame reader's monotonic clock.
                    PhonePrompt card = prompts.current;
                    long callNow = card == null ? 0 : android.os.SystemClock.elapsedRealtime();
                    if (calls.tick(card, callNow) && sendFrame(0x9, new byte[0]) != Delivery.SENT)
                        throw new IOException("Call status ping failed");
                    int timeout = calls.timeout(callNow, drive.timeout(now, idleLimit));
                    connected.setSoTimeout(timeout);
                    int b0;
                    try {
                        b0 = in.read();
                    } catch (SocketTimeoutException idle) {
                        if (timeout < idleLimit) continue; // Recheck the driving deadline.
                        if (awaitingPong || sendFrame(0x9, new byte[0]) != Delivery.SENT) {
                            throw new IOException("WebSocket ping timeout");
                        }
                        awaitingPong = true;
                        continue;
                    }
                    if (b0 < 0) throw new EOFException();
                    // Age a cue from the first frame byte, excluding idle
                    // time but including a stalled body and UI dispatch.
                    long startedMs = PhoneSound.nowMs();
                    awaitingPong = false;
                    // Remainder of an in-progress frame must arrive promptly.
                    connected.setSoTimeout(drive.timeout(startedMs, 3_500));
                    int b1 = in.read();
                    if (b1 < 0) throw new EOFException();
                    if ((b0 & 0x70) != 0) throw new IOException("Unexpected WebSocket RSV bits");
                    int opcode = b0 & 0x0F;
                    boolean masked = (b1 & 0x80) != 0;
                    if (masked) throw new IOException("Unexpected masked server frame");
                    int len = b1 & 0x7F;
                    if (len == 126) {
                        byte[] ext = new byte[2];
                        HttpWire.readFully(in, ext, 2);
                        len = ((ext[0] & 0xFF) << 8) | (ext[1] & 0xFF);
                    } else if (len == 127) {
                        throw new IOException("Server frame too large");
                    }
                    if (opcode >= 0x8 && len > 125) throw new IOException("Control frame too large");
                    if (len > MAX_FRAME_LEN) throw new IOException("Server frame too large");
                    byte[] payload = new byte[len];
                    if (len > 0) HttpWire.readFully(in, payload, len);
                    // Check again even under a continuous backlog or if a
                    // frame straddled the deadline while we were reading it.
                    checkDrive(drive, PhoneSound.nowMs());
                    if (opcode == 0x1) {
                        handleText(new String(payload, StandardCharsets.UTF_8), startedMs, drive);
                    } else if (opcode == 0xA) {
                        drive.pong(payload);
                    } else if (opcode == 0x2 && payload.length >= 5
                            && payload[0] == 'I' && payload[1] == 'F' && payload[2] == 'P'
                            && payload[3] == 'V' && payload[4] == '1') {
                        listener.onPreview(this, payload);
                    } else if (opcode == 0x2 && storyEvents != null && payload.length >= 12
                            && payload[0] == 'I' && payload[1] == 'F' && payload[2] == 'C'
                            && payload[3] == 'A') {
                        storyEvents.packet(storyConnection, payload);
                    } else if (opcode == 0x9) {
                        sendFrame(0xA, payload);
                    } else if (opcode == 0x8) {
                        break;
                    }
                }
            } catch (SocketTimeoutException ignored) {
            } catch (Exception ignored) {
            } finally {
                if (connected != null) {
                    try { connected.close(); } catch (IOException ignored) {}
                }
                open = false;
                alertConnection = null;
                prompts = new PhonePrompt.Stream();
                storyOffer = null;
                storySequence = new CompanionClient.StoryCall.Sequence();
                if (storyEvents != null && announced) storyEvents.closed(storyConnection);
                storyConnection = null;
                synchronized (writeLock) { activeOut = touchOut = null; }
                activeSocket = null;
                if (running) {
                    if (announced) listener.onState(this, false);
                    else listener.onConnectFailed(this);
                }
            }
            if (!running) return;
            backoffMs = reconnectDelay(backoffMs, announced ? PhoneSound.nowMs() - connectedAt : 0);
            synchronized (this) {
                if (!running) return;
                try { wait(backoffMs); } catch (InterruptedException e) { return; }
            }

        }
    }

    private void handleText(String text, long startedMs, DriveProbe drive) {
        try {
            JSONObject obj = new JSONObject(text);
            if ("status".equals(obj.optString("t", ""))) {
                CompanionClient.Status status = CompanionClient.parseStatus(obj);
                drive.status(status, startedMs);
                receiveStatus(status, PhoneSound.nowMs() - startedMs);
            } else if ("gps".equals(obj.opt("t"))) {
                listener.onGps(this, obj, startedMs);
            } else if ("phone_sound".equals(obj.opt("t"))) {
                PhoneSound sound = PhoneSound.from(obj.opt("id"), obj.opt("cue"), startedMs,
                        obj.opt("confirmed_touch"));
                if (sound != null) listener.onSound(this, sound);
            } else if ("phone_voice".equals(obj.opt("t"))) {
                PhoneSound voice = PhoneSound.voice(obj.opt("id"), obj.opt("line"), obj.opt("volume"), startedMs);
                if (voice != null) listener.onSound(this, voice);
            } else if ("phone_ring_stop".equals(obj.opt("t"))) {
                PhoneSound stop = PhoneSound.stopRing(obj.opt("id"), startedMs);
                if (stop != null) listener.onSound(this, stop);
            } else if ("weapon_hit".equals(obj.opt("t"))) {
                double strength = obj.optDouble("strength", 0.5);
                float clamped = Double.isFinite(strength) ? (float) Math.max(0.0, Math.min(1.0, strength)) : 0.5f;
                listener.onWeaponHit(this, clamped);
            } else if ("error".equals(obj.optString("t", ""))) {
                String reason = obj.optString("error", "declined");
                // A scroll can replace the page before the same finger lifts.
                // Refresh the route without reporting the whole swipe as failed.
                if (storyEvents != null && "story_call".equals(obj.opt("command")))
                    storyEvents.rejected(storyConnection, reason);
                else if ("stale_route".equals(reason) && "touch".equals(obj.opt("command")))
                    listener.onStaleTouch(this);
                else listener.onError(this, reason);
            }
        } catch (Exception ignored) {}
    }
}
