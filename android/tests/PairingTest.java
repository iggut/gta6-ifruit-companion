package com.gta6.ifruit;

public class PairingTest {
    public static void main(String[] args) {
        Config.Parsed pair = Config.parseInput(" PC.local ", "abc", "0091");
        require(pair.host.equals("http://PC.local:8768") && pair.pin.equals("0091"));
        pair = Config.parseInput("https://[::1]:8766/?t=a%2Bb&pin=0001", "", "");
        require(pair.host.equals("https://[::1]:8766") && pair.token.equals("a+b") && pair.pin.equals("0001"));
        pair = Config.parseInput("http://pc.local:8768/#t=frag%2Btok&pin=4321", "", "");
        require(pair.host.equals("http://pc.local:8768") && pair.token.equals("frag+tok") && pair.pin.equals("4321"));
        pair = Config.parseInput("ifruit://pair?host=http%3A%2F%2F100.64.0.9%3A8768&t=qr%2Btok&pin=9876", "", "");
        require(pair.host.equals("http://100.64.0.9:8768") && pair.token.equals("qr+tok") && pair.pin.equals("9876"));
        String ticket = "0123456789abcdef0123456789abcdef";
        String link = "ifruit://pair?host=http%3A%2F%2F192.168.1.3%3A8768&code=";
        pair = Config.parseInput(link + ticket, "", "");
        require(pair.code.equals(ticket) && pair.token.isEmpty() && pair.pin.isEmpty());
        for (String bad : new String[]{link, link + "1234", link + ticket + "&pin=0001",
                link + ticket + "&code=" + ticket, link.replace("192.168.1.3","example.org") + ticket,
                link.replace("192.168.1.3","8.8.8.8") + ticket, link + ticket + "%0a"}) {
            require(Config.parseInput(bad, "", "").host.isEmpty());
        }
        for (String s : new String[]{
                "", "http://", "https://u@host", "ftp://pc", "http://pc:65536", "example.com\r\nx",
                "ifruit://pair?t=abc&pin=1234",
                "ifruit://other?host=http%3A%2F%2Fpc%3A8768&t=abc&pin=1234",
                "ifruit://pair?host=ifruit%3A%2F%2Fpair%3Fhost%3Dpc&t=abc&pin=1234"
        }) {
            require(Config.parseInput(s,"test","0000").host.isEmpty());
        }
        System.out.println("Pairing tests passed");
    }
    private static void require(boolean result) {
        if (!result) throw new AssertionError("unexpected pairing result");
    }
}
