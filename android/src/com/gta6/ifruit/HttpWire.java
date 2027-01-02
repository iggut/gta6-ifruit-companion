package com.gta6.ifruit;

import java.io.ByteArrayOutputStream;
import java.io.EOFException;
import java.io.IOException;
import java.io.InputStream;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.net.URI;
import java.net.URISyntaxException;
import java.nio.charset.StandardCharsets;
import java.util.Locale;
import java.security.GeneralSecurityException;
import java.security.MessageDigest;
import java.security.cert.CertificateException;
import java.security.cert.X509Certificate;
import javax.net.ssl.SSLContext;
import javax.net.ssl.TrustManager;
import javax.net.ssl.X509TrustManager;

import javax.net.ssl.SSLParameters;
import javax.net.ssl.SSLSocket;
import javax.net.ssl.SSLSocketFactory;

/** Shared socket setup and bounded HTTP/1.1 framing for the API and MJPEG connections. */
final class HttpWire {
    private static final int MAX_BODY = 64 * 1024; // Short JSON responses only.
    static final int MAX_HEADERS = 16 * 1024;

    private HttpWire() {}

    // A pending QR applies only to its redemption thread. A cancelled or failed
    // proposal must never replace the current pairing, even for the same IP.
    private static final class Pin {
        final String origin, digest, spki, usbOrigin;
        Pin(String origin, String digest, String spki) {
            this(origin, digest, spki, "");
        }
        Pin(String origin, String digest, String spki, String usbOrigin) {
            this.origin = origin;
            this.digest = digest;
            this.spki = spki == null ? "" : spki;
            this.usbOrigin = usbOrigin == null ? "" : usbOrigin;
        }
        boolean matches(String key) {
            return key.equals(origin) || (!usbOrigin.isEmpty() && key.equals(usbOrigin));
        }
    }
    private static final ThreadLocal<Pin> proposal = new ThreadLocal<>();
    private static volatile Pin saved = new Pin("", "", "");
    private static final java.util.concurrent.ConcurrentHashMap<String, String> VERIFIED_SPKI =
            new java.util.concurrent.ConcurrentHashMap<>();

    static void paired(String origin, String digest) { paired(origin, digest, ""); }
    static synchronized void paired(String origin, String digest, String spki) {
        // Config.host() is also read by background services during a USB session.
        Pin current = saved;
        String alias = !digest.isEmpty() && current.origin.equals(origin) && current.digest.equals(digest)
                ? current.usbOrigin : "";
        saved = new Pin(origin, digest, spki, alias);
    }
    static synchronized void setUsbAlias(String usbOrigin) {
        Pin cur = saved;
        saved = new Pin(cur.origin, cur.digest, cur.spki, usbOrigin);
    }
    static void beginPair(String origin, String digest) { beginPair(origin, digest, ""); }
    static void beginPair(String origin, String digest, String spki) { proposal.set(new Pin(origin, digest, spki)); }
    static void endPair() { proposal.remove(); }
    static void beginUsbProbe(String usbOrigin, String digest, String spki) {
        proposal.set(new Pin(usbOrigin, digest, spki));
    }
    static void endUsbProbe() { proposal.remove(); }
    static void beginRecovery(String origin, String newLeafDigest, String pinnedSpki) {
        proposal.set(new Pin(origin, newLeafDigest, pinnedSpki));
    }
    static void endRecovery() { proposal.remove(); }
    static String verifiedKeyForLeaf(String digest) {
        return VERIFIED_SPKI.getOrDefault(digest, "");
    }
    static String lastVerifiedSpki(String origin) {
        Pin pin = proposal.get();
        if (pin == null) pin = saved;
        return origin != null && pin.matches(origin) ? verifiedKeyForLeaf(pin.digest) : "";
    }

    static String sha256Hex(byte[] data) throws java.security.NoSuchAlgorithmException {
        byte[] bytes = MessageDigest.getInstance("SHA-256").digest(data);
        StringBuilder hex = new StringBuilder(64);
        for (byte b : bytes) hex.append(String.format(Locale.ROOT, "%02x", b & 255));
        return hex.toString();
    }

    static String spkiDigest(X509Certificate leaf) throws java.security.NoSuchAlgorithmException {
        byte[] encoded = leaf.getPublicKey().getEncoded();
        return encoded == null ? "" : sha256Hex(encoded);
    }

