package com.gta6.ifruit;

import android.content.Context;
import android.content.SharedPreferences;
import android.net.Uri;

/** Persistent pairing settings and user preferences. */
public final class Config {
    private static final String PREFS = "ifruit";
    public static final int DEFAULT_PORT = 8768;

    private Config() {}

    private static SharedPreferences prefs(Context c) {
        return c.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
    }

    public static String host(Context c) { return prefs(c).getString("host", ""); }
    public static String token(Context c) { return prefs(c).getString("token", ""); }
    public static String pin(Context c) { return prefs(c).getString("pin", ""); }

    public static boolean naturalScroll(Context c) { return prefs(c).getBoolean("natural_scroll", false); }
    public static boolean hapticsEnabled(Context c) { return prefs(c).getBoolean("haptics", true); }
    public static boolean showOverlay(Context c) { return prefs(c).getBoolean("show_overlay", true); }
    public static boolean lockPortrait(Context c) { return prefs(c).getBoolean("lock_portrait", false); }

    public static boolean configured(Context c) {
        return !host(c).isEmpty() && !token(c).isEmpty();
    }

    public static void save(Context c, String host, String token, String pin) {
        prefs(c).edit()
                .putString("host", host)
                .putString("token", token)
                .putString("pin", pin)
                .apply();
    }

    public static void savePrefs(Context c, boolean naturalScroll, boolean haptics, boolean showOverlay, boolean lockPortrait) {
        prefs(c).edit()
                .putBoolean("natural_scroll", naturalScroll)
                .putBoolean("haptics", haptics)
                .putBoolean("show_overlay", showOverlay)
                .putBoolean("lock_portrait", lockPortrait)
                .apply();
    }

    /** Normalises a host or pairing link into "http://host:port" and extracts ?t= as token. */
    public static final class Parsed {
        public String host = "";
        public String token = "";
    }

    public static Parsed parseInput(String raw, String fallbackToken) {
        Parsed p = new Parsed();
        String s = raw == null ? "" : raw.trim();
        if (s.isEmpty()) {
            p.token = fallbackToken == null ? "" : fallbackToken;
            return p;
        }
        if (!s.startsWith("http://") && !s.startsWith("https://")) {
            s = "http://" + s;
        }
        Uri u = Uri.parse(s);
        String authority = u.getEncodedAuthority();
        if (authority == null || authority.isEmpty()) authority = u.getHost();
        int port = u.getPort();
        String scheme = u.getScheme() == null ? "http" : u.getScheme();
        StringBuilder h = new StringBuilder(scheme).append("://").append(authority == null ? "" : authority);
        if (port == -1 && authority != null && !authority.isEmpty()) {
            h.append(':').append(DEFAULT_PORT);
        }
        p.host = h.toString();
        String t = u.getQueryParameter("t");
        p.token = (t != null && !t.isEmpty()) ? t : (fallbackToken == null ? "" : fallbackToken);
        return p;
    }

    public static String baseUrl(Context c) {
        String h = host(c).trim();
        while (h.endsWith("/")) h = h.substring(0, h.length() - 1);
        return h;
    }
}
