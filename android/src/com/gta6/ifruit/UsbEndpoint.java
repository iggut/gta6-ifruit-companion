package com.gta6.ifruit;

import java.net.URI;
import java.net.URISyntaxException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;

/** Transport candidate ranking and TLS-preserving USB loopback rewrite (P4). */
final class UsbEndpoint {
    enum Kind { USB_LOOPBACK, LAN_MDNS, LAN_SAVED, TAILSCALE }

    static final class Candidate {
        final Kind kind;
        final String baseUrl;

        Candidate(Kind kind, String baseUrl) {
            this.kind = kind;
            this.baseUrl = baseUrl;
        }
    }

    private UsbEndpoint() {}

    static int extractPort(String baseUrl) {
        if (baseUrl == null) return -1;
        try {
            URI uri = new URI(baseUrl.trim());
            String scheme = uri.getScheme();
            if (scheme == null) return -1;
            String lower = scheme.toLowerCase();
            if (!"https".equals(lower) && !"http".equals(lower)) return -1;
            int port = uri.getPort();
            if (port == 0 || port > 65535) return -1;
            return port > 0 ? port : ("https".equals(lower) ? 443 : 80);
        } catch (URISyntaxException e) {
            return -1;
        }
    }

    static boolean isUsbLoopbackUrl(String url) {
        if (url == null) return false;
        try {
            URI uri = new URI(url.trim());
            String h = uri.getHost();
            return "127.0.0.1".equals(h) || "::1".equals(h) || "localhost".equalsIgnoreCase(h);
        } catch (URISyntaxException e) {
            return false;
        }
    }

    static String rewriteForUsbLoopback(String baseUrl, int localPort, boolean requireTls) {
        if (baseUrl == null || localPort < 1 || localPort > 65535) return null;
        try {
            URI uri = new URI(baseUrl.trim());
            String scheme = uri.getScheme();
            if (scheme == null) return null;
            String lower = scheme.toLowerCase();
            if (!"https".equals(lower) && !"http".equals(lower)) return null;
            if (requireTls && !"https".equals(lower)) return null;
            return lower + "://127.0.0.1:" + localPort;
        } catch (URISyntaxException e) {
            return null;
        }
    }

    static List<Candidate> orderedCandidates(String savedUrl, String mdnsUrl, int usbPort,
            boolean usbAttached, String tailscaleUrl) {
        List<Candidate> out = new ArrayList<>();
        Set<String> seen = new LinkedHashSet<>();
        boolean requireTls = savedUrl != null && savedUrl.trim().toLowerCase().startsWith("https://");
        if (usbAttached && usbPort > 0) {
            String usb = rewriteForUsbLoopback(savedUrl, usbPort, requireTls);
            if (usb != null && seen.add(usb)) out.add(new Candidate(Kind.USB_LOOPBACK, usb));
        }
        if (mdnsUrl != null && !mdnsUrl.trim().isEmpty()) {
            String clean = mdnsUrl.trim();
            if ((!requireTls || clean.toLowerCase().startsWith("https://")) && seen.add(clean)) {
                out.add(new Candidate(Kind.LAN_MDNS, clean));
            }
        }
        if (savedUrl != null && !savedUrl.trim().isEmpty()) {
            String clean = savedUrl.trim();
            if (seen.add(clean)) out.add(new Candidate(Kind.LAN_SAVED, clean));
        }
        if (tailscaleUrl != null && !tailscaleUrl.trim().isEmpty()) {
            String clean = tailscaleUrl.trim();
            if ((!requireTls || clean.toLowerCase().startsWith("https://")) && seen.add(clean)) {
                out.add(new Candidate(Kind.TAILSCALE, clean));
            }
        }
        return Collections.unmodifiableList(out);
    }
}
