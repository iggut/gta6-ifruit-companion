package com.gta6.ifruit;

/** Diffuse the colours along a single edge, without reflecting text or stretching the UI. */
final class EdgeFill {
    static final int WIDTH = 128, HEIGHT = 24;
    private final int[] pixels = new int[WIDTH * HEIGHT];
    private final int[] red = new int[513], green = new int[513], blue = new int[513];

    // First row meets the game image. The far end softens behind the cutout and handle.
    int[] render(int[] edge) {
        for (int i = 0; i < 512; i++) {
            int c = edge[i];
            red[i+1] = red[i] + ((c >> 16) & 255);
            green[i+1] = green[i] + ((c >> 8) & 255);
            blue[i+1] = blue[i] + (c & 255);
        }
        for (int y = 0; y < HEIGHT; y++) {
            int radius = 2 + y * 4;
            int light = 256 - y * y * 2 / 13;
            for (int x = 0; x < WIDTH; x++) {
                int center = x * 4 + 2;
                int left = Math.max(0, center-radius), right = Math.min(512, center+radius);
                int divisor = (right-left) * 256;
                int r = (red[right]-red[left]) * light / divisor;
                int g = (green[right]-green[left]) * light / divisor;
                int b = (blue[right]-blue[left]) * light / divisor;
                pixels[y*WIDTH+x] = 0xff000000 | (r << 16) | (g << 8) | b;
            }
        }
        return pixels;
    }
}
