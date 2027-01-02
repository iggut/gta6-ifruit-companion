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

    private static void pairingCheck(boolean denied) throws Exception {
        try (ServerSocket server = new ServerSocket(0, 2, InetAddress.getByName("127.0.0.1"))) {
            server.setSoTimeout(2200);
            CompanionClient client = new CompanionClient("http://127.0.0.1:" + server.getLocalPort(),
                    "token", "pin", false);
            FutureTask<Void> peer = new FutureTask<>(() -> {
                for (int i = 0; i < (denied ? 1 : 2); i++) {
                    try (Socket socket = server.accept()) {
                        Map<String, String> headers = new HashMap<>();
                        assert "GET /api/status HTTP/1.1".equals(readRequest(socket, headers));
                        assert "Bearer token:pin".equals(headers.get("authorization"));
                        if (denied || i == 1) {
                            String code = denied ? "403 Forbidden" : "200 OK";
                            socket.getOutputStream().write(("HTTP/1.1 " + code +
                                    "\r\nContent-Length: 2\r\n\r\n{}").getBytes(US_ASCII));
                        } // First successful authentication can lose the status response.
                    }
                }
                return null;
            });
            new Thread(peer).start();
            try {
                assert "{}".equals(client.pairingStatusBody()) && !denied;
            } catch (CompanionClient.HttpException e) {
                assert denied && e.code == 403;
            } finally {
                peer.get(4, TimeUnit.SECONDS);
            }
        }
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
            CompanionClient client = new CompanionClient(url, "token", "", false);
            String result = client.input("A", 55);
            assert result.equals("{}");
            long now = System.nanoTime();
            assert client.recentHttpMs(now) >= 0;
            assert client.recentHttpMs(now + 5_000_000_000L) == -1;
            assert new CompanionClient(url, "token", "", false).recentHttpMs(now) == -1;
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

    // A pin mismatch fails even when the platform would trust the certificate.
    private static void usbLoopbackPin() throws Exception {
        java.security.KeyStore keys = java.security.KeyStore.getInstance("PKCS12");
        try (InputStream file = new java.io.FileInputStream(System.getProperty("javax.net.ssl.keyStore"))) {
            keys.load(file, System.getProperty("javax.net.ssl.keyStorePassword").toCharArray());
        }
        java.security.cert.X509Certificate cert = (java.security.cert.X509Certificate) keys.getCertificate("test");
        String pin = HttpWire.sha256Hex(cert.getEncoded());
        String spki = HttpWire.spkiDigest(cert);
        try (ServerSocket server = SSLServerSocketFactory.getDefault().createServerSocket(
                0, 2, InetAddress.getByName("127.0.0.2"))) {
            server.setSoTimeout(4000);
            FutureTask<Void> peer = new FutureTask<>(() -> {
                try (Socket wrong = server.accept()) {
                    try { readRequest(wrong); } catch (IOException expected) {}
                }
                for (int i = 0; i < 2; i++) {
                    try (Socket right = server.accept()) {
                        readRequest(right);
                        right.getOutputStream().write(OK.getBytes(US_ASCII));
                    }
                }
                return null;
            });
            new Thread(peer).start();
            String usbUrl = "https://127.0.0.2:" + server.getLocalPort();
            // Mismatched pin on aliased endpoint must fail.
            HttpWire.beginUsbProbe(usbUrl, "0".repeat(64), spki);
            try {
                assert !HttpWire.probeStatus(usbUrl, "Bearer token:pin", 1000) : "mismatched USB cert accepted";
            } finally {
                HttpWire.endUsbProbe();
            }
            // Matching pin aliased from LAN origin must succeed.
            HttpWire.paired("https://192.168.2.37:53317", pin, spki);
            HttpWire.setUsbAlias(usbUrl);
            try {
                // Reading Config.host() in the handset service re-publishes the LAN pin.
                HttpWire.paired("https://192.168.2.37:53317", pin, spki);
                assert new HttpWire.Endpoint(usbUrl).pinned() : "config refresh lost the USB pin";
                assert HttpWire.probeStatus(usbUrl, "Bearer token:pin", 1000) : "matching USB alias rejected";
                assert HttpWire.probeUsb(usbUrl, "", "", "Bearer token:pin") == null;
                HttpWire.Endpoint share = HttpWire.probeUsb(usbUrl, pin, spki, "Bearer token:pin");
                assert share != null && share.pinned() : "matching USB share rejected";
                HttpWire.paired("https://192.168.2.37:53317", "0".repeat(64), "");
                assert !new HttpWire.Endpoint(usbUrl).pinned() : "alias carried over to a different PC";
                assert HttpWire.lastVerifiedSpki(usbUrl).isEmpty();
                assert share.pinned() : "independent share lost its pin";
            } finally {
                HttpWire.paired("", "");
            }
            peer.get(4, TimeUnit.SECONDS);
        }
    }

    private static void pinnedTls() throws Exception {
        java.security.KeyStore keys = java.security.KeyStore.getInstance("PKCS12");
        try (InputStream file = new java.io.FileInputStream(System.getProperty("javax.net.ssl.keyStore"))) {
            keys.load(file, System.getProperty("javax.net.ssl.keyStorePassword").toCharArray());
        }
        StringBuilder pin = new StringBuilder();
        byte[] leaf = keys.getCertificate("test").getEncoded();
        for (byte b : java.security.MessageDigest.getInstance("SHA-256").digest(leaf))
            pin.append(String.format("%02x", b & 255));
        phoneAlerts(pin.toString());
        try (ServerSocket server = SSLServerSocketFactory.getDefault().createServerSocket(
                0, 2, InetAddress.getByName("127.0.0.2"))) {
            server.setSoTimeout(4000);
            FutureTask<Void> task = new FutureTask<>(() -> {
                try (Socket wrong = server.accept()) {
                    try { request(wrong); throw new AssertionError("pairing reached the wrong key"); }
                    catch (IOException expected) {}
                }
                try (Socket right = server.accept()) {
                    request(right);
                    right.getOutputStream().write(OK.getBytes(US_ASCII));
                }
                return null;
            });
            new Thread(task).start();
            String host = "https://127.0.0.2:" + server.getLocalPort();
            HttpWire.paired(host, pin.toString());
            HttpWire.beginPair(host, "0".repeat(64));
            try {
                new CompanionClient(host, "token", "", false).input("A", 55);
                throw new AssertionError("mismatched pin accepted");
            } catch (SSLHandshakeException expected) {
            } finally {
                HttpWire.endPair();
            }
            assert new CompanionClient(host, "token", "", false).input("A", 55).equals("{}");
            task.get(4, TimeUnit.SECONDS);
        } finally {
            HttpWire.paired("", "");
            CompanionClient.closeAll();
        }
        // Verify SPKI recovery pinning on a real TLS socket.
        java.security.cert.X509Certificate cert = (java.security.cert.X509Certificate) keys.getCertificate("test");
        String spki = HttpWire.spkiDigest(cert);
        try (ServerSocket server = SSLServerSocketFactory.getDefault().createServerSocket(
                0, 2, InetAddress.getByName("127.0.0.2"))) {
            server.setSoTimeout(4000);
            FutureTask<Void> task = new FutureTask<>(() -> {
                try (Socket wrongSpki = server.accept()) {
                    try { request(wrongSpki); throw new AssertionError("wrong SPKI accepted"); }
                    catch (IOException expected) {}
                }
                try (Socket rightSpki = server.accept()) {
                    request(rightSpki);
                    rightSpki.getOutputStream().write(OK.getBytes(US_ASCII));
                }
                return null;
            });
            new Thread(task).start();
            String host = "https://127.0.0.2:" + server.getLocalPort();
            HttpWire.beginRecovery(host, pin.toString(), "f".repeat(64));
            try {
                new CompanionClient(host, "token", "", false).input("A", 55);
                throw new AssertionError("mismatched SPKI accepted");
            } catch (SSLHandshakeException expected) {
            } finally {
                HttpWire.endRecovery();
            }
            HttpWire.beginRecovery(host, pin.toString(), spki);
            try {
                assert new CompanionClient(host, "token", "", false).input("A", 55).equals("{}");
                assert spki.equals(HttpWire.lastVerifiedSpki(host));
            } finally {
                HttpWire.endRecovery();
            }
            task.get(4, TimeUnit.SECONDS);
        } finally {
            HttpWire.paired("", "");
            CompanionClient.closeAll();
        }
    }

    private static void oneShotMap() throws Exception {
        try (ServerSocket server = SSLServerSocketFactory.getDefault().createServerSocket(
                0, 3, InetAddress.getByName("127.0.0.1"))) {
            server.setSoTimeout(3500);
            String host = "https://localhost:" + server.getLocalPort();
            FutureTask<Void> tls = new FutureTask<>(() -> {
                for (String response : new String[]{OK,
                        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n",
                        "HTTP/1.1 200 OK\r\nContent-Length: 2097153\r\n\r\n"}) {
                    try (Socket socket = server.accept()) {
                        Map<String,String> headers = new HashMap<>();
                        assert readRequest(socket, headers).equals("GET /api/gps/background HTTP/1.1");
                        assert "Bearer token:1234".equals(headers.get("authorization"));
                        socket.getOutputStream().write(response.getBytes(US_ASCII));
                    }
                }
                return null;
            });
            new Thread(tls).start();
            for (CompanionClient c : new CompanionClient[]{
                    new CompanionClient(host, "token", "1234", true),
                    new CompanionClient(host.replace("https:", "http:"), "token", "1234", false),
                    new CompanionClient(host, "", "", false)}) {
                try {
                    c.gpsBackground();
                    throw new AssertionError("accepted an unpaired map download");
                } catch (IOException expected) { }
            }
            CompanionClient client = new CompanionClient(host, "token", "1234", false);
            assert Arrays.equals(client.gpsBackground(), "{}".getBytes(US_ASCII));
            try {
                client.gpsBackground();
                throw new AssertionError("accepted missing map");
            } catch (CompanionClient.HttpException expected) { assert expected.code == 404; }
            try {
                client.gpsBackground();
                throw new AssertionError("accepted oversized image");
            } catch (IOException expected) { }
            tls.get(4, TimeUnit.SECONDS);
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

    private static void asynchronousHeartbeat() throws Exception {
        String ok = "HTTP/1.1 204 No Content\r\n\r\n";
        CountDownLatch writing = new CountDownLatch(1), release = new CountDownLatch(1);
        java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream() {
            @Override public void flush() throws IOException {
                writing.countDown();
                try {
                    if (!release.await(2, TimeUnit.SECONDS)) throw new IOException("write timeout");
                } catch (InterruptedException e) { throw new IOException(e); }
            }
        };
        ShareWire wire = new ShareWire("", bytes(ok + ok), out);
        wire.keepAlive();
        if (!writing.await(1, TimeUnit.SECONDS) || wire.pollHeartbeat())
            throw new AssertionError("UDP blocked on TLS heartbeat");
        try {
            wire.keepAlive();
            throw new AssertionError("two heartbeat writers");
        } catch (IOException expected) { /* Single outstanding writer. */ }
        release.countDown();
        if (!wire.video(new byte[]{1}, 42) || !wire.drain() || !wire.pollHeartbeat())
            throw new AssertionError("failed to resume reliable transport");
        String requests = out.toString(US_ASCII);
        if (!requests.startsWith("POST /api/share/frame") || !requests.contains("POST /api/share/avc"))
            throw new AssertionError("heartbeat request order");
        ShareWire ended = new ShareWire("", bytes("HTTP/1.1 409 Conflict\r\n\r\n"), out);
        ended.keepAlive();
        try {
            ended.drain();
            throw new AssertionError("continued after rejected heartbeat");
        } catch (IOException expected) { /* Stop sharing. */ }
    }

    private static void datagrams() throws Exception {
        asynchronousHeartbeat();
        String ok = "HTTP/1.1 204 No Content\r\n";
        java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
        ShareWire wire = new ShareWire(" HTTP/1.1\r\nContent-Type: ", bytes(ok + "\r\n"), out);
        if (wire.offer() != null || !out.toString(US_ASCII).contains("X-iFruit-Datagram: 1\r\n")
                || !out.toString(US_ASCII).contains("X-iFruit-Delivery: 1\r\n"))
            throw new AssertionError("legacy relay negotiation");
        String offer = "ab".repeat(32) + "cd".repeat(32);
        wire = new ShareWire("", bytes(ok + "X-iFruit-Datagram: " + offer + "\r\n\r\n"), out);
        if (!offer.equals(wire.offer())) throw new AssertionError("missing encrypted video offer");

        try (java.net.DatagramSocket peer = new java.net.DatagramSocket(0, InetAddress.getLoopbackAddress())) {
            peer.setSoTimeout(2000);
            java.net.InetSocketAddress address = new java.net.InetSocketAddress(
                    peer.getLocalAddress(), peer.getLocalPort());
            ShareStats stats = new ShareStats();
            try {
                ShareDatagram.connect(address, offer, stats);
                throw new AssertionError("missing probe feedback accepted");
            } catch (SocketTimeoutException expected) { /* use TCP */ }
            java.net.DatagramPacket packet = new java.net.DatagramPacket(new byte[1201], 1201);
            peer.receive(packet);
            FutureTask<ShareDatagram> connect = new FutureTask<>(() -> ShareDatagram.connect(address, offer, stats));
            new Thread(connect).start();
            peer.receive(packet);
            if (packet.getLength() != 28) throw new AssertionError("probe length");
            byte[] key = new byte[32];
            Arrays.fill(key, (byte)0xcd);
            javax.crypto.Cipher ack = javax.crypto.Cipher.getInstance("AES/GCM/NoPadding");
            ack.init(javax.crypto.Cipher.ENCRYPT_MODE, new javax.crypto.spec.SecretKeySpec(key, "AES"),
                    new javax.crypto.spec.GCMParameterSpec(128, new byte[12]));
            byte[] reply = new byte[30];
            ack.doFinal(new byte[]{0, (byte)204}, 0, 2, reply, 12);
            peer.send(new java.net.DatagramPacket(reply, reply.length, packet.getSocketAddress()));
            try (ShareDatagram stream = connect.get(2, TimeUnit.SECONDS)) {
                ShareTransport policy = new ShareTransport(ShareTransport.AUTO);
                stream.send(new byte[ShareDatagram.FRAGMENT + 1], 200, 210);
                packet.setLength(1201);
                peer.receive(packet);
                if (packet.getLength() != 1200) throw new AssertionError("datagram size");
                peer.receive(packet);
                if (packet.getLength() != 41) throw new AssertionError("tail fragment");
                // A real authenticated acceptance is counted once even if duplicated.
                java.nio.ByteBuffer.wrap(reply).putLong(1);
                ack.init(javax.crypto.Cipher.ENCRYPT_MODE, new javax.crypto.spec.SecretKeySpec(key, "AES"),
                        new javax.crypto.spec.GCMParameterSpec(128, reply, 0, 12));
                ack.doFinal(new byte[]{0, (byte)204}, 0, 2, reply, 12);
                for (int i = 0; i < 2; i++)
                    peer.send(new java.net.DatagramPacket(reply, reply.length, packet.getSocketAddress()));
                // The peer already sent the reply. A late phone poll alone
                // can put it in the slow tail even on a loopback connection.
                Thread.sleep(410);
                int udp = ShareStats.Path.UDP.ordinal();
                for (int i = 0; i < 100 && stats.snapshot(0).feedback[udp].length == 0; i++) {
                    stream.poll(220, policy);
                    Thread.sleep(2);
                }
                stream.send(new byte[10], 240, 240);
                // A negotiated relay can send a cumulative timing record.
                // Corrupted, oversized and duplicate packets must not alter it.
                byte[] extended = new byte[54];
                java.nio.ByteBuffer.wrap(extended).putLong(2);
                byte[] body = java.nio.ByteBuffer.allocate(26).putShort((short)204)
                        .putInt(1).putInt(1).putInt(310000).putInt(40)
                        .putInt(300000).putInt(12000).array();
                ack.init(javax.crypto.Cipher.ENCRYPT_MODE, new javax.crypto.spec.SecretKeySpec(key, "AES"),
                        new javax.crypto.spec.GCMParameterSpec(128, extended, 0, 12));
                ack.doFinal(body, 0, body.length, extended, 12);
                byte[] corrupt = extended.clone();
                corrupt[22] ^= 1;
                for (byte[] invalid : new byte[][]{corrupt, Arrays.copyOf(extended, 55),
                        Arrays.copyOf(extended, 30)}) {
                    peer.send(new java.net.DatagramPacket(invalid, invalid.length, packet.getSocketAddress()));
                }
                stream.poll(241, policy);
                if (stats.snapshot(0).feedback[udp].length != 1) throw new AssertionError("invalid timing");
                for (int i = 0; i < 2; i++)
                    peer.send(new java.net.DatagramPacket(extended, extended.length, packet.getSocketAddress()));
                for (int i = 0; i < 100 && stats.snapshot(0).feedback[udp].length == 1; i++) {
                    stream.poll(242, policy);
                    Thread.sleep(2);
                }
                stream.send(new byte[10], 245, 245);
                // The third picture has no authenticated response.
                if (stream.poll(250, policy) != 204) throw new AssertionError("false negative feedback");
                try {
                    if (stream.poll(561, policy) != 205 || stream.poll(650, policy) != 204)
                        throw new AssertionError("missing or repeated proactive refresh");
                    stream.poll(1095, policy);
                    throw new AssertionError("lost feedback did not time out");
                } catch (IOException expected) { /* reset with JPEG and resume AVC on TCP */ }
                ShareStats.Snapshot data = stats.snapshot(System.nanoTime());
                if (data.sent[udp] != 3 || data.feedback[udp].length != 2 || data.refreshes != 0
                        || data.feedback[udp][0] < 400_000_000L || !data.report().contains("1 of 2 over 250 ms")
                        || !data.report().contains("1 of 1 over 250 ms · 310.0 ms max")
                        || data.bytes != ShareDatagram.FRAGMENT + 21)
                    throw new AssertionError("UDP report included probe, duplicate or proactive refresh");
            }
        }
    }

    private static void boundedVideo() throws IOException {
        String ok = "HTTP/1.1 204 No Content\r\n\r\n";
        String skip = "HTTP/1.1 204 No Content\r\nX-iFruit-Sync: 1\r\n\r\n";
        java.io.ByteArrayOutputStream sent = new java.io.ByteArrayOutputStream();
        ShareWire live = new ShareWire(" HTTP/1.1\r\nContent-Type: ", bytes(skip + ok), sent);
        if (!live.video(new byte[]{1}, 987) || !live.video(new byte[]{2}, 988)
                || !live.takeSync() || live.takeSync() || !live.drain()
                || !sent.toString(java.nio.charset.StandardCharsets.US_ASCII).contains("X-iFruit-Frame-Ms: 987\r\n"))
            throw new AssertionError("missing keyframe request after late picture");
        ShareStats.Snapshot report = live.stats.snapshot(System.nanoTime());
        int tcp = ShareStats.Path.TCP.ordinal();
        if (report.refreshes != 1 || report.feedback[tcp].length != 1 || report.sent[tcp] != 2)
            throw new AssertionError("refresh was counted as acceptance");
        String reject = "HTTP/1.1 422 Unprocessable Entity\r\nContent-Length: 3\r\n\r\nbad";
        byte[] picture = {1, 2, 3};
        ByteArrayInputStream in = bytes(ok + ok + ok);
        java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
        ShareWire wire = new ShareWire(" HTTP/1.1\r\nContent-Type: ", in, out);
        if (!wire.video(picture, 100) || in.available() != 3 * ok.length())
            throw new AssertionError("first upload waited for its response");
        if (!wire.video(picture, 100) || in.available() != 2 * ok.length())
            throw new AssertionError("unbounded upload");
        if (!wire.drain() || in.available() != ok.length())
            throw new AssertionError("last response lost at idle");
        wire.post("frame", null);
        if (in.available() != 0 || !out.toString(US_ASCII).contains("video/avc"))
            throw new AssertionError("heartbeat ordering");
        report = wire.stats.snapshot(System.nanoTime());
        if (report.bytes != 6 || report.feedback[tcp].length != 2 || report.latest != ShareStats.Path.TCP)
            throw new AssertionError("heartbeat was counted as a picture");
        in = bytes(reject + reject + ok);
        wire = new ShareWire("", in, out);
        if (!wire.video(picture, 100) || wire.video(picture, 100) || in.available() != ok.length())
            throw new AssertionError("did not drain dependent rejection");
        wire.post("frame", picture);
        report = wire.stats.snapshot(System.nanoTime());
        if (report.latest != ShareStats.Path.JPEG || report.feedback[tcp].length != 0
                || report.feedback[ShareStats.Path.JPEG.ordinal()].length != 1)
            throw new AssertionError("rejected AVC included in JPEG timings");
        if (in.available() != 0) throw new AssertionError("JPEG misaligned");
        wire = new ShareWire("", bytes("HTTP/1.1 409 Conflict\r\n\r\n"), out);
        wire.video(picture, 100);
        try {
            wire.drain();
            throw new AssertionError("continued after session loss");
        } catch (IOException expected) { /* Session must end. */ }
    }

    private static void shareNegotiation() throws IOException {
        String empty = "HTTP/1.1 204 No Content\r\n\r\n";
        InputStream wire = bytes(empty + "HTTP/1.1 204 No Content\r\nX-iFruit-AVC: 1\r\n\r\n"
                + "HTTP/1.1 422 Unprocessable Entity\r\nContent-Length: 3\r\n\r\nbad" + empty);
        if (HttpWire.readResponse(wire).avc) throw new AssertionError("Legacy server");
        if (!HttpWire.readResponse(wire).avc) throw new AssertionError("AVC capability");
        HttpWire.Response rejected = HttpWire.readResponse(wire);
        if (rejected.code != 422 || rejected.closeAfter || !"bad".equals(rejected.readBody(wire))
                || HttpWire.readResponse(wire).code != 204)
            throw new AssertionError("JPEG fallback on the same connection");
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

    static MjpegStream.Jpeg cameraFrame(long time) {
        MjpegStream.Jpeg f = new MjpegStream.Jpeg();
        byte ff = (byte) 0xff;
        java.io.ByteArrayOutputStream jpg = new java.io.ByteArrayOutputStream();
        jpg.writeBytes(new byte[]{ff, (byte) 0xd8, ff, (byte) 0xef, 0, 0x10});
        jpg.writeBytes("IFRT1:00000031".getBytes(US_ASCII));
        if (time >= 0) {
            jpg.writeBytes(new byte[]{ff, (byte) 0xef, 0, 0x14});
            jpg.writeBytes(String.format("IFTS1:%012X", time).getBytes(US_ASCII));
        }
        jpg.writeBytes(new byte[]{ff, (byte) 0xc0, 0, 0x0b, 8, 4, 0, 2, 0, 1, 1, 0x11, 0, ff, (byte) 0xd9});
        f.bytes = jpg.toByteArray();
        f.length = f.bytes.length;
        return f;
    }

    private static byte[] sourceMovie(long... stamps) throws IOException {
        java.io.ByteArrayOutputStream data = new java.io.ByteArrayOutputStream();
        java.io.DataOutputStream out = new java.io.DataOutputStream(data);
        out.writeInt(stamps.length);
        for (long time : stamps) {
            MjpegStream.Jpeg jpeg = cameraFrame(time);
            out.writeInt(jpeg.length);
            out.write(jpeg.bytes);
        }
        return data.toByteArray();
    }

    private static SourceCopy.Frames sourceReader(byte[] bytes) throws IOException {
        return new SourceCopy.Frames(new java.io.DataInputStream(
                new ByteArrayInputStream(bytes)), 49, 10_000, 1_010_000);
    }

    private static java.io.DataInputStream streamOf(byte[] bytes) {
        return new java.io.DataInputStream(new ByteArrayInputStream(bytes));
    }

    private static void resumeMovieChecks() throws Exception {
        for (int window : new int[]{30, 60}) {
            assert !SourceCopy.pastLimit(window, window * 1000L - 1);
            assert !SourceCopy.pastLimit(window, window * 1000L);
            assert SourceCopy.pastLimit(window, window * 1000L + 1);
            assert SourceCopy.pastLimit(window, 180_000);
        }
        assert !SourceCopy.pastLimit(-1, 180_000);
        assert !SourceCopy.pastLimit(0, 180_000);
        assert SourceCopy.recordingLabel(0, 250).equals("Checking PC copy…");
        assert SourceCopy.recordingLabel(-1, 250).equals("Phone only · PC unavailable");
        assert SourceCopy.recordingLabel(30, 0).equals("PC copy · 30 s left");
        assert SourceCopy.recordingLabel(60, 30_001).equals("PC copy · 30 s left");
        assert SourceCopy.recordingLabel(30, 29_999).equals("PC copy · 1 s left");
        assert SourceCopy.recordingLabel(30, 30_001).equals("Phone only · PC limit reached");
        long[] times = {50_000, 300_000, 1_010_000};
        byte[] movie = sourceMovie(times);
        // Disconnect anywhere, including the count, length fields and JPEG bodies.
        for (int end = 0; end < movie.length; end++) {
            int[] calls = {0};
            int complete = Math.max(0, end - 4) / ((movie.length - 4) / times.length);
            SourceCopy.Progress progress = new SourceCopy.Progress();
            assert progress.label().equals("Getting PC copy…");
            SourceCopy.Frames frames = new SourceCopy.Frames(streamOf(Arrays.copyOf(movie, end)),
                    49, 10_000, 1_010_000, 30, 1_010_000, skip -> {
                assert skip == complete && ++calls[0] == 1;
                assert progress.retrying() && progress.label().equals("Reconnecting to PC…");
                return streamOf(sourceMovie(Arrays.copyOfRange(times, skip, times.length)));
            }, progress);
            int read = 0;
            for (long time : times) {
                assert frames.next().ptsUs == time - times[0];
                read++;
                String prefix = read > complete ? "PC copy resumed" : "PC copy";
                assert !progress.retrying();
                assert progress.label().equals(read == times.length ? "Saving PC copy…"
                        : prefix + " · " + (100 * read / times.length) + "%");
            }
            assert frames.next() == null && calls[0] == 1;
        }
        int split = sourceMovie(50_000).length + 10;
        for (byte[] suffix : new byte[][]{sourceMovie(300_000), sourceMovie(50_000, 1_010_000),
                sourceMovie(300_000, 700_000), Arrays.copyOf(sourceMovie(300_000, 1_010_000), 12)}) {
            int[] calls = {0};
            SourceCopy.Progress progress = new SourceCopy.Progress();
            SourceCopy.Frames frames = new SourceCopy.Frames(streamOf(Arrays.copyOf(movie, split)),
                    49, 10_000, 1_010_000, 30, 1_010_000, skip -> {
                assert skip == 1 && ++calls[0] == 1;
                return streamOf(suffix);
            }, progress);
            try {
                while (frames.next() != null) { }
                throw new AssertionError("Accepted invalid continuation");
            } catch (IOException expected) {
                assert calls[0] == 1;
                assert !progress.label().equals("Saving PC copy…");
            }
        }
        movie[4] = 1;
        try {
            new SourceCopy.Frames(streamOf(movie), 49, 10_000, 1_010_000, 30, 1_010_000,
                    skip -> { throw new AssertionError("Retried malformed length"); }).next();
            throw new AssertionError("Accepted invalid length");
        } catch (IOException expected) { }
    }

    private static void sourceMovieChecks() throws Exception {
        resumeMovieChecks();
        String start = "HTTP/1.1 204 No Content\r\n";
        String minute = "X-iFruit-Clip-Seconds: 60\r\n";
        assert HttpWire.readResponse(bytes(start + "\r\n")).copySeconds == 0;
        assert HttpWire.readResponse(bytes(start + minute + "\r\n")).copySeconds == 60;
        for (String bad : new String[]{minute + minute, minute.replace("60", "61")}) {
            try {
                HttpWire.readResponse(bytes(start + bad + "\r\n"));
                throw new AssertionError("Invalid copy window");
            } catch (IOException expected) { }
        }
        long[] times = java.util.stream.LongStream.range(0, 1500).map(i -> 10_000 + i * 40_000).toArray();
        byte[] movie = sourceMovie(times);
        SourceCopy.Frames extended = new SourceCopy.Frames(new java.io.DataInputStream(
                new ByteArrayInputStream(movie)), 49, times[0], times[times.length - 1], 60);
        for (long time : times) assert extended.next().ptsUs == time - times[0];
        assert extended.next() == null;
        try {
            sourceReader(movie);
            throw new AssertionError("Minute allowed without negotiation");
        } catch (IOException expected) { }
        try {
            new SourceCopy.Frames(new java.io.DataInputStream(new ByteArrayInputStream(
                    new byte[]{0, 0, 7, 19})), 49, 0, 60_000_000, 60); // 1811
            throw new AssertionError("Oversized extended recording");
        } catch (IOException expected) { }
        byte[] good = sourceMovie(50_000, 300_000, 1_010_000);
        SourceCopy.Frames frames = sourceReader(good);
        assert frames.next().ptsUs == 0;
        assert frames.next().ptsUs == 250_000;
        assert frames.next().ptsUs == 960_000;
        assert frames.next() == null;
        byte[] wrong = good.clone();
        wrong[8 + 19] = '2';
        byte[] large = good.clone();
        large[4] = 1;
        byte[] corrupt = good.clone();
        corrupt[corrupt.length - 1] = 0;
        for (byte[] bad : new byte[][]{wrong, large, corrupt, Arrays.copyOf(good, good.length - 1),
                sourceMovie(), sourceMovie(0, 1_010_000), sourceMovie(10_000, 1_010_001),
                sourceMovie(10_000, 10_000, 1_010_000), sourceMovie(10_000, 810_000),
                sourceMovie(10_000, 900_000, 700_000, 1_010_000)}) {
            try {
                SourceCopy.Frames reader = sourceReader(bad);
                while (reader.next() != null) { }
                throw new AssertionError("Accepted invalid copy");
            } catch (IOException expected) { }
        }
    }

    private static void delayedCameraPictures() throws Exception {
        // Six real pictures survive a long read. One crosses the old one-second
        // threshold and the following ones quickly catch up to the live view.
        ClipQueue q = new ClipQueue(49);
        long[] published = {40_000, 160_000, 380_000, 600_000, 820_000, 1_040_000, 1_260_000};
        for (long us : published) {
            q.offer(cameraFrame(17_000_000 + us), us == 40_000 ? us : 1_280_000);
            if (us == 160_000) q.offer(cameraFrame(17_000_000 + us), 1_280_000);
        }
        q.close();
        ClipQueue.Sample sample = new ClipQueue.Sample();
        for (long expected : published) {
            sample = q.take(sample);
            assert sample != null && sample.ptsUs == expected : "delayed span jumped at " + expected;
        }
        assert q.take(sample) == null && q.timed == published.length + 1;

        // A long source pause is real elapsed time. A discontinuity in the
        // sender clock must not push the recording several seconds ahead.
        q = new ClipQueue(49);
        q.offer(cameraFrame(40_000), 40_000);
        q.offer(cameraFrame(1_740_000), 1_780_000);
        q.offer(cameraFrame(8_000_000), 1_820_000);
        q.offer(cameraFrame(8_040_000), 1_860_000);
        q.offer(cameraFrame(8_080_000), 5_500_000);
        q.close();
        sample = new ClipQueue.Sample();
        for (long expected : new long[]{40_000, 1_740_000, 1_820_000, 1_860_000, 5_500_000}) {
            sample = q.take(sample);
            assert sample != null && sample.ptsUs == expected;
        }
        assert q.timed == 3;
    }

    private static ClipQueue stalledClip() {
        ClipQueue q = new ClipQueue(49);
        // First read took 10 ms. The last picture at Stop is already 820 ms old.
        for (long pts : new long[]{40_000, 4_200_000, 5_170_000})
            q.offer(cameraFrame(17_000_000 + pts), pts + 10_000);
        q.requestStop(6_000_000);
        return q;
    }

    private static void delayedStop() throws Exception {
        ClipQueue q = stalledClip();
        // Complete the last read after Stop, then receive a queued burst.
        for (long pts : new long[]{5_400_000, 5_400_000, 5_700_000, 5_950_000, 5_960_000, 6_100_000})
            q.offer(cameraFrame(17_000_000 + pts), 6_550_000);
        ClipQueue.Sample slot = new ClipQueue.Sample();
        for (long pts : new long[]{50_000, 4_210_000, 5_180_000, 5_410_000, 5_710_000, 5_960_000}) {
            slot = q.take(slot);
            assert slot != null && slot.ptsUs == pts;
        }
        assert q.take(slot) == null && q.tailFrames == 3 && q.wallUs == 6_000_000;
        // Freeze the PC copy request at the original Stop boundary.
        assert q.lastSource == 22_170_000 && q.anchor().limit(q.firstSource, q.lastSource, 30) == 22_956_667;

        for (int reason = 0; reason < 6; reason++) {
            q = stalledClip();
            MjpegStream.Jpeg frame = cameraFrame(22_700_000);
            if (reason == 0) frame.bytes[18] = '2'; // changed route
            if (reason == 1) frame = cameraFrame(-1);
            if (reason == 2) frame = cameraFrame(22_100_000); // clock went backwards
            if (reason == 3) frame = cameraFrame(22_956_668); // exceeds conservative cutoff by 1 us
            if (reason == 4) q.close(); // disconnect
            q.offer(frame, reason == 5 ? 7_000_001 : 6_100_000);
            q.offer(cameraFrame(22_800_000), 6_200_000);
            assert q.sampled == 3 && q.tailFrames == 0 : reason;
        }
        for (long last : new long[]{-1, 5_990_000}) {
            q = new ClipQueue(49);
            q.offer(cameraFrame(40_000), 40_000);
            q.offer(cameraFrame(last), 5_990_000);
            q.requestStop(6_000_000);
            q.offer(cameraFrame(6_020_000), 6_020_000);
            assert q.received == 2;
        }
        // A silent socket must never wedge the encoder, even with no further read.
        q = stalledClip();
        long start = System.nanoTime();
        while ((slot = q.take(new ClipQueue.Sample())) != null) { }
        assert System.nanoTime() - start < 2_000_000_000L;
    }

    private static void cameraStopClock() throws Exception {
        ClipQueue q = new ClipQueue(49);
        q.offer(cameraFrame(10_000), 30_000);
        q.offer(cameraFrame(410_000), 420_000);
        q.offer(cameraFrame(810_000), 1_500_000);
        q.offer(cameraFrame(810_000), 1_900_000);
        q.wallUs = 2_000_000;
        ClipQueue.Anchor anchor = q.anchor();
        assert anchor.source == 410_000 && anchor.elapsed == 1_546_667;
        assert anchor.limit(10_000, 810_000, 30) == 1_956_667;
        assert anchor.limit(10_000, 810_000, 1) == 1_010_000;
        q.wallUs = 6_000_000;
        assert q.anchor() == null;
        q.wallUs = 2_000_000;
        q.offer(cameraFrame(650_000), 1_920_000);
        assert q.anchor() == null;

        q = new ClipQueue(49);
        for (int i = 0; i < 320; i++) q.offer(cameraFrame(i * 40_000), i * 40_000 + 10_000);
        q.wallUs = 13_800_000;
        anchor = q.anchor();
        assert anchor.source >= 10_290_000;
        assert anchor.limit(0, q.lastSource, 30) == 13_756_667;
        q.offer(cameraFrame(-1), 13_790_000);
        assert q.anchor() == null;

        // A possible extension never becomes mandatory on an older relay or
        // when the game stopped publishing. Extra frames cannot mask a short copy.
        for (long end : new long[]{810_000, 1_210_000}) {
            SourceCopy.Frames frames = new SourceCopy.Frames(new java.io.DataInputStream(
                    new ByteArrayInputStream(sourceMovie(10_000, 410_000, end))),
                    49, 10_000, 810_000, 30, 1_210_000);
            while (frames.next() != null) { }
            assert frames.recoveredUs() == end - 810_000;
        }
        for (long[] times : new long[][]{{10_000, 1_210_001}, {210_000, 1_210_000}}) {
            try {
                SourceCopy.Frames frames = new SourceCopy.Frames(new java.io.DataInputStream(
                        new ByteArrayInputStream(sourceMovie(times))), 49, 10_000, 810_000, 30, 1_210_000);
                while (frames.next() != null) { }
                throw new AssertionError("Accepted unbounded or incomplete tail");
            } catch (IOException expected) { }
        }
    }

    private static void cameraStartClock() throws Exception {
        ClipQueue.Clock clock = new ClipQueue.Clock();
        // Lowest transit delay was 10 ms. Backlog starts before Record.
        clock.observe(cameraFrame(17_000_000), 1_010_000);
        clock.observe(cameraFrame(17_080_000), 1_800_000);
        ClipQueue q = new ClipQueue(49);
        clock.attach(q, 2_010_000);
        q.offer(cameraFrame(17_400_000), 200_000);
        q.offer(cameraFrame(18_040_000), 400_000);
        q.offer(cameraFrame(18_080_000), 410_000);
        q.offer(cameraFrame(18_480_000), 481_000);
        q.close();
        ClipQueue.Sample sample = new ClipQueue.Sample();
        for (long pts : new long[]{40_000, 80_000, 480_000}) {
            sample = q.take(sample);
            assert sample != null && sample.ptsUs == pts : "late first read shifted movie";
        }
        assert q.take(sample) == null && q.beforeStart == 1;
        assert q.firstSource == 18_040_000 && q.lastSource == 18_480_000;

        // A faster connection after Record must not send the whole movie ahead.
        q = new ClipQueue(49);
        clock.attach(q, 2_010_000);
        q.offer(cameraFrame(18_840_000), 40_000);
        q.offer(cameraFrame(18_880_000), 200_000);
        q.close();
        assert q.take(sample).ptsUs == 40_000;
        assert q.take(sample).ptsUs == 80_000;

        // A missed source update and a shorter delivery delay can produce
        // one off-grid interval mid-clip. Later pictures keep the new phase.
        q = new ClipQueue(49);
        clock.attach(q, 2_010_000); // Estimated source time at Record is 18 s.
        q.offer(cameraFrame(19_076_267), 1_086_000);
        q.offer(cameraFrame(19_156_267), 1_166_000);
        q.offer(cameraFrame(19_316_267), 1_246_200);
        q.offer(cameraFrame(19_396_267), 1_347_000);
        q.close();
        assert q.correctedUs == 70_067;
        for (long pts : new long[]{1_076_267, 1_156_267, 1_246_200, 1_326_200}) {
            assert q.take(sample).ptsUs == pts;
        }
        assert q.take(sample) == null;

        // Roll the ring twice. A fast but expired observation cannot place
        // the first picture before Record on a now slower connection.
        ClipQueue.Clock rolling = new ClipQueue.Clock();
        rolling.observe(cameraFrame(10_000_000), 0);
        for (int second = 1; second <= 9; second++) {
            long now = second * 1_000_000L;
            rolling.observe(cameraFrame(9_500_000 + now), now);
        }
        q = new ClipQueue(49);
        rolling.attach(q, 9_100_000);
        q.offer(cameraFrame(18_640_000), 120_000);
        q.close();
        assert q.take(sample).ptsUs == 40_000;

        // Expired history, a clock restart, legacy parts and a new route.
        q = new ClipQueue(49);
        clock.attach(q, 7_000_000);
        q.offer(cameraFrame(23_000_000), 230_000);
        q.close();
        assert q.take(sample).ptsUs == 230_000;
        clock.observe(cameraFrame(400_000), 7_010_000);
        q = new ClipQueue(49);
        clock.attach(q, 7_110_000);
        q.offer(cameraFrame(540_000), 380_000);
        q.close();
        assert q.take(sample).ptsUs == 40_000;
        MjpegStream.Jpeg other = cameraFrame(620_000);
        other.bytes[19] = '2';
        for (MjpegStream.Jpeg reset : new MjpegStream.Jpeg[]{cameraFrame(-1), other}) {
            clock.observe(cameraFrame(600_000), 7_210_000);
            clock.observe(reset, 7_230_000);
            q = new ClipQueue(49);
            clock.attach(q, 7_310_000);
            q.offer(cameraFrame(740_000), 400_000);
            q.close();
            assert q.take(sample).ptsUs == 400_000;
        }
    }

    private static void clipBurst() throws Exception {
        ClipQueue measured = new ClipQueue(49);
        measured.offerRead(cameraFrame(20_000), -900_000, 20_000);
        measured.offerRead(cameraFrame(160_000), 21_000, 160_000);
        measured.offerRead(cameraFrame(315_000), 312_000, 315_000);
        measured.close();
        measured.offerRead(cameraFrame(900_000), 612_000, 900_000);
        assert measured.maxReadUs == 139_000 && measured.slowReads == 1;
        assert measured.maxHandoffUs == 152_000 && measured.slowHandoffs == 1;
        assert measured.received == 3;
        ClipQueue queue = new ClipQueue(49);
        MjpegStream.Jpeg jpeg = cameraFrame(0xABCDEF012345L);
        assert jpeg.publishedUs() == 0xABCDEF012345L;
        jpeg.length = 42;
        assert jpeg.publishedUs() == -1;
        jpeg.length = jpeg.bytes.length;
        jpeg.bytes[34] = 'G';
        assert jpeg.publishedUs() == -1;
        assert cameraFrame(-1).publishedUs() == -1;
        for (int i = 0; i < 9; i++) {
            MjpegStream.Jpeg packet = cameraFrame(44_000_000 + i * 40_000);
            queue.offer(packet, i == 0 ? 40_000 : 360_000);
            packet.bytes[12] = 'F';
        }
        queue.offer(cameraFrame(44_320_000), 362_000);
        queue.offer(cameraFrame(900_000_000), 400_000);
        queue.offer(cameraFrame(-1), 440_000);
        MjpegStream.Jpeg unrelated = cameraFrame(44_440_000);
        unrelated.bytes[19] = '2';
        queue.offer(unrelated, 480_000);
        queue.offer(cameraFrame(-1), 520_000);
        ClipQueue.Sample slot = new ClipQueue.Sample();
        for (int i = 1; i <= 11; i++) {
            slot = queue.take(slot);
            assert slot.ptsUs == i * 40_000 : slot.ptsUs;
            assert slot.bytes[12] == '0';
        }
        assert queue.take(slot) == null : "another route entered the movie";
        assert queue.overflow == 0;
        queue = new ClipQueue(49);
        for (int i = 1; i <= 60; i++) queue.offer(cameraFrame(i * 16_667), i * 16_667);
        assert queue.sampled == 30 && queue.overflow == 30 - ClipQueue.CAPACITY;
        slot = queue.take(slot);
        assert slot.ptsUs == (31 - ClipQueue.CAPACITY) * 33_334;
        queue.close();

        // One burst delivered while the live decoder is stalled. Its queue
        // coalesces all but the newest part. The recorder retains their spacing.
        java.io.ByteArrayOutputStream burst = new java.io.ByteArrayOutputStream();
        for (int i = 0; i < 8; i++) {
            byte[] data = cameraFrame(i * 40_000).bytes;
            burst.writeBytes(("--frame\r\nContent-Length: " + data.length + "\r\n\r\n").getBytes(US_ASCII));
            burst.writeBytes(data);
            burst.writeBytes("\r\n".getBytes(US_ASCII));
        }
        MjpegStream.Reader reader = new MjpegStream.Reader(new ByteArrayInputStream(burst.toByteArray()));
        queue = new ClipQueue(49);
        reader.attach(queue);
        reader.run();
        assert reader.take(null).publishedUs() == 280_000;
        long previous = -1;
        int count = 0;
        slot = new ClipQueue.Sample();
        while ((slot = queue.take(slot)) != null) {
            if (previous >= 0) assert slot.ptsUs - previous == 40_000;
            previous = slot.ptsUs;
            count++;
        }
        assert count >= 7;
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

    private static void callHeartbeat() {
        WsClient.CallProbe probe = new WsClient.CallProbe();
        PhonePrompt.Stream stream = new PhonePrompt.Stream();
        assert !probe.tick(null, 500) && probe.timeout(500, 15000) == 15000;
        PhonePrompt text = stream.refresh(PhonePrompt.offer(1, 1, "TRAP", "A", "B", 5, 1400), 600, 0);
        assert text != null && !probe.tick(text, 600) && probe.timeout(600, 15000) == 15000;
        PhonePrompt card = stream.refresh(PhonePrompt.call(1, 1, "ringing", "Test", 1400), 1000, 0);
        assert !probe.tick(card, 1000) && probe.timeout(1000, 15000) == 270;
        assert probe.timeout(1000, 40) == 40 : "do not defer a driving check";
        assert !probe.tick(card, 1269);
        assert probe.tick(card, 1270);
        assert !probe.tick(card, 1270) && probe.timeout(1270, 15000) == 65;
        assert probe.tick(card, 1335) && probe.tick(card, 1400);
        assert !probe.tick(card, 1465) && probe.timeout(1465, 15000) == 15000;
        PhonePrompt.Tap tap = card.tap(PhonePrompt.Action.ANSWER);
        assert stream.refresh(PhonePrompt.call(1, 2, "ringing", "Test", 1400), 1480, 0) == card;
        assert !probe.tick(card, 1480) && probe.timeout(1480, 15000) == 270;
        assert tap.json.contains("\"revision\":1") : "a ping cannot refresh an existing tap";
        assert !probe.tick(card, 2000) && probe.timeout(2000, 15000) == 15000 : "missed window";
        assert !probe.tick(card, 2001) : "no burst after a stall";
        PhonePrompt next = stream.refresh(PhonePrompt.call(2, 3, "connected", "Test", 1400), 2150, 0);
        assert !probe.tick(next, 2150);
        assert !probe.tick(null, 2420) && probe.timeout(2420, 15000) == 15000 : "withdrawal";
        PhonePrompt shortLived = stream.refresh(PhonePrompt.call(3, 4, "dialing", "Test", 180), 2600, 0);
        assert !probe.tick(shortLived, 2600) && !probe.tick(shortLived, 2870) : "expired call";
    }

    private static void drivingGap() throws Exception {
        WsClient.DriveProbe probe = new WsClient.DriveProbe();
        java.security.SecureRandom rng = new java.security.SecureRandom();
        CompanionClient.Status snapshot = new CompanionClient.Status();
        Handset.Drive route = new Handset.Drive(50, 90, 10, 3000);
        assert probe.timeout(10, 15000) == 15000;
        snapshot.drive = route;
        probe.status(snapshot, 100);
        assert probe.timeout(500, 15000) == 2600;
        probe.status(snapshot, 600);
        assert probe.tick(3100, rng) == null : "fresh reading should defer probe";
        snapshot.drive = null;
        probe.status(snapshot, 3300);
        assert probe.tick(3900, rng) == null : "vehicle exit should cancel probe";

        snapshot.drive = route;
        probe.status(snapshot, 4000);
        byte[] ping = probe.tick(7000, rng);
        assert ping.length == 8;
        probe.pong(new byte[0]); // An idle pong must not release queued directions.
        byte[] wrong = ping.clone();
        wrong[0] ^= 1;
        probe.pong(wrong);
        snapshot.gameHooked = true;
        probe.status(snapshot, 7050);
        assert snapshot.drive == null && snapshot.gameHooked;
        assert probe.tick(7200, rng) == null && probe.timeout(7200, 15000) == 1800;
        probe.pong(ping.clone());
        assert probe.tick(10000, rng) == null : "healthy quiet connection should go idle";
        snapshot.drive = route;
        probe.status(snapshot, 11000);
        assert snapshot.drive == route;
        byte[] next = probe.tick(14000, rng);
        assert next != null;
        probe.pong(ping);
        probe.status(snapshot, 15999);
        assert snapshot.drive == null;
        reject(() -> probe.tick(16000, rng)); // A backlog cannot extend the timeout.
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

    private static void failedWebSocketHandshake() throws Exception {
        try (ServerSocket server = new ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"))) {
            server.setSoTimeout(2000);
            CountDownLatch failures = new CountDownLatch(2);
            WsClient ws = new WsClient("http://127.0.0.1:" + server.getLocalPort(), "tok", "1234",
                    new WsClient.Listener() {
                        public void onStatus(WsClient owner, CompanionClient.Status status) {}
                        public void onState(WsClient owner, boolean open) {
                            throw new AssertionError("failed upgrade announced as a state transition");
                        }
                        public void onConnectFailed(WsClient owner) { failures.countDown(); }
                    });
            Thread thread = new Thread(ws);
            thread.start();
            try {
                for (int i = 0; i < 2; i++) {
                    try (Socket peer = server.accept()) {
                        readRequest(peer);
                        peer.getOutputStream().write("HTTP/1.1 503 Unavailable\r\n\r\n".getBytes(US_ASCII));
                    }
                }
                assert failures.await(1, TimeUnit.SECONDS) : "handset recovery never saw failed upgrades";
            } finally {
                ws.stop();
                thread.join(1000);
            }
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

    private static void phoneAlerts(String pin) throws Exception {
        try (ServerSocket server = SSLServerSocketFactory.getDefault().createServerSocket(
                0, 2, InetAddress.getByName("127.0.0.2"))) {
            String host = "https://127.0.0.2:" + server.getLocalPort();
            HttpWire.paired(host, pin);
            server.setSoTimeout(4000);
            CountDownLatch first = new CountDownLatch(1), second = new CountDownLatch(2);
            WsClient.Listener standby = new WsClient.Listener() {
                public void onStatus(WsClient owner, CompanionClient.Status s) {}
                public void onState(WsClient owner, boolean open) {
                    if (open) { first.countDown(); second.countDown(); }
                }
            };
            WsClient ws = new WsClient(host, "token", "", standby);
            Thread worker = new Thread(ws);
            worker.start();
            Object original;
            CompanionClient.Status offered = new CompanionClient.Status();
            offered.phoneAlert = true;
            try {
                try (Socket peer = server.accept()) {
                    peer.setSoTimeout(3000);
                    upgrade(peer);
                    assert first.await(2, TimeUnit.SECONDS);
                    assert ws.alertOffer(standby) == null;
                    ws.receiveStatus(offered, 501);
                    assert ws.alertOffer(standby) == null;
                    ws.receiveStatus(offered, 0);
                    original = ws.alertOffer(standby);
                    assert original != null;
                    assert !ws.sendPhoneAlert(standby, original, () -> false);
                    assert !ws.sendPhoneAlert(standby, original, () -> {
                        ws.receiveStatus(new CompanionClient.Status(), 0);
                        return true;
                    });
                    ws.receiveStatus(offered, 0);
                    assert ws.sendPhoneAlert(standby, original, () -> true);
                    expectShortText(peer, "{\"t\":\"phone_alert\"}");
                }
                try (Socket peer = server.accept()) {
                    upgrade(peer);
                    assert second.await(2, TimeUnit.SECONDS);
                    assert ws.alertOffer(standby) == null;
                    ws.receiveStatus(offered, 0);
                    assert ws.alertOffer(standby) != null;
                    assert !ws.sendPhoneAlert(standby, original, () -> true);
                }
            } finally {
                ws.stop();
                worker.join(1000);
            }
        } finally {
            HttpWire.paired("", "");
        }
    }

    private static void storyCalls() throws Exception {
        try (ServerSocket server = new ServerSocket(0, 2, InetAddress.getLoopbackAddress())) {
            server.setSoTimeout(4000);
            CountDownLatch first = new CountDownLatch(1), second = new CountDownLatch(2);
            CountDownLatch audio = new CountDownLatch(1), closed = new CountDownLatch(1);
            WsClient ws = new WsClient("http://127.0.0.1:" + server.getLocalPort(), "tok", "", new WsClient.Listener() {
                public void onStatus(WsClient o, CompanionClient.Status s) {}
                public void onState(WsClient o, boolean open) {
                    if (open) { first.countDown(); second.countDown(); }
                }
            });
            byte[] frame = new byte[]{'I', 'F', 'C', 'A', 1, 0, 0, 0, 1, 0, 0, 0, 0, 0};
            Object[] connection = new Object[1];
            ws.storyEvents = new WsClient.StoryEvents() {
                public void status(Object source, CompanionClient.Status s) { connection[0] = source; }
                public void packet(Object source, byte[] bytes) {
                    if (source == connection[0] && Arrays.equals(frame, bytes)) audio.countDown();
                }
                public void rejected(Object source, String reason) {}
                public void closed(Object source) { if (source == connection[0]) closed.countDown(); }
            };
            Thread worker = new Thread(ws);
            worker.start();
            Object original;
            CompanionClient.StoryCall ring = CompanionClient.StoryCall.fromFields(
                    1, 2L, "ringing", "Caller", "", 1, 0L, 2500,
                    true, false, false, true, true, false);
            CompanionClient.Status offered = new CompanionClient.Status();
            offered.storyCall = ring;
            try {
                try (Socket peer = server.accept()) {
                    upgrade(peer);
                    assert first.await(2, TimeUnit.SECONDS);
                    ws.receiveStatus(offered, 0);
                    original = connection[0];
                    assert original != null;
                    assert ws.sendStoryCall(original, null, "ready", () -> true);
                    expectShortText(peer, "{\"t\":\"story_call\",\"action\":\"ready\",\"enabled\":true}");
                    assert !ws.sendStoryCall(original, ring, "answer", () -> false);
                    assert ws.sendStoryCall(original, ring, "answer", () -> true);
                    expectShortText(peer, ring.command("answer"));
                    peer.getOutputStream().write(new byte[]{(byte) 0x82, (byte) frame.length});
                    peer.getOutputStream().write(frame);
                    assert audio.await(2, TimeUnit.SECONDS) : "IFCA packet was not delivered";
                    CompanionClient.StoryCall connected = CompanionClient.StoryCall.fromFields(
                            1, 3L, "connected", "Caller", "", 1, 0L, 2500,
                            true, true, true, false, false, true);
                    CompanionClient.Status speaking = new CompanionClient.Status();
                    speaking.storyCall = connected;
                    assert !ws.sendStoryCall(original, ring, "decline", () -> {
                        ws.receiveStatus(speaking, 0);
                        return true;
                    });
                    assert ws.sendStoryCall(original, connected, "hangup", () -> true);
                    expectShortText(peer, connected.command("hangup"));
                    // Mandatory calls may keep going. A late ring must not
                    // interrupt ACKs or restore the old Decline action.
                    ws.receiveStatus(offered, 0);
                    assert offered.storyCall == null && !ws.sendStoryCall(original, ring, "decline", () -> true);
                    assert ws.sendStoryCall(original, connected, "audio_ack", () -> true);
                    expectShortText(peer, connected.command("audio_ack"));
                    ws.receiveStatus(speaking, 0);
                    assert ws.sendStoryCall(original, connected, "hangup", () -> true);
                    expectShortText(peer, connected.command("hangup"));
                    ws.receiveStatus(new CompanionClient.Status(), 0);
                    ws.receiveStatus(speaking, 0);
                    assert speaking.storyCall == null : "ended call revived from stale status";
                    assert !ws.sendStoryCall(original, connected, "audio_ack", () -> true);
                }
                assert closed.await(2, TimeUnit.SECONDS);
                try (Socket peer = server.accept()) {
                    upgrade(peer);
                    assert second.await(2, TimeUnit.SECONDS);
                    offered.storyCall = ring;
                    ws.receiveStatus(offered, 0);
                    assert connection[0] != original;
                    assert !ws.sendStoryCall(original, ring, "answer", () -> true);
                    assert ws.sendStoryCall(connection[0], ring, "decline", () -> true);
                    expectShortText(peer, ring.command("decline"));
                    ws.receiveStatus(offered, 501);
                    assert offered.storyCall == null && !ws.sendStoryCall(connection[0], ring, "decline", () -> true);
                }
            } finally { ws.stop(); worker.join(2000); }
        }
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
                CompanionClient.Status stale = new CompanionClient.Status();
                stale.phoneAlert = true;
                ws.receiveStatus(stale, 0);
                assert ws.alertOffer(live) == null : "cleartext connection authorized a phone alert";
                stale.gameCall = CompanionClient.Notice.from(1,900,"call","Marina","");
                stale.gameMessages.add(CompanionClient.Notice.from(2,900,"sms","Marina","Hello"));
                stale.drive = new Handset.Drive(50, 90, 10, 3000);
                ws.receiveStatus(stale, 1200);
                assert stale.gameCall == null && stale.gameMessages.isEmpty() && stale.drive == null;
                ws.receiveStatus(field, 0);
                assert !ws.sendEdit(8, field, insert, () -> false) : "inactive field";
                assert !ws.sendEdit(8, page, insert, () -> true) : "gesture page armed typing";
                assert ws.sendEdit(8, field, insert, () -> true);
                expectShortText(peer, insert);
                CompanionClient.Status search = new CompanionClient.Status();
                search.catalogSearch = CompanionClient.CatalogBox.parse(20, 30, 800, 220);
                search.routeId = 9;
                assert !ws.sendSearch(search, "car", () -> true);
                ws.receiveStatus(search, 0);
                assert !ws.sendSearch(search, "car", () -> false);
                for (String invalid : new String[]{"ß", "a\nb", "wrong!", "123456789012345678901"})
                    assert !ws.sendSearch(search, invalid, () -> true);
                assert ws.sendSearch(search, "comet S-2", () -> true);
                expectShortText(peer, "{\"t\":\"catalog_search\",\"route_id\":9,\"text\":\"COMET S-2\"}");
                assert ws.sendSearch(search, "", () -> true);
                expectShortText(peer, "{\"t\":\"catalog_search\",\"route_id\":9,\"text\":\"\"}");
                ws.receiveStatus(page, 0);
                assert !ws.sendSearch(search, "stale", () -> true);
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
                CompanionClient.Status batch = new CompanionClient.Status();
                batch.gameMessages.add(CompanionClient.Notice.from(18, 2000, "sms", "Sender", "First"));
                ws.receiveStatus(batch, 501);
                assert batch.gameMessages.isEmpty() : "stale frame delivered native texts";
                batch.gameMessages.add(CompanionClient.Notice.from(19, 2000, "sms", "Sender", "Second"));
                ws.receiveStatus(batch, 35);
                assert batch.gameMessages.size() == 1 : "fresh frame lost native texts";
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

    private static void adaptiveTransport() {
        ShareTransport auto = new ShareTransport(ShareTransport.AUTO);
        assert auto.probe(0);
        // Four sequence jumps and one refresh per window are below threshold.
        for (int i = 0; i < 96; ++i)
            assert !auto.congested(i % 48 < 4 ? 1 : 0, i % 48 == 0 ? 205 : 204);
        for (int i = 0; i < 96; ++i)
            assert auto.congested(0, i % 24 == 0 ? 205 : 204) == (i == 95);
        auto.fallback(1_000, true);
        assert !auto.probe(30_999) && auto.probe(31_000);
        for (int i = 0; i < 144; ++i)
            assert !auto.congested(i >= 48 && i < 96 ? 0 : 1, 204);
        for (int i = 0; i < 48; ++i)
            assert auto.congested(1, 204) == (i == 47);
        auto.fallback(40_000, true);
        assert !auto.probe(99_999) && auto.probe(100_000);
        for (long t : new long[]{110_000, 240_000}) {
            auto.fallback(t, true);
            assert !auto.probe(t + 119_999) && auto.probe(t + 120_000);
        }
        auto.fallback(370_000, false);
        assert !auto.probe(1_000_000);
        assert !new ShareTransport(ShareTransport.TCP).probe(0);
        ShareTransport manual = new ShareTransport(ShareTransport.UDP);
        assert manual.probe(0);
        for (int i = 0; i < 150; ++i) assert !manual.congested(1, 205);
        manual.fallback(1, true);
        assert !manual.probe(1_000_000);
    }

    private static void datagramBackpressure() throws Exception {
        ShareStats stats = new ShareStats();
        class SocketStub implements java.nio.channels.WritableByteChannel {
            int calls, blocked;
            boolean fail, partial;
            @Override public int write(java.nio.ByteBuffer b) throws IOException {
                calls++;
                assert b.position() == 0 && b.remaining() == 3 && b.get(0) == 19;
                if (fail) throw new IOException("test socket closed");
                if (blocked-- > 0) return 0;
                int length = partial ? 2 : b.remaining();
                b.position(length);
                return length;
            }
            @Override public boolean isOpen() { return true; }
            @Override public void close() {}
        }
        class FakeBudget extends ShareDatagram.WriteBudget {
            long nanos;
            boolean delayed;
            @Override long pause(long wait) {
                nanos += wait;
                return delayed ? 3_000_000 : wait;
            }
        }
        FakeBudget budget = new FakeBudget();
        SocketStub socket = new SocketStub();
        java.nio.ByteBuffer bytes = java.nio.ByteBuffer.wrap(new byte[]{19, 20, 21});
        socket.blocked = 2;
        budget.write(socket, bytes, stats);
        assert socket.calls == 3 && !bytes.hasRemaining() && budget.nanos == 600_000;
        socket.blocked = 5;
        try {
            budget.write(socket, bytes.rewind(), stats);
            throw new AssertionError("Per-fragment retry budget");
        } catch (ShareDatagram.QueueFull expected) {
            assert socket.calls == 5 && budget.nanos == 1_400_000;
        }
        budget.reset();
        budget.delayed = true;
        try {
            budget.write(socket, bytes, stats);
            throw new AssertionError("Retried after deadline");
        } catch (ShareDatagram.QueueFull expected) {
            assert socket.calls == 6;
        }
        budget.reset();
        socket.fail = true;
        try {
            budget.write(socket, bytes, stats);
            throw new AssertionError("Expected hard failure");
        } catch (IOException expected) {
            assert socket.calls == 7 && expected.getMessage().equals("test socket closed");
        }
        socket.fail = false;
        socket.blocked = 0;
        socket.partial = true;
        try {
            budget.write(socket, bytes, stats);
            throw new AssertionError("Accepted partial datagram");
        } catch (IOException expected) {
            assert !(expected instanceof ShareDatagram.QueueFull) && socket.calls == 8;
        }
        socket.partial = false;
        socket.blocked = 1;
        Thread.currentThread().interrupt();
        try {
            budget.write(socket, bytes.rewind(), stats);
            throw new AssertionError("Retried after interrupt");
        } catch (ShareDatagram.QueueFull expected) {
            assert socket.calls == 9;
        } finally { Thread.interrupted(); }
        stats.sent(ShareStats.Path.UDP, 100, 0);
        stats.fallback(ShareStats.Fallback.QUEUE);
        stats.stop(100, null);
        stats.queueRecovered();
        stats.fallback(ShareStats.Fallback.GAPS);
        String report = stats.snapshot(101).report();
        assert report.contains("brief wait · 1") && report.contains("TCP switches · 1")
                && report.contains("Send queue full") && !report.contains("delivery gaps");
    }

    private static void independentRestart() {
        byte[] idr = {0,0,0,1,103,70,0,0,1,104,7,0,0,0,1,6,1,0,0,1,101,65};
        assert ShareTransport.independent(idr);
        assert !ShareTransport.independent(Arrays.copyOf(idr, idr.length - 1));
        assert !ShareTransport.independent(Arrays.copyOfRange(idr, 6, idr.length));
        assert !ShareTransport.independent(new byte[0]);
        idr[9] = 6;
        assert !ShareTransport.independent(idr);
        idr[9] = 104;
        idr[15] = 65;
        assert !ShareTransport.independent(idr);
        idr[15] = 6;
        idr[20] = 65;
        assert !ShareTransport.independent(idr);
    }

    private static void connectTimeout() throws Exception {
        // No actual network traffic. The error carries only the destination port.
        try (Socket socket = new Socket() {
            @Override public void connect(java.net.SocketAddress address, int timeout) throws IOException {
                throw new SocketTimeoutException("private test details");
            }
        }) {
            new HttpWire.Endpoint("https://127.0.0.1:53317/pair?private").connect(socket);
            throw new AssertionError("Expected a connect timeout");
        } catch (HttpWire.ConnectTimeout e) {
            assert e.port == 53317 && !e.getMessage().contains("private");
        }
        try (Socket socket = new Socket() {
            @Override public void connect(java.net.SocketAddress address, int timeout) throws IOException {
                throw new java.net.ConnectException("connection refused");
            }
        }) {
            new HttpWire.Endpoint("https://127.0.0.1:9768/pair").connect(socket);
            throw new AssertionError("Expected a refused connection");
        } catch (java.net.ConnectException expected) { /* No timeout advice. */ }
    }

    private static void cameraPacing() throws Exception {
        String header = "X-iFruit-Camera-Pacing: ";
        assert MjpegStream.pacingHeader(true, 0).isEmpty();
        assert MjpegStream.pacingHeader(true, 1).equals(header + "early\r\n");
        assert MjpegStream.pacingHeader(true, 2).equals(header + "standard\r\n");
        assert MjpegStream.pacingHeader(true, 7).isEmpty();
        assert MjpegStream.pacingHeader(false, 1).isEmpty();
        String ok = "HTTP/1.1 200 OK\r\n";
        for (String mode : new String[]{"standard", "early", "off"}) {
            String wire = ok + header.toLowerCase(java.util.Locale.ROOT) + mode + "\r\n\r\n";
            HttpWire.Response reply = HttpWire.readResponse(bytes(wire));
            assert mode.equals(reply.cameraPacing);
            assert MjpegStream.pacingLabel(true, reply).endsWith(mode);
            assert MjpegStream.pacingLabel(false, reply).equals("Camera pacing needs secure pairing");
        }
        for (String fields : new String[]{"", header + "invalid\r\n",
                header + "early\r\n" + header + "standard\r\n"}) {
            InputStream raw = bytes(ok + fields + "\r\n--frame");
            HttpWire.Response reply = HttpWire.readResponse(raw);
            assert MjpegStream.pacingLabel(true, reply).equals("Camera pacing unavailable on this PC");
            assert reply.content(raw).read() == '-';
        }
    }

    private static void packedCamera() throws Exception {
        byte[] prefix = ("\u00ff\u00d8\u00ff\u00ef\u0000\u0010IFRT1:00000031"
                + "\u00ff\u00ef\u0000\u0014IFTS1:000000000049\u00ff\u0001")
                .getBytes(StandardCharsets.ISO_8859_1);
        byte[] plain = Arrays.copyOf(prefix, 44 + 400 + 2 + 401 + 2);
        plain[444] = (byte) 0xff;
        plain[445] = 2;
        plain[847] = (byte) 0xff;
        plain[848] = (byte) 0xd9;
        byte[] packed = java.nio.ByteBuffer.allocate(69)
                .putInt(plain.length).put((byte) 2)
                .putInt(44).putInt(400).put(prefix)
                .putInt(2).putInt(401).put(plain, 444, 2).put(plain, 847, 2).array();
        String header = "--frame\r\nContent-Type: application/x-ifruit-zeros-v1\r\n"
                + "Content-Length: " + packed.length + "\r\n\r\n";
        byte[] bytes = header.getBytes(US_ASCII);
        byte[] wire = java.nio.ByteBuffer.allocate(bytes.length + packed.length).put(bytes).put(packed).array();
        MjpegStream.Jpeg jpeg = new MjpegStream.Jpeg();
        reject(() -> jpeg.read(new ByteArrayInputStream(wire)));
        for (int i = 0; i < wire.length; i++) {
            ByteArrayInputStream cut = new ByteArrayInputStream(wire, 0, i);
            reject(() -> jpeg.read(cut, true));
        }
        for (int i : new int[]{0, 4, 5, 9, 13, 57, 61, 68}) {
            byte[] bad = wire.clone();
            bad[bytes.length + i] ^= (byte) 0x80;
            reject(() -> jpeg.read(new ByteArrayInputStream(bad), true));
        }
        byte[] next = "\r\n--frame\r\nContent-Type: image/jpeg\r\nContent-Length: 3\r\n\r\nabc".getBytes(US_ASCII);
        ByteArrayInputStream both = new ByteArrayInputStream(java.nio.ByteBuffer
                .allocate(wire.length + next.length).put(wire).put(next).array());
        Arrays.fill(jpeg.bytes, (byte) 1);
        jpeg.read(both, true);
        assert jpeg.length == plain.length && Arrays.equals(plain, Arrays.copyOf(jpeg.bytes, jpeg.length));
        assert jpeg.publishedUs() == 73 && jpeg.routeId() == 49;
        jpeg.read(both, true);
        assert jpeg.length == 3 && jpeg.bytes[2] == 'c' && jpeg.routeId() == 0;
        String offer = "X-iFruit-Camera-Pack: zeros-v1\r\n";
        String status = "HTTP/1.1 200 OK\r\n";
        assert "zeros-v1".equals(HttpWire.readResponse(bytes(status + offer + "\r\n")).cameraPack);
        assert "".equals(HttpWire.readResponse(bytes(status + offer + offer + "\r\n")).cameraPack);
    }

    public static void main(String[] args) throws Exception {
        packedCamera();
        cameraPacing();
        connectTimeout();
        datagramBackpressure();
        independentRestart();
        noReplay("");
        noReplay("HTTP/1.1 401 Unauthorized\r\nContent-Length: 10\r\n\r\ntoken-body");
        noReplay("HTTP/1.1 409 Conflict\r\nContent-Length: 10\r\n\r\ntoken-body");
        cancelBlockedInput();
        tlsHostname();
        oneShotMap();
        pinnedTls();
        pairingCheck(false);
        pairingCheck(true);
        fruitBowlCamera();
        scopedCamera();
        managedRoute();
        scopedControls();
        configHeaderAuth();
        callHeartbeat();
        drivingGap();
        webSocketTransport();
        storyCalls();
        reconnectDuringTouch();
        standbyHandoff();
        uncertainDelivery(false);
        uncertainDelivery(true);
        credentials();
        shareNegotiation();
        boundedVideo();
        datagrams();
        adaptiveTransport();
        ShareTransport burst = new ShareTransport(ShareTransport.AUTO);
        for (int i = 0; i < 96; i++) {
            int status = (i == 12 || (i >= 45 && i < 55) || i == 71) ? 205 : 204;
            if (burst.congested(0, status)) throw new AssertionError("count contiguous refresh only once");
        }
        if (ShareDatagram.pauseNanos(0, 0) != 0 ||
                ShareDatagram.pauseNanos(3, 0) != 0 ||
                ShareDatagram.pauseNanos(4, 400_000) != 200_000 ||
                ShareDatagram.pauseNanos(8, 1_300_000) != 0 ||
                ShareDatagram.pauseNanos(32, 0) != 4_800_000 ||
                ShareDatagram.pauseNanos(36, 0) != 0)
            throw new AssertionError("UDP pacing budget");
        ShareDatagram.Recovery fast = new ShareDatagram.Recovery();
        if (fast.update(79, 79, 0, 4, 2) != 204 || fast.update(80, 80, 0, 4, 2) != 205
                || fast.update(113, 0, 205, 5, 4) != 204 // Delayed, predates request.
                || fast.update(123, 0, 205, 6, 5) != 205 // New negative feedback.
                || fast.update(164, 0, 205, 7, 6) != 204
                || fast.update(302, 0, 205, 8, 7) != 204
                || fast.update(303, 0, 205, 9, 8) != 205
                || fast.update(320, 0, 204, 9, 9) != 204
                || fast.update(370, 0, 205, 10, 10) != 205
                || fast.update(399, 0, 205, 11, 11) != 204
                || fast.update(410, 0, 205, 12, 12) != 205)
            throw new AssertionError("bounded recovery after fresh negative feedback");
        ShareDatagram.Recovery silent = new ShareDatagram.Recovery();
        if (silent.update(119, 119, 0, 1, 0) != 204 || silent.update(120, 120, 0, 1, 0) != 205
                || silent.update(209, 209, 205, 1, 0) != 204 || silent.update(210, 210, 0, 1, 0) != 205
                || silent.update(389, 389, 205, 1, 0) != 204 || silent.update(390, 390, 0, 1, 0) != 205
                || silent.update(391, 0, 204, 1, 0) != 204 || silent.update(392, 0, 205, 1, 0) != 205)
            throw new AssertionError("silent recovery and bounded retry");
        try {
            silent.update(850, 850, 0, 1, 0);
            throw new AssertionError("lost hard fallback");
        } catch (IOException expected) { /* switch to TLS */ }
        ShareDatagram.Recovery recovery = new ShareDatagram.Recovery();
        if (recovery.update(0, 0, 205, 1, 0) != 205) throw new AssertionError("first refresh");
        for (int i = 1; i < 14; i++)
            if (recovery.update(i, 0, 205, 1, 0) != 204) throw new AssertionError("burst refresh");
        if (recovery.update(180, 0, 0, 1, 0) != 205 || recovery.update(220, 0, 204, 1, 0) != 204
                || recovery.update(901, 0, 0, 1, 0) != 204 || recovery.update(902, 0, 205, 1, 0) != 205)
            throw new AssertionError("refresh recovery");
        try {
            recovery.update(1802, 0, 205, 1, 0);
            throw new AssertionError("unbounded refresh");
        } catch (IOException expected) { /* persistent IDR failure */ }
        multipart();
        latestDuringSlowDecode();
        jpegDimensions();
        jpegRoutes();
        sourceMovieChecks();
        delayedCameraPictures();
        cameraStartClock();
        cameraStopClock();
        delayedStop();
        clipBurst();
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
        // IFV1 response header parsing
        HttpWire.Response ifv1Resp = HttpWire.readResponse(bytes(
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\n"
                        + "X-iFruit-Framing: ifv1\r\nX-iFruit-Video: avc-v1\r\n\r\n"));
        assert "ifv1".equals(ifv1Resp.framing) : "missing x-ifruit-framing";
        assert "avc-v1".equals(ifv1Resp.videoMode) : "missing x-ifruit-video";
        // USB loopback alias keeps strict pinned TLS verification on 127.0.0.1.
        assert new HttpWire.Endpoint("https://127.0.0.1:53317/api/status").isLoopback();
        assert !new HttpWire.Endpoint("https://192.168.2.37:53317/api/status").isLoopback();
        failedWebSocketHandshake();
        usbLoopbackPin();
        System.out.println("Transport tests passed");
    }
}
