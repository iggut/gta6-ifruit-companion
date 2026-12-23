package com.gta6.ifruit;

import java.io.ByteArrayOutputStream;
import java.io.EOFException;
import java.io.IOException;
import java.io.InputStream;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.URI;
import java.net.URISyntaxException;
import java.nio.charset.StandardCharsets;
import java.util.Locale;

import javax.net.ssl.SSLParameters;
import javax.net.ssl.SSLSocket;
import javax.net.ssl.SSLSocketFactory;

/** Shared socket setup and bounded HTTP/1.1 framing for the API and MJPEG connections. */
final class HttpWire {
    private static final int MAX_BODY = 64 * 1024; // Short JSON responses only.
    static final int MAX_HEADERS = 16 * 1024;

    private HttpWire() {}

    static final class Endpoint {
        final String key, authority, path;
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
            path = (uri.getRawPath().isEmpty() ? "/" : uri.getRawPath())
                    + (uri.getRawQuery() == null ? "" : "?" + uri.getRawQuery());
        }

        Socket connect(Socket raw) throws IOException {
            raw.setTcpNoDelay(true);
            raw.setKeepAlive(true);
            raw.setSoTimeout(3500);
            raw.connect(new InetSocketAddress(host, port), 3000);
            if (!tls) return raw;
            SSLSocketFactory factory = (SSLSocketFactory) SSLSocketFactory.getDefault();
            SSLSocket socket = (SSLSocket) factory.createSocket(raw, host, port, true);
            socket.setSoTimeout(3500);
            SSLParameters parameters = socket.getSSLParameters();
            parameters.setEndpointIdentificationAlgorithm("HTTPS");
            socket.setSSLParameters(parameters);
            socket.startHandshake();
            return socket;
        }
    }

    static final class Response {
        final int code;
        boolean closeAfter;
        private int length = -1;
        private boolean chunked;

        Response(int code) { this.code = code; }

        InputStream content(InputStream in) {
            return chunked ? new Chunked(in) : in;
        }

        String readBody(InputStream in) throws IOException {
            if (code == 204) return "";
            if (length > MAX_BODY) throw new IOException("API response too large");
            if (length >= 0) {
                byte[] body = new byte[length];
                readFully(in, body, length);
                return new String(body, StandardCharsets.UTF_8);
            }
            InputStream body = content(in);
            ByteArrayOutputStream result = new ByteArrayOutputStream(256);
            byte[] buffer = new byte[4096];
            int count;
            while ((count = body.read(buffer)) != -1) {
                if (count > MAX_BODY - result.size()) throw new IOException("API response too large");
                result.write(buffer, 0, count);
            }
            return new String(result.toByteArray(), StandardCharsets.UTF_8);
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
            if ("content-length".equals(name)) {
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
