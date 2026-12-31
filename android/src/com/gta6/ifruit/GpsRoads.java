package com.gta6.ifruit;

import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;

import java.util.LinkedHashMap;
import java.util.Map;
import org.json.JSONArray;
import org.json.JSONObject;

/** Temporary road samples for one standby session. North is up, including at negative coordinates. */
final class GpsRoads {
    private static final int SIDE = 32, STEP = 4, WIDTH = SIDE * STEP;
    private static final int LIMIT = 96;
    private static final String FIX = "{\"t\":\"gps\",\"action\":\"map\",\"world\":true";
    private final Map<Integer, Bitmap> tiles = new LinkedHashMap<>();
    private final Paint paint = new Paint(Paint.FILTER_BITMAP_FLAG);
    private final RectF box = new RectF();
    private String origin;
    private boolean ready;
    private Integer pending;
    private final GpsRoadPriority priority = new GpsRoadPriority();

    void pause() {
        priority.sample(null, WIDTH);
        pending = null;
        ready = false;
    }

    private static int key(int x, int y) { return x << 16 | (y & 65535); }
    private static int east(int id) { return id >> 16; }
    private static int north(int id) { return (short)id; }
    private static int base(double pos) { return (int)Math.floor(pos / WIDTH); }

    private static boolean near(int id, GpsMapProjection.World fix) {
        return Math.abs(east(id) - base(fix.east)) <= 2 && Math.abs(north(id) - base(fix.north)) <= 2;
    }

    String request(GpsMapProjection.World fix, boolean sketch) {
        if (!ready || !sketch || fix == null) return FIX + "}";
        if (pending == null || !near(pending, fix)) {
            pending = null;
            double best = Double.POSITIVE_INFINITY;
            int cx = base(fix.east), cy = base(fix.north);
            for (int x = cx - 2; x <= cx + 2; x++) {
                for (int y = cy - 2; y <= cy + 2; y++) {
                    int id = key(x, y);
                    if (tiles.containsKey(id)) continue;
                    double dx = (x + .5) * WIDTH - fix.east, dy = (y + .5) * WIDTH - fix.north;
                    double distance = priority.score(dx, dy, x == cx && y == cy);
                    if (distance < best) {
                        pending = id;
                        best = distance;
                    }
                }
            }
        }
        return pending == null ? FIX + "}" :
                FIX + ",\"roads\":[" + east(pending) + "," + north(pending) + "]}";
    }

    void update(JSONObject value, GpsMapProjection.World fix) {
        Object session = value.opt("origin");
        ready = fix != null && value.optInt("road_step") == STEP
                && session instanceof String && !((String)session).isEmpty() && ((String)session).length() <= 128;
        if (!ready || !session.equals(origin)) {
            tiles.clear();
            pending = null;
            origin = ready ? (String)session : null;
            priority.sample(null, WIDTH);
            if (ready) priority.sample(fix, WIDTH);
            return;
        }
        priority.sample(fix, WIDTH);
        JSONArray data = value.optJSONArray("roads");
        if (pending == null || data == null || data.length() != 3 || !near(pending, fix)
                || data.optDouble(0) != east(pending) || data.optDouble(1) != north(pending)
                || !(data.opt(2) instanceof String)) return;
        String bits = (String)data.opt(2);
        if (bits.length() != SIDE * SIDE / 4) return;
        int[] pixels = new int[SIDE * SIDE];
        boolean any = false;
        for (int i = 0; i < bits.length(); i++) {
            int n = Character.digit(bits.charAt(i), 16);
            if (n < 0) return;
            for (int bit = 0; bit < 4; bit++) {
                if ((n & (1 << bit)) == 0) continue;
                int index = i * 4 + bit;
                pixels[(SIDE - 1 - index / SIDE) * SIDE + index % SIDE] = 0xff697a99;
                any = true;
            }
        }
        if (tiles.size() >= LIMIT) tiles.remove(tiles.keySet().iterator().next());
        tiles.put(pending, any ? Bitmap.createBitmap(pixels, SIDE, SIDE, Bitmap.Config.ARGB_8888) : null);
        pending = null;
    }

    void draw(Canvas canvas, GpsMapProjection.World fix, float scale) {
        if (!ready || fix == null) return;
        for (Map.Entry<Integer, Bitmap> tile : tiles.entrySet()) {
            if (tile.getValue() == null) continue;
            int id = tile.getKey();
            float x = (float)((east(id) * WIDTH - fix.east) / scale);
            float y = (float)((fix.north - (north(id) + 1) * WIDTH) / scale);
            box.set(x, y, x + WIDTH / scale, y + WIDTH / scale);
            canvas.drawBitmap(tile.getValue(), null, box, paint);
        }
    }
}
