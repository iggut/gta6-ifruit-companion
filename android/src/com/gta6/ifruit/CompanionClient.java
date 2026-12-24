package com.gta6.ifruit;

import org.json.JSONException;
import org.json.JSONObject;

import java.io.BufferedInputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.net.Socket;
import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.atomic.AtomicReference;

/**
 * Low-latency persistent HTTP/1.1 Keep-Alive client for the iFruit Companion API
 * (PengVIn native mod via the shared host relay, or Vodka/FruitBowl).
 *
 * Keeps separate control and status connections so periodic status polling never stalls
 * touch inputs or navigation sequences.
 */
public final class CompanionClient {
    private static final KeepAliveConn CONTROL_CONN = new KeepAliveConn();
    private static final KeepAliveConn STATUS_CONN = new KeepAliveConn();
    private static final KeepAliveConn LOOK_CONN = new KeepAliveConn();
    private static volatile long lastRttMs = -1;

    private CompanionClient() {}

    public static final class Status {
        public boolean unlocked;
        public boolean stowing;
        public boolean phoneVisible;
        public boolean gameHooked;
        public boolean batchInput;
        public boolean ws;
        public boolean config;
        public boolean headerAuth;
        public boolean touch;
        public boolean camera;
        public boolean thirdPersonPhone;
        public boolean firstPerson;
        public int streamFps;
        public int jpegQuality;
        public String version = "";
        public String app = "";
        public String mode = "";
        public int width;
        public int height;
        public int frames;
    }

    public static long lastRttMs() {
        return lastRttMs;
    }

    public static void closeAll() {
        CONTROL_CONN.close();
        STATUS_CONN.close();
        LOOK_CONN.close();
    }

    public static String enc(String s) {
        try {
            return URLEncoder.encode(s == null ? "" : s, "UTF-8");
        } catch (Exception e) {
            return s == null ? "" : s;
        }
    }

    private static String q(String base, String path, String token, String pin, String extra) {
        StringBuilder u = new StringBuilder(base.length() + path.length() + 96);
        u.append(base).append(path).append("?t=").append(enc(token));
        if (pin != null && !pin.isEmpty()) u.append("&pin=").append(enc(pin));
        if (extra != null && !extra.isEmpty()) u.append('&').append(extra);
        return u.toString();
    }

    static String bearerHeader(String token, String pin) {
        String t = token == null ? "" : token;
        String p = pin == null ? "" : pin;
        return "Bearer " + t + ":" + p;
    }

    private static String execute(KeepAliveConn conn, String urlStr, String method, boolean measureRtt) throws Exception {
        return execute(conn, urlStr, method, measureRtt, null);
    }

    private static String execute(KeepAliveConn conn, String urlStr, String method, boolean measureRtt, String authHeader) throws Exception {
        long t0 = System.nanoTime();
        String body = conn.request(urlStr, method, authHeader);
        if (measureRtt) {
            lastRttMs = (System.nanoTime() - t0) / 1_000_000L;
        }
        return body;
    }

    static Status parseStatus(JSONObject o) {
        Status s = new Status();
        s.unlocked = o.optBoolean("unlocked", false);
        s.stowing = o.optBoolean("stowing", false);
        s.phoneVisible = o.optBoolean("phone_visible", false);
        s.gameHooked = o.optBoolean("game_hooked", false);
        s.batchInput = o.optBoolean("batch_input", false);
        s.ws = o.optBoolean("ws", false);
        s.config = o.optBoolean("config", false);
        s.headerAuth = o.optBoolean("header_auth", false);
        s.touch = o.optBoolean("touch", false);
        s.camera = o.optBoolean("camera", false) || "camera".equals(o.optString("mode", ""));
        s.thirdPersonPhone = o.optBoolean("third_person_phone", false);
        s.firstPerson = o.optBoolean("first_person", false);
        s.streamFps = o.optInt("stream_fps", 0);
        s.jpegQuality = o.optInt("jpeg_quality", 62);
        s.version = o.optString("version", "");
        s.app = o.optString("app", "");
        s.mode = o.optString("mode", "");
        if (!s.batchInput && s.phoneVisible && s.unlocked) {
            s.camera |= "camera".equals(s.app) || "waink".equals(s.app) || "waink".equals(s.mode);
        }
        s.width = o.optInt("width", 0);
        s.height = o.optInt("height", 0);
        s.frames = o.optInt("frames", 0);
        return s;
    }

