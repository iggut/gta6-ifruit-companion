package com.gta6.ifruit;

import android.animation.ValueAnimator;
import android.graphics.Canvas;
import android.graphics.DashPathEffect;
import android.graphics.Outline;
import android.graphics.Paint;
import android.graphics.Path;
import android.view.View;
import android.view.ViewOutlineProvider;
import org.json.JSONArray;
import org.json.JSONObject;

/** A read-only viewport. Only the expanded sheet owns commands, search and voice. */
final class GpsPreview extends View {
    private final View host;
    private final GpsTiles tiles;
    private final float density;
    private final Runnable expire = this::clear;
    private GpsRoads roads;
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path path = new Path();
    private final DashPathEffect dash;
    GpsMapProjection.World world;
    private int[] line;
    private int pinX, pinY;
    private float angle;
    private ValueAnimator turn;

    GpsPreview(View host, GpsTiles tiles) {
        super(host.getContext());
        this.host = host;
        this.tiles = tiles;
        density = getResources().getDisplayMetrics().density;
        dash = new DashPathEffect(new float[]{4*density, 4*density}, 0);
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
        setOutlineProvider(new ViewOutlineProvider() {
            @Override public void getOutline(View v, Outline o) {
                o.setRoundRect(0, 0, v.getWidth(), v.getHeight(), 16*density);
            }
        });
        setClipToOutline(true);
    }

    void pause() {
        removeCallbacks(expire);
        if (turn != null) turn.cancel();
        turn = null;
    }

    void clear() {
        pause();
        roads = null;
        line = null;
        world = null;
        host.setVisibility(GONE);
    }

    void update(JSONObject value, long left, GpsRoads roads) {
        JSONArray pin = value.optJSONArray("pin");
        long revision = value.optLong("revision", 0);
        if (left <= 0 || left > 1600 || revision <= 0 || revision > 0xffffffffL
                || pin == null || pin.length() != 2) {
            clear();
            return;
        }
        GpsMapProjection.World fix = GpsRoute.position(value);
        tiles.update(value.optString("origin", ""), value.optLong("map_rev", 0),
                value.optBoolean("has_tiles", false));
        roads.update(value, fix);
        show(roads, fix, pin.optInt(0), pin.optInt(1), GpsRoute.path(value),
                value.optInt("heading", 0), left);
    }

    void show(GpsRoads roads, GpsMapProjection.World fix, int x, int y, int[] route,
            float heading, long left) {
        removeCallbacks(expire);
        this.roads = roads;
        world = fix;
        pinX = x;
        pinY = y;
        if (line == null) angle = heading;
        line = route;
        if (turn != null) turn.cancel();
        float target = GpsMapProjection.Course.nearest(angle, heading);
        if (angle != target) {
            turn = ValueAnimator.ofFloat(angle, target);
            turn.setDuration(340);
            turn.addUpdateListener(a -> { angle = (float)a.getAnimatedValue(); invalidate(); });
            turn.start();
        }
        if (host.getVisibility() != VISIBLE) {
            host.setVisibility(VISIBLE);
            setAlpha(0);
            animate().alpha(1).setDuration(220).start();
        }
        postDelayed(expire, left);
        invalidate();
    }

    @Override protected void onDraw(Canvas c) {
        if (line == null || roads == null) return;
        float x = getWidth() / 2f, y = getHeight() * .72f;
        float scale = 250f / Math.max(1f, y);
        float radius = (float)Math.hypot(x,y);
        c.drawColor(0xff142537);
        c.save();
        c.translate(x,y);
        c.rotate(-angle);
        if (world == null || !tiles.hasTiles()
                || !tiles.draw(c, world.east, world.north, radius, radius, scale)) {
            roads.draw(c, world, scale);
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(density);
            paint.setColor(0x485e87ac);
            c.drawCircle(0,0,100/scale,paint);
            c.drawCircle(0,0,200/scale,paint);
        }
        path.reset();
        path.moveTo(0,0);
        float endX = 0, endY = 0;
        for (int i = 0; i < line.length; i += 2) {
            endX = line[i] / scale;
            endY = -line[i+1] / scale;
            path.lineTo(endX, endY);
        }
        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeCap(Paint.Cap.ROUND);
        paint.setStrokeJoin(Paint.Join.ROUND);
        GpsRoute.trace(c, paint, path, dash, .84f*density, endX, endY, pinX/scale, -pinY/scale);
        paint.setStyle(Paint.Style.FILL);
        paint.setColor(0xffffffff);
        c.drawCircle(pinX/scale, -pinY/scale, 7*density, paint);
        paint.setColor(0xffff507e);
        c.drawCircle(pinX/scale, -pinY/scale, 5*density, paint);
        GpsRoute.marker(c, paint, path, .82f*density, angle, true);
        c.restore();
    }
}
