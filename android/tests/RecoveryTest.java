package com.gta6.ifruit;

public final class RecoveryTest {
    public static void main(String[] args) {
        int wait = 0;
        for (int expected : new int[]{400,800,1600,3000,3000}) {
            wait = WsClient.reconnectDelay(wait, 150);
            if (wait != expected) throw new AssertionError("Reconnect storm");
        }
        if (WsClient.reconnectDelay(wait,5000) != 250) throw new AssertionError("Slow recovery");
    }
}
