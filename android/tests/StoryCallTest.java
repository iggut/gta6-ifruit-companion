package com.gta6.ifruit;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;

/** JVM unit tests for StoryCall field parsing, IFCA binary audio validation, and jitter queue bounding. */
public final class StoryCallTest {
    public static void main(String[] args) throws Exception {
        testStoryCallParsing();
        testCommandsAndProgress();
        testCallContinuity();
        testIfcaPacketValidation();
        testJitterQueueCapsLatency();
        System.out.println("StoryCallTest passed");
    }

    private static void check(boolean ok, String msg) {
        if (!ok) throw new AssertionError(msg);
    }

    private static void testStoryCallParsing() {
        CompanionClient.StoryCall ring = CompanionClient.StoryCall.fromFields(
                42, 3L, "ringing", "Lucia", "001a3674d21708b0", 2, 0L, 2500,
                true, false, false, true, true, false);
        check(ring != null, "ringing story_call parsed");
        check(ring.id == 42, "call id");
        check(ring.revision == 3, "call revision");
        check(ring.ringing() && !ring.connected(), "ringing phase");
        check("Lucia".equals(ring.name), "caller name");
        check(ring.tone == 2, "tone");
        check(ring.audioReady && !ring.audioRouted, "audio flags");

        CompanionClient.StoryCall conn = CompanionClient.StoryCall.fromFields(
                42, 4L, "connected", "Lucia", "001a3674d21708b0", 2, 12L, 2500,
                true, true, true, false, false, true);
        check(conn != null && conn.connected() && !conn.ringing(), "connected phase");
        check(conn.elapsedS == 12, "elapsed_s");
        check(conn.audioRouted && conn.canHangup && !conn.canAnswer, "routed and hangup");

        // Control chars stripped; invalid phase or expired remaining_ms rejected.
        CompanionClient.StoryCall clean = CompanionClient.StoryCall.fromFields(
                7, 1L, "ringing", "Lucia\n\tX", "", 1, 0L, 1000,
                false, false, false, null, null, null);
        check(clean != null && "Lucia  X".equals(clean.name) && !clean.canAnswer && !clean.canDecline, "sanitized name, no implicit permission");
        check(CompanionClient.StoryCall.fromFields(42, 1L, "unknown", "Lucia", "", 1, 0L, 1000,
                true, false, false, false, false, false) == null, "reject unknown phase");
        check(CompanionClient.StoryCall.fromFields(42, 1L, "ringing", "Lucia", "", 1, 0L, 0,
                true, false, false, true, true, false) == null, "reject expired");
        check(CompanionClient.StoryCall.fromFields(0, 1L, "ringing", "Lucia", "", 1, 0L, 1000,
                true, false, false, true, true, false) == null, "reject zero id");
    }

    private static CompanionClient.StoryCall sample(int id, long revision, boolean connected) {
        return CompanionClient.StoryCall.fromFields(id, revision, connected ? "connected" : "ringing",
                "Caller", "", 1, 0L, 2500, true, connected, connected, !connected, !connected, connected);
    }

    private static void testCallContinuity() {
        CompanionClient.StoryCall.Sequence stream = new CompanionClient.StoryCall.Sequence();
        check(stream.accept(sample(9, 2, false)), "fresh ring");
        check(!stream.accept(sample(9, 1, false)), "stale revision");
        check(!stream.accept(sample(9, 2, true)), "phase transition must advance revision");
        check(stream.accept(sample(9, 3, true)), "confirmed answer");
        check(!stream.accept(sample(9, 4, false)), "no return to ringing after connection");
        check(stream.accept(sample(9, 3, true)), "ongoing dialogue after End");
        check(stream.accept(null), "authoritative end");
        check(!stream.accept(sample(9, 4, true)), "no resurrection");
        check(stream.accept(sample(11, 5, false)), "fresh call after End");
        check(!stream.accept(sample(9, 6, true)), "old call cannot replace new call");
        stream = new CompanionClient.StoryCall.Sequence();
        check(stream.accept(sample(Integer.MAX_VALUE, 7, true)) && stream.accept(sample(1, 8, false)),
                "call IDs wrap");
    }

