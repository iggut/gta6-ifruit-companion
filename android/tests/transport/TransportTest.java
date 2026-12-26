package com.gta6.ifruit;

import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.HashMap;
import java.util.Map;
import java.util.List;
import java.util.concurrent.CountDownLatch;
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
        return readRequest(client, null);
    }

    private static String readRequest(Socket client, Map<String, String> headers) throws IOException {
        client.setSoTimeout(2000);
        InputStream in = client.getInputStream();
        String first = HttpWire.readLineAscii(in);
        String line;
        while ((line = HttpWire.readLineAscii(in)) != null && !line.isEmpty()) {
            if (headers != null) {
                int colon = line.indexOf(':');
                if (colon > 0) {
                    headers.put(line.substring(0, colon).trim().toLowerCase(java.util.Locale.US),
                            line.substring(colon + 1).trim());
                }
            }
        }
        assert line != null;
        return first;
    }

    private static void request(Socket client) throws IOException {
        Map<String, String> headers = new HashMap<>();
        String first = readRequest(client, headers);
        assert first.startsWith("POST /api/input?btn=") && !first.contains("token") : first;
        assert "Bearer token:".equals(headers.get("authorization"));
    }

    private static void fruitBowlCamera() throws Exception {
        try (ServerSocket server = new ServerSocket(0, 2, InetAddress.getByName("127.0.0.1"))) {
            String url = "http://127.0.0.1:" + server.getLocalPort();
            FutureTask<Void> camera = new FutureTask<>(() -> {
                // Aim travels over the dedicated look connection so it never blocks camera buttons.
                try (Socket lookSock = server.accept()) {
                    for (String expected : new String[] {
                            "/api/aim?t=token&rx=1.000&ry=-0.500",
                            "/api/aim?t=token&rx=0.000&ry=0.000"
                    }) {
                        String first = readRequest(lookSock);
                        assert ("POST " + expected + " HTTP/1.1").equals(first);
                        lookSock.getOutputStream().write(OK.getBytes(US_ASCII));
                    }
                }
                try (Socket ctrlSock = server.accept()) {
                    for (String expected : new String[] {
                            "/api/input?t=token&btn=X&ms=150",
                            "/api/input?t=token&btn=R3&ms=110",
                            "/api/input?t=token&btn=LB&ms=110",
                            "/api/input?t=token&btn=B&ms=60"
                    }) {
                        String first = readRequest(ctrlSock);
                        assert ("POST " + expected + " HTTP/1.1").equals(first);
                        ctrlSock.getOutputStream().write(OK.getBytes(US_ASCII));
                    }
                }
                return null;
            });
            new Thread(camera).start();
            new CompanionClient(url, "token", "", true).fruitBowlAim(30, 6);
            new CompanionClient(url, "token", "", true).fruitBowlAim(0, 0);
            for (String action : new String[] {"take", "selfie", "light", "exit"}) {
                new CompanionClient(url, "token", "", true).fruitBowlCameraAction(action, 0);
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
            String result = new CompanionClient(url, "token", "", false).input("A", 55);
            assert result.equals("{}");
            IOException error = null;
            try {
                new CompanionClient(url, "token", "", false).input("B", 55);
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
                reject(() -> new CompanionClient(url, "token", "", false).input("A", 55));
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
            String body = new CompanionClient("https://localhost" + suffix, "token", "", false).input("A", 55);
            assert body.equals("{}");
            try {
                new CompanionClient("https://127.0.0.1" + suffix, "token", "", false).input("A", 55);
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
        // While loading, the relay emits blank lines before the first JPEG.
        String frames = "\r\n\r\n\r\n\r\n--frame\r\nContent-Length: 4\r\n\r\nABCD\r\n"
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

    private static void latestDuringSlowDecode() throws Exception {
        java.io.PipedInputStream input = new java.io.PipedInputStream();
        try (OutputStream out = new java.io.PipedOutputStream(input)) {
            MjpegStream.Reader reader = new MjpegStream.Reader(input);
            Thread pump = new Thread(reader);
            pump.start();
            String prefix = "--frame\r\nContent-Length: 1\r\n\r\n";
            out.write((prefix + "A\r\n").getBytes(US_ASCII));
            MjpegStream.Jpeg first = reader.take(null);
            for (char c = 'B'; c <= 'Z'; c++)
                out.write((prefix + c + "\r\n").getBytes(US_ASCII));
            out.close();
            pump.join(2000);
            assert !pump.isAlive() && first.bytes[0] == 'A' : "tore decoder buffer";
            MjpegStream.Jpeg last = reader.take(first);
            assert last.length == 1 && last.bytes[0] == 'Z' : "decoded a stale frame";
            reject(() -> reader.take(last));
        }
    }

    private static void jpegRoutes() throws IOException {
        final byte ff = (byte) 0xFF;
        byte[] tagged = {
                ff, (byte) 0xD8, ff, (byte) 0xEF, 0, 0x10,
                'I', 'F', 'R', 'T', '1', ':', '8', '9', 'A', 'B', 'C', 'D', 'E', 'F',
                ff, (byte) 0xC0, 0, 0x0B, 8, 4, 0, 2, 0, 1, 1, 0x11, 0, ff, (byte) 0xD9
        };
        MjpegStream.Jpeg frame = new MjpegStream.Jpeg();
        byte[] slot = frame.bytes;
        java.io.ByteArrayOutputStream parts = new java.io.ByteArrayOutputStream();
        for (byte[] image : new byte[][] {tagged, Arrays.copyOf(tagged, 15),
                {ff, (byte) 0xD8, ff, (byte) 0xD9}}) {
            parts.write(("--frame\r\nContent-Length: " + image.length + "\r\n\r\n").getBytes(US_ASCII));
            parts.write(image);
            parts.write("\r\n".getBytes(US_ASCII));
        }
        // Legacy multipart sources can also omit the part length.
        parts.write("--frame\r\nContent-Type: image/jpeg\r\n\r\n".getBytes(US_ASCII));
        parts.write(tagged);
        InputStream wire = new ByteArrayInputStream(parts.toByteArray());
        frame.read(wire);
        assert frame.routeId() == 0x89ab_cdefL;
        assert Arrays.equals(MjpegStream.readJpegDimensions(frame.bytes, frame.length), new int[]{512, 1024});
        frame.read(wire);
        assert frame.bytes == slot && frame.routeId() == 0 : "truncated marker reused stale bytes";
        frame.read(wire);
        assert frame.bytes == slot && frame.routeId() == 0 : "legacy frame inherited route";
        frame.read(wire);
        assert frame.routeId() == 0x89ab_cdefL;
        for (int i = 0; i < 12; i++) {
            frame.bytes[i] ^= 1;
            assert frame.routeId() == 0 : "accepted malformed APP15 prefix at " + i;
            frame.bytes[i] ^= 1;
        }
        for (String id : new String[]{"00000000", "0000000a", "00000G01", "-0000001", "000000010"}) {
            System.arraycopy(id.getBytes(US_ASCII), 0, frame.bytes, 12, id.length());
            assert frame.routeId() == 0 : "accepted invalid route " + id;
        }
        frame.bytes = tagged.clone();
        System.arraycopy("00000001".getBytes(US_ASCII), 0, frame.bytes, 12, 8);
        assert frame.routeId() == 1;
        Arrays.fill(frame.bytes, 12, 20, (byte) 'F');
        assert frame.routeId() == 0xffff_ffffL : "unsigned route truncated";
    }

    private static void jpegDimensions() {
        // SOF0 512x1024 right after SOI.
        byte[] sof0 = {
                (byte) 0xFF, (byte) 0xD8,
                (byte) 0xFF, (byte) 0xC0, 0x00, 0x11, 0x08,
                0x04, 0x00, // height = 1024
                0x02, 0x00, // width = 512
                0x03, 0x01, 0x22, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01
        };
        int[] dims = MjpegStream.readJpegDimensions(sof0, sof0.length);
        assert dims != null && dims[0] == 512 && dims[1] == 1024;

        // APP0 + COM + DRI + SOF2 640x480 with fill bytes before marker.
        byte[] sof2 = {
                (byte) 0xFF, (byte) 0xD8,
                (byte) 0xFF, (byte) 0xE0, 0x00, 0x04, 0x00, 0x00,
                (byte) 0xFF, (byte) 0xFE, 0x00, 0x05, 'a', 'b', 'c',
                (byte) 0xFF, (byte) 0xFF, (byte) 0xC2, 0x00, 0x0B, 0x08,
                0x01, (byte) 0xE0, // height = 480
                0x02, (byte) 0x80, // width = 640
                0x01, 0x01, 0x11, 0x00
        };
        int[] dims2 = MjpegStream.readJpegDimensions(sof2, sof2.length);
        assert dims2 != null && dims2[0] == 640 && dims2[1] == 480;

        // Non-JPEG, truncated, and zero-dimension headers return null so decoding falls back safely.
        assert MjpegStream.readJpegDimensions(new byte[]{0, 1, 2, 3}, 4) == null;
        assert MjpegStream.readJpegDimensions(sof0, 8) == null;
        byte[] zeroW = sof0.clone();
        zeroW[9] = 0;
        zeroW[10] = 0;
        assert MjpegStream.readJpegDimensions(zeroW, zeroW.length) == null;
    }

    private static void managedRoute() throws Exception {
        String[] buttons = {"LEFT", "RIGHT", "UP", "DOWN", "A", "B",
                "APP_FIRST", "APP_SECOND", "APP_WHEEL_UP", "APP_WHEEL_DOWN", "APP_PORTRAIT", "APP_LANDSCAPE"};
        try (ServerSocket server = new ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"))) {
            String url = "http://127.0.0.1:" + server.getLocalPort();
            FutureTask<Void> task = new FutureTask<>(() -> {
                try (Socket peer = server.accept()) {
                    for (long route : new long[]{0, 0xffff_ffffL}) {
                        for (String button : buttons) {
                            if (route == 0 && button.startsWith("APP_")) continue;
                            String line = readRequest(peer);
                            String suffix = route == 0 ? "" : "&route_id=4294967295";
                            assert ("POST /api/input?btn=" + button + "&ms=55" + suffix + " HTTP/1.1").equals(line) : line;
                            peer.getOutputStream().write(OK.getBytes(US_ASCII));
                        }
                    }
                }
                return null;
            });
            new Thread(task).start();
            CompanionClient client = new CompanionClient(url, "tok", "", false);
            for (long route : new long[]{0, 0xffff_ffffL}) {
                for (String button : buttons) {
                    if (route == 0 && button.startsWith("APP_")) {
                        try {
                            client.input(button, 55, route);
                            throw new AssertionError("unscoped app button over HTTP");
                        } catch (IllegalArgumentException expected) {}
                        try {
                            CompanionClient.inputJson(button, 55, route);
                            throw new AssertionError("unscoped app button over WebSocket");
                        } catch (IllegalArgumentException expected) {}
                        continue;
                    }
                    client.input(button, 55, route);
                    String suffix = route == 0 ? "" : ",\"route_id\":4294967295";
                    String json = CompanionClient.inputJson(button, 55, route);
                    assert ("{\"t\":\"input\",\"btn\":\"" + button + "\",\"ms\":55" + suffix + "}").equals(json) : json;
                }
            }
            task.get(2, TimeUnit.SECONDS);
        } finally {
            CompanionClient.closeAll();
        }
    }

    private static void scopedCamera() throws Exception {
        try (ServerSocket server = new ServerSocket(0, 2, InetAddress.getByName("127.0.0.1"))) {
            String url = "http://127.0.0.1:" + server.getLocalPort();
            FutureTask<Void> task = new FutureTask<>(() -> {
                // Motion and buttons have independent keep-alive connections.
                try (Socket aim = server.accept()) {
                    for (String scope : List.of("", "&route_id=4294967295")) {
                        String line = readRequest(aim);
                        assert ("POST /api/look?dx=1.50&dy=-2.25" + scope + " HTTP/1.1").equals(line) : line;
                        aim.getOutputStream().write(OK.getBytes(US_ASCII));
                    }
                }
                try (Socket keys = server.accept()) {
                    for (String scope : List.of("", "&route_id=4294967295")) {
                        String line = readRequest(keys);
                        assert ("POST /api/camera?action=exit" + scope + " HTTP/1.1").equals(line) : line;
                        keys.getOutputStream().write(OK.getBytes(US_ASCII));
                    }
                }
                return null;
            });
            new Thread(task).start();
            CompanionClient client = new CompanionClient(url, "tok", "", false);
            for (long route : new long[]{0, 0xffff_ffffL}) {
                client.look(1.5f, -2.25f, route);
                String suffix = route == 0 ? "" : ",\"route_id\":4294967295";
                assert CompanionClient.lookJson(1.5f, -2.25f, route)
                        .equals("{\"t\":\"look\",\"dx\":1.50,\"dy\":-2.25" + suffix + "}");
                assert CompanionClient.cameraJson("exit", route)
                        .equals("{\"t\":\"camera\",\"action\":\"exit\"" + suffix + "}");
            }
            client.cameraAction("exit", 0);
            client.cameraAction("exit", 0xffff_ffffL);
            task.get(2, TimeUnit.SECONDS);
        } finally {
            CompanionClient.closeAll();
        }
    }

    private static void scopedControls() throws Exception {
        try (ServerSocket server = new ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"))) {
            String url = "http://127.0.0.1:" + server.getLocalPort();
            FutureTask<Void> task = new FutureTask<>(() -> {
                try (Socket peer = server.accept()) {
                    for (String scope : List.of("", "&route_id=4294967295")) {
                        for (String path : List.of(
                                "/api/input/seq?keys=RIGHT%2CA&ms=55&replace=1",
                                "/api/touch?x=0.2500&y=0.5000&down=1",
                                "/api/touch?x=0.2500&y=0.5000&down=0&held_ms=940",
                                "/api/touch?x=0.2500&y=0.5000&down=1",
                                "/api/touch?x=0.2500&y=0.5000&down=0&cancel=1")) {
                            String line = readRequest(peer);
                            assert ("POST " + path + scope + " HTTP/1.1").equals(line) : line;
                            peer.getOutputStream().write(OK.getBytes(US_ASCII));
                        }
                    }
                }
                return null;
            });
            new Thread(task).start();
            CompanionClient client = new CompanionClient(url, "tok", "", false);
            for (long route : new long[]{0, 0xffff_ffffL}) {
                List<String> keys = List.of("RIGHT", "A");
                String scope = route == 0 ? "" : ",\"route_id\":4294967295";
                client.inputSeq(keys, 55, true, route);
                String seq = CompanionClient.inputSeqJson(keys, 55, true, route);
                assert seq.equals("{\"t\":\"seq\",\"keys\":[\"RIGHT\",\"A\"],\"ms\":55,\"replace\":1" + scope + "}") : seq;
                for (boolean cancel : new boolean[]{false, true}) {
                    for (boolean down : new boolean[]{true, false}) {
                        client.touch(.25f, .5f, down, !down && cancel, 940, route);
                        String event = CompanionClient.touchJson(.25f, .5f, down, !down && cancel, 940, route);
                        String fields = down ? "1" : cancel ? "0,\"cancel\":1" : "0,\"held_ms\":940";
                        assert event.equals("{\"t\":\"touch\",\"x\":0.2500,\"y\":0.5000,\"down\":" + fields + scope + "}") : event;
                    }
                }
            }
            task.get(2, TimeUnit.SECONDS);
        } finally {
            CompanionClient.closeAll();
        }
    }

    private static void configHeaderAuth() throws Exception {
        try (ServerSocket server = new ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"))) {
            String url = "http://127.0.0.1:" + server.getLocalPort();
            FutureTask<Void> task = new FutureTask<>(() -> {
                try (Socket client = server.accept()) {
                    Map<String, String> headers = new HashMap<>();
                    String first = readRequest(client, headers);
                    assert "POST /api/config?fps=30&quality=75 HTTP/1.1".equals(first) : first;
                    assert "Bearer tok:1234".equals(headers.get("authorization")) : headers.get("authorization");
                    client.getOutputStream().write(OK.getBytes(US_ASCII));
                }
                return null;
            });
            new Thread(task).start();
            String body = new CompanionClient(url, "tok", "1234", false).config(30, 75);
            assert "{}".equals(body);
            task.get(2, TimeUnit.SECONDS);
        } finally {
            CompanionClient.closeAll();
        }
    }

    private static void webSocketTransport() throws Exception {
        // RFC 6455 §1.3 test vector.
        assert "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=".equals(WsClient.acceptKey("dGhlIHNhbXBsZSBub25jZQ=="));

        try (ServerSocket server = new ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"))) {
            String url = "http://127.0.0.1:" + server.getLocalPort();
            FutureTask<String> srv = new FutureTask<>(() -> {
                try (Socket client = server.accept()) {
                    Map<String, String> headers = new HashMap<>();
                    String first = readRequest(client, headers);
                    assert "GET /api/ws HTTP/1.1".equals(first) : first;
                    assert "Bearer tok:1234".equals(headers.get("authorization")) : headers.get("authorization");
                    String key = headers.get("sec-websocket-key");
                    assert key != null && !key.isEmpty();
                    String accept = WsClient.acceptKey(key);
                    OutputStream out = client.getOutputStream();
                    String resp = "HTTP/1.1 101 Switching Protocols\r\n"
                            + "Upgrade: websocket\r\n"
                            + "Connection: Upgrade\r\n"
                            + "Sec-WebSocket-Accept: " + accept + "\r\n\r\n";
                    out.write(resp.getBytes(US_ASCII));
                    out.flush();

                    // Read one masked text frame sent by the client.
                    InputStream in = client.getInputStream();
                    int b0 = in.read();
                    int b1 = in.read();
                    assert (b0 & 0x0F) == 0x1;
                    assert (b1 & 0x80) != 0;
                    int len = b1 & 0x7F;
                    byte[] mask = new byte[4];
                    HttpWire.readFully(in, mask, 4);
                    byte[] payload = new byte[len];
                    HttpWire.readFully(in, payload, len);
                    for (int i = 0; i < len; i++) payload[i] ^= mask[i & 3];

                    // Send a Ping frame and verify the client replies with Pong.
                    out.write(new byte[]{(byte) 0x89, 0x02, 'h', 'i'});
                    out.flush();
                    int pb0 = in.read();
                    int pb1 = in.read();
                    assert (pb0 & 0x0F) == 0xA && (pb1 & 0x80) != 0;
                    int plen = pb1 & 0x7F;
                    byte[] pmask = new byte[4];
                    HttpWire.readFully(in, pmask, 4);
                    byte[] ppayload = new byte[plen];
                    HttpWire.readFully(in, ppayload, plen);
                    for (int i = 0; i < plen; i++) ppayload[i] ^= pmask[i & 3];
                    assert "hi".equals(new String(ppayload, US_ASCII));

                    // Wait for client's idle keepalive Ping frame and reply with Pong.
                    int ib0 = in.read();
                    int ib1 = in.read();
                    assert (ib0 & 0x0F) == 0x9 && (ib1 & 0x80) != 0 : "expected idle ping";
                    int ilen = ib1 & 0x7F;
                    byte[] imask = new byte[4];
                    HttpWire.readFully(in, imask, 4);
                    if (ilen > 0) HttpWire.readFully(in, new byte[ilen], ilen);
                    out.write(new byte[]{(byte) 0x8A, 0x00});
                    out.flush();

                    // Read a second masked text frame proving the connection stayed healthy.
                    int sb0 = in.read();
                    int sb1 = in.read();
                    assert (sb0 & 0x0F) == 0x1 && (sb1 & 0x80) != 0;
                    int slen = sb1 & 0x7F;
                    byte[] smask = new byte[4];
                    HttpWire.readFully(in, smask, 4);
                    byte[] spayload = new byte[slen];
                    HttpWire.readFully(in, spayload, slen);
                    for (int i = 0; i < slen; i++) spayload[i] ^= smask[i & 3];
                    assert "{\"t\":\"ok\"}".equals(new String(spayload, StandardCharsets.UTF_8));

                    // Clean server close frame.
                    out.write(new byte[]{(byte) 0x88, 0x00});
                    out.flush();
                    return new String(payload, StandardCharsets.UTF_8);
                }
            });
            new Thread(srv).start();

            CountDownLatch opened = new CountDownLatch(1);
            CountDownLatch closed = new CountDownLatch(1);
            WsClient ws = new WsClient(url, "tok", "1234", 120, new WsClient.Listener() {
                @Override public void onStatus(WsClient owner, CompanionClient.Status s) {}
                @Override public void onState(WsClient owner, boolean open) {
                    if (open) opened.countDown();
                    else closed.countDown();
                }
            });
            Thread t = new Thread(ws, "ws-test");
            t.start();
            assert opened.await(2, TimeUnit.SECONDS) : "ws did not open";
            assert ws.dispatch("{\"t\":\"ping\"}");
            Thread.sleep(220);
            assert ws.dispatch("{\"t\":\"ok\"}");
            assert "{\"t\":\"ping\"}".equals(srv.get(2, TimeUnit.SECONDS));
            assert closed.await(2, TimeUnit.SECONDS) : "ws did not close cleanly";
            ws.stop();
            t.join(1000);
        }
    }

    private static void upgrade(Socket peer) throws Exception {
        Map<String, String> h = new HashMap<>();
        readRequest(peer, h);
        String reply = "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                + "Sec-WebSocket-Accept: " + WsClient.acceptKey(h.get("sec-websocket-key")) + "\r\n\r\n";
        peer.getOutputStream().write(reply.getBytes(US_ASCII));
    }

    private static void expectShortText(Socket peer, String expected) throws IOException {
        InputStream in = peer.getInputStream();
        assert in.read() == 0x81;
        int len = in.read();
        assert len >= 128 && len < 254;
        byte[] mask = new byte[4], data = new byte[len - 128];
        HttpWire.readFully(in, mask, mask.length);
        HttpWire.readFully(in, data, data.length);
        for (int i = 0; i < data.length; i++) data[i] ^= mask[i & 3];
        String actual = new String(data, StandardCharsets.UTF_8);
        assert expected.equals(actual) : actual;
    }

    private static void reconnectDuringTouch() throws Exception {
        try (ServerSocket server = new ServerSocket(0, 1, InetAddress.getLoopbackAddress())) {
            CountDownLatch first = new CountDownLatch(1), second = new CountDownLatch(2);
            WsClient ws = new WsClient("http://127.0.0.1:" + server.getLocalPort(), "tok", "", new WsClient.Listener() {
                public void onStatus(WsClient o, CompanionClient.Status s) {}
                public void onState(WsClient o, boolean open) {
                    if (open) { first.countDown(); second.countDown(); }
                }
            });
            String down = CompanionClient.touchJson(.2f, .3f, true, false, 0, 7);
            String move = CompanionClient.touchJson(.2f, .6f, true, false, 0, 7);
            String up = CompanionClient.touchJson(.2f, .6f, false, false, 0, 7);
            assert !ws.dispatchTouch(down, true) : "offline press should allow HTTP";
            assert ws.dispatchTouch(move, false) : "offline move cannot fall back to HTTP";
            server.setSoTimeout(3000);
            Thread worker = new Thread(ws);
            worker.start();
            CompanionClient.Status queued;
            try {
                try (Socket peer = server.accept()) {
                    upgrade(peer);
                    assert first.await(2, TimeUnit.SECONDS);
                    queued = new CompanionClient.Status();
                    assert ws.currentStatus(queued);
                    assert ws.dispatchTouch(down, true);
                    expectShortText(peer, down);
                }
                try (Socket peer = server.accept()) {
                    upgrade(peer);
                    assert second.await(2, TimeUnit.SECONDS);
                    assert !ws.currentStatus(queued) : "previous connection took over after reconnect";
                    assert ws.currentStatus(new CompanionClient.Status());
                    assert ws.dispatchTouch(move, false);
                    assert ws.dispatchTouch(up, false);
                    String back = CompanionClient.inputJson("B", 55, 7);
                    assert ws.dispatch(back);
                    expectShortText(peer, back); // No move or lift from the previous socket.
                    assert ws.dispatchTouch(down, true);
                    assert ws.dispatchTouch(move, false);
                    assert ws.dispatchTouch(up, false);
                    expectShortText(peer, down);
                    expectShortText(peer, move);
                    expectShortText(peer, up);
                }
            } finally { ws.stop(); worker.join(2000); }
        }
    }

    private static void standbyHandoff() throws Exception {
        try (ServerSocket server = new ServerSocket(0, 1, InetAddress.getLoopbackAddress())) {
            server.setSoTimeout(3000);
            CountDownLatch opened = new CountDownLatch(1);
            String base = "http://127.0.0.1:" + server.getLocalPort();
            WsClient.Listener live = new WsClient.Listener() {
                public void onStatus(WsClient o, CompanionClient.Status s) {}
                public void onState(WsClient o, boolean open) { if (open) opened.countDown(); }
            };
            WsClient.Listener standby = new WsClient.Listener() {
                public void onStatus(WsClient o, CompanionClient.Status s) {}
                public void onState(WsClient o, boolean open) {}
            };
            WsClient ws = new WsClient(base, "tok", "1234", live);
            Thread worker = new Thread(ws);
            worker.start();
            CompanionClient credentials = new CompanionClient(base, "tok", "1234", false);
            try (Socket peer = server.accept()) {
                upgrade(peer);
                assert opened.await(2, TimeUnit.SECONDS);
                assert !ws.handoff(new CompanionClient(base, "tok", "1234", true), standby);
                assert !ws.handoff(new CompanionClient(base + "/other", "tok", "1234", false), standby);
                assert !ws.handoff(new CompanionClient(base, "token2", "1234", false), standby);
                PhoneSession session = new PhoneSession(credentials);
                CompanionClient.Status page = new CompanionClient.Status();
                page.batchInput = page.phoneVisible = page.touch = page.scopedInput = true;
                page.routeId = 7;
                session.updateStatus(page, 120);
                session.lastFrame = 125;
                assert session.acceptTouch(true, 130, 130, 7);
                session.deliverTouch(ws, true, .2f, .3f, true, false, 0);
                expectShortText(peer, CompanionClient.touchJson(.2f, .3f, true, false, 0, 7));
                session.active = false;
                CompanionClient.Status field = new CompanionClient.Status();
                field.textInput = true;
                field.routeId = 8;
                String insert = "{\"t\":\"phone_text\",\"action\":\"insert\",\"text\":\"café\",\"route_id\":8}";
                assert !ws.sendEdit(8, field, insert, () -> true) : "HTTP snapshot armed typing";
                ws.receiveStatus(field, 0);
                assert !ws.sendEdit(8, field, insert, () -> false) : "inactive field";
                assert !ws.sendEdit(8, page, insert, () -> true) : "gesture page armed typing";
                assert ws.sendEdit(8, field, insert, () -> true);
                expectShortText(peer, insert);
                ws.receiveStatus(page, 0);
                assert !ws.sendEdit(8, field, insert, () -> true) : "stale draft left device";
                CompanionClient.Status queued = new CompanionClient.Status();
                assert ws.handoff(credentials, standby);
                assert ws.currentStatus(queued) : "same-connection stow lost queued status";
                session.cancelSocketTouch();
                session.cancelSocketTouch();
                expectShortText(peer, CompanionClient.touchJson(0, 0, false, true, 0, 7));
                CompanionClient.Status ringing = new CompanionClient.Status();
                ringing.receivedAt = 500;
                ringing.phonePrompt = PhonePrompt.call(21, 3, "ringing", "Marina", 1600);
                assert !ws.offers(standby, ringing.phonePrompt) : "HTTP status granted a call";
                ws.receiveStatus(ringing, 0);
                PhonePrompt offer = ringing.phonePrompt;
                PhonePrompt.Tap tap = offer.tap(PhonePrompt.Action.ANSWER);
                assert !ws.sendPrompt(live, tap, () -> true);
                assert !ws.sendPrompt(standby, tap, () -> false);
                assert !ws.sendPrompt(standby, offer.tap(PhonePrompt.Action.HANGUP), () -> true);
                CompanionClient.Status heartbeat = new CompanionClient.Status();
                heartbeat.receivedAt = 800;
                heartbeat.phonePrompt = PhonePrompt.call(21, 4, "ringing", "Marina", 1600);
                ws.receiveStatus(heartbeat, 0);
                assert ws.sendPrompt(standby, tap, () -> true);
                expectShortText(peer, "{\"t\":\"phone_call\",\"call_id\":21,\"revision\":3,\"action\":\"answer\"}");
                assert ws.offers(standby, offer);
                CompanionClient.Status regression = new CompanionClient.Status();
                regression.receivedAt = 850;
                regression.phonePrompt = PhonePrompt.call(21, 3, "ringing", "Marina", 1600);
                ws.receiveStatus(regression, 0);
                assert !ws.sendPrompt(standby, tap, () -> true);
                CompanionClient.Status connected = new CompanionClient.Status();
                connected.receivedAt = 900;
                connected.phonePrompt = PhonePrompt.call(22, 5, "connected", "Marina", 1600);
                ws.receiveStatus(connected, 0);
                assert !ws.sendPrompt(standby, offer.tap(PhonePrompt.Action.DECLINE), () -> true);
                CompanionClient.Status text = new CompanionClient.Status();
                text.receivedAt = 1000;
                text.phonePrompt = PhonePrompt.offer(22, 1, "TRAP", "Ana", "Meet up?", 30, 1400);
                PhonePrompt.Tap later = text.phonePrompt.tap(PhonePrompt.Action.LATER);
                assert !ws.sendPrompt(standby, later, () -> true) : "HTTP status armed an offer";
                ws.receiveStatus(text, 0);
                assert !ws.sendPrompt(live, later, () -> true) : "wrong listener";
                assert !ws.sendPrompt(standby, later, () -> false) : "background or expired offer";
                assert ws.sendPrompt(standby, later, () -> true);
                expectShortText(peer, "{\"t\":\"phone_offer\",\"offer_id\":22,\"revision\":1,\"action\":\"later\"}");
                PhonePrompt.Tap held = text.phonePrompt.tap(PhonePrompt.Action.ACCEPT);
                CompanionClient.Status incoming = new CompanionClient.Status();
                incoming.receivedAt = 1200;
                incoming.phonePrompt = PhonePrompt.call(22, 6, "ringing", "Marina", 1600);
                ws.receiveStatus(incoming, 0);
                assert !ws.sendPrompt(standby, held, () -> true) : "offer leaked into call";
                CompanionClient.Status restored = new CompanionClient.Status();
                restored.receivedAt = 1350;
                restored.phonePrompt = PhonePrompt.offer(22, 2, "TRAP", "Ana", "Meet up?", 29, 1400);
                ws.receiveStatus(restored, 0);
                assert !ws.sendPrompt(standby, held, () -> true) : "offer tap survived intervening call";
                assert ws.offers(standby, restored.phonePrompt);
                assert ws.handoff(credentials, live);
                assert !ws.sendPrompt(standby, connected.phonePrompt.tap(PhonePrompt.Action.HANGUP), () -> true);
                assert !ws.sendPrompt(standby, restored.phonePrompt.tap(PhonePrompt.Action.ACCEPT), () -> true);
                String back = CompanionClient.inputJson("B", 55, 9);
                assert ws.dispatch(back);
                expectShortText(peer, back);
            } finally { ws.stop(); worker.join(2000); }
            assert !ws.handoff(credentials, live);
            assert !ws.currentStatus(new CompanionClient.Status());
        }
    }

    // Inject a failure after bytes have reached the peer. The caller must not resend.
    private static void uncertainDelivery(boolean touch) throws Exception {
        try (ServerSocket server = new ServerSocket(0, 1, InetAddress.getLoopbackAddress())) {
            CountDownLatch opened = new CountDownLatch(1);
            CountDownLatch closed = new CountDownLatch(1);
            java.util.concurrent.atomic.AtomicInteger closes = new java.util.concurrent.atomic.AtomicInteger();
            java.util.concurrent.atomic.AtomicInteger errors = new java.util.concurrent.atomic.AtomicInteger();
            WsClient ws = new WsClient("http://127.0.0.1:" + server.getLocalPort(), "tok", "1234", new WsClient.Listener() {
                public void onStatus(WsClient o, CompanionClient.Status s) {}
                public void onError(WsClient o, String reason) {
                    assert "delivery_unknown".equals(reason);
                    errors.incrementAndGet();
                }
                public void onState(WsClient o, boolean open) {
                    if (open) opened.countDown();
                    else { closes.incrementAndGet(); closed.countDown(); }
                }
            });
            assert !ws.dispatch("offline");
            Thread worker = new Thread(ws);
            worker.start();
            server.setSoTimeout(2500);
            try (Socket peer = server.accept()) {
                upgrade(peer);
                assert opened.await(2, TimeUnit.SECONDS);
                java.lang.reflect.Field f = WsClient.class.getDeclaredField("activeOut");
                f.setAccessible(true);
                f.set(ws, new java.io.FilterOutputStream((OutputStream) f.get(ws)) {
                    @Override public void flush() throws IOException {
                        super.flush();
                        throw new IOException("after delivery");
                    }
                });
                String message = touch ? CompanionClient.touchJson(.4f, .6f, true, false, 0, 7) : "B";
                assert (touch ? ws.dispatchTouch(message, true) : ws.dispatch(message)) : "HTTP fallback would repeat input";
                expectShortText(peer, message);
                assert closed.await(2, TimeUnit.SECONDS);
                assert !ws.isOpen() && closes.get() == 1 && errors.get() == 1;
            } finally { ws.stop(); worker.join(2000); }
        }
    }

    private static void credentials() {
        CompanionClient c = new CompanionClient("http://localhost", "a+b", "0032", false);
        assert "http://localhost/stream".equals(c.streamUrl());
        assert "Bearer a+b:0032".equals(c.authHeader);
        CompanionClient legacy = new CompanionClient(c.base, c.token, c.pin, true);
        assert legacy.authHeader == null && legacy.streamUrl().endsWith("?t=a%2Bb&pin=0032");
        for (String bad : new String[]{"a\rb", "a\nb", "a:b", "a b"}) {
            try {
                CompanionClient.bearerHeader(bad, "0123");
                throw new AssertionError("invalid credentials accepted");
            } catch (IllegalArgumentException expected) {}
        }
    }

    public static void main(String[] args) throws Exception {
        noReplay("");
        noReplay("HTTP/1.1 401 Unauthorized\r\nContent-Length: 10\r\n\r\ntoken-body");
        noReplay("HTTP/1.1 409 Conflict\r\nContent-Length: 10\r\n\r\ntoken-body");
        cancelBlockedInput();
        tlsHostname();
        fruitBowlCamera();
        scopedCamera();
        managedRoute();
        scopedControls();
        configHeaderAuth();
        webSocketTransport();
        reconnectDuringTouch();
        standbyHandoff();
        uncertainDelivery(false);
        uncertainDelivery(true);
        credentials();
        multipart();
        latestDuringSlowDecode();
        jpegDimensions();
        jpegRoutes();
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
