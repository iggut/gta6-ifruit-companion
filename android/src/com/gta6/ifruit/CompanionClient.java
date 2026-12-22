package com.gta6.ifruit;

import android.os.SystemClock;

import org.json.JSONObject;

import java.io.BufferedInputStream;
import java.io.ByteArrayOutputStream;
import java.io.EOFException;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.URL;
import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.Locale;

import javax.net.ssl.SSLSocketFactory;

/**
 * Low-latency persistent HTTP/1.1 Keep-Alive client for the iFruit Companion API
 * (PengVIn native mod via the shared host relay, or Vodka/FruitBowl).
 *
 * Keeps separate control and status connections so periodic status polling never stalls
 * touch inputs or navigation sequences.
 */
public final class CompanionClient {
    private static final int CONNECT_TIMEOUT_MS = 3000;
    private static final int READ_TIMEOUT_MS = 3500;

    private static final KeepAliveConn CONTROL_CONN = new KeepAliveConn();
    private static final KeepAliveConn STATUS_CONN = new KeepAliveConn();
    private static volatile long lastRttMs = -1;

    private CompanionClient() {}

    public static final class Status {
        public boolean unlocked;
        public boolean phoneVisible;
        public boolean gameHooked;
        public boolean batchInput;
        public boolean thirdPersonPhone;
        public boolean firstPerson;
        public int streamFps;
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

    private static String execute(KeepAliveConn conn, String urlStr, String method, boolean measureRtt) throws Exception {
        long t0 = SystemClock.elapsedRealtime();
        String body = conn.request(urlStr, method);
        if (measureRtt) {
            lastRttMs = Math.max(0, SystemClock.elapsedRealtime() - t0);
        }
        return body;
    }

