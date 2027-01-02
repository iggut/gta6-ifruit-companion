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

    public static String host(Context c) {
        SharedPreferences pref = prefs(c);
        String host = pref.getString("host", "");
        HttpWire.paired(host, pref.getString("cert", ""), pref.getString("spki", ""));
        return host;
    }

    static String certificate(Context c, String origin) {
        return origin.equals(host(c)) ? prefs(c).getString("cert", "") : "";
    }
    static String spki(Context c) { return prefs(c).getString("spki", ""); }
    static String hostId(Context c) { return prefs(c).getString("host_id", ""); }
    public static boolean lanDiscoveryEnabled(Context c) { return prefs(c).getBoolean("lan_discovery", true); }
    public static void setLanDiscoveryEnabled(Context c, boolean enabled) {
        prefs(c).edit().putBoolean("lan_discovery", enabled).apply();
    }
    public static boolean forwardAvcEnabled(Context c) { return prefs(c).getBoolean("forward_avc", true); }
    public static void setForwardAvcEnabled(Context c, boolean enabled) {
        prefs(c).edit().putBoolean("forward_avc", enabled).apply();
    }
    public static boolean liveUpdatesEnabled(Context c) { return prefs(c).getBoolean("live_updates", true); }
    public static void setLiveUpdatesEnabled(Context c, boolean enabled) {
        prefs(c).edit().putBoolean("live_updates", enabled).apply();
    }
    public static boolean usbTransportEnabled(Context c) { return prefs(c).getBoolean("usb_transport", true); }
    public static void setUsbTransportEnabled(Context c, boolean enabled) {
        prefs(c).edit().putBoolean("usb_transport", enabled).apply();
    }
    public static boolean handsetEnabled(Context c) { return prefs(c).getBoolean("handset", true); }
    public static void setHandsetEnabled(Context c, boolean enabled) {
        prefs(c).edit().putBoolean("handset", enabled).apply();
    }
    public static boolean cockpitSplitEnabled(Context c) { return prefs(c).getBoolean("cockpit_split", true); }
    public static void setCockpitSplitEnabled(Context c, boolean enabled) {
        prefs(c).edit().putBoolean("cockpit_split", enabled).apply();
    }
    public static boolean voiceCommandsEnabled(Context c) { return prefs(c).getBoolean("voice_commands", false); }
    public static void setVoiceCommandsEnabled(Context c, boolean enabled) {
        prefs(c).edit().putBoolean("voice_commands", enabled).apply();
    }
    public static boolean onboardingComplete(Context c) { return prefs(c).getBoolean("onboarding_done", false); }
    public static void setOnboardingComplete(Context c, boolean done) {
        prefs(c).edit().putBoolean("onboarding_done", done).apply();
    }

    static void recordVerifiedSpki(Context c, String origin, String spki) {
        if (!LanDiscovery.isValidSha256Hex(spki)) return;
        SharedPreferences p = prefs(c);
        if (!origin.equals(p.getString("host", ""))) return;
        String cert = p.getString("cert", "");
        if (!LanDiscovery.isValidSha256Hex(cert)) return;
        if (spki.equals(p.getString("spki", ""))) return;
        p.edit().putString("spki", spki).apply();
        HttpWire.paired(origin, cert, spki);
    }

    static Pc activePc(Context c) { return new Pc(prefs(c), ""); }

    static boolean applyRecovery(Context c, Pc pc, LanDiscovery.Resolution match) {
        return pc.active() && pc.activateRecovered(prefs(c), match,
                HttpWire.verifiedKeyForLeaf(match.leafCertSha256));
    }

    public static String token(Context c) { return prefs(c).getString("token", ""); }
    public static String pin(Context c) { return prefs(c).getString("pin", ""); }

    public static boolean legacyQuery(Context c) { return prefs(c).getBoolean("legacy_query", false); }
    public static boolean naturalScroll(Context c) { return prefs(c).getBoolean("natural_scroll", false); }
    public static boolean hapticsEnabled(Context c) { return prefs(c).getBoolean("haptics", true); }
    static final String AUDIO_HAPTICS = "audio_haptics";
    static boolean audioHapticsEnabled(Context c) { return prefs(c).getBoolean(AUDIO_HAPTICS, true); }
    public static boolean soundsEnabled(Context c) { return prefs(c).getBoolean("phone_sounds", true); }
    public static boolean showOverlay(Context c) { return prefs(c).getBoolean("show_overlay", false); }
    public static boolean lockPortrait(Context c) { return prefs(c).getBoolean("lock_portrait", false); }
    public static boolean phoneWeaponEnabled(Context c) { return prefs(c).getBoolean("phone_weapon", true); }
    public static boolean storyCallPhoneEnabled(Context c) { return prefs(c).getBoolean("story_call_phone", true); }
    public static boolean storyCallSpeakerDefault(Context c) { return prefs(c).getBoolean("story_call_speaker_default", true); }
    public static String wallpaperPhoto(Context c) { return prefs(c).getString("wallpaper_photo", ""); }

    public static void setWallpaperPhoto(Context c, String name) {
        prefs(c).edit().putString("wallpaper_photo", name == null ? "" : name).apply();
    }

    // Keep the original keys for the active PC so upgrades and background
    // services see the same account. Only a verified connection swaps slots.
    static final class Pc {
        private final String prefix;
        final String host, token, pin, cert, spki, hostId, name, reference;
        final boolean legacy;

        private Pc(SharedPreferences p, String prefix) {
            this.prefix = prefix;
            host = p.getString(prefix + "host", "");
            token = p.getString(prefix + "token", "");
            pin = p.getString(prefix + "pin", "");
            cert = p.getString(prefix + "cert", "");
            spki = p.getString(prefix + "spki", "");
            hostId = p.getString(prefix + "host_id", "");
            name = p.getString(prefix + "pc_name", "");
            reference = p.getString(prefix + "pc_ref", "");
            legacy = p.getBoolean(prefix + "legacy_query", false);
        }

        static java.util.List<Pc> list(SharedPreferences p) {
            java.util.ArrayList<Pc> pcs = new java.util.ArrayList<>();
            Pc active = new Pc(p, "");
            if (!active.token.isEmpty()) pcs.add(active);
            for (String key : new java.util.TreeSet<>(p.getAll().keySet())) {
                if (key.startsWith("pc.") && key.endsWith(".token"))
                    pcs.add(new Pc(p, key.substring(0, key.length() - "token".length())));
            }
            return pcs;
        }

        boolean active() { return prefix.isEmpty(); }

        boolean matchesAccount(CompanionClient client) {
            return !legacy && !token.isEmpty() && token.equals(client.token) && pin.equals(client.pin);
        }

        LanDiscovery.SavedEndpoint identity() {
            return new LanDiscovery.SavedEndpoint(host.startsWith("https://"), cert, spki, hostId);
        }

        String title() {
            return (name.isEmpty() ? host : name) + (reference.isEmpty() ? "" : " · " + reference);
        }

        private boolean same(String origin, String bearer, String code, String certificate) {
            return host.equals(origin) && token.equals(bearer) && pin.equals(code) && cert.equals(certificate);
        }

        boolean current(SharedPreferences p) {
            Pc stored = new Pc(p, prefix);
            return same(stored.host, stored.token, stored.pin, stored.cert);
        }

        void rename(SharedPreferences p, String label) {
            if (current(p)) p.edit().putString(prefix + "pc_name", label.trim()).apply();
        }

        private void remove(SharedPreferences.Editor e) {
            for (String key : new String[]{"host", "token", "pin", "cert", "spki", "host_id", "legacy_query", "pc_name", "pc_ref"})
                e.remove(prefix + key);
        }

        boolean removeIfInactive(SharedPreferences p) {
            if (active() || !current(p)) return false;
            SharedPreferences.Editor e = p.edit();
            remove(e);
            e.apply();
            return true;
        }

        static boolean replaceInactive(SharedPreferences p, Pc target, String newName) {
            java.util.List<Pc> pcs = list(p);
            if (pcs.isEmpty() || !pcs.get(0).active()) return false;
            Pc active = pcs.get(0);
            String label = newName == null ? "" : newName.trim();
            if (target != null) {
                if (target.active()) return false;
                if (label.isEmpty()) label = target.name;
                if (!target.removeIfInactive(p)) return false;
            }
            if (!label.isEmpty()) active.rename(p, label);
            return true;
        }

        // Called only after status succeeds under the proposed leaf and key pins.
        boolean activateRecovered(SharedPreferences p, LanDiscovery.Resolution match, String verifiedKey) {
            if (!current(p) || !LanDiscovery.isLanAutoDiscoverable(match.hostUrl)
                    || !LanDiscovery.isValidSha256Hex(match.leafCertSha256)
                    || !LanDiscovery.isValidSha256Hex(verifiedKey)
                    || (!spki.isEmpty() && !spki.equals(verifiedKey))
                    || (!cert.equals(match.leafCertSha256) && !verifiedKey.equals(spki))) return false;
            Pc selected = new Pc(p, prefix);
            SharedPreferences.Editor e = p.edit();
            if (!active()) {
                Pc old = new Pc(p, "");
                if (!old.token.isEmpty()) old.archive(e);
                selected.remove(e);
            }
            put(e, "", match.hostUrl, token, pin, false, match.leafCertSha256,
                    verifiedKey, match.hostId, selected.name, selected.reference);
            e.apply();
            HttpWire.paired(match.hostUrl, match.leafCertSha256, verifiedKey);
            return true;
        }

        private void archive(SharedPreferences.Editor e) {
            put(e, "pc." + java.util.UUID.randomUUID() + ".", host, token, pin,
                    legacy, cert, spki, hostId, name, reference);
        }

        private static void put(SharedPreferences.Editor e, String prefix, String host, String token,
                                String pin, boolean legacy, String cert, String spki, String hostId,
                                String name, String reference) {
            e.putString(prefix + "host", host).putString(prefix + "token", token)
                    .putString(prefix + "pin", pin).putBoolean(prefix + "legacy_query", legacy)
                    .putString(prefix + "cert", cert).putString(prefix + "spki", spki == null ? "" : spki)
                    .putString(prefix + "host_id", hostId == null ? "" : hostId)
                    .putString(prefix + "pc_name", name).putString(prefix + "pc_ref", reference);
        }

        static void activate(SharedPreferences p, String host, String token, String pin,
                             boolean legacy, String cert, String reference) {
            SharedPreferences.Editor e = p.edit();
            String name = "", spki = "", hostId = "";
            for (Pc pc : list(p)) {
                // Two runners can share the exact same host and port.
                if (pc.same(host, token, pin, cert)) {
                    name = pc.name;
                    spki = pc.spki;
                    hostId = pc.hostId;
                    if (reference.isEmpty()) reference = pc.reference;
                    if (!pc.active()) pc.remove(e);
                } else if (pc.active()) {
                    pc.archive(e);
                }
            }
            put(e, "", host, token, pin, legacy, cert, spki, hostId, name, reference);
            e.apply();
        }
    }

    public static void clearCredentials(Context c) {
        HttpWire.paired("", "", "");
        prefs(c).edit().remove("token").remove("pin").remove("cert").remove("spki").remove("host_id")
                .remove("host").remove("pc_name").remove("pc_ref").remove("legacy_query").remove("handset").apply();
    }

    public static boolean configured(Context c) {
        return !host(c).isEmpty() && !token(c).isEmpty();
    }

    public static void save(Context c, String host, String token, String pin, boolean legacyQuery) {
        save(c, host, token, pin, legacyQuery, certificate(c, host));
    }

    static void save(Context c, String host, String token, String pin, boolean legacyQuery, String cert) {
        save(c, host, token, pin, legacyQuery, cert, "");
    }

    static void save(Context c, String host, String token, String pin, boolean legacyQuery,
                     String cert, String reference) {
        Pc.activate(prefs(c), host, token, pin, legacyQuery, cert, reference);
        HttpWire.paired(host, cert);
    }

    public static void savePrefs(Context c, boolean naturalScroll, boolean haptics, boolean sounds,
                                 boolean showOverlay, boolean lockPortrait) {
        savePrefs(c, naturalScroll, haptics, sounds, showOverlay, lockPortrait, phoneWeaponEnabled(c));
    }

    public static void savePrefs(Context c, boolean naturalScroll, boolean haptics, boolean sounds,
                                 boolean showOverlay, boolean lockPortrait, boolean phoneWeapon) {
        prefs(c).edit()
                .putBoolean("natural_scroll", naturalScroll)
                .putBoolean("haptics", haptics)
                .putBoolean("phone_sounds", sounds)
                .putBoolean("show_overlay", showOverlay)
                .putBoolean("lock_portrait", lockPortrait)
                .putBoolean("phone_weapon", phoneWeapon)
                .apply();
    }

    public static final class Parsed {
        String reference = "";
        boolean fromQrScan;
        public String host = "";
        public String code = "";
        public String cert = "";
        public String token = "";
        public String pin = "";
    }

    // A QR proposal is an exact local endpoint (or HTTPS Tailscale MagicDNS). Never
    // accept redirects or allow a nested pairing URL to change where the ticket is redeemed.
    private static boolean isTailscaleHost(String host) {
        if (host == null || host.length() > 253) return false;
        String lower = host.toLowerCase(java.util.Locale.ROOT);
        if (!lower.endsWith(".ts.net")) return false;
        String[] labels = lower.split("[.]", -1);
        if (labels.length < 4) return false;
        for (String label : labels) {
            if (!label.matches("[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?")) return false;
        }
        return true;
    }

    private static boolean privateEndpoint(URI uri) {
        String scheme = uri.getScheme();
        String host = uri.getHost();
        if (scheme == null || host == null || uri.getPort() < 1 || uri.getPort() > 65535) return false;
        if (!("http".equals(scheme) || "https".equals(scheme))) return false;
        if (!uri.toString().equals(scheme + "://" + host + ":" + uri.getPort())) return false;
        if (isTailscaleHost(host)) {
            return "https".equals(scheme);
        }
        String[] parts = host.split("[.]", -1);
        if (parts.length != 4) return false;
        for (String part : parts)
            if (!part.matches("0|[1-9][0-9]{0,2}") || Integer.parseInt(part) > 255) return false;
        int first = Integer.parseInt(parts[0]), second = Integer.parseInt(parts[1]);
        return first == 10 || host.equals("127.0.0.1") || (first == 192 && second == 168)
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
                String targetHost = null, code = null, cert = null;
                String t = token == null ? "" : token.trim();
                String p = pin == null ? "" : pin.trim();
                if (pairUri.getRawQuery() != null) {
                    for (String part : pairUri.getRawQuery().split("&")) {
                        if (part.startsWith("host=")) {
                            if (targetHost != null) return result;
                            targetHost = URLDecoder.decode(part.substring(5), "UTF-8");
                        }
                        if (part.startsWith("cert=")) {
                            if (cert != null) return result;
                            cert = part.substring(5);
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
                if (cert != null && (code == null || !cert.matches("[0-9a-f]{64}")
                        || !targetHost.startsWith("https://") || isTailscaleHost(new URI(targetHost).getHost())))
                    return result;
                if (code != null) {
                    if (!code.matches("[0-9a-f]{32}") || !privateEndpoint(new URI(targetHost))
                            || !t.isEmpty() || !p.isEmpty()) return result;
                    result.code = code;
                    if (cert != null) result.cert = cert;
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