    private static SSLSocketFactory pinned(String host, String digest, String spki) throws IOException {
        try {
            SSLContext ctx = SSLContext.getInstance("TLS");
            ctx.init(null, new TrustManager[]{new X509TrustManager() {
                public X509Certificate[] getAcceptedIssuers() { return new X509Certificate[0]; }
                public void checkClientTrusted(X509Certificate[] c, String type) throws CertificateException {
                    throw new CertificateException("Unexpected client certificate");
                }
                public void checkServerTrusted(X509Certificate[] chain, String type) throws CertificateException {
                    if (chain == null || chain.length == 0) throw new CertificateException("Missing certificate");
                    X509Certificate leaf = chain[0];
                    leaf.checkValidity();
                    String actualSpki;
                    try {
                        String actualLeaf = sha256Hex(leaf.getEncoded());
                        if (!MessageDigest.isEqual(
                                digest.getBytes(StandardCharsets.US_ASCII),
                                actualLeaf.getBytes(StandardCharsets.US_ASCII))) {
                            throw new CertificateException("New pairing required");
                        }
                        actualSpki = spkiDigest(leaf);
                        if (!spki.isEmpty() && !MessageDigest.isEqual(
                                spki.getBytes(StandardCharsets.US_ASCII),
                                actualSpki.getBytes(StandardCharsets.US_ASCII))) {
                            throw new CertificateException("Key mismatch");
                        }
                    } catch (java.security.NoSuchAlgorithmException e) { throw new CertificateException(e); }
                    // Custom trust managers on Android can skip normal hostname checks.
                    if (leaf.getSubjectAlternativeNames() != null)
                        for (java.util.List<?> san : leaf.getSubjectAlternativeNames())
                            if (Integer.valueOf(7).equals(san.get(0)) && host.equals(san.get(1))) {
                                if (!actualSpki.isEmpty()) VERIFIED_SPKI.put(digest, actualSpki);
                                return;
                            }
                    throw new CertificateException("Unexpected relay address");
                }
            }}, null);
            return ctx.getSocketFactory();
        } catch (GeneralSecurityException e) { throw new IOException("TLS setup failed", e); }
    }

    // Distinguish a TCP connect timeout from a slow TLS handshake or reply.
    static final class ConnectTimeout extends SocketTimeoutException {
        private static final long serialVersionUID = 1L;
        final int port;

        ConnectTimeout(int port) {
            super("Connection timed out");
            this.port = port;
        }
    }

    static final class Endpoint {
        final String key, authority, path, poolKey;
        private final String digest, spki;
        private final String host;
        private final boolean tls;
        private final int port;

        Endpoint(String url) throws IOException {
            URI uri;
            try {
                uri = new URI(url);
            } catch (URISyntaxException invalid) {
                // Never include a query string with credentials in an error.
                throw new IOException("Invalid companion address");
            }
            tls = "https".equalsIgnoreCase(uri.getScheme());
            if ((!tls && !"http".equalsIgnoreCase(uri.getScheme())) || uri.getHost() == null
                    || uri.getUserInfo() != null || uri.getFragment() != null
                    || uri.getPort() == 0 || uri.getPort() > 65535) {
                throw new IOException("Invalid companion address");
            }
            String name = uri.getHost();
            host = name.startsWith("[") ? name.substring(1, name.length() - 1) : name;
            port = uri.getPort() == -1 ? (tls ? 443 : 80) : uri.getPort();
            authority = uri.getRawAuthority();
            key = uri.getScheme() + "://" + authority;
            Pin pin = proposal.get();
            if (pin == null) pin = saved;
            digest = tls && pin.matches(key) ? pin.digest : "";
            spki = tls && pin.matches(key) ? pin.spki : "";
            poolKey = key + "#" + digest;
            path = (uri.getRawPath().isEmpty() ? "/" : uri.getRawPath())
                    + (uri.getRawQuery() == null ? "" : "?" + uri.getRawQuery());
        }

        boolean pinned() { return tls && !digest.isEmpty(); }
        boolean isLoopback() {
            return host.startsWith("127.") && host.matches("127(\\.[0-9]{1,3}){3}")
                    || "::1".equals(host) || "localhost".equalsIgnoreCase(host);
        }

        Socket connect(Socket raw) throws IOException {
            return connect(raw, 3000, 3500);
        }

        Socket probeConnect(Socket raw, int timeoutMs) throws IOException {
            int clamped = Math.max(150, Math.min(timeoutMs, 2000));
            return connect(raw, clamped, clamped);
        }

