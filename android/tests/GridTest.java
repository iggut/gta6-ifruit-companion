package com.gta6.ifruit;

public class GridTest {
    private static int[] ring(int x, int y, int rx, int ry) {
        int[] pixels = new int[512 * 1024];
        for (int j = 320; j < 800; j++) {
            for (int i = 0; i < 512; i++) {
                if (Math.abs(Math.hypot((i-x)/(double)rx, (j-y)/(double)ry)-1) < .025)
                    pixels[j*512+i] = 0xffffffff;
            }
        }
        return pixels;
    }
    private static void check(int[] pixels, int col, int row) {
        GridDetector.RingResult r = GridDetector.detectFromFullArgb(pixels, 512, 1024);
        if (col < 0 ? r != null : r == null || GridDetector.nearestCol(r.cx) != col
                || GridDetector.nearestRow(r.cy) != row)
            throw new AssertionError("expected cell " + col + "," + row + ", got " +
                    (r == null ? "no ring" : r.cx + "," + r.cy));
    }
    public static void main(String[] args) {
        check(ring(100,376,44,44),0,0);
        check(ring(412,724,43,48),3,3);
        check(ring(256,550,44,44),-1,-1); // circular button in an app, between grid cells
        int[] pixels = new int[512*1024];
        java.util.Arrays.fill(pixels, 0xffffffff);
        check(pixels,-1,-1);
        System.out.println("Grid tests passed");
    }
}
