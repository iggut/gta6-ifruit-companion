package com.gta6.ifruit;

/** Geometry shared by drawing and hit testing. PengVIn packs wide pages clockwise. */
final class PhoneViewport {
    boolean turned, cameraCrop;
    int insetX, insetY, width, height, right, bottom;
    private int frameWidth, frameHeight;

    void measure(int w, int h, int fw, int fh, boolean landscape) {
        measure(w, h, fw, fh, landscape, false);
    }

    void measure(int w, int h, int fw, int fh, boolean landscape, boolean camera) {
        measure(w, h, fw, fh, landscape, camera, 0f);
    }

    void measure(int w, int h, int fw, int fh, boolean landscape, boolean camera, float controlsDensity) {
        // Both runners pack the square picture above a blank controls panel.
        cameraCrop = camera && fw == 512 && fh == 1024;
        if (cameraCrop) fh = fw;
        turned = landscape && w > h && fw == 512 && fh == 1024;
        // Work in the canvas coordinate system before its quarter turn.
        width = turned ? h : w;
        height = turned ? w : h;
        frameWidth = fw;
        frameHeight = fh;
        if (cameraCrop && controlsDensity > 0) {
            // Leave space for an action strip and a deeper shutter strip. Both move
            // to the sides in landscape. Never trim the square game picture.
            int length = Math.max(w, h), span = Math.min(w, h);
            float density = Math.min(controlsDensity, length / 400f);
            int side = Math.min(span, length - Math.round(288 * density));
            int lead = Math.round(86 * density + (length - side - 288 * density) * .33f);
            int across = (span - side) / 2;
            insetX = w > h ? lead : across;
            insetY = w > h ? across : lead;
            right = insetX + side;
            bottom = insetY + side;
            return;
        }
        float scale = Math.min((float) width / fw, (float) height / fh);
        insetX = Math.round((width - fw * scale) / 2);
        insetY = Math.round((height - fh * scale) / 2);
        right = width - insetX;
        bottom = height - insetY;
    }

    int left() { return turned ? insetY : insetX; }
    int top() { return turned ? insetX : insetY; }
    int longEdge() { return bottom - insetY; }

    boolean contains(float x, float y) {
        int top = top();
        return x >= left() && x < (turned ? bottom : right)
                && y >= top && y < (turned ? right : bottom);
    }

    float screenX(float x, float y) {
        return ((turned ? width - y : x) - insetX) * frameWidth / (right - insetX);
    }

    float screenY(float x, float y) {
        return ((turned ? x : y) - insetY) * frameHeight / longEdge();
    }
}
