package com.gta6.ifruit;

import android.content.Context;
import android.content.SharedPreferences;
import android.net.Uri;

/** Persistent pairing settings: PC host:port, token, PIN. */
public final class Config {
    private static final String PREFS = "ifruit";

    private Config() {}

    private static SharedPreferences prefs(Context c) {
        return c.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
    }

    public static String host(Context c) { return prefs(c).getString("host", ""); }
    public static String token(Context c) { return prefs(c).getString("token", ""); }
    public static String pin(Context c) { return prefs(c).getString("pin", ""); }

    public static boolean configured(Context c) {
        return !host(c).isEmpty() && !token(c).isEmpty();
    }

    public static void save(Context c, String host, String token, String pin) {
        prefs(c).edit().putString("host", host).putString("token", token).putString("pin", pin).apply();
    }

    /** Normalises a host or pairing link into "http://host:port" and extracts ?t= as token. */
    public static final class Parsed {
        public String host;
        public String token;
    }

    public static Parsed parseInput(String raw, String fallbackToken) {
        Parsed p = new Parsed();
        String s = raw == null ? "" : raw.trim();
        if (s.isEmpty()) { p.token = fallbackToken; return p; }
        if (!s.startsWith("http://") && !s.startsWith("https://")) s = "http://" + s;
        Uri u = Uri.parse(s);
        String authority = u.getEncodedAuthority();
        if (authority == null || authority.isEmpty()) authority = u.getHost();
        int port = u.getPort();
        String scheme = u.getScheme() == null ? "http" : u.getScheme();
        StringBuilder h = new StringBuilder(scheme).append("://").append(authority == null ? "" : authority);
        if (port == -1) h.append(":8765");
        p.host = h.toString();
        String t = u.getQueryParameter("t");
        p.token = (t != null && !t.isEmpty()) ? t : fallbackToken;
        return p;
    }

    public static String baseUrl(Context c) {
        String h = host(c).trim();
        if (h.endsWith("/")) h = h.substring(0, h.length() - 1);
        return h;
    }
}