    public static Status status(String base, String token, String pin) throws Exception {
        String body = execute(STATUS_CONN, q(base, "/api/status", token, pin, null), "GET", true);
        JSONObject o = new JSONObject(body);
        Status s = new Status();
        s.unlocked = o.optBoolean("unlocked", false);
        s.phoneVisible = o.optBoolean("phone_visible", false);
        s.gameHooked = o.optBoolean("game_hooked", false);
        s.batchInput = o.optBoolean("batch_input", false);
        s.thirdPersonPhone = o.optBoolean("third_person_phone", false);
        s.firstPerson = o.optBoolean("first_person", false);
        s.streamFps = o.optInt("stream_fps", 0);
        s.version = o.optString("version", "");
        s.app = o.optString("app", "");
        s.mode = o.optString("mode", "");
        s.width = o.optInt("width", 0);
        s.height = o.optInt("height", 0);
        s.frames = o.optInt("frames", 0);
        return s;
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

    public static String streamUrl(String base, String token, String pin) {
        return q(base, "/stream", token, pin, null);
    }

    // ---------------------------------------------------------------- HTTP/1.1 Keep-Alive socket

    private static final class KeepAliveConn {
        private Socket socket;
        private BufferedInputStream in;
        private OutputStream out;
        private String hostKey = "";

        synchronized void close() {
            if (socket != null) {
                try { socket.close(); } catch (IOException ignored) {}
            }
            socket = null;
            in = null;
            out = null;
            hostKey = "";
        }

        synchronized String request(String urlStr, String method) throws Exception {
            URL url = new URL(urlStr);
            String scheme = url.getProtocol().toLowerCase(Locale.ROOT);
            String host = url.getHost();
            int port = url.getPort();
            if (port == -1) port = "https".equals(scheme) ? 443 : 80;
            String targetHostKey = scheme + "://" + host + ":" + port;
            String path = url.getFile();
            if (path == null || path.isEmpty()) path = "/";
            String hostHeader = (("http".equals(scheme) && port == 80) || ("https".equals(scheme) && port == 443))
                    ? host
                    : (host + ":" + port);

            // Up to 2 attempts: first reuses existing keep-alive socket, second reconnects cleanly.
            for (int attempt = 0; attempt < 2; attempt++) {
                boolean reused = socket != null && !socket.isClosed() && hostKey.equals(targetHostKey);
                if (!reused) {
                    connect(scheme, host, port, targetHostKey);
                }
                try {
                    String req = method + " " + path + " HTTP/1.1\r\n"
                            + "Host: " + hostHeader + "\r\n"
                            + "Connection: keep-alive\r\n"
                            + "Content-Length: 0\r\n"
                            + "\r\n";
                    out.write(req.getBytes(StandardCharsets.US_ASCII));
                    out.flush();
                    Response resp = readResponse(in);
                    if (resp.closeAfter) {
                        close();
                    }
                    if (resp.code == 401) {
                        throw new IOException("unauthorized (PIN/token)");
                    }
                    if (resp.code >= 400) {
                        throw new IOException("HTTP " + resp.code + (resp.body.isEmpty() ? "" : (" " + resp.body)));
                    }
                    return resp.body;
                } catch (IOException e) {
                    close();
                    if (!reused || attempt == 1) {
                        throw e;
                    }
                }
            }
            throw new IOException("request failed");
        }

        private void connect(String scheme, String host, int port, String key) throws IOException {
            close();
            Socket s = new Socket();
            s.setTcpNoDelay(true);
            s.setKeepAlive(true);
            s.setSoTimeout(READ_TIMEOUT_MS);
            s.connect(new InetSocketAddress(host, port), CONNECT_TIMEOUT_MS);
            if ("https".equals(scheme)) {
                SSLSocketFactory sf = (SSLSocketFactory) SSLSocketFactory.getDefault();
                s = sf.createSocket(s, host, port, true);
                s.setSoTimeout(READ_TIMEOUT_MS);
            }
            this.socket = s;
            this.in = new BufferedInputStream(s.getInputStream(), 8192);
            this.out = s.getOutputStream();
            this.hostKey = key;
        }
    }

    private static final class Response {
        final int code;
        final String body;
        final boolean closeAfter;

        Response(int code, String body, boolean closeAfter) {
            this.code = code;
            this.body = body;
            this.closeAfter = closeAfter;
        }
    }

    private static Response readResponse(InputStream in) throws IOException {
        String statusLine = readLineAscii(in);
        if (statusLine == null || statusLine.isEmpty()) {
            throw new EOFException("empty HTTP response");
        }
        int code = parseStatusCode(statusLine);
        int contentLength = -1;
        boolean chunked = false;
        boolean closeAfter = false;
        boolean http10 = statusLine.startsWith("HTTP/1.0");
        boolean keepAliveHeader = false;

        String line;
        while ((line = readLineAscii(in)) != null && !line.isEmpty()) {
            int colon = line.indexOf(':');
            if (colon <= 0) continue;
            String name = line.substring(0, colon).trim().toLowerCase(Locale.ROOT);
            String value = line.substring(colon + 1).trim();
            if ("content-length".equals(name)) {
                try { contentLength = Integer.parseInt(value); } catch (NumberFormatException ignored) {}
            } else if ("transfer-encoding".equals(name)) {
                if (value.toLowerCase(Locale.ROOT).contains("chunked")) chunked = true;
            } else if ("connection".equals(name)) {
                String lower = value.toLowerCase(Locale.ROOT);
                if (lower.contains("close")) closeAfter = true;
                if (lower.contains("keep-alive")) keepAliveHeader = true;
            }
        }
        if (http10 && !keepAliveHeader) {
            closeAfter = true;
        }

        byte[] bodyBytes;
        if (code == 204 || code == 304) {
            bodyBytes = new byte[0];
        } else if (chunked) {
            bodyBytes = readChunked(in);
        } else if (contentLength >= 0) {
            bodyBytes = new byte[contentLength];
            readFully(in, bodyBytes, 0, contentLength);
        } else {
            bodyBytes = readToEof(in);
            closeAfter = true;
        }
        return new Response(code, new String(bodyBytes, StandardCharsets.UTF_8), closeAfter);
    }

    static int parseStatusCode(String statusLine) throws IOException {
        int sp1 = statusLine.indexOf(' ');
        if (sp1 < 0) throw new IOException("bad HTTP status: " + statusLine);
        int sp2 = statusLine.indexOf(' ', sp1 + 1);
        String codeStr = sp2 > sp1 ? statusLine.substring(sp1 + 1, sp2) : statusLine.substring(sp1 + 1);
        try {
            return Integer.parseInt(codeStr.trim());
        } catch (NumberFormatException e) {
            throw new IOException("bad HTTP status code: " + statusLine);
        }
    }

    static String readLineAscii(InputStream in) throws IOException {
        ByteArrayOutputStream bo = new ByteArrayOutputStream(64);
        int c;
        boolean sawAny = false;
        while ((c = in.read()) != -1) {
            sawAny = true;
            if (c == '\n') break;
            if (c != '\r') bo.write(c);
            if (bo.size() > 8192) throw new IOException("HTTP line too long");
        }
        if (!sawAny && c == -1) return null;
        return new String(bo.toByteArray(), StandardCharsets.US_ASCII);
    }

    static void readFully(InputStream in, byte[] dst, int off, int len) throws IOException {
        int done = 0;
        while (done < len) {
            int n = in.read(dst, off + done, len - done);
            if (n < 0) throw new EOFException("unexpected EOF");
            done += n;
        }
    }

    static byte[] readChunked(InputStream in) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream(256);
        while (true) {
            String sizeLine = readLineAscii(in);
            if (sizeLine == null) throw new EOFException("EOF in chunk header");
            int semi = sizeLine.indexOf(';');
            if (semi >= 0) sizeLine = sizeLine.substring(0, semi);
            int size = Integer.parseInt(sizeLine.trim(), 16);
            if (size == 0) {
                // Consume trailer lines until blank line
                String tr;
                while ((tr = readLineAscii(in)) != null && !tr.isEmpty()) {}
                break;
            }
            byte[] chunk = new byte[size];
            readFully(in, chunk, 0, size);
            out.write(chunk);
            readLineAscii(in); // trailing CRLF
        }
        return out.toByteArray();
    }

    private static byte[] readToEof(InputStream in) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream(256);
        byte[] buf = new byte[4096];
        int n;
        while ((n = in.read(buf)) > 0) out.write(buf, 0, n);
        return out.toByteArray();
    }
}