    public static Status status(String base, String token, String pin) throws Exception {
        String body = execute(STATUS_CONN, q(base, "/api/status", token, pin, null), "GET", true);
        JSONObject o;
        try {
            o = new JSONObject(body);
        } catch (JSONException invalid) {
            // Parser diagnostics can echo a response containing pairing details.
            throw new IOException("Invalid status from companion");
        }
        return parseStatus(o);
    }

    /** Updates live capture FPS and JPEG quality on backends that advertise `config: true`. */
    public static String config(String base, String token, String pin, Integer fps, Integer quality) throws Exception {
        StringBuilder extra = new StringBuilder();
        if (fps != null) extra.append("fps=").append(fps);
        if (quality != null) {
            if (extra.length() > 0) extra.append('&');
            extra.append("quality=").append(quality);
        }
        String url = base + "/api/config" + (extra.length() > 0 ? "?" + extra : "");
        return execute(CONTROL_CONN, url, "POST", false, bearerHeader(token, pin));
    }

    public static String unlock(String base, String token, String pin) throws Exception {
        return execute(CONTROL_CONN, q(base, "/api/unlock", token, pin, null), "POST", true);
    }

    public static String lock(String base, String token, String pin) throws Exception {
        return execute(CONTROL_CONN, q(base, "/api/lock", token, pin, null), "POST", true);
    }

    public static String resync(String base, String token, String pin) throws Exception {
        return execute(CONTROL_CONN, q(base, "/api/resync", token, pin, null), "POST", false);
    }

    public static String input(String base, String token, String pin, String btn, int ms) throws Exception {
        return input(base, token, pin, btn, ms, false);
    }

    public static String input(String base, String token, String pin, String btn, int ms, boolean replace) throws Exception {
        String extra = "btn=" + enc(btn) + "&ms=" + ms + (replace ? "&replace=1" : "");
        return execute(CONTROL_CONN, q(base, "/api/input", token, pin, extra), "POST", true);
    }

    public static String inputSeq(String base, String token, String pin, List<String> keys, int ms, boolean replace) throws Exception {
        StringBuilder joined = new StringBuilder();
        for (int i = 0; i < keys.size(); i++) {
            if (i > 0) joined.append(',');
            joined.append(keys.get(i));
        }
        String extra = "keys=" + enc(joined.toString()) + "&ms=" + ms + (replace ? "&replace=1" : "");
        return execute(CONTROL_CONN, q(base, "/api/input/seq", token, pin, extra), "POST", true);
    }

    /** Positional touch for the PengVIn phone touch layer. x,y are normalized 0..1 on the 512x1024 screen. */
    public static String touch(String base, String token, String pin, float x, float y, boolean down) throws Exception {
        String extra = String.format(Locale.US, "x=%.4f&y=%.4f&down=%d", x, y, down ? 1 : 0);
        return execute(CONTROL_CONN, q(base, "/api/touch", token, pin, extra), "POST", false);
    }

    /** Gyro aiming in the phone camera: moves the host look mouse by dx,dy counts. */
    public static String look(String base, String token, String pin, float dx, float dy) throws Exception {
        String extra = String.format(Locale.US, "dx=%.2f&dy=%.2f", dx, dy);
        return execute(LOOK_CONN, q(base, "/api/look", token, pin, extra), "POST", false);
    }

