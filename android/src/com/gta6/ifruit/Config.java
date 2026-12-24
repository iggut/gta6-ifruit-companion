package com.gta6.ifruit;

import android.content.Context;
import android.content.SharedPreferences;
import java.net.URI;
import java.net.URLDecoder;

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

    public static boolean legacyQuery(Context c) { return prefs(c).getBoolean("legacy_query", false); }
    public static boolean naturalScroll(Context c) { return prefs(c).getBoolean("natural_scroll", false); }
    public static boolean hapticsEnabled(Context c) { return prefs(c).getBoolean("haptics", true); }
    public static boolean showOverlay(Context c) { return prefs(c).getBoolean("show_overlay", false); }
    public static boolean lockPortrait(Context c) { return prefs(c).getBoolean("lock_portrait", false); }

    public static boolean configured(Context c) {
        return !host(c).isEmpty() && !token(c).isEmpty();
    }

    public static void save(Context c, String host, String token, String pin, boolean legacyQuery) {
        prefs(c).edit()
                .putBoolean("legacy_query", legacyQuery)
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

    public static final class Parsed {
        public String host = "";
        public String token = "";
        public String pin = "";
    }

    public static Parsed parseInput(String raw, String token, String pin) {
        Parsed result = new Parsed();
        if (raw == null || raw.trim().isEmpty()) return result;
        String s = raw.trim();
        try {
            if (s.regionMatches(true, 0, "ifruit://", 0, 9)) {
                URI pairUri = new URI(s);
                if (!"pair".equalsIgnoreCase(pairUri.getAuthority())) return result;
                String targetHost = null;
                String t = token == null ? "" : token.trim();
                String p = pin == null ? "" : pin.trim();
                if (pairUri.getRawQuery() != null) {
                    for (String part : pairUri.getRawQuery().split("&")) {
                        if (part.startsWith("host=")) targetHost = URLDecoder.decode(part.substring(5), "UTF-8");
                        if (part.startsWith("t=")) t = URLDecoder.decode(part.substring(2), "UTF-8");
                        if (part.startsWith("pin=")) p = URLDecoder.decode(part.substring(4), "UTF-8");
                    }
                }
                if (targetHost == null || targetHost.trim().regionMatches(true, 0, "ifruit:", 0, 7)) {
                    return result;
                }
                return parseInput(targetHost, t, p);
            }
            URI uri = new URI(s.contains("://") ? s : "http://" + s);
            String scheme = uri.getScheme();
            if (!("http".equalsIgnoreCase(scheme) || "https".equalsIgnoreCase(scheme))
                    || uri.getHost() == null || uri.getUserInfo() != null || uri.getPort() == 0
                    || uri.getPort() > 65535 || uri.getRawAuthority().endsWith(":")) return result;
            int port = uri.getPort() < 0 ? DEFAULT_PORT : uri.getPort();
            result.host = scheme + "://" + uri.getHost() + ":" + port;
            result.token = token == null ? "" : token.trim();
            result.pin = pin == null ? "" : pin.trim();
            applyParams(uri.getRawQuery(), result);
            applyParams(uri.getRawFragment(), result);
            return result;
        } catch (Exception malformed) {
            return new Parsed();
        }
    }

    private static void applyParams(String rawParams, Parsed result) throws Exception {
        if (rawParams == null || rawParams.isEmpty()) return;
        for (String part : rawParams.split("&")) {
            if (part.startsWith("t=")) result.token = URLDecoder.decode(part.substring(2), "UTF-8");
            if (part.startsWith("pin=")) result.pin = URLDecoder.decode(part.substring(4), "UTF-8");
        }
    }
}
