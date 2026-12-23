package com.gta6.ifruit;

import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.util.Arrays;
import java.util.concurrent.FutureTask;
import java.util.concurrent.TimeUnit;

import javax.net.ssl.SSLHandshakeException;
import javax.net.ssl.SSLServerSocketFactory;

import static java.nio.charset.StandardCharsets.US_ASCII;

/** Run on a plain JVM using android.jar for type resolution only. */
public final class TransportTest {
    private static final String OK = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}";
    private static final String CHUNKED = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n";

    private static ByteArrayInputStream bytes(String s) {
        return new ByteArrayInputStream(s.getBytes(US_ASCII));
    }

    private static String readRequest(Socket client) throws IOException {
        client.setSoTimeout(2000);
        InputStream in = client.getInputStream();
        String first = HttpWire.readLineAscii(in);
        String line;
        while ((line = HttpWire.readLineAscii(in)) != null && !line.isEmpty()) {}
        assert line != null;
        return first;
    }

    private static void request(Socket client) throws IOException {
        String first = readRequest(client);
        assert first != null && first.startsWith("POST /api/input?");
    }

    private static void fruitBowlCamera() throws Exception {
        try (ServerSocket server = new ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"))) {
            String url = "http://127.0.0.1:" + server.getLocalPort();
            FutureTask<Void> camera = new FutureTask<>(() -> {
                try (Socket client = server.accept()) {
                    for (String expected : new String[] {
                            "/api/aim?t=token&rx=1.000&ry=-0.500",
                            "/api/aim?t=token&rx=0.000&ry=0.000",
                            "/api/input?t=token&btn=X&ms=150",
                            "/api/input?t=token&btn=R3&ms=110",
                            "/api/input?t=token&btn=LB&ms=110",
                            "/api/input?t=token&btn=B&ms=60"
                    }) {
                        String first = readRequest(client);
                        assert ("POST " + expected + " HTTP/1.1").equals(first);
                        client.getOutputStream().write(OK.getBytes(US_ASCII));
                    }
                }
                return null;
            });
            new Thread(camera).start();
            CompanionClient.fruitBowlAim(url, "token", "", 30, 6);
            CompanionClient.fruitBowlAim(url, "token", "", 0, 0);
            for (String action : new String[] {"take", "selfie", "light", "exit"}) {
                CompanionClient.fruitBowlCameraAction(url, "token", "", action);
            }
            camera.get(2, TimeUnit.SECONDS);
        } finally {
            CompanionClient.closeAll();
        }
    }

    // Prime keep-alive, then lose a reply after processing the tap, or return an HTTP error.
    private static void noReplay(String response) throws Exception {
        try (ServerSocket server = new ServerSocket(0, 2, InetAddress.getByName("127.0.0.1"))) {
            String url = "http://127.0.0.1:" + server.getLocalPort();
            FutureTask<Boolean> replay = new FutureTask<>(() -> {
                try (Socket first = server.accept()) {
                    request(first);
                    first.getOutputStream().write(OK.getBytes(US_ASCII));
                    request(first);
                    first.getOutputStream().write(response.getBytes(US_ASCII));
                }
                server.setSoTimeout(300);
                try (Socket second = server.accept()) {
                    request(second);
                    second.getOutputStream().write(OK.getBytes(US_ASCII));
                    return true;
                } catch (SocketTimeoutException expected) {
                    return false;
                }
            });
            new Thread(replay).start();
            String result = CompanionClient.input(url, "token", "", "A", 55);
            assert result.equals("{}");
            IOException error = null;
            try {
                CompanionClient.input(url, "token", "", "B", 55);
            } catch (IOException e) {
                error = e;
            }
            assert !replay.get(2, TimeUnit.SECONDS) : "replayed a game input";
            assert error != null && !error.getMessage().contains("token-body") : "wrong or unsafe error";
            if (response.startsWith("HTTP/1.1 401")) {
                assert ((CompanionClient.HttpException) error).code == 401;
            }
        } finally {
            CompanionClient.closeAll();
        }
    }

    private interface Checked { void run() throws Exception; }

    private static void reject(Checked action) throws Exception {
        try {
            action.run();
            throw new AssertionError("accepted invalid framing");
        } catch (IOException expected) {}
    }

    private static void cancelBlockedInput() throws Exception {
        try (ServerSocket server = new ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"))) {
            server.setSoTimeout(2000);
            String url = "http://127.0.0.1:" + server.getLocalPort();
            FutureTask<Void> input = new FutureTask<>(() -> {
                reject(() -> CompanionClient.input(url, "token", "", "A", 55));
                return null;
            });
            new Thread(input).start();
            try (Socket client = server.accept()) {
                request(client);
                long start = System.nanoTime();
                CompanionClient.closeAll();
                input.get(1, TimeUnit.SECONDS);
                assert System.nanoTime() - start < 1_000_000_000L : "UI teardown blocked on a network read";
            }
        }
    }

    // A trusted certificate issued for localhost must not be accepted for a different host.
    private static void tlsHostname() throws Exception {
        try (ServerSocket server = SSLServerSocketFactory.getDefault().createServerSocket(
                0, 2, InetAddress.getByName("127.0.0.1"))) {
            server.setSoTimeout(3000);
            FutureTask<Void> tls = new FutureTask<>(() -> {
                try (Socket right = server.accept()) {
                    request(right);
                    right.getOutputStream().write(OK.getBytes(US_ASCII));
                }
                try (Socket wrong = server.accept()) {
                    try { request(wrong); } catch (IOException expected) { return null; }
                    throw new AssertionError("sent pairing data to the wrong host");
                }
            });
            new Thread(tls).start();
            String suffix = ":" + server.getLocalPort();
            String body = CompanionClient.input("https://localhost" + suffix, "token", "", "A", 55);
            assert body.equals("{}");
            try {
                CompanionClient.input("https://127.0.0.1" + suffix, "token", "", "A", 55);
                throw new AssertionError("accepted certificate for another host");
            } catch (SSLHandshakeException expected) {}
            tls.get(3, TimeUnit.SECONDS);
        } finally {
            CompanionClient.closeAll();
        }
    }

    private static String body(String wire) throws IOException {
        InputStream in = bytes(wire);
        return HttpWire.readResponse(in).readBody(in);
    }

    private static void multipart() throws IOException {
        String frames = "--frame\r\nContent-Length: 4\r\n\r\nABCD\r\n"
                + "--frame\r\nContent-Length: 2\r\n\r\nEF\r\n--frame--\r\n";
        StringBuilder wire = new StringBuilder(CHUNKED);
        for (char c : frames.toCharArray()) wire.append("1\r\n").append(c).append("\r\n");
        InputStream raw = bytes(wire + "0\r\n\r\n");
        InputStream parts = HttpWire.readResponse(raw).content(raw);
        for (String expected : new String[] {"ABCD", "EF"}) {
            int n = MjpegStream.readPartContentLength(parts);
            byte[] data = new byte[n];
            HttpWire.readFully(parts, data, n);
            assert expected.equals(new String(data, US_ASCII));
        }
        assert MjpegStream.readPartContentLength(parts) == -1;
        byte[] jpeg = {(byte)255, (byte)216, 0, (byte)255, (byte)217};
        assert Arrays.equals(jpeg, MjpegStream.scanNextJpeg(new ByteArrayInputStream(jpeg)));
    }

    public static void main(String[] args) throws Exception {
        noReplay("");
        noReplay("HTTP/1.1 401 Unauthorized\r\nContent-Length: 10\r\n\r\ntoken-body");
        noReplay("HTTP/1.1 409 Conflict\r\nContent-Length: 10\r\n\r\ntoken-body");
        cancelBlockedInput();
        tlsHostname();
        fruitBowlCamera();
        multipart();
        assert body(CHUNKED + "2;ext=1\r\n{}\r\n0\r\nTrailer: ok\r\n\r\n").equals("{}");
        reject(() -> body("HTTP/1.1 200 OK\r\nContent-Length: 100000\r\n\r\n" + "a".repeat(100000)));
        reject(() -> body("HTTP/1.0 200 OK\r\n\r\n" + "a".repeat(100000)));
        reject(() -> body("HTTP/1.1 200 OK\r\nContent-Length: 3\r\nContent-Length: 2\r\n\r\n{}"));
        reject(() -> body("HTTP/1.1 200 OK\r\n" + "Header: abc\r\n".repeat(2000) + "\r\n"));
        reject(() -> body(CHUNKED + "10001\r\n" + "a".repeat(65537) + "\r\n0\r\n\r\n"));
        reject(() -> body(CHUNKED + "-1\r\n"));
        reject(() -> body(CHUNKED + "2\r\n{}XX0\r\n\r\n"));
        reject(() -> body(CHUNKED + "0\r\n"));
        reject(() -> new HttpWire.Endpoint("ftp://localhost:8768/stream"));
        reject(() -> new HttpWire.Endpoint("http://user@localhost/stream"));
        reject(() -> MjpegStream.readPartContentLength(bytes("--frame\r\nContent-Length: -1\r\n\r\n")));
        reject(() -> MjpegStream.readPartContentLength(bytes("--frame\r\nContent-Length: 8oops\r\n\r\n")));
        reject(() -> MjpegStream.readPartContentLength(bytes("--frame\r\nContent-Length: 9999999\r\n\r\n")));
        System.out.println("Transport tests passed");
    }
}
