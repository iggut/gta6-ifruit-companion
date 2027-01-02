package com.gta6.ifruit;

import android.content.Context;
import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.IOException;
import java.net.Socket;
import java.net.InetSocketAddress;
import java.security.GeneralSecurityException;
import android.os.SystemClock;
import java.util.UUID;
import java.util.concurrent.atomic.AtomicBoolean;

/** Pinned TLS with bounded, ordered uploads. No replay, redirects, or cleartext fallback. */
final class ShareLink {
    private final String session = UUID.randomUUID().toString().replace("-", "");
    private final String headers;
    final boolean avc;
    private final HttpWire.Endpoint endpoint;
    private final Socket raw = new Socket();
    private final AtomicBoolean stopped = new AtomicBoolean();
    private final ShareWire wire;
    private volatile ShareDatagram udp;
    private final ShareTransport transport;
    private boolean decoderRejected;
    private long keepAlive;
    static final class SwitchTransport extends IOException {
        final boolean toTcp;
        SwitchTransport(boolean toTcp) { this.toTcp = toTcp; }
    }

    private SwitchTransport fallback(ShareStats.Fallback why) {
        wire.stats.fallback(why);
        disableUdp(true);
        return new SwitchTransport(true);
    }

    static int mode(android.content.SharedPreferences prefs) {
        // Respect choices stored by earlier previews, including explicit TCP.
        int legacy = !prefs.contains("share_udp") ? ShareTransport.AUTO
                : prefs.getBoolean("share_udp", false) ? ShareTransport.UDP : ShareTransport.TCP;
        int choice = prefs.getInt("share_transport", legacy);
        return choice >= ShareTransport.AUTO && choice <= ShareTransport.UDP ? choice : ShareTransport.TCP;
    }

    static boolean ready(Context c) {
        String host = Config.host(c);
        return host.startsWith("https://") && !Config.certificate(c, host).isEmpty()
                && !Config.legacyQuery(c) && Config.configured(c);
    }

    ShareLink(Context c, ShareStats stats) throws IOException {
        if (!ready(c)) throw new IOException("Pair using the Android tile first");
        Config.Pc pc = Config.activePc(c);
        String auth = CompanionClient.bearerHeader(pc.token, pc.pin);
        HttpWire.Endpoint usb = null;
        if (Config.usbTransportEnabled(c)) {
            String url = UsbEndpoint.rewriteForUsbLoopback(pc.host, UsbEndpoint.extractPort(pc.host), true);
            usb = HttpWire.probeUsb(url, pc.cert, pc.spki, auth);
        }
        endpoint = usb != null ? usb : new HttpWire.Endpoint(pc.host);
        if (!endpoint.pinned() || !pc.current(c.getSharedPreferences("ifruit", Context.MODE_PRIVATE)))
            throw new IOException("Pairing changed during share setup");
        headers = " HTTP/1.1\r\nHost: " + endpoint.authority + "\r\nAuthorization: "
                + auth
                + "\r\nX-iFruit-Share: " + session + "\r\nContent-Type: ";
        try {
            Socket connected = endpoint.connect(raw);
            // Coalesce request headers and typical access units in one TLS write.
            wire = new ShareWire(headers, new BufferedInputStream(connected.getInputStream()),
                    new BufferedOutputStream(connected.getOutputStream(), 64 * 1024), stats);
            transport = new ShareTransport(endpoint.isLoopback() ? ShareTransport.TCP
                    : mode(c.getSharedPreferences("ifruit", Context.MODE_PRIVATE)));
            avc = wire.post("start", null, android.os.SystemClock.elapsedRealtime()).avc
                    && c.getSharedPreferences("ifruit", Context.MODE_PRIVATE).getBoolean("share_avc", true);
        } catch (IOException | RuntimeException e) {
            raw.close();
            throw e;
        }
    }

    // Open lazily after motion detection. Old relays answer a heartbeat
    // without an offer, so the normal pinned connection remains usable.
    void beginMotion() throws IOException {
        if (!transport.probe(SystemClock.elapsedRealtime())) return;
        String keys = wire.offer();
        try {
            ShareDatagram candidate = ShareDatagram.connect(
                    new InetSocketAddress(raw.getInetAddress(), raw.getPort()), keys, wire.stats);
            udp = candidate;
            if (stopped.get()) candidate.close();
            keepAlive = SystemClock.elapsedRealtime();
            android.util.Log.i("iFruitShare", "Encrypted UDP active");
        } catch (IOException | GeneralSecurityException | RuntimeException unavailable) {
            disableUdp(keys != null && !keys.isEmpty());
        }
    }

    private void closeUdp() {
        ShareDatagram active = udp;
        udp = null;
        if (active != null) active.close();
    }

    private void disableUdp(boolean supported) {
        closeUdp();
        transport.fallback(SystemClock.elapsedRealtime(), supported);
        android.util.Log.i("iFruitShare", "UDP unavailable, using TLS video");
    }

    boolean behind() {
        ShareDatagram active = udp;
        return active != null && active.behind();
    }

    boolean takeSync() throws IOException {
        ShareDatagram active = udp;
        if (active != null) {
            int status;
            try { status = active.poll(SystemClock.elapsedRealtime(), transport); }
            catch (IOException | RuntimeException failure) {
                throw fallback(ShareStats.Fallback.FEEDBACK);
            }
            if (status == ShareDatagram.CONGESTED) {
                android.util.Log.i("iFruitShare", "Adaptive video: sustained UDP delivery gaps");
                throw fallback(ShareStats.Fallback.GAPS);
            }
            if (status == 205) return true;
            if (status == 422) decoderRejected = true;
            else if (status != 204) throw new IOException("Android tile unavailable");
        } else if (transport.probe(SystemClock.elapsedRealtime())) {
            // The caller sends a reliable still (draining pending TCP)
            // and creates a fresh encoder before negotiating new keys.
            throw new SwitchTransport(false);
        }
        return wire.takeSync();
    }

    boolean sendAvc(byte[] frame, long capturedMs) throws IOException {
        if (stopped.get()) throw new IOException("Sharing ended");
        if (decoderRejected) return false;
        ShareDatagram active = udp;
        if (active == null) return wire.video(frame, capturedMs);
        long now = SystemClock.elapsedRealtime();
        if (wire.pollHeartbeat() && now - keepAlive >= 4000) {
            wire.keepAlive();
            keepAlive = now;
        }
        try {
            active.send(frame, capturedMs, now);
            return true;
        } catch (IOException | GeneralSecurityException | RuntimeException failure) {
            throw fallback(failure instanceof ShareDatagram.QueueFull
                    ? ShareStats.Fallback.QUEUE : ShareStats.Fallback.SEND);
        }
    }

    boolean drain() throws IOException {
        if (udp != null && !wire.pollHeartbeat()) return true;
        return wire.drain();
    }

    void send(byte[] jpeg) throws IOException {
        if (stopped.get()) throw new IOException("Sharing ended");
        if (jpeg != null) closeUdp();
        wire.post("frame", jpeg);
    }

    void close() {
        if (!stopped.compareAndSet(false, true)) return;
        closeUdp();
        try { raw.close(); } catch (IOException ignored) {}
        // A write can be blocked while Stop is pressed. A separate socket
        // cancels the same session. The host lease also expires on link loss.
        try (Socket stop = new Socket(); Socket tls = endpoint.connect(stop)) {
            new ShareWire(headers, tls.getInputStream(), tls.getOutputStream()).post("stop", null);
        } catch (IOException ignored) {}
    }
}
