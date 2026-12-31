package com.gta6.ifruit;

/** Geometry shared by drawing and hit testing. PengVIn packs wide pages clockwise. */
final class PhoneViewport {
    boolean turned, cameraCrop;
    int insetX, insetY, width, height;
    private int frameWidth, frameHeight;

    void measure(int w, int h, int fw, int fh, boolean landscape) {
        measure(w, h, fw, fh, landscape, false);
    }

    void measure(int w, int h, int fw, int fh, boolean landscape, boolean cleanCamera) {
        // Both runners pack the square picture above a blank controls panel.
        cameraCrop = cleanCamera && fw == 512 && fh == 1024;
        if (cameraCrop) fh = fw;
        turned = landscape && w > h && fw == 512 && fh == 1024;
        // Work in the canvas coordinate system before its quarter turn.
        width = turned ? h : w;
        height = turned ? w : h;
        frameWidth = fw;
        frameHeight = fh;
        float scale = Math.min((float) width / fw, (float) height / fh);
        insetX = Math.round((width - fw * scale) / 2);
        insetY = Math.round((height - fh * scale) / 2);
    }

    int left() { return turned ? insetY : insetX; }
    int top() { return turned ? insetX : insetY; }
    int longEdge() { return height - 2 * insetY; }

    boolean contains(float x, float y) {
        int top = top();
        return x >= left() && x < (turned ? height : width) - left()
                && y >= top && y < (turned ? width : height) - top;
    }

    float screenX(float x, float y) {
        return ((turned ? width - y : x) - insetX) * frameWidth / (width - 2 * insetX);
    }

    float screenY(float x, float y) {
        return ((turned ? x : y) - insetY) * frameHeight / longEdge();
    }
}
