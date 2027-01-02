// SPDX-License-Identifier: GPL-3.0-or-later
package com.gta6.ifruit;

import java.net.URI;
import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/**
 * Zero-dependency ISO/IEC 18004 QR decoder (Versions 1..16, ECC L/M/Q/H).
 * Reads Y-plane luminance directly so it runs identically on Android Camera2 and desktop JVM.
 */
public final class QrDecoder {
    private static final int MIN_VERSION = 1;
    private static final int MAX_VERSION = 16;

    // Format info BCH(15,5) generator mask and valid codewords indexed by (eccBits << 3) | mask.
    // ISO 18004 ECC format bits: M=0 (00), L=1 (01), H=2 (10), Q=3 (11).
    private static final int FORMAT_MASK = 0x5412;
    private static final int[] FORMAT_WORDS = buildFormatWords();
    private static final int[] VERSION_WORDS = buildVersionWords(); // indexed by version 7..40

    // Alignment pattern center coordinates for Versions 1..16 (ISO/IEC 18004 Annex E).
    private static final int[][] ALIGN_CENTERS = {
            {},                         // v1
            {6, 18},                    // v2
            {6, 22},                    // v3
            {6, 26},                    // v4
            {6, 30},                    // v5
            {6, 34},                    // v6
            {6, 22, 38},                // v7
            {6, 24, 42},                // v8
            {6, 26, 46},                // v9
            {6, 28, 50},                // v10
            {6, 30, 54},                // v11
            {6, 32, 58},                // v12
            {6, 34, 62},                // v13
            {6, 26, 46, 66},            // v14
            {6, 26, 48, 70},            // v15
            {6, 26, 50, 74}             // v16
    };

    // ECC level indices: 0=L, 1=M, 2=Q, 3=H.
    // Entry format: { ecBytesPerBlock, count1, dataBytes1, [count2, dataBytes2] }.
    // Source: ISO/IEC 18004 Table 9 (Error correction characteristics for QR Code symbols).
    private static final int[][][] RS_BLOCKS = {
            // Version 1
            {{7, 1, 19}, {10, 1, 16}, {13, 1, 13}, {17, 1, 9}},
            // Version 2
            {{10, 1, 34}, {16, 1, 28}, {22, 1, 22}, {28, 1, 16}},
            // Version 3
            {{15, 1, 55}, {26, 1, 44}, {18, 2, 17}, {22, 2, 13}},
            // Version 4
            {{20, 1, 80}, {18, 2, 32}, {26, 2, 24}, {16, 4, 9}},
            // Version 5
            {{26, 1, 108}, {24, 2, 43}, {18, 2, 15, 2, 16}, {22, 2, 11, 2, 12}},
            // Version 6
            {{18, 2, 68}, {16, 4, 27}, {24, 4, 19}, {28, 4, 15}},
            // Version 7
            {{20, 2, 78}, {18, 4, 31}, {18, 2, 14, 4, 15}, {26, 4, 13, 1, 14}},
            // Version 8
            {{24, 2, 97}, {22, 2, 38, 2, 39}, {22, 4, 18, 2, 19}, {26, 4, 14, 2, 15}},
            // Version 9
            {{30, 2, 116}, {22, 3, 36, 2, 37}, {20, 4, 16, 4, 17}, {24, 4, 12, 4, 13}},
            // Version 10
            {{18, 2, 68, 2, 69}, {26, 4, 43, 1, 44}, {24, 6, 19, 2, 20}, {28, 6, 15, 2, 16}},
            // Version 11
            {{20, 4, 81}, {30, 1, 50, 4, 51}, {28, 4, 22, 4, 23}, {24, 3, 12, 8, 13}},
            // Version 12
            {{24, 2, 92, 2, 93}, {22, 6, 36, 2, 37}, {26, 4, 20, 6, 21}, {28, 7, 14, 4, 15}},
            // Version 13
            {{26, 4, 107}, {22, 8, 37, 1, 38}, {24, 8, 20, 4, 21}, {22, 12, 11, 4, 12}},
            // Version 14
            {{30, 3, 115, 1, 116}, {24, 4, 40, 5, 41}, {20, 11, 16, 5, 17}, {24, 11, 12, 5, 13}},
            // Version 15
            {{22, 5, 87, 1, 88}, {24, 5, 41, 5, 42}, {30, 5, 24, 7, 25}, {24, 11, 12, 7, 13}},
            // Version 16
            {{24, 5, 98, 1, 99}, {28, 7, 45, 3, 46}, {24, 15, 19, 2, 20}, {30, 3, 15, 13, 16}}
    };

    private static final char[] ALPHANUM =
            "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:".toCharArray();

    // GF(256) with primitive polynomial 0x11D.
    private static final int[] EXP_TABLE = new int[512];
    private static final int[] LOG_TABLE = new int[256];

    static {
        int x = 1;
        for (int i = 0; i < 255; i++) {
            EXP_TABLE[i] = x;
            LOG_TABLE[x] = i;
            x <<= 1;
            if ((x & 0x100) != 0) x ^= 0x11D;
        }
        for (int i = 255; i < 512; i++) EXP_TABLE[i] = EXP_TABLE[i - 255];
    }

    private QrDecoder() {}

    public static final class ScanResult {
        public enum Kind { PAIRING_LINK, INSTALL_QR, OTHER }
        public final Kind kind;
        public final String link;
        public final String raw;

        ScanResult(Kind kind, String link, String raw) {
            this.kind = kind;
            this.link = link == null ? "" : link;
            this.raw = raw == null ? "" : raw;
        }
    }

    public static ScanResult classifyPairingQr(String raw) {
        if (raw == null) return new ScanResult(ScanResult.Kind.OTHER, "", "");
        String s = raw.trim();
        if (s.isEmpty()) return new ScanResult(ScanResult.Kind.OTHER, "", "");
        if (s.regionMatches(true, 0, "ifruit://", 0, 9)) {
            Config.Parsed p = Config.parseInput(s, "", "");
            if (!p.host.isEmpty() && (!p.code.isEmpty() || (!p.token.isEmpty() && !p.pin.isEmpty()))) {
                return new ScanResult(ScanResult.Kind.PAIRING_LINK, s, s);
            }
            return new ScanResult(ScanResult.Kind.OTHER, "", s);
        }
        try {
            URI u = new URI(s);
            String scheme = u.getScheme();
            String host = u.getHost();
            String path = u.getPath();
            if (scheme != null && host != null
                    && ("http".equalsIgnoreCase(scheme) || "https".equalsIgnoreCase(scheme))
                    && "/setup".equals(path) && u.getUserInfo() == null) {
                int port = u.getPort() > 0 ? u.getPort() : ("https".equalsIgnoreCase(scheme) ? 443 : 80);
                String origin = scheme.toLowerCase(java.util.Locale.ROOT) + "://" + host + ":" + port;
                String frag = u.getRawFragment();
                if (frag != null && frag.matches("[0-9a-f]{32}")) {
                    String converted = "ifruit://pair?host="
                            + URLEncoder.encode(origin, "UTF-8") + "&code=" + frag;
                    Config.Parsed p = Config.parseInput(converted, "", "");
                    if (!p.host.isEmpty() && !p.code.isEmpty()) {
                        return new ScanResult(ScanResult.Kind.PAIRING_LINK, converted, s);
                    }
                }
                if (frag == null || frag.isEmpty()) {
                    Config.Parsed p = Config.parseInput(origin, "", "");
                    if (!p.host.isEmpty() && isPrivateOrTailscale(host)) {
                        return new ScanResult(ScanResult.Kind.INSTALL_QR, "", s);
                    }
                }
            }
        } catch (Exception ignored) {
            // Not a pairing URL.
        }
        return new ScanResult(ScanResult.Kind.OTHER, "", s);
    }

