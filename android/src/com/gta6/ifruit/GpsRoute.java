package com.gta6.ifruit;

import android.graphics.Canvas;
import android.graphics.DashPathEffect;
import android.graphics.Paint;
import android.graphics.Path;
import org.json.JSONArray;
import org.json.JSONObject;

/** The same game coordinates, road path, direct gap and marker at both map sizes. */
final class GpsRoute {
    static GpsMapProjection.Bounds bounds(JSONObject value) {
        JSONArray b = value.optJSONArray("map_bounds");
        if (b == null || b.length() != 4) return null;
        for (int i = 0; i < 4; i++) if (!(b.opt(i) instanceof Number)) return null;
        return GpsMapProjection.Bounds.of(b.optDouble(0), b.optDouble(1), b.optDouble(2), b.optDouble(3));
    }

    static GpsMapProjection.World position(JSONObject value) {
        JSONArray point = value.optJSONArray("world");
        return point != null && point.length() == 2 && point.opt(0) instanceof Number
                && point.opt(1) instanceof Number
                ? GpsMapProjection.World.at(point.optDouble(0), point.optDouble(1)) : null;
    }

    static int[] path(JSONObject value) {
        JSONArray line = value.optJSONArray("route");
        int[] route = new int[line == null ? 0 : Math.min(121, line.length()) * 2];
        for (int i = 0; i < route.length; i += 2) {
            JSONArray p = line.optJSONArray(i / 2);
            if (p == null || p.length() != 2) { route = new int[0]; break; }
            route[i] = p.optInt(0);
            route[i + 1] = p.optInt(1);
        }
        return route;
    }

    static void trace(Canvas c, Paint paint, Path path, DashPathEffect dash, float unit,
            float lastRouteX, float lastRouteY, float pinX, float pinY) {
        paint.setColor(0xff281453);
        paint.setStrokeWidth(10 * unit);
        c.drawPath(path, paint);
        paint.setColor(0xff9550f8);
        paint.setStrokeWidth(7.5f * unit);
        c.drawPath(path, paint);
        paint.setColor(0xffdaacff);
        paint.setStrokeWidth(3.6f * unit);
        c.drawPath(path, paint);
        paint.setPathEffect(dash);
        paint.setStrokeWidth(2.2f * unit);
        paint.setColor(0xff73f6d6);
        c.drawLine(lastRouteX, lastRouteY, pinX, pinY, paint);
        paint.setPathEffect(null);
    }

    static void marker(Canvas c, Paint paint, Path path, float unit, float heading, boolean pin) {
        if (pin) {
            c.save();
            c.rotate(heading);
            paint.setStyle(Paint.Style.FILL);
            paint.setShader(new android.graphics.LinearGradient(0, 0, 0, -90*unit,
                    0x99429eff, 0x00429eff, android.graphics.Shader.TileMode.CLAMP));
            c.drawArc(-105*unit,-105*unit,105*unit,105*unit,242,56,true,paint);
            paint.setShader(null);
            c.restore();
        }
        // A white keyline gives the location enough contrast over light and dark tiles.
        paint.setStyle(Paint.Style.FILL);
        paint.setColor(0x3D218DFF);
        c.drawCircle(0, 0, 25 * unit, paint);
        paint.setColor(0x5504142A);
        c.drawCircle(0, unit, 16 * unit, paint);
        paint.setColor(0xffffffff);
        c.drawCircle(0, 0, 15 * unit, paint);
        paint.setColor(0xff147ff7);
        c.drawCircle(0, 0, 12.8f * unit, paint);
        c.save();
        c.rotate(heading);
        paint.setColor(0xffffffff);
        path.reset();
        path.moveTo(0, -9 * unit);
        path.lineTo(-6.5f * unit, 6 * unit);
        path.lineTo(0, 3 * unit);
        path.lineTo(6.5f * unit, 6 * unit);
        path.close();
        c.drawPath(path, paint);
        c.restore();
    }
}
