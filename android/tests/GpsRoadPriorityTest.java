package com.gta6.ifruit;

import com.gta6.ifruit.GpsMapProjection.World;

public class GpsRoadPriorityTest {
    static void check(boolean ok) {
        if (!ok) throw new AssertionError();
    }
    public static void main(String[] args) {
        GpsRoadPriority p = new GpsRoadPriority();
        p.sample(World.at(-100, 0), 128);
        check(p.score(128, 0, false) == 128 * 128);
        p.sample(World.at(-80, 0), 128);
        check(p.score(144, 0, false) < p.score(-112, 0, false));
        check(p.score(144, 0, false) == 80 * 80);
        check(p.score(-63, -63, true) < p.score(65, 0, false));
        p.sample(World.at(-90, 0), 128);
        check(p.score(-128, 0, false) < p.score(128, 0, false));
        p.sample(World.at(-90, -10), 128);
        check(p.score(0, -128, false) < p.score(-128, 0, false));
        p.sample(World.at(-90, -11), 128);
        check(p.score(0, -128, false) == 128 * 128);
        p.sample(World.at(200, 0), 128);
        check(p.score(128, 0, false) == 128 * 128);
        p.sample(null, 128);
        p.sample(World.at(210, 0), 128);
        check(p.score(128, 0, false) == 128 * 128);
        System.out.println("Road priority tests passed");
    }
}