    private static boolean isPrivateOrTailscale(String host) {
        if (host == null) return false;
        String lower = host.toLowerCase(java.util.Locale.ROOT);
        if (lower.endsWith(".ts.net")) return true;
        String[] parts = host.split("[.]", -1);
        if (parts.length != 4) return false;
        try {
            int a = Integer.parseInt(parts[0]), b = Integer.parseInt(parts[1]);
            for (String p : parts) {
                if (!p.matches("0|[1-9][0-9]{0,2}") || Integer.parseInt(p) > 255) return false;
            }
            return a == 10 || host.equals("127.0.0.1") || (a == 192 && b == 168)
                    || (a == 172 && b >= 16 && b <= 31) || (a == 100 && b >= 64 && b <= 127);
        } catch (NumberFormatException e) {
            return false;
        }
    }

    public static String decodeGray(byte[] gray, int width, int height) {
        return decodeLuma(gray, width, height, width);
    }

    public static String decodeLuma(byte[] yPlane, int width, int height, int rowStride) {
        if (yPlane == null || width < 21 || height < 21 || rowStride < width) return null;
        if (yPlane.length < (height - 1) * rowStride + width) return null;

        int scale = 1;
        int dw = width, dh = height;
        while (dw > 960 || dh > 960) {
            scale *= 2;
            dw = width / scale;
            dh = height / scale;
        }
        byte[] work;
        if (scale == 1 && rowStride == width) {
            work = yPlane;
        } else {
            work = new byte[dw * dh];
            for (int y = 0; y < dh; y++) {
                int sy = y * scale * rowStride;
                int dy = y * dw;
                for (int x = 0; x < dw; x++) {
                    work[dy + x] = yPlane[sy + x * scale];
                }
            }
        }

        long[] integral = buildIntegral(work, dw, dh);
        // Try adaptive thresholds first (handles glare / uneven monitor brightness), then global Otsu.
        int block = Math.max(16, Math.min(dw, dh) / 8);
        int[] deltas = {8, 3};
        for (int delta : deltas) {
            boolean[] bits = binarizeAdaptive(integral, work, dw, dh, block, delta);
            String res = decodeFromBinary(bits, dw, dh, scale, yPlane, width, height, rowStride);
            if (res != null) return res;
        }
        int otsu = otsuThreshold(work, dw * dh);
        boolean[] bits = binarizeGlobal(work, dw * dh, otsu);
        return decodeFromBinary(bits, dw, dh, scale, yPlane, width, height, rowStride);
    }

    private static long[] buildIntegral(byte[] gray, int w, int h) {
        long[] sum = new long[(w + 1) * (h + 1)];
        int stride = w + 1;
        for (int y = 0; y < h; y++) {
            long row = 0;
            int gy = y * w;
            int sy = (y + 1) * stride;
            int py = y * stride;
            for (int x = 0; x < w; x++) {
                row += gray[gy + x] & 0xFF;
                sum[sy + x + 1] = sum[py + x + 1] + row;
            }
        }
        return sum;
    }

    private static boolean[] binarizeAdaptive(long[] integral, byte[] gray, int w, int h, int block, int delta) {
        boolean[] out = new boolean[w * h];
        int half = block / 2;
        int stride = w + 1;
        for (int y = 0; y < h; y++) {
            int y0 = Math.max(0, y - half);
            int y1 = Math.min(h, y + half + 1);
            int ry0 = y0 * stride;
            int ry1 = y1 * stride;
            int row = y * w;
            for (int x = 0; x < w; x++) {
                int x0 = Math.max(0, x - half);
                int x1 = Math.min(w, x + half + 1);
                long s = integral[ry1 + x1] - integral[ry0 + x1] - integral[ry1 + x0] + integral[ry0 + x0];
                int area = (x1 - x0) * (y1 - y0);
                int v = gray[row + x] & 0xFF;
                out[row + x] = v * area < s - (long) delta * area;
            }
        }
        return out;
    }

    private static int otsuThreshold(byte[] gray, int n) {
        int[] hist = new int[256];
        for (int i = 0; i < n; i++) hist[gray[i] & 0xFF]++;
        double sum = 0;
        for (int i = 0; i < 256; i++) sum += i * hist[i];
        double sumB = 0;
        int wB = 0;
        double maxVar = -1;
        int threshold = 128;
        for (int t = 0; t < 256; t++) {
            wB += hist[t];
            if (wB == 0) continue;
            int wF = n - wB;
            if (wF == 0) break;
            sumB += t * hist[t];
            double mB = sumB / wB;
            double mF = (sum - sumB) / wF;
            double between = (double) wB * wF * (mB - mF) * (mB - mF);
            if (between > maxVar) {
                maxVar = between;
                threshold = t;
            }
        }
        return threshold;
    }

    private static boolean[] binarizeGlobal(byte[] gray, int n, int threshold) {
        boolean[] out = new boolean[n];
        for (int i = 0; i < n; i++) out[i] = (gray[i] & 0xFF) < threshold;
        return out;
    }

    private static final class Finder {
        double x, y, size;
        int count;

        Finder(double x, double y, double size) {
            this.x = x;
            this.y = y;
            this.size = size;
            this.count = 1;
        }

        boolean matches(double cx, double cy, double mod) {
            if (Math.abs(cy - y) > mod && Math.abs(cx - x) > mod) return false;
            double dx = cx - x, dy = cy - y;
            double dist = Math.hypot(dx, dy);
            return dist <= Math.max(mod, size) * 1.5 && Math.abs(mod - size) <= Math.max(1.0, size * 0.5);
        }

        void combine(double cx, double cy, double mod) {
            int n = count + 1;
            x = (x * count + cx) / n;
            y = (y * count + cy) / n;
            size = (size * count + mod) / n;
            count = n;
        }
    }

