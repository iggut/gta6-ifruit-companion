package com.gta6.ifruit;

import java.util.List;

public final class UsbEndpointTest {
    private static void require(boolean ok, String msg) {
        if (!ok) throw new AssertionError(msg);
    }

    public static void main(String[] args) {
        require("https://127.0.0.1:9768".equals(
                UsbEndpoint.rewriteForUsbLoopback("https://192.168.1.20:9768", 9768, true)),
                "must preserve HTTPS scheme");
        require(UsbEndpoint.rewriteForUsbLoopback("http://192.168.1.20:8768", 8768, true) == null,
                "must refuse HTTP when TLS is required");
        require(UsbEndpoint.rewriteForUsbLoopback("https://192.168.1.20:9768", 0, true) == null,
                "must reject invalid port");

        List<UsbEndpoint.Candidate> list = UsbEndpoint.orderedCandidates(
                "https://192.168.1.20:9768",
                "https://192.168.1.44:9768",
                9768,
                true,
                "https://pc.tail.ts.net:9768");
        require(list.size() == 4, "all four candidates expected");
        require(list.get(0).kind == UsbEndpoint.Kind.USB_LOOPBACK, "USB first");
        require(list.get(1).kind == UsbEndpoint.Kind.LAN_MDNS, "mDNS second");
        require(list.get(2).kind == UsbEndpoint.Kind.LAN_SAVED, "saved LAN third");
        require(list.get(3).kind == UsbEndpoint.Kind.TAILSCALE, "Tailscale last");

        List<UsbEndpoint.Candidate> noDowngrade = UsbEndpoint.orderedCandidates(
                "https://192.168.1.20:9768",
                "http://192.168.1.44:8768",
                9768,
                false,
                null);
        require(noDowngrade.size() == 1 && noDowngrade.get(0).kind == UsbEndpoint.Kind.LAN_SAVED,
                "plaintext mDNS candidate must be dropped for HTTPS pairing");

        require(UsbEndpoint.extractPort("https://192.168.1.20:9768") == 9768, "explicit https port");
        require(UsbEndpoint.extractPort("https://192.168.1.20") == 443, "default https port");
        require(UsbEndpoint.extractPort("http://192.168.1.20") == 80, "default http port");
        require(UsbEndpoint.extractPort("ftp://192.168.1.20:21") == -1, "reject ftp");
        require(UsbEndpoint.isUsbLoopbackUrl("https://127.0.0.1:53317"), "127.0.0.1 is loopback");
        require(UsbEndpoint.isUsbLoopbackUrl("https://localhost:53317"), "localhost is loopback");
        require(!UsbEndpoint.isUsbLoopbackUrl("https://192.168.1.20:53317"), "LAN IP not loopback");
    }
}
