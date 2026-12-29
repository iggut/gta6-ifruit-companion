package com.gta6.ifruit;

import android.content.ContentResolver;
import android.content.ContentUris;
import android.content.ContentValues;
import android.content.Context;
import android.content.SharedPreferences;
import android.database.Cursor;
import android.media.MediaCodec;
import android.media.MediaExtractor;
import android.media.MediaFormat;
import android.media.MediaMuxer;
import android.net.Uri;
import android.os.Environment;
import android.os.ParcelFileDescriptor;
import android.provider.MediaStore;

import java.io.*;
import java.nio.ByteBuffer;

import static android.provider.MediaStore.MediaColumns.*;
import static com.gta6.ifruit.ClipPolicy.SIDE;

/** One private recording per app. All operations run on CameraClip's serial worker. */
final class ClipStore {
    private static final String DEST = "Movies/iFruit/";
    private static final String ROW = "draft_media_id", NAME = "draft_media_name";
    private static final String PHONE = "draft_phone", PHONE_DETAILS = "draft_phone_details";
    private static final String PHONE_GAP = "draft_phone_gap_ms";
    static final String LAST_GAP = "last_clip_gap_ms", ORIGINAL_GAP = "last_clip_phone_gap_ms";
    static final String MATCHES = "last_clip_matches";
    static final String MATCH_PHONE_MS = "last_clip_match_phone_ms";
    static final String MATCH_MS = "last_clip_match_ms", MATCH_FRAMES = "last_clip_match_frames";
    private static final Uri VIDEOS = MediaStore.Video.Media.EXTERNAL_CONTENT_URI;
    private final Context app;
    private final SharedPreferences prefs;
    private final ContentResolver store;
    private final ClipMatch match;
    final File draft;

    ClipStore(Context context) { this(context, false); }

    ClipStore(Context context, boolean compare) {
        match = compare ? new ClipMatch() : null;
        app = context.getApplicationContext();
        prefs = app.getSharedPreferences("ifruit", Context.MODE_PRIVATE);
        store = app.getContentResolver();
        draft = new File(app.getNoBackupFilesDir(), "camera-v1.draft");
    }

    void submitted(long ptsUs, long sourceUs) {
        if (match != null) match.submitted(ptsUs, sourceUs);
    }

    boolean space() {
        // Leave room for the public MP4 while the private copy still exists.
        long available = Math.min(draft.getParentFile().getUsableSpace(),
                Environment.getExternalStorageDirectory().getUsableSpace());
        return ClipPolicy.enoughSpace(available - draft.length());
    }

    // The serial worker starts a copy only immediately after publishing its
    // original. Save that association before writing any recoverable frames.
    void create(boolean copy) throws IOException {
        if (draft.exists()) throw new IOException("Unfinished recording");
        SharedPreferences.Editor edit = prefs.edit().remove(ROW).remove(NAME);
        if (copy) {
            edit.putString(PHONE, prefs.getString("last_clip", null))
                    .putLong(PHONE_GAP, prefs.getLong(LAST_GAP, -1))
                    .putString(PHONE_DETAILS, prefs.getString("last_clip_details", null));
        } else {
            edit.remove(PHONE).remove(PHONE_DETAILS).remove(PHONE_GAP);
        }
        if (!edit.commit() || !draft.createNewFile())
            throw new IOException("Could not reserve recording");
    }

    private Uri destination() {
        long id = prefs.getLong(ROW, -1);
        return id < 0 ? null : ContentUris.withAppendedId(VIDEOS, id);
    }

    // A kill can also interrupt muxing or occur just after publication. Never
    // replace or delete an existing public file, even if a media ID was reused.
    static final class DestinationChanged extends IOException {
        DestinationChanged() { super("Recording destination changed"); }
    }

    private enum State { MISSING, PENDING, SAVED }

