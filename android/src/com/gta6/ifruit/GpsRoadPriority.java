package com.gta6.ifruit;

import com.gta6.ifruit.GpsMapProjection.World;

/** Shift the search centre four polls ahead, at most half a block. */
final class GpsRoadPriority {
    private World previous;
    private double east, north;

    void sample(World fix, int width) {
        east = north = 0;
        if (previous != null && fix != null) {
            double dx = fix.east - previous.east, dy = fix.north - previous.north;
            double distance = Math.hypot(dx, dy);
            if (distance >= 2 && distance <= width / 2.0) {
                double factor = Math.min(4, width / (2 * distance));
                east = dx * factor;
                north = dy * factor;
            }
        }
        previous = fix;
    }

    double score(double dx, double dy, boolean current) {
        if (current) return -1;
        return (dx - east) * (dx - east) + (dy - north) * (dy - north);
    }
}