        private Socket connect(Socket raw, int connectMs, int readMs) throws IOException {
            raw.setTcpNoDelay(true);
            raw.setKeepAlive(true);
            raw.setSoTimeout(readMs);
            try {
                raw.connect(new InetSocketAddress(host, port), connectMs);
            } catch (SocketTimeoutException timeout) {
                throw new ConnectTimeout(port);
            }
            if (!tls) return raw;
            SSLSocketFactory factory = digest.isEmpty() ? (SSLSocketFactory) SSLSocketFactory.getDefault()
                    : HttpWire.pinned(host, digest, spki);
            SSLSocket socket = (SSLSocket) factory.createSocket(raw, host, port, true);
            socket.setSoTimeout(readMs);
            SSLParameters parameters = socket.getSSLParameters();
            parameters.setEndpointIdentificationAlgorithm("HTTPS");
            socket.setSSLParameters(parameters);
            socket.startHandshake();
            return socket;
        }
    }

    // Capture the verified pin in the endpoint so a share can use it without
    // changing the viewer's global USB alias.
    static Endpoint probeUsb(String usbUrl, String digest, String spki, String authHeader) {
        if (usbUrl == null || digest == null || digest.isEmpty()) return null;
        beginUsbProbe(usbUrl, digest, spki);
        try {
            Endpoint candidate = new Endpoint(usbUrl);
            if (!candidate.pinned() || !candidate.isLoopback()) return null;
            return probeStatus(usbUrl, authHeader, 400) ? candidate : null;
        } catch (IOException invalid) {
            return null;
        } finally {
            endUsbProbe();
        }
    }

    static boolean probeStatus(String baseUrl, String authHeader, int timeoutMs) {
        try (Socket raw = new Socket()) {
            Endpoint ep = new Endpoint(baseUrl + "/api/status");
            if (!ep.pinned()) return false;
            Socket conn = ep.probeConnect(raw, timeoutMs);
            String req = "GET " + ep.path + " HTTP/1.1\r\n"
                    + "Host: " + ep.authority + "\r\n"
                    + (authHeader == null ? "" : "Authorization: " + authHeader + "\r\n")
                    + "Connection: close\r\n\r\n";
            conn.getOutputStream().write(req.getBytes(StandardCharsets.US_ASCII));
            conn.getOutputStream().flush();
            Response resp = readResponse(conn.getInputStream());
            return resp.code == 200;
        } catch (IOException | RuntimeException e) {
            return false;
        }
    }

    static final class Response {
        final int code;
        boolean closeAfter, avc, requestSync;
        String datagram, cameraPacing, cameraPack, copyResume, framing, videoMode;
        int copySeconds;
        private int length = -1;
        private boolean chunked;

        Response(int code) { this.code = code; }

        InputStream content(InputStream in) {
            return chunked ? new Chunked(in) : in;
        }

        String readBody(InputStream in) throws IOException {
            return new String(readBytes(in, MAX_BODY), StandardCharsets.UTF_8);
        }

        byte[] readBytes(InputStream in, int maxBytes) throws IOException {
            if (code == 204) return new byte[0];
            if (length > maxBytes) throw new IOException("API response too large");
            if (length >= 0) {
                byte[] body = new byte[length];
                readFully(in, body, length);
                return body;
            }
            InputStream body = content(in);
            ByteArrayOutputStream result = new ByteArrayOutputStream(256);
            byte[] buffer = new byte[4096];
            int count;
            while ((count = body.read(buffer)) != -1) {
                if (count > maxBytes - result.size()) throw new IOException("API response too large");
                result.write(buffer, 0, count);
            }
            return result.toByteArray();
        }
    }