    private State state(Uri row) throws IOException {
        if (row == null) return State.MISSING;
        String[] columns = {IS_PENDING, OWNER_PACKAGE_NAME, RELATIVE_PATH, DISPLAY_NAME};
        try (Cursor c = store.query(row, columns, null, null, null)) {
            if (c == null) throw new IOException("Cannot query Movies");
            if (!c.moveToFirst()) return State.MISSING; // Pending entries can expire.
            if (!app.getPackageName().equals(c.getString(1))
                    || !DEST.equals(c.getString(2)) || !prefs.getString(NAME, "").equals(c.getString(3)))
                throw new DestinationChanged();
            return c.getInt(0) == 1 ? State.PENDING : State.SAVED;
        }
    }

    private Uri insert() throws IOException {
        ContentValues values = new ContentValues();
        String name = "iFruit-" + System.currentTimeMillis() + ".mp4";
        values.put(DISPLAY_NAME, name);
        values.put(MIME_TYPE, "video/mp4");
        values.put(RELATIVE_PATH, DEST);
        values.put(IS_PENDING, 1);
        Uri row = store.insert(VIDEOS, values);
        if (row == null) throw new IOException("No media entry");
        if (!prefs.edit().putLong(ROW, ContentUris.parseId(row)).putString(NAME, name).commit()) {
            store.delete(row, IS_PENDING + "=1", null);
            throw new IOException("Unable to track pending video");
        }
        return row;
    }

    boolean recoverable() throws IOException {
        try (InputStream file = new BufferedInputStream(new FileInputStream(draft))) {
            ClipDraft.Reader reader = new ClipDraft.Reader(file);
            while (!reader.playable() && reader.next()) { /* Require a playable prefix. */ }
            return reader.playable();
        } catch (EOFException truncated) {
            return false;
        }
    }

    private void deletePending(Uri row) throws IOException {
        String match = IS_PENDING + "=1 AND " + OWNER_PACKAGE_NAME + "=? AND "
                + RELATIVE_PATH + "=? AND " + DISPLAY_NAME + "=?";
        if (store.delete(row, match, new String[]{app.getPackageName(), DEST, prefs.getString(NAME, "")}) != 1)
            throw new IOException("Pending destination changed");
    }

    void discard() throws IOException {
        Uri row = destination();
        if (row != null) {
            try {
                if (state(row) == State.PENDING) deletePending(row);
            } catch (IOException | RuntimeException ignored) {
                // Leave an inaccessible pending item to MediaStore expiry.
            }
        }
        removeDraft();
    }

    private void removeDraft() throws IOException {
        if (draft.exists() && !draft.delete()) throw new IOException("Could not clear private recording");
        prefs.edit().remove(ROW).remove(NAME).remove(PHONE).remove(PHONE_DETAILS).remove(PHONE_GAP).apply();
    }

    // expected == 0 only for an explicitly requested recovery. A normal
    // recording must retain every sample the encoder handed to the writer.
    void publish(int expected) throws IOException {
        publish(expected, destination());
    }

    // Only after explicit confirmation. Do not inspect, replace or clean up
    // the mismatched row. A new insert becomes the retry target on failure.
    void saveNewCopy() throws IOException {
        publish(0, null);
    }

