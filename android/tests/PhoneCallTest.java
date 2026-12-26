package com.gta6.ifruit;

public final class PhoneCallTest {
    private static void require(boolean ok, String description) {
        if (!ok) throw new AssertionError(description);
    }

    private static PhoneCall ring(Object revision) {
        return PhoneCall.from(22, revision, "ringing", "  Mar\u202eina\n", 1500);
    }

    public static void main(String[] args) {
        for (Object invalid : new Object[]{null, -1, 0, 1L, 1.0, "1", true, 2147483648L}) {
            require(PhoneCall.from(invalid, 1, "ringing", "M", 1) == null, "invalid call id");
            require(PhoneCall.from(1, 1, "connected", "M", invalid) == null, "invalid deadline");
        }
        for (Object revision : new Object[]{null, -1, 0, 1.0, "1", true, 4294967296L})
            require(ring(revision) == null, "invalid revision");
        for (Object phase : new Object[]{null, "incoming", "ended", "ring", "CONNECTED", 1})
            require(PhoneCall.from(1, 1, phase, "M", 1) == null, "invalid phase");
        for (Object name : new Object[]{null, 42, "  \u0000", "x".repeat(129)})
            require(PhoneCall.from(1, 1, "ringing", name, 1) == null, "invalid caller");
        require(PhoneCall.from(1, 1, "connected", "M", 1801) == null, "oversize lifetime");
        require(PhoneCall.from(1, 1, "connected", "M", 1) != null, "minimum lifetime");
        PhoneCall.Stream stream = new PhoneCall.Stream();
        PhoneCall call = stream.refresh(ring(1), 500, 125);
        require(call.name.equals("Marina") && !call.connected, "plain caller");
        require(call.remaining(600) == 1275, "body and UI delay included");
        PhoneCall.Tap first = call.tap(PhoneCall.Action.ANSWER);
        require(stream.refresh(ring(1), 700, 0) == call, "equal heartbeat replaced tap target");
        require(stream.refresh(ring(2), 950, 0) == call, "new heartbeat replaced tap target");
        require(call.remaining(2449) == 1, "heartbeat renews lifetime");
        require(first.json.equals("{\"t\":\"phone_call\",\"call_id\":22,\"revision\":1,\"action\":\"answer\"}"),
                "writer changed the offered revision after click");
        require(call.tap(PhoneCall.Action.HANGUP) == null, "hangup while ringing");
        require(call.tap(PhoneCall.Action.DECLINE).json.equals(
                "{\"t\":\"phone_call\",\"call_id\":22,\"revision\":2,\"action\":\"decline\"}"), "new revision");
        require(stream.refresh(ring(2), 2450, 0) != call, "expired target reused");
        require(stream.refresh(ring(1), 2500, 0) == null, "revision regressed");
        require(stream.refresh(ring(1), 2600, 0) == null, "repeated regression");
        require(stream.refresh(ring(3), 2800, 0) != null, "recovery");
        require(stream.refresh(PhoneCall.from(22, 4, "connected", "Marina", 900), 2900, 0) == null,
                "phase must change id");
        require(stream.refresh(ring(4), 3000, 0) != null, "recovery after invalid phase");
        require(stream.refresh(PhoneCall.from(22, 5, "ringing", "Other", 900), 3100, 0) == null,
                "caller changed under finger");
        require(stream.refresh(ring(6), 3200, 1500) == null, "stalled frame");
        PhoneCall connected = stream.refresh(
                PhoneCall.from(Integer.MAX_VALUE, 4294967295L, "connected", "Marina", 1800), 3300, 0);
        require(connected != call && connected.connected, "connected phase");
        require(connected.tap(PhoneCall.Action.ANSWER) == null
                && connected.tap(PhoneCall.Action.DECLINE) == null, "connected choices");
        require(connected.tap(PhoneCall.Action.HANGUP).json.equals(
                "{\"t\":\"phone_call\",\"call_id\":2147483647,\"revision\":4294967295,\"action\":\"hangup\"}"),
                "hangup payload");
        require(stream.refresh(null, 3400, 0) == null, "withdrawn");
        System.out.println("Call validation, revision at tap, expiry and phase-specific actions passed");
    }
}