    private static String decodeFromBinary(boolean[] bits, int w, int h, int scale,
                                           byte[] orig, int origW, int origH, int origStride) {
        List<Finder> finders = findFinders(bits, w, h);
        if (finders.size() < 3) return null;

        // Sort strongest clusters first, cap search to avoid O(n^3) blowup on busy backgrounds.
        finders.sort((a, b) -> Integer.compare(b.count, a.count));
        if (finders.size() > 12) finders = new ArrayList<>(finders.subList(0, 12));

        List<Finder[]> triples = rankTriples(finders);
        int tried = 0;
        for (Finder[] t : triples) {
            if (++tried > 8) break;
            Finder tl = t[0], tr = t[1], bl = t[2];
            double modSize = (tl.size + tr.size + bl.size) / 3.0;
            // Also refine finder centers to sub-pixel precision on the binary image.
            double avgDist = (dist(tl, tr) + dist(tl, bl)) * 0.5;
            int estDim = (int) Math.round(avgDist / modSize) + 7;
            int rem = estDim & 3;
            if (rem == 0) estDim++;
            else if (rem == 2) estDim--;
            else if (rem == 3) estDim += 2;
            int estVer = (estDim - 17) / 4;
            int[] tryVersions = {estVer, estVer - 1, estVer + 1};

            for (int ver : tryVersions) {
                if (ver < MIN_VERSION || ver > MAX_VERSION) continue;
                int dim = 4 * ver + 17;
                double[] align = null;
                if (ver >= 2) {
                    double u = (dim - 10.0) / (dim - 7.0);
                    double predX = tl.x + u * (tr.x - tl.x) + u * (bl.x - tl.x);
                    double predY = tl.y + u * (tr.y - tl.y) + u * (bl.y - tl.y);
                    double modEst = avgDist / (dim - 7.0);
                    align = findAlignment(bits, w, h, predX, predY, modEst);
                }

                String res = trySampleAndDecode(bits, w, h, scale, orig, origW, origH, origStride,
                        ver, tl, tr, bl, align);
                if (res != null) return res;
                // Fallback to 3-point affine if alignment point was noisy.
                if (align != null) {
                    res = trySampleAndDecode(bits, w, h, scale, orig, origW, origH, origStride,
                            ver, tl, tr, bl, null);
                    if (res != null) return res;
                }
            }
        }
        return null;
    }

    private static String trySampleAndDecode(boolean[] bits, int w, int h, int scale,
                                             byte[] orig, int origW, int origH, int origStride,
                                             int ver, Finder tl, Finder tr, Finder bl, double[] align) {
        int dim = 4 * ver + 17;
        double[] H = buildTransform(dim, tl, tr, bl, align);
        if (H == null) return null;

        boolean[] matrix = sampleMatrix(bits, w, h, scale, orig, origW, origH, origStride, dim, H);
        if (matrix == null) return null;

        int format = readFormat(matrix, dim);
        if (format < 0) return null;
        int eccBits = (format >> 3) & 3;
        int mask = format & 7;

        int actualVer = ver;
        if (ver >= 7) {
            int bv = readVersion(matrix, dim);
            if (bv >= MIN_VERSION && bv <= MAX_VERSION && bv != ver) {
                // Re-sample at the confirmed BCH version.
                int dim2 = 4 * bv + 17;
                double[] H2 = buildTransform(dim2, tl, tr, bl, align);
                if (H2 == null) return null;
                boolean[] m2 = sampleMatrix(bits, w, h, scale, orig, origW, origH, origStride, dim2, H2);
                if (m2 == null) return null;
                int f2 = readFormat(m2, dim2);
                if (f2 < 0) return null;
                actualVer = bv;
                dim = dim2;
                matrix = m2;
                eccBits = (f2 >> 3) & 3;
                mask = f2 & 7;
            }
        }

        return decodeMatrix(matrix, actualVer, dim, eccBits, mask);
    }

    private static boolean[] sampleMatrix(boolean[] bits, int w, int h, int scale,
                                          byte[] orig, int origW, int origH, int origStride,
                                          int dim, double[] H) {
        boolean[] mat = new boolean[dim * dim];
        if (scale == 1) {
            for (int r = 0; r < dim; r++) {
                double sy = r + 0.5;
                int rowOff = r * dim;
                for (int c = 0; c < dim; c++) {
                    double sx = c + 0.5;
                    double denom = H[6] * sx + H[7] * sy + H[8];
                    if (Math.abs(denom) < 1e-9) return null;
                    int px = (int) Math.floor((H[0] * sx + H[1] * sy + H[2]) / denom);
                    int py = (int) Math.floor((H[3] * sx + H[4] * sy + H[5]) / denom);
                    if (px < 0 || px >= w || py < 0 || py >= h) return null;
                    mat[rowOff + c] = bits[py * w + px];
                }
            }
            return mat;
        }
        // When downscaled, sample original luma directly against local dark/light reference from finder!
        double[][] corners = {{0.5, 0.5}, {dim - 0.5, 0.5}, {0.5, dim - 0.5}};
        int lightSum = 0, lightN = 0, darkSum = 0, darkN = 0;
        for (double[] pt : corners) {
            double denom = H[6] * pt[0] + H[7] * pt[1] + H[8];
            if (Math.abs(denom) < 1e-9) return null;
            int px = (int) Math.floor(((H[0] * pt[0] + H[1] * pt[1] + H[2]) / denom) * scale);
            int py = (int) Math.floor(((H[3] * pt[0] + H[4] * pt[1] + H[5]) / denom) * scale);
            if (px >= 0 && px < origW && py >= 0 && py < origH) {
                darkSum += orig[py * origStride + px] & 0xFF;
                darkN++;
            }
        }
        // Also use white ring sample around top-left finder (row 1, col 1..5).
        double[] ws = {1.5, 1.5, 5.5, 1.5, 1.5, 5.5};
        for (int i = 0; i < ws.length; i += 2) {
            double denom = H[6] * ws[i] + H[7] * ws[i + 1] + H[8];
            int px = (int) Math.floor(((H[0] * ws[i] + H[1] * ws[i + 1] + H[2]) / denom) * scale);
            int py = (int) Math.floor(((H[3] * ws[i] + H[4] * ws[i + 1] + H[5]) / denom) * scale);
            if (px >= 0 && px < origW && py >= 0 && py < origH) {
                lightSum += orig[py * origStride + px] & 0xFF;
                lightN++;
            }
        }
        double threshold = (darkN > 0 && lightN > 0)
                ? 0.5 * ((double) darkSum / darkN + (double) lightSum / lightN)
                : 128.0;
        for (int r = 0; r < dim; r++) {
            double sy = r + 0.5;
            int rowOff = r * dim;
            for (int c = 0; c < dim; c++) {
                double sx = c + 0.5;
                double denom = H[6] * sx + H[7] * sy + H[8];
                if (Math.abs(denom) < 1e-9) return null;
                double fx = ((H[0] * sx + H[1] * sy + H[2]) / denom) * scale;
                double fy = ((H[3] * sx + H[4] * sy + H[5]) / denom) * scale;
                int px = (int) Math.floor(fx);
                int py = (int) Math.floor(fy);
                if (px < 0 || px >= origW || py < 0 || py >= origH) return null;
                // Fall back to binary map for uneven glare if scale is large.
                int bx = (int) Math.floor(fx / scale);
                int by = (int) Math.floor(fy / scale);
                if (bx >= 0 && bx < w && by >= 0 && by < h) {
                    mat[rowOff + c] = bits[by * w + bx];
                } else {
                    mat[rowOff + c] = (orig[py * origStride + px] & 0xFF) < threshold;
                }
            }
        }
        return mat;
    }