    private void publish(int expected, Uri row) throws IOException {
        State destination = state(row);
        boolean write = destination != State.SAVED;
        if (expected == 0 && write && !space()) throw new IOException("Free space before recovery");
        try (InputStream file = new BufferedInputStream(new FileInputStream(draft))) {
            ClipDraft.Reader reader = new ClipDraft.Reader(file);
            if (write) {
                // A failed open may have left a MediaStore row with no backing
                // directory. Only a fresh insert creates the directory again.
                if (destination == State.PENDING) deletePending(row);
                row = insert();
                try (ParcelFileDescriptor fd = store.openFileDescriptor(row, "rwt")) {
                    if (fd == null) throw new IOException("Cannot open Movies");
                    mux(fd, reader);
                }
            } else {
                while (reader.next()) { /* Count the original complete samples. */ }
            }
            if (!reader.playable() || (expected != 0 && expected != reader.count))
                throw new IOException("Recording incomplete");
            ClipPolicy.Timeline saved = verify(row, reader.count, reader.time);
            if (write) {
                ContentValues values = new ContentValues();
                values.put(IS_PENDING, 0);
                if (store.update(row, values, IS_PENDING + "=1", null) != 1)
                    throw new IOException("Could not finish recording");
            }
            // Commit both shortcuts together. A single save clears any older
            // pair. Replaying this step after a kill reuses the same original.
            boolean paired = prefs.contains(PHONE);
            if (match != null && !paired) match.beginCopy(saved);
            if (!prefs.edit().putString("last_clip", row.toString())
                    .putString(MATCHES, paired && match != null ? match.encode() : null)
                    .putLong(MATCH_MS, paired && match != null ? match.positionMs() : -1)
                    .putLong(MATCH_PHONE_MS, paired && match != null ? match.phoneMs() : -1)
                    .putInt(MATCH_FRAMES, paired && match != null ? match.inside() : 0)
                    .putString("last_clip_details", saved.details())
                    .putLong(LAST_GAP, saved.gapMs())
                    .putLong(ORIGINAL_GAP, prefs.getLong(PHONE_GAP, -1))
                    .putString("last_clip_phone", prefs.getString(PHONE, null))
                    .putString("last_clip_phone_details", prefs.getString(PHONE_DETAILS, null)).commit())
                throw new IOException("Could not update last clip");
            removeDraft();
        }
    }

    private static void mux(ParcelFileDescriptor file, ClipDraft.Reader reader) throws IOException {
        MediaFormat format = MediaFormat.createVideoFormat("video/avc", SIDE, SIDE);
        format.setByteBuffer("csd-0", ByteBuffer.wrap(reader.sps));
        if (reader.pps.length != 0) format.setByteBuffer("csd-1", ByteBuffer.wrap(reader.pps));
        MediaMuxer mux = new MediaMuxer(file.getFileDescriptor(), MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4);
        try {
            int track = mux.addTrack(format);
            mux.start();
            MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();
            while (reader.next()) {
                info.set(0, reader.length, reader.time, reader.key ? MediaCodec.BUFFER_FLAG_KEY_FRAME : 0);
                mux.writeSampleData(track, ByteBuffer.wrap(reader.data, 0, reader.length), info);
            }
            // Without an explicit end time the MP4 muxer repeats the previous
            // interval, including any delivery stall, on the final picture.
            info.set(0, 0, reader.time + ClipPolicy.PERIOD_US, MediaCodec.BUFFER_FLAG_END_OF_STREAM);
            mux.writeSampleData(track, ByteBuffer.wrap(reader.data), info);
            mux.stop();
        } finally {
            mux.release();
        }
    }

    private ClipPolicy.Timeline verify(Uri uri, int encoded, long spanUs) throws IOException {
        MediaExtractor reader = new MediaExtractor();
        try {
            reader.setDataSource(app, uri, null);
            if (reader.getTrackCount() != 1) throw new IOException("Unexpected track count");
            MediaFormat format = reader.getTrackFormat(0);
            if (!"video/avc".equals(format.getString(MediaFormat.KEY_MIME))
                    || format.getInteger(MediaFormat.KEY_WIDTH) != SIDE
                    || format.getInteger(MediaFormat.KEY_HEIGHT) != SIDE)
                throw new IOException("Invalid viewfinder track");
            reader.selectTrack(0);
            ClipPolicy.Timeline saved = new ClipPolicy.Timeline();
            do {
                long stamp = reader.getSampleTime();
                if (!saved.add(stamp, reader.getSampleSize(),
                        (reader.getSampleFlags() & MediaExtractor.SAMPLE_FLAG_SYNC) != 0))
                    throw new IOException("Invalid video sample");
                if (match != null) match.saved(stamp);
            } while (reader.advance());
            if (!saved.complete(encoded, spanUs)) throw new IOException("Incomplete recording");
            return saved;
        } finally { reader.release(); }
    }
}