    private static void testCommandsAndProgress() {
        CompanionClient.StoryCall ring = CompanionClient.StoryCall.fromFields(
                42, 3L, "ringing", "Caller", "", 2, 0L, 2500,
                true, false, false, true, true, true);
        check(ring.command("answer").equals("{\"t\":\"story_call\",\"action\":\"answer\",\"call_id\":42,"
                + "\"revision\":3,\"claim_audio\":true}"), "answer with scoped lease");
        check(ring.command("hangup") == null && ring.command("audio_ack") == null, "wrong phase");
        CompanionClient.StoryCall other = CompanionClient.StoryCall.fromFields(
                42, 4L, "connected", "Caller", "", 2, 12L, 2500,
                true, true, false, false, false, true);
        check(!other.permits("audio_claim") && !other.permits("audio_ack") && !other.permits("pc_audio") && !other.canHangup,
                "another handset owns the audio");
        CompanionClient.StoryCall ours = CompanionClient.StoryCall.fromFields(
                42, 4L, "connected", "Caller", "", 2, 12L, 2500,
                true, true, true, false, false, true);
        check(ours.permits("audio_ack") && ours.command("pc_audio").contains("\"route\":\"pc\"")
                && ours.command("audio_release").contains("\"call_id\":42"), "owner-only controls");
        for (Number invalid : new Number[]{1.5, 0L, -1, 0x1_0000_0001L}) {
            check(CompanionClient.StoryCall.fromFields(invalid, 1L, "ringing", "", "", 1, 0L, 1000,
                    true, false, false, true, false, false) == null, "bad call id");
            check(CompanionClient.StoryCall.fromFields(1, invalid, "ringing", "", "", 1, 0L, 1000,
                    true, false, false, true, false, false) == null, "bad call revision");
        }
        check(CompanionClient.StoryCall.fromFields(1, 2L, "ringing", "", "", 1, 0L, 3001,
                true, false, false, true, false, false) == null, "too long to be fresh");
        StoryCallAudio.Progress progress = new StoryCallAudio.Progress();
        check(!progress.advanced(0, 0, 100), "priming is not playback");
        check(progress.advanced(20, 350, 360), "fresh acknowledged writes");
        check(!progress.advanced(20, 350, 710), "no playback progress");
        check(!progress.advanced(25, 420, 1060), "stale playback");
        check(progress.advanced(40, 1200, 1410), "progress resumed");
    }

    private static byte[] makeIfca(int callId, int seq, int flags, short[] samples) {
        ByteBuffer buf = ByteBuffer.allocate(12 + samples.length * 2).order(ByteOrder.LITTLE_ENDIAN);
        buf.put((byte) 'I').put((byte) 'F').put((byte) 'C').put((byte) 'A');
        buf.putInt(callId);
        buf.putShort((short) seq);
        buf.putShort((short) flags);
        for (short s : samples) buf.putShort(s);
        return buf.array();
    }

    private static void testIfcaPacketValidation() {
        short[] pcm = new short[]{100, -200, 12345, -12345};
        byte[] valid = makeIfca(9, 77, StoryCallAudio.FLAG_HAS_SPEECH, pcm);
        check(StoryCallAudio.isIfca(valid), "IFCA magic check");
        StoryCallAudio.Packet p = StoryCallAudio.Packet.parse(valid);
        check(p != null, "valid IFCA parses");
        check(p.callId == 9 && p.seq == 77 && p.flags == 1, "header fields");
        check(p.pcm.length == 4 && p.pcm[0] == 100 && p.pcm[1] == -200 && p.pcm[2] == 12345 && p.pcm[3] == -12345, "pcm decode");

        check(!StoryCallAudio.isIfca(new byte[]{'I', 'F', 'P', 'V', '1', 0, 0, 0, 0, 0, 0, 0}), "reject IFPV1");
        check(StoryCallAudio.Packet.parse(new byte[]{'I', 'F', 'C', 'A', 1, 2, 3, 4, 5, 6, 7, 8}) == null, "reject empty pcm");
        byte[] odd = new byte[15];
        odd[0] = 'I'; odd[1] = 'F'; odd[2] = 'C'; odd[3] = 'A';
        check(StoryCallAudio.Packet.parse(odd) == null, "reject odd length");
        check(StoryCallAudio.Packet.parse(makeIfca(1, 65535, 0, new short[480])) != null, "20 ms frame");
        check(StoryCallAudio.Packet.parse(makeIfca(1, 0, 0, new short[481])) == null, "reject >20 ms frames");
        check(StoryCallAudio.Packet.parse(makeIfca(0, 0, 0, pcm)) == null, "zero call ID");
        check(StoryCallAudio.Packet.parse(makeIfca(1, 0, 2, pcm)) == null, "unknown flags");
    }

    private static void testJitterQueueCapsLatency() throws Exception {
        StoryCallAudio.JitterQueue q = new StoryCallAudio.JitterQueue();
        for (int i = 0; i < 10; i++) {
            q.offer(StoryCallAudio.Packet.parse(makeIfca(5, i, 0, new short[]{(short) i})));
        }
        check(q.size() == 6, "bounded to 6 frames");
        check(q.dropped.get() == 4, "dropped 4 oldest frames");
        StoryCallAudio.Packet first = q.poll(10);
        check(first != null && first.seq == 4, "kept newest frames starting at seq 4");
    }
}