    private static List<Finder> findFinders(boolean[] bits, int w, int h) {
        List<Finder> found = new ArrayList<>();
        int skip = Math.max(1, h / 120);
        int[] counts = new int[5];
        for (int y = skip - 1; y < h; y += skip) {
            Arrays.fill(counts, 0);
            int state = 0;
            int row = y * w;
            for (int x = 0; x < w; x++) {
                boolean dark = bits[row + x];
                if (dark) {
                    if ((state & 1) == 1) state++;
                    counts[state]++;
                } else {
                    if ((state & 1) == 0) {
                        if (state == 4) {
                            if (checkRatio(counts, 0.55)) {
                                handleCandidate(found, bits, w, h, counts, x, y);
                                Arrays.fill(counts, 0);
                                state = 0;
                            } else {
                                counts[0] = counts[2];
                                counts[1] = counts[3];
                                counts[2] = counts[4];
                                counts[3] = 1;
                                counts[4] = 0;
                                state = 3;
                            }
                        } else {
                            state++;
                            counts[state]++;
                        }
                    } else {
                        counts[state]++;
                    }
                }
            }
            if (state == 4 && checkRatio(counts, 0.55)) {
                handleCandidate(found, bits, w, h, counts, w, y);
            }
        }
        return found;
    }

    private static boolean checkRatio(int[] c, double maxVarRatio) {
        int total = 0;
        for (int i = 0; i < 5; i++) {
            if (c[i] == 0) return false;
            total += c[i];
        }
        if (total < 7) return false;
        double mod = total / 7.0;
        double maxVar = mod * maxVarRatio;
        return Math.abs(mod - c[0]) < maxVar
                && Math.abs(mod - c[1]) < maxVar
                && Math.abs(3.0 * mod - c[2]) < 3.0 * maxVar
                && Math.abs(mod - c[3]) < maxVar
                && Math.abs(mod - c[4]) < maxVar;
    }

    private static void handleCandidate(List<Finder> found, boolean[] bits, int w, int h,
                                        int[] c, int endX, int y) {
        int total = c[0] + c[1] + c[2] + c[3] + c[4];
        double cx = endX - c[4] - c[3] - c[2] * 0.5;
        int ix = (int) Math.floor(cx);
        if (ix < 0 || ix >= w) return;

        double[] vy = crossCheckVertical(bits, w, h, ix, y, c[2], total);
        if (vy == null) return;
        double cy = vy[0];
        int iy = (int) Math.floor(cy);
        if (iy < 0 || iy >= h) return;

        double[] hx = crossCheckHorizontal(bits, w, h, ix, iy, c[2], total);
        if (hx == null) return;
        cx = hx[0];

        if (!crossCheckDiagonal(bits, w, h, (int) Math.floor(cx), iy, c[2], total)) return;

        double modSize = (total + vy[1] + hx[1]) / 21.0;
        for (Finder f : found) {
            if (f.matches(cx, cy, modSize)) {
                f.combine(cx, cy, modSize);
                return;
            }
        }
        found.add(new Finder(cx, cy, modSize));
    }

    private static double[] crossCheckVertical(boolean[] bits, int w, int h, int cx, int sy, int maxC, int origTotal) {
        int[] c = new int[5];
        int y = sy;
        while (y >= 0 && bits[y * w + cx]) { c[2]++; y--; }
        if (y < 0 || c[2] == 0) return null;
        while (y >= 0 && !bits[y * w + cx] && c[1] <= maxC) { c[1]++; y--; }
        if (y < 0 || c[1] > maxC) return null;
        while (y >= 0 && bits[y * w + cx] && c[0] <= maxC) { c[0]++; y--; }
        if (c[0] > maxC) return null;

        y = sy + 1;
        while (y < h && bits[y * w + cx]) { c[2]++; y++; }
        if (y >= h) return null;
        while (y < h && !bits[y * w + cx] && c[3] <= maxC) { c[3]++; y++; }
        if (y >= h || c[3] > maxC) return null;
        while (y < h && bits[y * w + cx] && c[4] <= maxC) { c[4]++; y++; }
        if (c[4] > maxC) return null;

        int total = c[0] + c[1] + c[2] + c[3] + c[4];
        if (Math.abs(total - origTotal) * 5 >= origTotal * 2) return null;
        if (!checkRatio(c, 0.55)) return null;
        return new double[]{y - c[4] - c[3] - c[2] * 0.5, total};
    }

    private static double[] crossCheckHorizontal(boolean[] bits, int w, int h, int sx, int cy, int maxC, int origTotal) {
        int[] c = new int[5];
        int row = cy * w;
        int x = sx;
        while (x >= 0 && bits[row + x]) { c[2]++; x--; }
        if (x < 0 || c[2] == 0) return null;
        while (x >= 0 && !bits[row + x] && c[1] <= maxC) { c[1]++; x--; }
        if (x < 0 || c[1] > maxC) return null;
        while (x >= 0 && bits[row + x] && c[0] <= maxC) { c[0]++; x--; }
        if (c[0] > maxC) return null;

        x = sx + 1;
        while (x < w && bits[row + x]) { c[2]++; x++; }
        if (x >= w) return null;
        while (x < w && !bits[row + x] && c[3] <= maxC) { c[3]++; x++; }
        if (x >= w || c[3] > maxC) return null;
        while (x < w && bits[row + x] && c[4] <= maxC) { c[4]++; x++; }
        if (c[4] > maxC) return null;

        int total = c[0] + c[1] + c[2] + c[3] + c[4];
        if (Math.abs(total - origTotal) * 5 >= origTotal * 2) return null;
        if (!checkRatio(c, 0.55)) return null;
        return new double[]{x - c[4] - c[3] - c[2] * 0.5, total};
    }

    private static boolean crossCheckDiagonal(boolean[] bits, int w, int h, int cx, int cy, int maxC, int origTotal) {
        int[] c = new int[5];
        int i = 0;
        while (cy >= i && cx >= i && bits[(cy - i) * w + (cx - i)]) { c[2]++; i++; }
        if (c[2] == 0) return false;
        while (cy >= i && cx >= i && !bits[(cy - i) * w + (cx - i)] && c[1] <= maxC) { c[1]++; i++; }
        if (c[1] > maxC) return false;
        while (cy >= i && cx >= i && bits[(cy - i) * w + (cx - i)] && c[0] <= maxC) { c[0]++; i++; }
        if (c[0] > maxC) return false;

        i = 1;
        while (cy + i < h && cx + i < w && bits[(cy + i) * w + (cx + i)]) { c[2]++; i++; }
        while (cy + i < h && cx + i < w && !bits[(cy + i) * w + (cx + i)] && c[3] <= maxC) { c[3]++; i++; }
        if (c[3] > maxC) return false;
        while (cy + i < h && cx + i < w && bits[(cy + i) * w + (cx + i)] && c[4] <= maxC) { c[4]++; i++; }
        if (c[4] > maxC) return false;

        int total = c[0] + c[1] + c[2] + c[3] + c[4];
        if (Math.abs(total - origTotal) >= origTotal) return false;
        return checkRatio(c, 0.70);
    }

