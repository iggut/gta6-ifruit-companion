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
    public static boolean soundsEnabled(Context c) { return prefs(c).getBoolean("phone_sounds", true); }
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

    public static void savePrefs(Context c, boolean naturalScroll, boolean haptics, boolean sounds,
                                 boolean showOverlay, boolean lockPortrait) {
        prefs(c).edit()
                .putBoolean("natural_scroll", naturalScroll)
                .putBoolean("haptics", haptics)
                .putBoolean("phone_sounds", sounds)
                .putBoolean("show_overlay", showOverlay)
                .putBoolean("lock_portrait", lockPortrait)
                .apply();
    }

    public static final class Parsed {
        public String host = "";
        public String code = "";
        public String token = "";
        public String pin = "";
    }

    // A QR proposal is an exact local endpoint. Never resolve DNS, accept a redirect
    // or allow a nested pairing URL to change where the ticket is redeemed.
    private static boolean privateEndpoint(URI uri) {
        String ip = uri.getHost();
        if (ip == null || uri.getPort() < 1 || uri.getPort() > 65535
                || !uri.toString().equals("http://" + ip + ":" + uri.getPort())) return false;
        String[] parts = ip.split("[.]", -1);
        if (parts.length != 4) return false;
        for (String part : parts)
            if (!part.matches("0|[1-9][0-9]{0,2}") || Integer.parseInt(part) > 255) return false;
        int first = Integer.parseInt(parts[0]), second = Integer.parseInt(parts[1]);
        return first == 10 || ip.equals("127.0.0.1") || (first == 192 && second == 168)
                || (first == 172 && second >= 16 && second <= 31)
                || (first == 100 && second >= 64 && second <= 127);
    }

    public static Parsed parseInput(String raw, String token, String pin) {
        Parsed result = new Parsed();
        if (raw == null || raw.trim().isEmpty()) return result;
        String s = raw.trim();
        try {
            if (s.regionMatches(true, 0, "ifruit://", 0, 9)) {
                URI pairUri = new URI(s);
                if (!"pair".equalsIgnoreCase(pairUri.getAuthority())) return result;
                String targetHost = null, code = null;
                String t = token == null ? "" : token.trim();
                String p = pin == null ? "" : pin.trim();
                if (pairUri.getRawQuery() != null) {
                    for (String part : pairUri.getRawQuery().split("&")) {
                        if (part.startsWith("host=")) {
                            if (targetHost != null) return result;
                            targetHost = URLDecoder.decode(part.substring(5), "UTF-8");
                        }
                        if (part.startsWith("code=")) {
                            if (code != null) return result;
                            code = part.substring(5);
                        }
                        if (part.startsWith("t=")) t = URLDecoder.decode(part.substring(2), "UTF-8");
                        if (part.startsWith("pin=")) p = URLDecoder.decode(part.substring(4), "UTF-8");
                    }
                }
                if (targetHost == null || targetHost.trim().regionMatches(true, 0, "ifruit:", 0, 7)) {
                    return result;
                }
                if (code != null) {
                    if (!code.matches("[0-9a-f]{32}") || !privateEndpoint(new URI(targetHost))
                            || !t.isEmpty() || !p.isEmpty()) return result;
                    result.code = code;
                    result.host = targetHost;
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
