package com.gta6.ifruit;

public class PairingTest {
    public static void main(String[] args) {
        Config.Parsed pair = Config.parseInput(" PC.local ", "abc", "0091");
        require(pair.host.equals("http://PC.local:8768") && pair.pin.equals("0091"));
        pair = Config.parseInput("https://[::1]:8766/?t=a%2Bb&pin=0001", "", "");
        require(pair.host.equals("https://[::1]:8766") && pair.token.equals("a+b") && pair.pin.equals("0001"));
        for (String s : new String[]{"", "http://", "https://u@host", "ftp://pc", "http://pc:65536", "example.com\r\nx"}) {
            require(Config.parseInput(s,"test","0000").host.isEmpty());
        }
        System.out.println("Pairing tests passed");
    }
    private static void require(boolean result) {
        if (!result) throw new AssertionError("unexpected pairing result");
    }
}