    static Response readResponse(InputStream in) throws IOException {
        String line = readLineAscii(in);
        if (line == null) throw new EOFException("Empty HTTP response");
        boolean http10 = line.startsWith("HTTP/1.0 ");
        if ((!http10 && !line.startsWith("HTTP/1.1 ")) || line.length() < 12
                || (line.length() > 12 && line.charAt(12) != ' ')) {
            throw new IOException("Bad HTTP status");
        }
        Response response = new Response(parseNumber(line.substring(9, 12), 10));
        boolean keepAlive = false;
        int total = line.length();
        while (true) {
            line = readLineAscii(in);
            if (line == null) throw new EOFException("Incomplete HTTP headers");
            if (line.isEmpty()) break;
            total += line.length() + 2;
            if (total > MAX_HEADERS) throw new IOException("HTTP headers too large");
            int colon = line.indexOf(':');
            if (colon <= 0) throw new IOException("Invalid HTTP header");
            String name = line.substring(0, colon).toLowerCase(Locale.ROOT);
            String value = line.substring(colon + 1).trim();
            if ("x-ifruit-camera-pack".equals(name)) {
                response.cameraPack = response.cameraPack == null ? value : "";
            } else if ("x-ifruit-camera-pacing".equals(name)) {
                // An unknown or repeated advisory cannot invalidate the video stream.
                response.cameraPacing = response.cameraPacing == null ? value : "";
            } else if ("x-ifruit-framing".equals(name)) {
                response.framing = value;
            } else if ("x-ifruit-video".equals(name)) {
                response.videoMode = value;
            } else if ("x-ifruit-avc".equals(name)) {
                response.avc = "1".equals(value);
            } else if ("x-ifruit-datagram".equals(name)) {
                if (response.datagram != null) throw new IOException("Duplicate video offer");
                response.datagram = value;
            } else if ("x-ifruit-clip-resume".equals(name)) {
                if (response.copyResume != null) throw new IOException("Duplicate copy acknowledgement");
                response.copyResume = value;
            } else if ("x-ifruit-clip-seconds".equals(name)) {
                if (response.copySeconds != 0 || !("30".equals(value) || "60".equals(value)))
                    throw new IOException("Invalid recording window");
                response.copySeconds = Integer.parseInt(value);
            } else if ("x-ifruit-sync".equals(name)) {
                response.requestSync = "1".equals(value);
            } else if ("content-length".equals(name)) {
                int n = parseNumber(value, 10);
                if (response.length >= 0 && response.length != n) throw new IOException("Conflicting lengths");
                response.length = n;
            } else if ("transfer-encoding".equals(name)) {
                if (response.chunked || !"chunked".equalsIgnoreCase(value)) {
                    throw new IOException("Unsupported HTTP transfer encoding");
                }
                response.chunked = true;
            } else if ("connection".equals(name)) {
                String lower = value.toLowerCase(Locale.ROOT);
                if (lower.contains("close")) response.closeAfter = true;
                if (lower.contains("keep-alive")) keepAlive = true;
            }
        }
        if (response.chunked && response.length >= 0) throw new IOException("Ambiguous HTTP framing");
        if ((http10 && !keepAlive) || (!response.chunked && response.length < 0)) response.closeAfter = true;
        return response;
    }

    static int parseNumber(String text, int radix) throws IOException {
        try {
            if (text.startsWith("-") || text.startsWith("+")) throw new NumberFormatException();
            return Integer.parseInt(text, radix);
        } catch (NumberFormatException invalid) {
            throw new IOException("Bad HTTP number");
        }
    }

    static String readLineAscii(InputStream in) throws IOException {
        ByteArrayOutputStream bytes = new ByteArrayOutputStream(64);
        int c;
        while ((c = in.read()) != -1) {
            if (c == '\n') return new String(bytes.toByteArray(), StandardCharsets.US_ASCII);
            if (c == '\r') {
                if (in.read() != '\n') throw new IOException("Invalid HTTP line ending");
                return new String(bytes.toByteArray(), StandardCharsets.US_ASCII);
            }
            if (bytes.size() >= 8192) throw new IOException("HTTP line too long");
            bytes.write(c);
        }
        if (bytes.size() != 0) throw new EOFException("Truncated HTTP line");
        return null;
    }

    static void readFully(InputStream in, byte[] dst, int len) throws IOException {
        for (int done = 0; done < len;) {
            int n = in.read(dst, done, len - done);
            if (n < 0) throw new EOFException("Unexpected EOF");
            done += n;
        }
    }

    // A JPEG, its headers and even its boundary may span independent HTTP chunks.
    private static final class Chunked extends InputStream {
        private final InputStream in;
        private int remaining;
        private boolean first = true;
        private final byte[] one = new byte[1];

        Chunked(InputStream in) { this.in = in; }

        @Override public int read() throws IOException {
            return read(one, 0, 1) == -1 ? -1 : one[0] & 255;
        }

        @Override public int read(byte[] dst, int off, int len) throws IOException {
            if (len == 0) return 0;
            if (remaining < 0) return -1;
            if (remaining == 0) {
                if (!first && (in.read() != '\r' || in.read() != '\n')) throw new IOException("Bad chunk ending");
                first = false;
                String line = readLineAscii(in);
                if (line == null) throw new EOFException("Missing chunk length");
                int semi = line.indexOf(';');
                remaining = parseNumber((semi < 0 ? line : line.substring(0, semi)).trim(), 16);
                if (remaining == 0) {
                    int total = 0;
                    do {
                        line = readLineAscii(in);
                        if (line == null) throw new EOFException("Incomplete HTTP trailers");
                        total += line.length() + 2;
                        if (total > MAX_HEADERS) throw new IOException("HTTP trailers too large");
                    } while (!line.isEmpty());
                    remaining = -1;
                    return -1;
                }
            }
            int n = in.read(dst, off, Math.min(len, remaining));
            if (n < 0) throw new EOFException("Truncated HTTP chunk");
            remaining -= n;
            return n;
        }
    }
}
