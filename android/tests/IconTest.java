package com.gta6.ifruit;

import java.awt.image.BufferedImage;
import java.io.File;
import javax.imageio.ImageIO;

public class IconTest {
    public static void main(String[] args) throws Exception {
        BufferedImage image = new BufferedImage(512, 1024, BufferedImage.TYPE_INT_RGB);
        for (int y=701; y<=747; y++) for (int x=300; x<=316; x++) image.setRGB(x,y,0xffffff);
        if (args.length != 0) image = ImageIO.read(new File(args[0]));
        int[] pixels = image.getRGB(0,320,512,480,null,0,512);
        if (GridDetector.hasIcon(pixels,3,3)) throw new AssertionError("empty slot was selectable");
        if (args.length == 0 && !GridDetector.hasIcon(pixels,2,3)) throw new AssertionError("missed icon");
        if (args.length != 0) {
            for (int i = 0; i < 16; i++) {
                if (GridDetector.hasIcon(pixels,i%4,i/4) != (i < 14))
                    throw new AssertionError("recorded frame slot " + i);
            }
        }
        System.out.println("Icon tests passed");
    }
}