    private static double dist(Finder a, Finder b) {
        return Math.hypot(a.x - b.x, a.y - b.y);
    }

    private static List<Finder[]> rankTriples(List<Finder> list) {
        List<double[]> scored = new ArrayList<>();
        int n = list.size();
        for (int i = 0; i < n; i++) {
            for (int j = i + 1; j < n; j++) {
                for (int k = j + 1; k < n; k++) {
                    Finder a = list.get(i), b = list.get(j), c = list.get(k);
                    double avgMod = (a.size + b.size + c.size) / 3.0;
                    double modSpread = (Math.abs(a.size - avgMod) + Math.abs(b.size - avgMod) + Math.abs(c.size - avgMod)) / avgMod;
                    if (modSpread > 0.6) continue;
                    double dab = dist(a, b), dbc = dist(b, c), dac = dist(a, c);
                    double d1, d2, hyp;
                    int ti;
                    if (dbc >= dab && dbc >= dac) { ti = 0; d1 = dab; d2 = dac; hyp = dbc; }
                    else if (dac >= dab && dac >= dbc) { ti = 1; d1 = dab; d2 = dbc; hyp = dac; }
                    else { ti = 2; d1 = dac; d2 = dbc; hyp = dab; }
                    if (d1 < avgMod * 8 || d2 < avgMod * 8) continue;
                    double legRatio = Math.abs(d1 - d2) / Math.max(d1, d2);
                    double expectedHyp = Math.hypot(d1, d2);
                    double rightErr = Math.abs(hyp - expectedHyp) / expectedHyp;
                    if (legRatio > 0.45 || rightErr > 0.35) continue;
                    double score = (a.count + b.count + c.count) - 8.0 * (modSpread + legRatio + rightErr);
                    scored.add(new double[]{score, i, j, k, ti});
                }
            }
        }
        scored.sort((u, v) -> Double.compare(v[0], u[0]));
        List<Finder[]> out = new ArrayList<>(scored.size());
        for (double[] s : scored) {
            Finder a = list.get((int) s[1]), b = list.get((int) s[2]), c = list.get((int) s[3]);
            Finder tl, p1, p2;
            int ti = (int) s[4];
            if (ti == 0) { tl = a; p1 = b; p2 = c; }
            else if (ti == 1) { tl = b; p1 = a; p2 = c; }
            else { tl = c; p1 = a; p2 = b; }
            // Order p1=TR, p2=BL so cross product (TR - TL) x (BL - TL) > 0 (screen coords, Y down).
            double cross = (p1.x - tl.x) * (p2.y - tl.y) - (p1.y - tl.y) * (p2.x - tl.x);
            if (cross < 0) out.add(new Finder[]{tl, p2, p1});
            else out.add(new Finder[]{tl, p1, p2});
        }
        return out;
    }

    private static double[] findAlignment(boolean[] bits, int w, int h, double predX, double predY, double mod) {
        int rad = (int) Math.ceil(mod * 7.5);
        int x0 = Math.max(2, (int) Math.floor(predX - rad));
        int x1 = Math.min(w - 3, (int) Math.ceil(predX + rad));
        int y0 = Math.max(2, (int) Math.floor(predY - rad));
        int y1 = Math.min(h - 3, (int) Math.ceil(predY + rad));
        double bestScore = Double.MAX_VALUE;
        double[] best = null;
        int[] c = new int[3]; // [white, black center dot, white]
        for (int y = y0; y <= y1; y++) {
            Arrays.fill(c, 0);
            int state = -1; // -1 = waiting for white after outer dark border
            int row = y * w;
            for (int x = x0; x <= x1; x++) {
                boolean dark = bits[row + x];
                if (state == -1) {
                    if (!dark) {
                        c[0] = 1;
                        c[1] = 0;
                        c[2] = 0;
                        state = 0;
                    }
                } else if (state == 0) {
                    if (!dark) {
                        c[0]++;
                    } else {
                        c[1] = 1;
                        state = 1;
                    }
                } else if (state == 1) {
                    if (dark) {
                        c[1]++;
                    } else {
                        c[2] = 1;
                        state = 2;
                    }
                } else {
                    if (!dark) {
                        c[2]++;
                    } else {
                        if (checkAlignRatio(c, mod)) {
                            double cx = x - c[2] - c[1] * 0.5;
                            int icx = (int) Math.floor(cx);
                            double[] vy = alignCrossCheckY(bits, w, h, icx, y, mod);
                            if (vy != null && hasAlignOuterRing(bits, w, h, cx, vy[0], mod)) {
                                double d = Math.hypot(cx - predX, vy[0] - predY);
                                if (d < bestScore) {
                                    bestScore = d;
                                    best = new double[]{cx, vy[0]};
                                }
                            }
                        }
                        c[0] = 0;
                        c[1] = 1;
                        c[2] = 0;
                        state = -1;
                    }
                }
            }
        }
        return best;
    }

    // Verify all 8 perimeter directions at radius ~2*mod hit the alignment pattern's dark outer ring
    // and all 4 cardinal directions at radius ~1*mod hit its light inner ring.
    private static boolean hasAlignOuterRing(boolean[] bits, int w, int h, double cx, double cy, double mod) {
        double rOut = mod * 2.0;
        int darkCount = 0;
        double[] dx = {1, -1, 0, 0, 1, -1, 1, -1};
        double[] dy = {0, 0, 1, -1, 1, 1, -1, -1};
        for (int i = 0; i < 8; i++) {
            int px = (int) Math.round(cx + dx[i] * rOut);
            int py = (int) Math.round(cy + dy[i] * rOut);
            if (px >= 0 && px < w && py >= 0 && py < h && bits[py * w + px]) darkCount++;
        }
        if (darkCount < 7) return false;
        double rIn = mod * 1.0;
        int lightCount = 0;
        for (int i = 0; i < 4; i++) {
            int px = (int) Math.round(cx + dx[i] * rIn);
            int py = (int) Math.round(cy + dy[i] * rIn);
            if (px >= 0 && px < w && py >= 0 && py < h && !bits[py * w + px]) lightCount++;
        }
        return lightCount == 4;
    }

    private static boolean checkAlignRatio(int[] c, double mod) {
        double max = mod * 2.1, min = Math.max(0.5, mod * 0.35);
        for (int v : c) {
            if (v < min || v > max) return false;
        }
        double avg = (c[0] + c[1] + c[2]) / 3.0;
        return Math.abs(c[0] - avg) < avg * 0.6 && Math.abs(c[1] - avg) < avg * 0.6 && Math.abs(c[2] - avg) < avg * 0.6;
    }

