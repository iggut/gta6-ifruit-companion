package com.gta6.ifruit;

public class ViewportTest {
    private static void point(PhoneViewport fit, int x, int y, int sx, int sy) {
        if (!fit.contains(x, y) || Math.abs(fit.screenX(x, y) - sx) > .01f
                || Math.abs(fit.screenY(x, y) - sy) > .01f)
            throw new AssertionError("wrong source for " + x + ", " + y);
    }

    public static void main(String[] args) {
        PhoneViewport fit = new PhoneViewport();
        fit.measure(1116, 2480, 512, 1024, true);
        if (fit.turned || fit.top() != 124 || fit.contains(500, 123) || fit.contains(500, 2356))
            throw new AssertionError("portrait phone must keep packed pixels");
        point(fit, 279, 682, 128, 256);

        fit.measure(2480, 1116, 512, 1024, true);
        if (!fit.turned || fit.top() != 0 || fit.contains(123, 600) || fit.contains(2356, 600)
                || fit.contains(650, 1116) || fit.left() != 124 || fit.longEdge() != 2232)
            throw new AssertionError("landscape frame or margins");
        point(fit, 682, 279, 384, 256);
        point(fit, 1798, 837, 128, 768);
        point(fit, 1240, 558, 256, 512);
        if (fit.screenY(0, 600) >= 0) throw new AssertionError("drag past margin");

        fit.measure(1800, 1650, 512, 1024, true);
        if (fit.top() != 375 || fit.contains(10, 374) || fit.contains(10, 1275)) throw new AssertionError("tablet margins");
        point(fit, 900, 825, 256, 512);
        fit.measure(2480, 1116, 512, 1024, false);
        if (fit.turned || fit.contains(680, 837)) throw new AssertionError("native portrait page");
        point(fit, 1240, 558, 256, 512);
        fit.measure(1116, 2480, 512, 1024, false, true);
        if (!fit.cameraCrop || fit.top() != 682 || fit.contains(200, 681) || fit.contains(200, 1798))
            throw new AssertionError("clean portrait fits only the square camera");
        point(fit, 558, 1240, 256, 256);
        fit.measure(2480, 1116, 512, 1024, true, true);
        if (!fit.cameraCrop || fit.turned || fit.left() != 682)
            throw new AssertionError("clean wide camera fills the short edge without rotating the picture");
        point(fit, 1240, 558, 256, 256);
        fit.measure(1116, 2480, 512, 1024, false);
        if (fit.cameraCrop || fit.top() != 124)
            throw new AssertionError("restore packed controls");
        fit.measure(1116, 2480, 640, 480, false, true);
        if (fit.cameraCrop) throw new AssertionError("unknown layout must stay intact");
        for (int[] size : new int[][]{{1080,2520},{1968,2184},{1116,2480},{800,1280},{1080,1080}}) {
            for (int i = 0; i < 2; i++) {
                int w = size[i], h = size[1-i];
                fit.measure(w, h, 512, 1024, true, true, 2.625f);
                int x = fit.left(), y = fit.top(), side = fit.longEdge();
                if (fit.turned || !fit.cameraCrop || side != fit.right - x || side <= 0
                        || fit.contains(x - 1, y) || fit.contains(x, y - 1)
                        || fit.contains(x + side, y) || fit.contains(x, y + side)
                        || fit.right > w || fit.bottom > h)
                    throw new AssertionError("camera controls or margins hit the live viewfinder");
                point(fit, x, y, 0, 0);
                if (Math.abs(fit.screenX(x+side-1, y) - (512 - 512f / side)) > .01f ||
                        Math.abs(fit.screenY(x, y+side-1) - (512 - 512f / side)) > .01f)
                    throw new AssertionError("camera source alignment changed");
                fit.measure(w, h, 512, 1024, true, false, 2.625f);
                if (fit.cameraCrop || fit.turned != (w > h)) throw new AssertionError("camera crop leaked");
            }
        }
        fit.measure(0, 0, 512, 1024, true);
        if (fit.contains(0, 0)) throw new AssertionError("empty viewport");
        System.out.println("Viewport tests passed");
    }
}
