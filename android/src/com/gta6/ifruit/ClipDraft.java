package com.gta6.ifruit;

import java.io.*;
import java.nio.ByteBuffer;
import java.util.zip.CRC32;

/** Private append-only AVC samples. A stopped process can leave the last write incomplete. */
final class ClipDraft {
    private static final int VERSION = 0x69464301;
    private static final int LIMIT = 4 * 1024 * 1024;

    private static int checksum(byte[] bytes, int len, long pts, boolean key) {
        CRC32 crc = new CRC32();
        crc.update(key ? 1 : 0);
        for (int shift = 0; shift < 64; shift += 8) crc.update((int) (pts >>> shift));
        crc.update(bytes, 0, len);
        return (int) crc.getValue();
    }

    static final class Writer {
        private final DataOutputStream out;
        private boolean ready;
        private byte[] buffer = new byte[0];
        int count;
        long last = -1;

        Writer(OutputStream stream) { out = new DataOutputStream(stream); }

        void format(ByteBuffer sps, ByteBuffer pps) throws IOException {
            if (ready || sps == null || !sps.hasRemaining()) throw new IOException("Invalid AVC format");
            out.writeInt(VERSION);
            config(sps);
            config(pps);
            out.flush();
            ready = true;
        }

        private void config(ByteBuffer src) throws IOException {
            int size = src == null ? 0 : src.remaining();
            if (size > 65536) throw new IOException("Invalid AVC parameters");
            byte[] data = new byte[size];
            if (size > 0) src.duplicate().get(data);
            out.writeInt(size);
            out.write(data);
            out.writeInt(checksum(data, size, 0, false));
        }

        void sample(ByteBuffer src, int offset, int size, long pts, boolean sync) throws IOException {
            if (!ready || size <= 0 || size > LIMIT || pts <= last || (count == 0 && (!sync || pts != 0)))
                throw new IOException("Invalid video sample");
            if (buffer.length < size) buffer = new byte[Math.min(LIMIT, size * 2)];
            ByteBuffer sample = src.duplicate();
            sample.position(offset);
            sample.get(buffer, 0, size);
            out.writeInt(sync ? -size : size);
            out.writeLong(pts);
            out.write(buffer, 0, size);
            out.writeInt(checksum(buffer, size, pts, sync));
            // Drain Java buffering per picture. This protects against process death, not power loss.
            out.flush();
            last = pts;
            count++;
        }
    }

    static final class Reader {
        private final DataInputStream input;
        final byte[] sps, pps;
        byte[] data = new byte[0];
        int count, length;
        long time = -1;
        boolean key;

        Reader(InputStream stream) throws IOException {
            input = new DataInputStream(stream);
            if (input.readInt() != VERSION) throw new IOException("Unknown clip format");
            sps = config();
            pps = config();
            if (sps.length == 0) throw new IOException("Missing AVC format");
        }

        private byte[] config() throws IOException {
            int size = input.readInt();
            if (size < 0 || size > 65536) throw new IOException("Invalid parameter length");
            byte[] bytes = new byte[size];
            input.readFully(bytes);
            if (input.readInt() != checksum(bytes, size, 0, false)) throw new IOException("Damaged AVC parameters");
            return bytes;
        }

        boolean next() throws IOException {
            try {
                int size = input.readInt();
                int n = Math.abs(size);
                long pts = input.readLong();
                if (n <= 0 || n > LIMIT || pts <= time || (count == 0 && (size > 0 || pts != 0)))
                    return false;
                if (data.length < n) data = new byte[Math.min(LIMIT, n * 2)];
                input.readFully(data, 0, n);
                if (input.readInt() != checksum(data, n, pts, size < 0)) return false;
                time = pts;
                key = size < 0;
                length = n;
                count++;
                return true;
            } catch (EOFException end) {
                return false;
            }
        }

        boolean playable() { return ClipPolicy.playable(count, time, count > 0); }
    }
}