    private static double[] alignCrossCheckY(boolean[] bits, int w, int h, int cx, int sy, double mod) {
        if (cx < 0 || cx >= w || sy < 0 || sy >= h) return null;
        int maxRun = (int) Math.ceil(mod * 2.5);
        int[] c = new int[3];
        int y = sy;
        while (y >= 0 && bits[y * w + cx] && c[1] <= maxRun) { c[1]++; y--; }
        if (c[1] == 0 || c[1] > maxRun) return null;
        while (y >= 0 && !bits[y * w + cx] && c[0] <= maxRun) { c[0]++; y--; }
        if (c[0] > maxRun) return null;

        y = sy + 1;
        while (y < h && bits[y * w + cx] && c[1] <= maxRun) { c[1]++; y++; }
        if (c[1] > maxRun) return null;
        while (y < h && !bits[y * w + cx] && c[2] <= maxRun) { c[2]++; y++; }
        if (c[2] > maxRun) return null;
        if (!checkAlignRatio(c, mod)) return null;
        return new double[]{y - c[2] - c[1] * 0.5};
    }

    // Maps module coords (u, v) -> image coords (x, y) as 3x3 row-major matrix H.
    private static double[] buildTransform(int dim, Finder tl, Finder tr, Finder bl, double[] align) {
        double srcBR = align != null ? dim - 6.5 : dim - 3.5;
        double dstBRx = align != null ? align[0] : (tr.x - tl.x + bl.x);
        double dstBRy = align != null ? align[1] : (tr.y - tl.y + bl.y);
        return quadToQuad(
                3.5, 3.5,
                dim - 3.5, 3.5,
                srcBR, srcBR,
                3.5, dim - 3.5,
                tl.x, tl.y,
                tr.x, tr.y,
                dstBRx, dstBRy,
                bl.x, bl.y
        );
    }

    private static double[] squareToQuad(double x0, double y0, double x1, double y1,
                                         double x2, double y2, double x3, double y3) {
        double dx3 = x0 - x1 + x2 - x3;
        double dy3 = y0 - y1 + y2 - y3;
        if (Math.abs(dx3) < 1e-9 && Math.abs(dy3) < 1e-9) {
            return new double[]{
                    x1 - x0, x3 - x0, x0,
                    y1 - y0, y3 - y0, y0,
                    0, 0, 1
            };
        }
        double dx1 = x1 - x2, dx2 = x3 - x2;
        double dy1 = y1 - y2, dy2 = y3 - y2;
        double denom = dx1 * dy2 - dx2 * dy1;
        if (Math.abs(denom) < 1e-12) return null;
        double a13 = (dx3 * dy2 - dx2 * dy3) / denom;
        double a23 = (dx1 * dy3 - dx3 * dy1) / denom;
        return new double[]{
                x1 - x0 + a13 * x1, x3 - x0 + a23 * x3, x0,
                y1 - y0 + a13 * y1, y3 - y0 + a23 * y3, y0,
                a13, a23, 1
        };
    }

    private static double[] adjoint3x3(double[] m) {
        return new double[]{
                m[4] * m[8] - m[5] * m[7], m[2] * m[7] - m[1] * m[8], m[1] * m[5] - m[2] * m[4],
                m[5] * m[6] - m[3] * m[8], m[0] * m[8] - m[2] * m[6], m[2] * m[3] - m[0] * m[5],
                m[3] * m[7] - m[4] * m[6], m[1] * m[6] - m[0] * m[7], m[0] * m[4] - m[1] * m[3]
        };
    }

    private static double[] mul3x3(double[] a, double[] b) {
        double[] c = new double[9];
        for (int r = 0; r < 3; r++) {
            for (int col = 0; col < 3; col++) {
                c[r * 3 + col] = a[r * 3] * b[col]
                        + a[r * 3 + 1] * b[3 + col]
                        + a[r * 3 + 2] * b[6 + col];
            }
        }
        return c;
    }

    private static double[] quadToQuad(double sx0, double sy0, double sx1, double sy1,
                                       double sx2, double sy2, double sx3, double sy3,
                                       double dx0, double dy0, double dx1, double dy1,
                                       double dx2, double dy2, double dx3, double dy3) {
        double[] sToQ = squareToQuad(sx0, sy0, sx1, sy1, sx2, sy2, sx3, sy3);
        double[] dToQ = squareToQuad(dx0, dy0, dx1, dy1, dx2, dy2, dx3, dy3);
        if (sToQ == null || dToQ == null) return null;
        return mul3x3(dToQ, adjoint3x3(sToQ));
    }

    private static int[] buildFormatWords() {
        int[] table = new int[32];
        for (int data = 0; data < 32; data++) {
            int v = data << 10;
            for (int i = 14; i >= 10; i--) {
                if (((v >> i) & 1) != 0) v ^= (0x537 << (i - 10));
            }
            table[data] = ((data << 10) | v) ^ FORMAT_MASK;
        }
        return table;
    }

    private static int[] buildVersionWords() {
        int[] table = new int[41];
        for (int ver = 7; ver <= 40; ver++) {
            int v = ver << 12;
            for (int i = 17; i >= 12; i--) {
                if (((v >> i) & 1) != 0) v ^= (0x1F25 << (i - 12));
            }
            table[ver] = (ver << 12) | v;
        }
        return table;
    }

    private static int readFormat(boolean[] mat, int dim) {
        int bits1 = 0;
        for (int c = 0; c <= 5; c++) bits1 = (bits1 << 1) | (mat[8 * dim + c] ? 1 : 0);
        bits1 = (bits1 << 1) | (mat[8 * dim + 7] ? 1 : 0);
        bits1 = (bits1 << 1) | (mat[8 * dim + 8] ? 1 : 0);
        bits1 = (bits1 << 1) | (mat[7 * dim + 8] ? 1 : 0);
        for (int r = 5; r >= 0; r--) bits1 = (bits1 << 1) | (mat[r * dim + 8] ? 1 : 0);

        int bits2 = 0;
        for (int r = dim - 1; r >= dim - 7; r--) bits2 = (bits2 << 1) | (mat[r * dim + 8] ? 1 : 0);
        for (int c = dim - 8; c < dim; c++) bits2 = (bits2 << 1) | (mat[8 * dim + c] ? 1 : 0);

        int best = -1, bestDist = 4;
        for (int data = 0; data < 32; data++) {
            int d1 = Integer.bitCount(bits1 ^ FORMAT_WORDS[data]);
            int d2 = Integer.bitCount(bits2 ^ FORMAT_WORDS[data]);
            int d = Math.min(d1, d2);
            if (d < bestDist) {
                bestDist = d;
                best = data;
            }
        }
        return best;
    }

