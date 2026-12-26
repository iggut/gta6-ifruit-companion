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
import java.util.concurrent.atomic.AtomicLong;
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

    final String base, token, pin, authHeader;

    CompanionClient(String base, String token, String pin, boolean legacyQuery) {
        this.base = base;
        this.token = token;
        this.pin = pin;
        authHeader = legacyQuery ? null : bearerHeader(token, pin);
    }

    /** A transient game notification. Never interpret mod text as markup or a command. */
    static final class Notice {
        final int id, remainingMs;
        final String name, body;
        final boolean call;

        private Notice(int id, int remainingMs, String name, String body, boolean call) {
            this.id = id;
            this.remainingMs = remainingMs;
            this.name = name;
            this.body = body;
            this.call = call;
        }

        static Notice parse(JSONObject value) {
            if (value == null) return null;
            return from(value.opt("id"), value.opt("remaining_ms"), value.opt("kind"),
                    value.opt("name"), value.opt("body"));
        }

        static String plain(Object value, int limit) {
            if (!(value instanceof String)) return "";
            String s = (String)value;
            if (s.length() > limit) return "";
            StringBuilder text = new StringBuilder(s.length());
            for (int i = 0; i < s.length();) {
                int cp = s.codePointAt(i);
                i += Character.charCount(cp);
                int type = Character.getType(cp);
                if (type == Character.FORMAT || type == Character.SURROGATE) continue;
                text.appendCodePoint(Character.isISOControl(cp) || Character.isWhitespace(cp) ? ' ' : cp);
            }
            return text.toString().trim();
        }

        static Notice from(Object id, Object ms, Object kind, Object sender, Object message) {
            if (!(id instanceof Integer) || (int)id < 1 || !(ms instanceof Integer)
                    || (int)ms < 1 || (int)ms > 10_000) return null;
            // A title ringtone carries neither an identity nor a direction.
            if ("ring".equals(kind))
                return new Notice((int)id, (int)ms, "iFruit", "Ringing…", true);
            boolean call = "call".equals(kind);
            if (!call && !"notice".equals(kind) && !"sms".equals(kind)) return null;
            String name = plain(sender, 128);
            String body = call ? "Incoming call" : plain(message, 512);
            if (name.isEmpty() || body.isEmpty()) return null;
            return new Notice((int)id, (int)ms, name, body, call);
        }
    }

    public static final class Status {
        // Order HTTP and socket snapshots at receipt, before either can
        // wait on the UI queue. Several can arrive in the same millisecond.
        private static final AtomicLong receipts = new AtomicLong();
        static long latestReceipt() { return receipts.get(); }
        final long receipt = receipts.incrementAndGet();
        long receivedAt;

        public boolean unlocked;
        public boolean stowing;
        public boolean phoneVisible;
        public boolean gameHooked;
        public boolean viewer = true; // Older servers omit the subscription flag.
        public boolean batchInput;
        public boolean ws;
        boolean standbyNotices, promptPresent, callHandoff;
        int endedCallId;
        Notice notice;
        PhonePrompt phonePrompt;
        public boolean config;
        public boolean headerAuth;
        public boolean touch;
        public boolean viewOnly;
        public boolean menuTouch;
        public boolean tapSelect;
        public boolean swipePages;
        public boolean backOnly;
        boolean keyCapture;
        public boolean landscape;
        public boolean managedApp;
        boolean textInput, textClear;
        static final int APP_BUTTONS = 1, APP_WHEEL = 2, APP_ROTATE = 4;
        int appControls;
        public boolean scopedInput;
        public boolean frameRoutes;
        public long routeId;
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

        boolean nativeControls() { return !viewOnly && !menuTouch && !managedApp; }

        private boolean plainMessage() {
            return standbyNotices && viewer && !stowing
                    && !viewOnly && !backOnly && !camera && !promptPresent
                    && notice != null && !notice.call;
        }

        boolean waitingMessage() { return !gameHooked && !phoneVisible && plainMessage(); }

        boolean liveMessage() { return gameHooked && phoneVisible && plainMessage(); }

        boolean directional() { return managedApp || (menuTouch && tapSelect); }

        long inputRoute() { return scopedInput || managedApp ? routeId : 0L; }

        static int parseAppControls(Object value) {
            if (!(value instanceof Integer || value instanceof Long)) return 0;
            long bits = ((Number)value).longValue();
            return (bits & ~(APP_BUTTONS | APP_WHEEL | APP_ROTATE)) == 0 ? (int)bits : 0;
        }

        boolean supportsAppKey(String key) {
            switch (key) {
                case "APP_FIRST": case "APP_SECOND": return (appControls & APP_BUTTONS) != 0;
                case "APP_WHEEL_UP": case "APP_WHEEL_DOWN": return (appControls & APP_WHEEL) != 0;
                case "APP_PORTRAIT": return (appControls & APP_ROTATE) != 0 && landscape;
                case "APP_LANDSCAPE": return (appControls & APP_ROTATE) != 0 && !landscape;
                default: return false;
            }
        }

        void normalizeControls() {
            // Only a protected native phone may yield video to a standby call.
            // Check conflicts before clearing any of the other control flags.
            callHandoff &= standbyNotices && headerAuth && ws && batchInput && gameHooked
                    && viewer && phoneVisible && viewOnly && scopedInput && frameRoutes
                    && routeId > 0 && routeId <= 0xffff_ffffL && !promptPresent && !stowing
                    && !touch && !camera && !textInput && !textClear && !menuTouch && !managedApp
                    && !tapSelect && !backOnly && !swipePages && !landscape && appControls == 0;
            // A focused app field is separate from ordinary touch and buttons.
            textInput &= ws && batchInput && gameHooked && viewer && phoneVisible && viewOnly
                    && frameRoutes && scopedInput && routeId > 0 && routeId <= 0xffff_ffffL
                    && !camera && !stowing && !touch && !menuTouch && !managedApp
                    && !tapSelect && !backOnly && !promptPresent && !swipePages && appControls == 0;
            textClear &= textInput;
            // Conflicting app modes must never fall back to game controls.
            if ((menuTouch && !touch) || (managedApp && touch)) viewOnly = true;
            if (backOnly && (!menuTouch || !frameRoutes || tapSelect)) viewOnly = true;
            if (frameRoutes && !scopedInput) viewOnly = true;
            if (scopedInput && (routeId < 1 || routeId > 0xffff_ffffL)) viewOnly = true;
            // Check conflicting camera/mode reports before clearing their flags.
            boolean currentPage = frameRoutes && scopedInput && phoneVisible && viewer
                    && !stowing && !camera && !viewOnly && !backOnly;
            // Paging describes an existing menu gesture. It never grants buttons
            // and can coexist with tap-to-select on a paged list.
            swipePages &= currentPage && menuTouch && touch && !managedApp && appControls == 0;
            if (!currentPage || (!managedApp && !(menuTouch && !tapSelect))) appControls = 0;
            if (viewOnly) touch = menuTouch = managedApp = false;
            if (!menuTouch) tapSelect = backOnly = false;
            keyCapture &= backOnly && !camera && !stowing && phoneVisible && viewer;
            landscape &= frameRoutes && scopedInput && routeId > 0 && routeId <= 0xffff_ffffL
                    && phoneVisible && !stowing && !nativeControls();
            if (!nativeControls()) camera = false;
        }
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

    private String url(String path, String extra) {
        if (authHeader != null) return base + path + (extra == null ? "" : "?" + extra);
        // Query-only FruitBowl is an explicit per-pairing choice. Never downgrade on a 401.
        StringBuilder u = new StringBuilder(base.length() + path.length() + 96);
        u.append(base).append(path).append("?t=").append(enc(token));
        if (pin != null && !pin.isEmpty()) u.append("&pin=").append(enc(pin));
        if (extra != null && !extra.isEmpty()) u.append('&').append(extra);
        return u.toString();
    }

    static String bearerHeader(String token, String pin) {
        String t = token == null ? "" : token;
        String p = pin == null ? "" : pin;
        if (!validCredential(t) || !validCredential(p))
            throw new IllegalArgumentException("Invalid pairing characters");
        return "Bearer " + t + ":" + p;
    }

    static boolean validCredential(String value) {
        for (int i = 0; i < value.length(); i++) {
            char c = value.charAt(i);
            if (c <= 32 || c >= 127 || c == ':') return false;
        }
        return true;
    }

    private String execute(KeepAliveConn conn, String urlStr, String method, boolean measureRtt) throws Exception {
        long t0 = System.nanoTime();
        String body = conn.request(urlStr, method, authHeader);
        if (measureRtt) {
            lastRttMs = (System.nanoTime() - t0) / 1_000_000L;
        }
        return body;
    }

    static Status parseStatus(JSONObject o) {
        Status s = new Status();
        s.receivedAt = android.os.SystemClock.elapsedRealtime();
        s.unlocked = o.optBoolean("unlocked", false);
        s.stowing = o.optBoolean("stowing", false);
        s.phoneVisible = o.optBoolean("phone_visible", false);
        s.gameHooked = o.optBoolean("game_hooked", false);
        s.viewer = o.optBoolean("viewer", true);
        s.batchInput = o.optBoolean("batch_input", false);
        s.ws = o.optBoolean("ws", false);
        s.standbyNotices = s.ws && Boolean.TRUE.equals(o.opt("standby_notices"));
        s.callHandoff = Boolean.TRUE.equals(o.opt("call_handoff"));
        if (s.standbyNotices) {
            Object ended = o.opt("ended_call_id");
            if (ended instanceof Integer && (int)ended > 0) s.endedCallId = (int)ended;
            s.notice = Notice.parse(o.optJSONObject("notice"));
            s.promptPresent = !o.isNull("phone_call") || !o.isNull("phone_offer");
            // Never let an overlapping text offer act through a call, even
            // if the call was malformed or has only a non-interactive preview.
            if (!o.isNull("phone_call")) {
                JSONObject call = o.optJSONObject("phone_call");
                if (call != null) s.phonePrompt = PhonePrompt.call(call.opt("id"), call.opt("revision"),
                        call.opt("phase"), call.opt("name"), call.opt("remaining_ms"));
            } else if (s.notice == null || !s.notice.call) {
                JSONObject offer = o.optJSONObject("phone_offer");
                if (offer != null) s.phonePrompt = PhonePrompt.offer(offer.opt("id"), offer.opt("revision"),
                        offer.opt("app"), offer.opt("name"), offer.opt("body"),
                        offer.opt("seconds"), offer.opt("remaining_ms"));
            }
        }
        s.config = o.optBoolean("config", false);
        s.headerAuth = o.optBoolean("header_auth", false);
        s.viewOnly = o.optBoolean("view_only", false);
        s.touch = o.optBoolean("touch", false);
        s.menuTouch = o.optBoolean("menu_touch", false);
        s.tapSelect = o.optBoolean("tap_select", false);
        s.swipePages = Boolean.TRUE.equals(o.opt("swipe_pages"));
        s.backOnly = o.optBoolean("back_only", false);
        s.keyCapture = o.optBoolean("key_capture", false);
        s.landscape = Boolean.TRUE.equals(o.opt("landscape"));
        s.textInput = Boolean.TRUE.equals(o.opt("text_input"));
        s.textClear = Boolean.TRUE.equals(o.opt("text_clear"));
        s.managedApp = o.optBoolean("managed_app", false);
        s.appControls = Status.parseAppControls(o.opt("app_controls"));
        s.scopedInput = o.optBoolean("scoped_input", false);
        s.frameRoutes = o.optBoolean("frame_routes", false);
        s.routeId = o.optLong("route_id", 0L);
        // optLong would silently truncate a fractional route.
        if (s.scopedInput && !(o.opt("route_id") instanceof Integer || o.opt("route_id") instanceof Long)) {
            s.routeId = 0;
        }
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
        s.normalizeControls();
        s.width = o.optInt("width", 0);
        s.height = o.optInt("height", 0);
        s.frames = o.optInt("frames", 0);
        return s;
    }

    static JSONObject redeem(String base, String code) throws Exception {
        if (!code.matches("[0-9a-f]{32}")) throw new IOException("Invalid pairing code");
        KeepAliveConn exchange = new KeepAliveConn();
        try {
            String reply = exchange.request(base + "/pair", "POST", "Pair " + code);
            return new JSONObject(reply);
        } finally {
            exchange.close();
        }
    }

    Status status() throws Exception {
        String body = execute(STATUS_CONN, url("/api/status", null), "GET", true);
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
    String config(Integer fps, Integer quality) throws Exception {
        StringBuilder extra = new StringBuilder();
        if (fps != null) extra.append("fps=").append(fps);
        if (quality != null) {
            if (extra.length() > 0) extra.append('&');
            extra.append("quality=").append(quality);
        }
        return execute(CONTROL_CONN, url("/api/config", extra.length() == 0 ? null : extra.toString()), "POST", false);
    }

    String unlock() throws Exception {
        return execute(CONTROL_CONN, url("/api/unlock", null), "POST", true);
    }

    String lock() throws Exception {
        return execute(CONTROL_CONN, url("/api/lock", null), "POST", true);
    }

    String resync() throws Exception {
        return execute(CONTROL_CONN, url("/api/resync", null), "POST", false);
    }

    String input(String btn, int ms) throws Exception {
        return input(btn, ms, 0L);
    }

    private static void checkAppRoute(String button, long routeId) {
        if (button.startsWith("APP_") && (routeId < 1 || routeId > 0xffff_ffffL))
            throw new IllegalArgumentException("App command needs a page");
    }

    String input(String btn, int ms, long routeId) throws Exception {
        checkAppRoute(btn, routeId);
        String extra = "btn=" + enc(btn) + "&ms=" + ms + (routeId == 0 ? "" : "&route_id=" + routeId);
        return execute(CONTROL_CONN, url("/api/input", extra), "POST", true);
    }

    static String inputJson(String btn, int ms, long routeId) {
        checkAppRoute(btn, routeId);
        return "{\"t\":\"input\",\"btn\":\"" + btn + "\",\"ms\":" + ms
                + (routeId == 0 ? "" : ",\"route_id\":" + routeId) + "}";
    }

    static String inputSeqJson(List<String> keys, int ms, boolean replace, long routeId) {
        return "{\"t\":\"seq\",\"keys\":[\"" + String.join("\",\"", keys) + "\"],\"ms\":" + ms
                + (replace ? ",\"replace\":1" : "") + (routeId == 0 ? "" : ",\"route_id\":" + routeId) + "}";
    }

    String inputSeq(List<String> keys, int ms, boolean replace, long routeId) throws Exception {
        String extra = "keys=" + enc(String.join(",", keys)) + "&ms=" + ms + (replace ? "&replace=1" : "")
                + (routeId == 0 ? "" : "&route_id=" + routeId);
        return execute(CONTROL_CONN, url("/api/input/seq", extra), "POST", true);
    }

    /** Positional touch for the PengVIn phone touch layer. x,y are normalized 0..1 on the 512x1024 screen. */
    static String touchJson(float x, float y, boolean down, boolean cancel, long heldMs, long routeId) {
        return String.format(Locale.US, "{\"t\":\"touch\",\"x\":%.4f,\"y\":%.4f,\"down\":%d%s%s}",
                x, y, down ? 1 : 0, cancel ? ",\"cancel\":1" :
                !down && heldMs > 0 ? ",\"held_ms\":" + heldMs : "",
                routeId == 0 ? "" : ",\"route_id\":" + routeId);
    }

    static String touchQuery(float x, float y, boolean down, boolean cancel, long heldMs, long routeId) {
        String extra = String.format(Locale.US, "x=%.4f&y=%.4f&down=%d", x, y, down ? 1 : 0);
        if (cancel) extra += "&cancel=1";
        else if (!down && heldMs > 0) extra += "&held_ms=" + heldMs;
        if (routeId != 0) extra += "&route_id=" + routeId;
        return extra;
    }

    String touch(float x, float y, boolean down, boolean cancel, long heldMs, long routeId) throws Exception {
        return execute(CONTROL_CONN, url("/api/touch", touchQuery(x, y, down, cancel, heldMs, routeId)), "POST", false);
    }

    static String lookJson(float dx, float dy, long routeId) {
        return String.format(Locale.US, "{\"t\":\"look\",\"dx\":%.2f,\"dy\":%.2f%s}", dx, dy,
                routeId == 0 ? "" : ",\"route_id\":" + routeId);
    }

    /** Gyro aiming in the phone camera: moves the host look mouse by dx,dy counts. */
    String look(float dx, float dy, long routeId) throws Exception {
        String extra = String.format(Locale.US, "dx=%.2f&dy=%.2f", dx, dy)
                + (routeId == 0 ? "" : "&route_id=" + routeId);
        return execute(LOOK_CONN, url("/api/look", extra), "POST", false);
    }

    /** FruitBowl takes a virtual right-stick position, with positive Y pointing up. */
    String fruitBowlAim(float dx, float dy) throws Exception {
        float rx = Math.max(-1f, Math.min(1f, dx / 12f));
        float ry = dy == 0f ? 0f : Math.max(-1f, Math.min(1f, -dy / 12f));
        String extra = String.format(Locale.US, "rx=%.3f&ry=%.3f", rx, ry);
        return execute(LOOK_CONN, url("/api/aim", extra), "POST", false);
    }

    String fruitBowlCameraAction(String action, long routeId) throws Exception {
        switch (action) {
            case "take": return input("X", 150, routeId);
            case "selfie": return input("R3", 110, routeId);
            case "light": return input("LB", 110, routeId);
            case "zoom_in": return input("UP", 140, routeId);
            case "zoom_out": return input("DOWN", 140, routeId);
            case "exit": return input("B", 60, routeId);
            default: throw new IllegalArgumentException("Unknown camera action");
        }
    }

    static String cameraJson(String action, long routeId) {
        return "{\"t\":\"camera\",\"action\":\"" + action + "\""
                + (routeId == 0 ? "" : ",\"route_id\":" + routeId) + "}";
    }

    /** Phone camera button: take, selfie, light, zoom_in, zoom_out, exit. */
    String cameraAction(String action, long routeId) throws Exception {
        String extra = "action=" + enc(action) + (routeId == 0 ? "" : "&route_id=" + routeId);
        return execute(CONTROL_CONN, url("/api/camera", extra), "POST", false);
    }

    String streamUrl() {
        return url("/stream", null);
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
