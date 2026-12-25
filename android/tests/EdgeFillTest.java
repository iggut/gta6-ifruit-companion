package com.gta6.ifruit;

import java.util.Arrays;

public class EdgeFillTest {
    public static void main(String[] args) {
        EdgeFill fill = new EdgeFill();
        int[] row = new int[512];
        Arrays.fill(row, 0xffeeeeee);
        int[] pixels = fill.render(row);
        if (pixels[0] != row[0]) throw new AssertionError("visible seam");
        int outer = pixels[pixels.length - 1] & 255;
        if (outer >= 238 || outer < 145) throw new AssertionError("incorrect fade");
        Arrays.fill(row, 0, 256, 0xffff2200);
        Arrays.fill(row, 256, 512, 0xff0011ff);
        pixels = fill.render(row);
        if (pixels[0] != row[0] || pixels[EdgeFill.WIDTH-1] != row[511])
            throw new AssertionError("left and right colours must track each edge");
        if ((pixels[(EdgeFill.HEIGHT-1)*EdgeFill.WIDTH+EdgeFill.WIDTH/2] & 255) >= 220)
            throw new AssertionError("no outward diffusion");
        System.out.println("Edge colour, alignment and diffusion passed");
    }
}