    private static int readVersion(boolean[] mat, int dim) {
        int v1 = 0, v2 = 0;
        for (int r = 5; r >= 0; r--) {
            for (int c = dim - 9; c >= dim - 11; c--) {
                v1 = (v1 << 1) | (mat[r * dim + c] ? 1 : 0);
            }
        }
        for (int c = 5; c >= 0; c--) {
            for (int r = dim - 9; r >= dim - 11; r--) {
                v2 = (v2 << 1) | (mat[r * dim + c] ? 1 : 0);
            }
        }
        int best = -1, bestDist = 4;
        for (int ver = 7; ver <= MAX_VERSION; ver++) {
            int d = Math.min(Integer.bitCount(v1 ^ VERSION_WORDS[ver]),
                    Integer.bitCount(v2 ^ VERSION_WORDS[ver]));
            if (d < bestDist) {
                bestDist = d;
                best = ver;
            }
        }
        return best;
    }

    private static boolean[] buildFunctionMask(int ver, int dim) {
        boolean[] fn = new boolean[dim * dim];
        // Finders + separators
        markRect(fn, dim, 0, 0, 9, 9);
        markRect(fn, dim, dim - 8, 0, 8, 9);
        markRect(fn, dim, 0, dim - 8, 9, 8);
        // Timing patterns
        for (int i = 8; i < dim - 8; i++) {
            fn[6 * dim + i] = true;
            fn[i * dim + 6] = true;
        }
        // Dark module
        fn[(4 * ver + 9) * dim + 8] = true;
        // Alignment patterns
        int[] centers = ALIGN_CENTERS[ver - 1];
        for (int cy : centers) {
            for (int cx : centers) {
                if ((cx == 6 && cy == 6) || (cx == 6 && cy == dim - 7) || (cx == dim - 7 && cy == 6)) continue;
                markRect(fn, dim, cx - 2, cy - 2, 5, 5);
            }
        }
        // Version info blocks (v >= 7)
        if (ver >= 7) {
            markRect(fn, dim, dim - 11, 0, 3, 6);
            markRect(fn, dim, 0, dim - 11, 6, 3);
        }
        return fn;
    }

    private static void markRect(boolean[] fn, int dim, int x, int y, int w, int h) {
        for (int r = y; r < y + h; r++) {
            int row = r * dim;
            for (int c = x; c < x + w; c++) {
                if (r >= 0 && r < dim && c >= 0 && c < dim) fn[row + c] = true;
            }
        }
    }

    private static boolean maskBit(int mask, int r, int c) {
        switch (mask) {
            case 0: return ((r + c) & 1) == 0;
            case 1: return (r & 1) == 0;
            case 2: return (c % 3) == 0;
            case 3: return ((r + c) % 3) == 0;
            case 4: return (((r >>> 1) + (c / 3)) & 1) == 0;
            case 5: return ((r * c) & 1) + ((r * c) % 3) == 0;
            case 6: return ((((r * c) & 1) + ((r * c) % 3)) & 1) == 0;
            default: return ((((r + c) & 1) + ((r * c) % 3)) & 1) == 0;
        }
    }

    private static String decodeMatrix(boolean[] matrix, int ver, int dim, int eccBits, int mask) {
        // ISO format bits: 0=M(1), 1=L(0), 2=H(3), 3=Q(2).
        int eccIdx;
        switch (eccBits) {
            case 1: eccIdx = 0; break; // L
            case 0: eccIdx = 1; break; // M
            case 3: eccIdx = 2; break; // Q
            case 2: eccIdx = 3; break; // H
            default: return null;
        }
        int[] spec = RS_BLOCKS[ver - 1][eccIdx];
        int ecPerBlock = spec[0];
        int numBlocks = 0;
        int totalData = 0;
        for (int i = 1; i < spec.length; i += 2) {
            numBlocks += spec[i];
            totalData += spec[i] * spec[i + 1];
        }
        int totalBytes = totalData + numBlocks * ecPerBlock;

        boolean[] fn = buildFunctionMask(ver, dim);
        byte[] raw = new byte[totalBytes];
        int bitIdx = 0;
        int maxBits = totalBytes * 8;
        boolean up = true;
        for (int col = dim - 1; col > 0; col -= 2) {
            if (col == 6) col--;
            for (int step = 0; step < dim; step++) {
                int r = up ? (dim - 1 - step) : step;
                for (int off = 0; off < 2; off++) {
                    int c = col - off;
                    if (fn[r * dim + c]) continue;
                    boolean dark = matrix[r * dim + c] ^ maskBit(mask, r, c);
                    if (bitIdx < maxBits) {
                        if (dark) raw[bitIdx >>> 3] |= (byte) (1 << (7 - (bitIdx & 7)));
                        bitIdx++;
                    }
                }
            }
            up = !up;
        }

        // De-interleave data and EC blocks.
        int[] blockDataLens = new int[numBlocks];
        int maxDataLen = 0;
        int bi = 0;
        for (int i = 1; i < spec.length; i += 2) {
            int cnt = spec[i], len = spec[i + 1];
            for (int k = 0; k < cnt; k++) {
                blockDataLens[bi++] = len;
                if (len > maxDataLen) maxDataLen = len;
            }
        }
        byte[][] blocks = new byte[numBlocks][];
        for (int b = 0; b < numBlocks; b++) blocks[b] = new byte[blockDataLens[b] + ecPerBlock];

        int pos = 0;
        for (int col = 0; col < maxDataLen; col++) {
            for (int b = 0; b < numBlocks; b++) {
                if (col < blockDataLens[b]) blocks[b][col] = raw[pos++];
            }
        }
        for (int col = 0; col < ecPerBlock; col++) {
            for (int b = 0; b < numBlocks; b++) {
                blocks[b][blockDataLens[b] + col] = raw[pos++];
            }
        }

        byte[] data = new byte[totalData];
        int outPos = 0;
        for (int b = 0; b < numBlocks; b++) {
            if (!rsCorrect(blocks[b], ecPerBlock)) return null;
            System.arraycopy(blocks[b], 0, data, outPos, blockDataLens[b]);
            outPos += blockDataLens[b];
        }

        return decodeBitStream(data, ver);
    }

    private static int gfMul(int a, int b) {
        if (a == 0 || b == 0) return 0;
        return EXP_TABLE[LOG_TABLE[a] + LOG_TABLE[b]];
    }

    private static int gfInv(int a) {
        return EXP_TABLE[255 - LOG_TABLE[a]];
    }

    private static int polyEval(int[] poly, int x) {
        int y = 0;
        for (int c : poly) y = gfMul(y, x) ^ c;
        return y;
    }

    private static int[] polyTrim(int[] p) {
        int i = 0;
        while (i < p.length - 1 && p[i] == 0) i++;
        return i == 0 ? p : Arrays.copyOfRange(p, i, p.length);
    }

    private static int[] polyAdd(int[] a, int[] b) {
        int len = Math.max(a.length, b.length);
        int[] out = new int[len];
        for (int i = 0; i < a.length; i++) out[len - a.length + i] ^= a[i];
        for (int i = 0; i < b.length; i++) out[len - b.length + i] ^= b[i];
        return polyTrim(out);
    }

    private static int[] polyMulScalar(int[] p, int s) {
        int[] out = new int[p.length];
        for (int i = 0; i < p.length; i++) out[i] = gfMul(p[i], s);
        return polyTrim(out);
    }

