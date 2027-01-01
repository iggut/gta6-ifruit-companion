package com.gta6.ifruit;

public final class OpeningWallpaperTest {
    public static void main(String[] args) {
        OpeningWallpaper.Pixels loading = (x, y) ->
                x > 28 && x < 484 ? 0xff2277ee : y < 280 ? 0xff535263 : 0xffbfbfc4;
        OpeningWallpaper.Pixels ready = (x, y) -> 0xff2277ee;
        if (OpeningWallpaper.waitMillis(0, 512, 1024, ready) == 0
                || OpeningWallpaper.waitMillis(120, 512, 1024, loading) == 0
                || OpeningWallpaper.waitMillis(340, 512, 1024, loading) != 510
                || OpeningWallpaper.waitMillis(380, 512, 1024, ready) != 0
                || OpeningWallpaper.waitMillis(850, 512, 1024, loading) != 0)
            throw new AssertionError("cached frame, loading, ready and static fallback");
        if (!OpeningWallpaper.pending(512, 1024, loading)) throw new AssertionError("cold home");
        if (OpeningWallpaper.pending(512, 1024, (x,y) -> y < 512 ? 0xff245ea0 : 0xffbfbfc4)
                || OpeningWallpaper.pending(512, 1024, (x,y) -> 0xffffffff)
                || OpeningWallpaper.pending(1024, 512, loading))
            throw new AssertionError("ready frame delayed");
    }
}
