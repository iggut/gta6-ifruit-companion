package com.gta6.ifruit;

import android.content.ContentResolver;
import android.content.ContentUris;
import android.content.ContentValues;
import android.database.Cursor;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.ColorMatrixColorFilter;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.net.Uri;
import android.provider.MediaStore;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.List;

import static android.provider.MediaStore.MediaColumns.*;

/** Only app-owned JPEGs are listed. Incoming Snapmatic names never become content URIs. */
final class GalleryCopies {
    private static final Uri IMAGES = MediaStore.Images.Media.EXTERNAL_CONTENT_URI;
    private static final String PATH = "Pictures/iFruit/";

    static List<CompanionClient.PhotoItem> list(ContentResolver resolver, String owner) {
        List<CompanionClient.PhotoItem> photos = new ArrayList<>();
        try (Cursor c = resolver.query(IMAGES, new String[]{_ID, SIZE, DATE_MODIFIED},
                RELATIVE_PATH + "=? AND " + OWNER_PACKAGE_NAME + "=? AND " + MIME_TYPE
                + "=? AND " + IS_PENDING + "=0", new String[]{PATH, owner, "image/jpeg"},
                DATE_MODIFIED + " DESC")) {
            while (c != null && c.moveToNext()) {
                long size = c.getLong(1);
                if (size > 0 && size <= 16 * 1024 * 1024)
                    photos.add(new CompanionClient.PhotoItem("Local " + c.getLong(0), size, c.getLong(2)*1000));
            }
        }
        return photos;
    }

    static byte[] read(ContentResolver resolver, CompanionClient client, CompanionClient.PhotoItem item)
            throws Exception {
        if (!item.name.startsWith("Local ")) return client.galleryPhoto(item.name);
        Uri uri = ContentUris.withAppendedId(IMAGES, Long.parseLong(item.name.substring(6)));
        try (InputStream stream = resolver.openInputStream(uri)) {
            if (stream == null) throw new IOException();
            byte[] data = new byte[(int)item.size];
            new java.io.DataInputStream(stream).readFully(data);
            return data;
        }
    }

    static Bitmap render(Bitmap source, int turns, boolean crop, boolean mono) {
        int w = source.getWidth(), h = source.getHeight();
        int side = Math.max(1, Math.min(w,h)*4/5);
        Matrix matrix = new Matrix();
        matrix.setRotate(turns*90);
        Bitmap result = Bitmap.createBitmap(source, crop ? (w-side)/2 : 0, crop ? (h-side)/2 : 0,
                crop ? side : w, crop ? side : h, matrix, true);
        if (!mono) return result;
        Bitmap copy = Bitmap.createBitmap(result.getWidth(),result.getHeight(),Bitmap.Config.ARGB_8888);
        Paint paint = new Paint();
        paint.setColorFilter(new ColorMatrixColorFilter(PhotoTone.matrix(0,3)));
        new Canvas(copy).drawBitmap(result,0,0,paint);
        return copy;
    }

    static Uri save(ContentResolver resolver, Bitmap photo, byte[] original) throws IOException {
        ContentValues values = new ContentValues();
        values.put(DISPLAY_NAME, "iFruit_" + System.currentTimeMillis() + ".jpg");
        values.put(RELATIVE_PATH, PATH);
        values.put(MIME_TYPE, "image/jpeg");
        values.put(IS_PENDING, 1);
        Uri uri = resolver.insert(IMAGES, values);
        if (uri == null) throw new IOException();
        boolean published = false;
        try {
            try (OutputStream out = resolver.openOutputStream(uri)) {
                if (out == null) throw new IOException();
                if (original != null) out.write(original);
                else if (!photo.compress(Bitmap.CompressFormat.JPEG, 96, out)) throw new IOException();
            }
            values.clear();
            values.put(IS_PENDING, 0);
            published = resolver.update(uri, values, null, null) == 1;
            if (!published) throw new IOException();
            return uri;
        } finally {
            if (!published) resolver.delete(uri, null, null);
        }
    }
}
