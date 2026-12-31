package com.gta6.ifruit;

public final class PrivacyTest {
    public static void main(String[] args) {
        SharePrivacy gate = new SharePrivacy();
        StringBuilder updates = new StringBuilder();
        Runnable first = () -> updates.append(gate.canStop() ? "on " : "off ");
        gate.watch(first);
        gate.requestStop();
        assert !gate.busy() && !gate.canStop();
        assert !gate.attach(() -> { throw new AssertionError(); });
        assert updates.toString().equals("off ");

        // A stop delivered between consent and service startup cancels the grant.
        gate.requested();
        assert gate.busy() && gate.canStop();
        gate.requestStop();
        assert gate.busy() && !gate.canStop();
        assert !gate.attach(() -> { throw new AssertionError(); });
        gate.released();
        assert !gate.busy() && updates.toString().equals("off on off ");

        // A replacement listener outlives the old tile's asynchronous unbind.
        int[] stopped = {0};
        Runnable second = () -> updates.append(gate.canStop() ? "yes " : "no ");
        gate.watch(second);
        gate.unwatch(first);
        gate.requested();
        assert gate.attach(() -> {
            assert !gate.canStop();
            gate.stopping();
            stopped[0]++;
        });
        assert !gate.attach(() -> { throw new AssertionError(); });
        gate.requestStop();
        gate.requestStop();
        assert stopped[0] == 1 && gate.busy() && !gate.canStop();
        gate.released();
        assert updates.toString().equals("off on off no yes no ");
        gate.unwatch(second);

        // A notification or projection stop must clear the owner's callback.
        gate.requested();
        assert gate.attach(() -> { throw new AssertionError(); });
        gate.stopping();
        gate.requestStop();
        gate.released();
        gate.requested();
        assert gate.attach(() -> stopped[0]++);
        gate.released();
        gate.requestStop();
        assert stopped[0] == 1 && updates.toString().equals("off on off no yes no ");
        System.out.println("Screen sharing privacy tile stop and lifecycle checks passed");
    }
}