    private static int[] polyShiftLeft(int[] p, int deg) {
        int[] out = new int[p.length + deg];
        System.arraycopy(p, 0, out, 0, p.length);
        return out;
    }

    // Standard high-degree-first RS decoder over GF(256) with generator prod_{i=0..nsym-1}(x - alpha^i).
    private static boolean rsCorrect(byte[] codeword, int nsym) {
        int n = codeword.length;
        int[] msg = new int[n];
        for (int i = 0; i < n; i++) msg[i] = codeword[i] & 0xFF;

        int[] synd = new int[nsym];
        boolean hasErr = false;
        for (int i = 0; i < nsym; i++) {
            int s = polyEval(msg, EXP_TABLE[i]);
            synd[nsym - 1 - i] = s; // S(x) = sum_{i=0..nsym-1} S_i x^i in high-degree-first form
            if (s != 0) hasErr = true;
        }
        if (!hasErr) return true;

        // Extended Euclidean algorithm on x^nsym and S(x).
        int[] rLast = new int[nsym + 1];
        rLast[0] = 1;
        int[] r = polyTrim(synd);
        int[] tLast = {0};
        int[] t = {1};
        int half = nsym / 2;

        while (r.length - 1 >= half) {
            int[] rLL = rLast;
            int[] tLL = tLast;
            rLast = r;
            tLast = t;
            if (rLast.length == 1 && rLast[0] == 0) return false;

            r = rLL;
            int[] q = {0};
            int denomLeadInv = gfInv(rLast[0]);
            while (r.length >= rLast.length && !(r.length == 1 && r[0] == 0)) {
                int degDiff = r.length - rLast.length;
                int scale = gfMul(r[0], denomLeadInv);
                q = polyAdd(q, polyShiftLeft(new int[]{scale}, degDiff));
                r = polyAdd(r, polyShiftLeft(polyMulScalar(rLast, scale), degDiff));
            }
            int[] qt = polyMul(q, tLast);
            t = polyAdd(qt, tLL);
            if (r.length >= rLast.length) return false;
        }

        int sigmaZero = t[t.length - 1];
        if (sigmaZero == 0) return false;
        int inv = gfInv(sigmaZero);
        int[] sigma = polyMulScalar(t, inv);
        int[] omega = polyMulScalar(r, inv);

        // Chien search for roots X_k^{-1} = alpha^{-i} (for error at index n - 1 - i).
        int numRoots = sigma.length - 1;
        int[] errLocs = new int[numRoots];
        int found = 0;
        for (int e = 1; e < 256 && found < numRoots; e++) {
            if (polyEval(sigma, e) == 0) errLocs[found++] = e;
        }
        if (found != numRoots) return false;

        // Forney magnitudes.
        for (int k = 0; k < found; k++) {
            int xiInv = errLocs[k];
            int denom = 1;
            for (int j = 0; j < found; j++) {
                if (j == k) continue;
                int term = 1 ^ gfMul(gfInv(errLocs[j]), xiInv);
                denom = gfMul(denom, term);
            }
            if (denom == 0) return false;
            int num = polyEval(omega, xiInv);
            int mag = gfMul(num, gfInv(denom));
            int power = (255 - LOG_TABLE[xiInv]) % 255;
            int idx = n - 1 - power;
            if (idx < 0 || idx >= n) return false;
            msg[idx] ^= mag;
        }

        // Verify corrected syndromes are all zero.
        for (int i = 0; i < nsym; i++) {
            if (polyEval(msg, EXP_TABLE[i]) != 0) return false;
        }
        for (int i = 0; i < n; i++) codeword[i] = (byte) msg[i];
        return true;
    }

    private static int[] polyMul(int[] a, int[] b) {
        int[] out = new int[a.length + b.length - 1];
        for (int i = 0; i < a.length; i++) {
            for (int j = 0; j < b.length; j++) {
                out[i + j] ^= gfMul(a[i], b[j]);
            }
        }
        return polyTrim(out);
    }

    private static final class BitReader {
        private final byte[] data;
        private int bitPos;

        BitReader(byte[] data) {
            this.data = data;
        }

        int available() {
            return data.length * 8 - bitPos;
        }

        int read(int n) {
            if (n == 0) return 0;
            if (available() < n) return -1;
            int v = 0;
            for (int i = 0; i < n; i++) {
                int b = (data[bitPos >>> 3] >>> (7 - (bitPos & 7))) & 1;
                v = (v << 1) | b;
                bitPos++;
            }
            return v;
        }
    }

    private static String decodeBitStream(byte[] data, int ver) {
        BitReader br = new BitReader(data);
        StringBuilder out = new StringBuilder();
        while (br.available() >= 4) {
            int mode = br.read(4);
            if (mode == 0) break; // terminator
            if (mode == 7) { // ECI
                int first = br.read(8);
                if (first < 0) return null;
                if ((first & 0x80) == 0) {
                    // 1-byte ECI assignment
                } else if ((first & 0xC0) == 0x80) {
                    if (br.read(8) < 0) return null;
                } else if ((first & 0xE0) == 0xC0) {
                    if (br.read(16) < 0) return null;
                } else {
                    return null;
                }
                continue;
            }
            int countBits;
            if (mode == 1) countBits = ver <= 9 ? 10 : 12;      // Numeric
            else if (mode == 2) countBits = ver <= 9 ? 9 : 11;  // Alphanumeric
            else if (mode == 4) countBits = ver <= 9 ? 8 : 16;  // Byte
            else return null;

            int count = br.read(countBits);
            if (count < 0) return null;
            if (mode == 1) {
                while (count >= 3) {
                    int v = br.read(10);
                    if (v < 0 || v >= 1000) return null;
                    out.append((char) ('0' + v / 100))
                            .append((char) ('0' + (v / 10) % 10))
                            .append((char) ('0' + v % 10));
                    count -= 3;
                }
                if (count == 2) {
                    int v = br.read(7);
                    if (v < 0 || v >= 100) return null;
                    out.append((char) ('0' + v / 10)).append((char) ('0' + v % 10));
                } else if (count == 1) {
                    int v = br.read(4);
                    if (v < 0 || v >= 10) return null;
                    out.append((char) ('0' + v));
                }
            } else if (mode == 2) {
                while (count >= 2) {
                    int v = br.read(11);
                    if (v < 0 || v >= 45 * 45) return null;
                    out.append(ALPHANUM[v / 45]).append(ALPHANUM[v % 45]);
                    count -= 2;
                }
                if (count == 1) {
                    int v = br.read(6);
                    if (v < 0 || v >= 45) return null;
                    out.append(ALPHANUM[v]);
                }
            } else {
                byte[] buf = new byte[count];
                for (int i = 0; i < count; i++) {
                    int b = br.read(8);
                    if (b < 0) return null;
                    buf[i] = (byte) b;
                }
                out.append(new String(buf, StandardCharsets.UTF_8));
            }
        }
        return out.toString();
    }
}
