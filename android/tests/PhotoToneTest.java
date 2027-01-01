package com.gta6.ifruit;

public final class PhotoToneTest {
    public static void main(String[] args) {
        float[] mono = PhotoTone.matrix(1, 3);
        if (PhotoTone.meter(0) != 1 || PhotoTone.meter(0xffffff) != -1
                || mono[0] != mono[5] || mono[6] != mono[11] || mono[18] != 1
                || PhotoTone.matrix(0,1)[0] <= PhotoTone.matrix(0,2)[0]
                || PhotoTone.matrix(8,0)[0] != 4) throw new AssertionError();
    }
}
