// SPDX-License-Identifier: GPL-3.0-or-later
package com.gta6.ifruit;

import java.util.Base64;

public final class QrDecoderTest {
    private static final String CERT = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    private static final String CODE = "fedcba98765432100123456789abcdef";

    // Generated directly from github.com/skip2/go-qrcode in pengvin/ifruit-companion/native.
    private static final class Fixture {
        final String name, payload, b64;
        final int dim;

        Fixture(String name, int dim, String b64, String payload) {
            this.name = name;
            this.dim = dim;
            this.b64 = b64;
            this.payload = payload;
        }
    }

    private static final Fixture[] FIXTURES = {
            new Fixture("SECURE_LAN", 49,
                    "/il2RcC/wSaGAiHQbp+U9B5rt06OXqIl26HUP2SC7Bclka0xB/qqqqqq/gAp9Fl3AJbNk+MIUBrkru7qILaDuVSzhjeVQ1Rx6gd16YLLu5wCAjSgbq/4Wd1qdkPa9+uMQjj/dX2DjKhschpQe6CbqG2qGKIBP3zALDNBYHas2ddSoS8OSIAN/3vPp/fvUYaccQETmuwioZupXEJpG3JFB+wV/8U/xBJQA7+vtWVz21uQesYTMo/K9oimBrraH8n79vgADYeIjJT8yaKV3P62MuzCmM7xrLkYr5tipS5/SmKCbkcA6BMDYL0cS6s3errhMEp6MOHi3F/yvPqAZJMTpUV/m5uu8GuQVbTH4VF7p49/h/+N1aa5Ifby6BCnILEzBFH1KDec/qihrDqfgA==",
                    "ifruit://pair?cert=" + CERT + "&code=" + CODE + "&host=https%3A%2F%2F192.168.2.37%3A53317"),
            new Fixture("BROWSER_QR", 33,
                    "/ujqv8FMMxBupCbrt0MEBduqs9LsE3G1B/qqqv4A7BkAn8OVy+4xUreDvvpDuZNvRll9fm4PBwVscNpK1yCQBvpl57DEPFwzFAUzmsLxtTn9V+B50ahHaoXBcjomRxdKRYs/+y2z+oBqQUV/sk3qkFli0Uut1h+d1UKPMuiCT+8Ew3nX/pAekgA=",
                    "http://192.168.2.37:8768/setup#" + CODE),
            new Fixture("SECURE_TS", 53,
                    "/sRuHu+j/BOBRYLBkG619IHONLt0NSIafdXbpwvvtyouwWewxF1RB/qqqqqqr+AJvnEirgCjaHL57Zkop9nSSOoqaPuR9v1kUwq5rjxikGd5UqFR6yVsz8cn0iqnaNOVXSlRao27ZVI6gqfWGKs9t1xnPSBgRq1YoD3HindhyFaKET5hr7S89M/bD7LTCplDQfaLqTp7PQk4DbVKWhfW764c+Nn/7cTqhESoxnqyIeundrNxbY0UpTGr/sA/p0/4woitkn5kp9iAk+FXVSmMssgSCGeK9n1ikcM8QDDqCvAKLYU9yubLtaIWBEHTvo0jD/pkj3zUBMjCsKXFiUXm0fUqV4lfYic3Z/4NEW7qs1XLxUa0Rad3lp/zvu+SwRpzxossgToXH4w9/IBxWkQmREP6uT6ph6sQTxexJVEYundW+dqvndGGpFnuFq6824N/9L8EJDwMVRMP7tK2UR5egA==",
                    "ifruit://pair?cert=" + CERT + "&code=" + CODE + "&host=https%3A%2F%2Fdesktop-pc.tail12345.ts.net%3A9768"),
            new Fixture("V1_L", 21,
                    "/iv8EFBuqLt0FdulrsE5B/qv4BQA764nZYR63LEyuuH3OoBRF/olkFRousv90aiurdMFOL/rcIA=",
                    "HELLO WORLD"),
            new Fixture("V1_Q", 21,
                    "/rv8EZBuoLt1tduhLsFhB/qv4BEAV6dpQehKzvSJzw34cYBvY/pKUFtLun591DruldsFMq/iVgA=",
                    "123456789"),
            new Fixture("V1_H", 21,
                    "/hP8FJBurrt1FduuLsFVB/qv4AUAJ/X0bWJY4BKQfaljoQBgB/tvMF9JujSN0q4us68Emo/k1IA=",
                    "ifruit"),
            new Fixture("V7_M", 45,
                    "/iw6Rkv8EZ4MTpBute1FBLt1tk1ttdutWP+XrsFYnEkhB/qqqqqv4BbdE5IAvj2/woviRjOGYIbqgwlM68X6ezShWsg/qMSGSry+XUr/pfgplC8MvxHTjtb0+pBMz0GPh81U0vo6sIluHW7QpH+4bpX9pvnk/sRt/Ha8cytxKgXq8RoxH00cn4lfgM/fS21oUA5elwX6/mXDt8kpFR2/5M1jqVaAQlsdGG7pom+kkR/45rdsChJCmV9g5XlgOB8CjoSkdu7z4I6ocom3v/uk/oBUxHlcd/gIKiFqkFsvF9seusCfpx/d1jIUkGKuvpdS/lkEWAl4Xk/qqHNnUQA=",
                    "https://example.local:8768/ifruit/test?payload=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
    };

    private static boolean[] unpack(Fixture f) {
        byte[] packed = Base64.getDecoder().decode(f.b64);
        int n = f.dim * f.dim;
        boolean[] m = new boolean[n];
        for (int i = 0; i < n; i++) {
            m[i] = ((packed[i >>> 3] >>> (7 - (i & 7))) & 1) != 0;
        }
        return m;
    }

    private static byte[] render(boolean[] mat, int dim, int scale, int quiet, int rotDeg) {
        int size = (dim + quiet * 2) * scale;
        byte[] gray = new byte[size * size];
        java.util.Arrays.fill(gray, (byte) 242);
        for (int r = 0; r < dim; r++) {
            for (int c = 0; c < dim; c++) {
                if (!mat[r * dim + c]) continue;
                int rr = r, cc = c;
                if (rotDeg == 90) { rr = c; cc = dim - 1 - r; }
                else if (rotDeg == 180) { rr = dim - 1 - r; cc = dim - 1 - c; }
                else if (rotDeg == 270) { rr = dim - 1 - c; cc = r; }
                int y0 = (rr + quiet) * scale;
                int x0 = (cc + quiet) * scale;
                for (int dy = 0; dy < scale; dy++) {
                    int row = (y0 + dy) * size + x0;
                    for (int dx = 0; dx < scale; dx++) gray[row + dx] = (byte) 18;
                }
            }
        }
        return gray;
    }

    private static byte[] renderPerspective(boolean[] mat, int dim, int outW, int outH, boolean strong) {
        // Maps unit square (0..1) -> tilted trapezoid inside (outW x outH).
        double[] dstX = strong
                ? new double[]{outW * 0.14, outW * 0.88, outW * 0.94, outW * 0.08}
                : new double[]{outW * 0.12, outW * 0.88, outW * 0.90, outW * 0.10};
        double[] dstY = strong
                ? new double[]{outH * 0.12, outH * 0.16, outH * 0.88, outH * 0.82}
                : new double[]{outH * 0.12, outH * 0.14, outH * 0.88, outH * 0.86};
        double[] H = quadToUnit(dstX, dstY);
        int quiet = 4;
        double span = dim + quiet * 2;
        byte[] gray = new byte[outW * outH];
        java.util.Arrays.fill(gray, (byte) 210);
        for (int y = 0; y < outH; y++) {
            for (int x = 0; x < outW; x++) {
                double d = H[6] * x + H[7] * y + H[8];
                double u = (H[0] * x + H[1] * y + H[2]) / d;
                double v = (H[3] * x + H[4] * y + H[5]) / d;
                int mc = (int) Math.floor(u * span) - quiet;
                int mr = (int) Math.floor(v * span) - quiet;
                int lum;
                if (u >= 0 && u < 1 && v >= 0 && v < 1) {
                    boolean dark = mr >= 0 && mr < dim && mc >= 0 && mc < dim && mat[mr * dim + mc];
                    // Add strong uneven lighting gradient (simulating monitor glare).
                    int glare = (int) (35.0 * x / outW - 18.0 * y / outH);
                    lum = (dark ? 28 : 225) + glare;
                } else {
                    lum = 95;
                }
                // Deterministic pseudo-noise.
                int noise = (((x * 73856093) ^ (y * 19349663)) & 15) - 7;
                lum = Math.max(0, Math.min(255, lum + noise));
                gray[y * outW + x] = (byte) lum;
            }
        }
        return gray;
    }

    // Inverse homography from quad (dstX, dstY) back to unit square (0,0)-(1,0)-(1,1)-(0,1).
    private static double[] quadToUnit(double[] x, double[] y) {
        double dx3 = x[0] - x[1] + x[2] - x[3];
        double dy3 = y[0] - y[1] + y[2] - y[3];
        double dx1 = x[1] - x[2], dx2 = x[3] - x[2];
        double dy1 = y[1] - y[2], dy2 = y[3] - y[2];
        double denom = dx1 * dy2 - dx2 * dy1;
        double a13 = (dx3 * dy2 - dx2 * dy3) / denom;
        double a23 = (dx1 * dy3 - dx3 * dy1) / denom;
        double[] m = {
                x[1] - x[0] + a13 * x[1], x[3] - x[0] + a23 * x[3], x[0],
                y[1] - y[0] + a13 * y[1], y[3] - y[0] + a23 * y[3], y[0],
                a13, a23, 1
        };
        return new double[]{
                m[4] * m[8] - m[5] * m[7], m[2] * m[7] - m[1] * m[8], m[1] * m[5] - m[2] * m[4],
                m[5] * m[6] - m[3] * m[8], m[0] * m[8] - m[2] * m[6], m[2] * m[3] - m[0] * m[5],
                m[3] * m[7] - m[4] * m[6], m[1] * m[6] - m[0] * m[7], m[0] * m[4] - m[1] * m[3]
        };
    }

    private static void require(boolean cond, String msg) {
        if (!cond) throw new AssertionError(msg);
    }

    public static void main(String[] args) {
        for (Fixture f : FIXTURES) {
            boolean[] mat = unpack(f);
            int size6 = (f.dim + 8) * 6;
            byte[] clean = render(mat, f.dim, 6, 4, 0);
            String got = QrDecoder.decodeGray(clean, size6, size6);
            require(f.payload.equals(got), f.name + " clean decode mismatch: got=" + got);

            // Rotations 90 / 180 / 270
            for (int rot : new int[]{90, 180, 270}) {
                byte[] img = render(mat, f.dim, 6, 4, rot);
                String rgot = QrDecoder.decodeGray(img, size6, size6);
                require(f.payload.equals(rgot), f.name + " rot=" + rot + " decode mismatch: got=" + rgot);
            }

            // Perspective warp + glare + noise (strong trapezoid for v>=2 with alignment pattern; mild tilt for v1).
            byte[] warped = renderPerspective(mat, f.dim, 640, 640, f.dim > 21);
            String wgot = QrDecoder.decodeGray(warped, 640, 640);
            require(f.payload.equals(wgot), f.name + " perspective+glare+noise mismatch: got=" + wgot);

            // Non-zero rowStride padding
            int stride = size6 + 37;
            byte[] padded = new byte[stride * size6];
            for (int r = 0; r < size6; r++) System.arraycopy(clean, r * size6, padded, r * stride, size6);
            String pgot = QrDecoder.decodeLuma(padded, size6, size6, stride);
            require(f.payload.equals(pgot), f.name + " padded rowStride mismatch: got=" + pgot);
        }

        // Reed-Solomon correction test on SECURE_LAN (flip a 3x3 block of data modules near center).
        Fixture sec = FIXTURES[0];
        boolean[] corrupted = unpack(sec);
        for (int r = 22; r <= 24; r++) {
            for (int c = 22; c <= 24; c++) corrupted[r * sec.dim + c] = !corrupted[r * sec.dim + c];
        }
        int sz = (sec.dim + 8) * 6;
        byte[] corrImg = render(corrupted, sec.dim, 6, 4, 0);
        String cgot = QrDecoder.decodeGray(corrImg, sz, sz);
        require(sec.payload.equals(cgot), "SECURE_LAN RS corruption recovery failed: got=" + cgot);

        // Large Camera2 frame downscale (>960px) test.
        int bigSize = (sec.dim + 8) * 20;
        byte[] bigImg = render(unpack(sec), sec.dim, 20, 4, 0);
        String bgot = QrDecoder.decodeGray(bigImg, bigSize, bigSize);
        require(sec.payload.equals(bgot), "SECURE_LAN downscaled decode failed: got=" + bgot);

        // Classification tests
        QrDecoder.ScanResult r1 = QrDecoder.classifyPairingQr(FIXTURES[0].payload);
        require(r1.kind == QrDecoder.ScanResult.Kind.PAIRING_LINK && r1.link.equals(FIXTURES[0].payload), "secure LAN classify");
        QrDecoder.ScanResult r2 = QrDecoder.classifyPairingQr(FIXTURES[1].payload);
        require(r2.kind == QrDecoder.ScanResult.Kind.PAIRING_LINK && r2.link.startsWith("ifruit://pair?"), "browser QR convert");
        require(!Config.parseInput(r2.link, "", "").code.isEmpty(), "converted browser QR parses");
        QrDecoder.ScanResult r3 = QrDecoder.classifyPairingQr("http://192.168.2.37:8768/setup");
        require(r3.kind == QrDecoder.ScanResult.Kind.INSTALL_QR, "install QR classify");
        QrDecoder.ScanResult r4 = QrDecoder.classifyPairingQr("https://evil.example/setup#" + CODE);
        require(r4.kind == QrDecoder.ScanResult.Kind.OTHER, "reject public host setup QR");
        QrDecoder.ScanResult r5 = QrDecoder.classifyPairingQr("https://example.com");
        require(r5.kind == QrDecoder.ScanResult.Kind.OTHER, "reject arbitrary URL");
        QrDecoder.ScanResult r6 = QrDecoder.classifyPairingQr("ifruit://pair?host=https%3A%2F%2F8.8.8.8%3A53317&code=" + CODE);
        require(r6.kind == QrDecoder.ScanResult.Kind.OTHER, "reject public IP ifruit link");

        System.out.println("QrDecoder tests passed (7 go-qrcode fixtures x clean/3rot/perspective+glare+noise/stride + RS + downscale + classify)");
    }
}