    /** FruitBowl takes a virtual right-stick position, with positive Y pointing up. */
    static String fruitBowlAim(String base, String token, String pin, float dx, float dy) throws Exception {
        float rx = Math.max(-1f, Math.min(1f, dx / 12f));
        float ry = dy == 0f ? 0f : Math.max(-1f, Math.min(1f, -dy / 12f));
        String extra = String.format(Locale.US, "rx=%.3f&ry=%.3f", rx, ry);
        return execute(LOOK_CONN, q(base, "/api/aim", token, pin, extra), "POST", false);
    }

    static String fruitBowlCameraAction(String base, String token, String pin, String action) throws Exception {
        switch (action) {
            case "take": return input(base, token, pin, "X", 150);
            case "selfie": return input(base, token, pin, "R3", 110);
            case "light": return input(base, token, pin, "LB", 110);
            case "zoom_in": return input(base, token, pin, "UP", 140);
            case "zoom_out": return input(base, token, pin, "DOWN", 140);
            case "exit": return input(base, token, pin, "B", 60);
            default: throw new IllegalArgumentException("Unknown camera action");
        }
    }

    /** Phone camera button: take, selfie, light, zoom_in, zoom_out, exit. */
    public static String cameraAction(String base, String token, String pin, String action) throws Exception {
        return execute(CONTROL_CONN, q(base, "/api/camera", token, pin, "action=" + enc(action)), "POST", false);
    }

    public static String streamUrl(String base, String token, String pin) {
        return q(base, "/stream", token, pin, null);
    }

    // ---------------------------------------------------------------- HTTP/1.1 Keep-Alive socket

    public static final class HttpException extends IOException {
        private static final long serialVersionUID = 1L;
        public final int code;

        HttpException(int code) {
            super(code == 401 || code == 403 ? "Check your token and PIN" : "HTTP " + code);
            this.code = code;
        }
    }

    private static final class KeepAliveConn {
        // Reconnect before the relay's 15s idle timeout without replaying a tap.
        private static final long IDLE_NS = 10_000_000_000L;
        private final AtomicReference<Socket> socket = new AtomicReference<>();
        private BufferedInputStream in;
        private OutputStream out;
        private String hostKey;
        private long lastResponseNs;

        // Activity teardown must be able to interrupt a blocked request without acquiring its lock.
        void close() {
            Socket raw = socket.getAndSet(null);
            if (raw != null) {
                try { raw.close(); } catch (IOException ignored) {}
            }
        }

        synchronized String request(String urlStr, String method, String authHeader) throws IOException {
            HttpWire.Endpoint endpoint = new HttpWire.Endpoint(urlStr);
            String request = method + " " + endpoint.path + " HTTP/1.1\r\n"
                    + "Host: " + endpoint.authority + "\r\n"
                    + (authHeader != null ? "Authorization: " + authHeader + "\r\n" : "")
                    + "Connection: keep-alive\r\nContent-Length: 0\r\n\r\n";
            while (true) {
                Socket raw = socket.get();
                boolean reuse = raw != null && endpoint.key.equals(hostKey)
                        && System.nanoTime() - lastResponseNs < IDLE_NS;
                try {
                    if (!reuse) {
                        close();
                        raw = new Socket();
                        socket.set(raw);
                        Socket connected = endpoint.connect(raw);
                        in = new BufferedInputStream(connected.getInputStream(), 8192);
                        out = connected.getOutputStream();
                        hostKey = endpoint.key;
                    }
                    out.write(request.getBytes(StandardCharsets.US_ASCII));
                    out.flush();
                    HttpWire.Response response = HttpWire.readResponse(in);
                    if (response.code < 200 || response.code >= 300) {
                        throw new HttpException(response.code);
                    }
                    String body = response.readBody(in);
                    lastResponseNs = System.nanoTime();
                    if (response.closeAfter) close();
                    return body;
                } catch (IOException e) {
                    boolean cancelled = socket.get() != raw;
                    close();
                    // The game may already have processed a POST even if no reply arrived.
                    if (!reuse || cancelled || !"GET".equals(method) || e instanceof HttpException) throw e;
                }
            }
        }
    }
}
