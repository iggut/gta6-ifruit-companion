package com.gta6.ifruit;

public final class OpeningWallpaperTest {
    public static void main(String[] args) {
        OpeningWallpaper.Pixels loading = (x, y) ->
                x > 28 && x < 484 ? 0xff2277ee : y < 280 ? 0xff535263 : 0xffbfbfc4;
        if (!OpeningWallpaper.pending(512, 1024, loading)) throw new AssertionError("cold home");
        if (OpeningWallpaper.pending(512, 1024, (x,y) -> y < 512 ? 0xff245ea0 : 0xffbfbfc4)
                || OpeningWallpaper.pending(512, 1024, (x,y) -> 0xffffffff)
                || OpeningWallpaper.pending(1024, 512, loading))
            throw new AssertionError("ready frame delayed");
    }
}
