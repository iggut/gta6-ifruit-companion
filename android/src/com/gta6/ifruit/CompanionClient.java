package com.gta6.ifruit;

import android.net.Uri;

import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.net.URLEncoder;

/** Minimal HTTP client for the iFruit Companion API (PengVIn native mod via host relay, or Vodka ifruit-companion.asi). */
public final class CompanionClient {
    private CompanionClient() {}

    public static final class Status {
        public boolean unlocked;
        public boolean phoneVisible;
        public boolean gameHooked;
        public String app = "";
        public String mode = "";
        public int width;
        public int height;
        public int frames;
    }

    public static String enc(String s) {
        try { return URLEncoder.encode(s == null ? "" : s, "UTF-8"); }
        catch (Exception e) { return s == null ? "" : s; }
    }

    private static String open(String urlStr, String method) throws Exception {
        HttpURLConnection c = (HttpURLConnection) new URL(urlStr).openConnection();
        c.setConnectTimeout(4000);
        c.setReadTimeout(6000);
        c.setRequestMethod(method);
        c.setRequestProperty("Connection", "close");
        if ("POST".equals(method)) {
            c.setDoOutput(true);
            c.setFixedLengthStreamingMode(0);
            OutputStream os = c.getOutputStream();
            os.close();
        }
        try {
            int code = c.getResponseCode();
            InputStream in = code >= 400 ? c.getErrorStream() : c.getInputStream();
            if (in == null) throw new Exception("HTTP " + code);
            ByteArrayOutputStream bo = new ByteArrayOutputStream();
            byte[] buf = new byte[4096];
            int n;
            while ((n = in.read(buf)) > 0) bo.write(buf, 0, n);
            in.close();
            String body = bo.toString("UTF-8");
            if (code == 401) throw new Exception("unauthorized (PIN/token)");
            if (code >= 400) throw new Exception("HTTP " + code + " " + body);
            return body;
        } finally {
            c.disconnect();
        }
    }

    private static String q(String base, String path, String token, String pin, String extra) {
        String u = base + path + "?t=" + enc(token);
        if (pin != null && !pin.isEmpty()) u += "&pin=" + enc(pin);
        if (extra != null) u += "&" + extra;
        return u;
    }

    public static Status status(String base, String token, String pin) throws Exception {
        String body = open(q(base, "/api/status", token, pin, null), "GET");
        JSONObject o = new JSONObject(body);
        Status s = new Status();
        s.unlocked = o.optBoolean("unlocked", false);
        s.phoneVisible = o.optBoolean("phone_visible", false);
        s.gameHooked = o.optBoolean("game_hooked", false);
        s.app = o.optString("app", "");
        s.mode = o.optString("mode", "");
        s.width = o.optInt("width", 0);
        s.height = o.optInt("height", 0);
        s.frames = o.optInt("frames", 0);
        return s;
    }

    public static String unlock(String base, String token, String pin) throws Exception {
        return open(q(base, "/api/unlock", token, pin, null), "POST");
    }

    public static String lock(String base, String token, String pin) throws Exception {
        return open(q(base, "/api/lock", token, pin, null), "POST");
    }

    public static String resync(String base, String token, String pin) throws Exception {
        return open(q(base, "/api/resync", token, pin, null), "POST");
    }

    public static String input(String base, String token, String pin, String btn, int ms) throws Exception {
        return open(q(base, "/api/input", token, pin, "btn=" + enc(btn) + "&ms=" + ms), "POST");
    }

    public static String streamUrl(String base, String token, String pin) {
        return q(base, "/stream", token, pin, null);
    }

    static String raw(String base, String token, String pin, String path) {
        return q(base, path, token, pin, null);
    }
}
