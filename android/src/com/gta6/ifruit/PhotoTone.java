package com.gta6.ifruit;

final class PhotoTone {
    static float meter(int rgb) {
        double luma = .213 * ((rgb >> 16) & 255) + .715 * ((rgb >> 8) & 255) + .072 * (rgb & 255);
        return (float)Math.max(-1, Math.min(1, Math.log(118 / Math.max(1, luma)) / Math.log(2)));
    }

    static float[] matrix(float ev, int style) {
        float gain = (float)Math.pow(2, Math.max(-2, Math.min(2, ev)));
        float warmth = style == 1 ? .12f : style == 2 ? -.12f : 0;
        float[] m = new float[20];
        m[18] = 1;
        if (style == 3) {
            for (int i = 0; i <= 10; i += 5) {
                m[i] = .213f * gain;
                m[i+1] = .715f * gain;
                m[i+2] = .072f * gain;
            }
        } else {
            m[0] = gain * (1 + warmth);
            m[6] = gain;
            m[12] = gain * (1 - warmth);
        }
        return m;
    }
}
