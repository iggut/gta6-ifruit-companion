package com.gta6.ifruit;

public final class PhonePromptTest {
    private static void require(boolean ok, String description) {
        if (!ok) throw new AssertionError(description);
    }

    private static PhonePrompt ring(Object revision) {
        return PhonePrompt.call(22, revision, "ringing", "  Mar\u202eina\n", 1500);
    }

    private static PhonePrompt text(int rev, int seconds) {
        return PhonePrompt.offer(22, rev, "TRAP", "Ana", "Meet near the docks?", seconds, 1400);
    }

    private static void textOffers() {
        for (Object app : new Object[]{null, 1, "", " ", "a".repeat(25), "TR\nAP", "ＴRAP", "App!"})
            require(PhonePrompt.offer(1, 1, app, "A", "B", 1, 1) == null, "invalid app");
        for (Object seconds : new Object[]{null, 0, -1, 3601, 1.5, "10"})
            require(PhonePrompt.offer(1, 1, "A", "B", "C", seconds, 1) == null, "invalid seconds");
        for (Object invalid : new Object[]{null, 0, "1", 1.0, 4294967296L}) {
            require(PhonePrompt.offer(invalid, 1, "A", "B", "C", 1, 1) == null, "invalid id");
            require(PhonePrompt.offer(1, invalid, "A", "B", "C", 1, 1) == null, "invalid revision");
            require(PhonePrompt.offer(1, 1, "A", "B", "C", 1, invalid) == null, "invalid lease");
        }
        require(PhonePrompt.offer(1, 1, "A", "B", "C", 1, 1401) == null, "oversize lease");
        require(PhonePrompt.offer(1, 1, "A", " ", "C", 1, 1400) == null, "empty sender");
        require(PhonePrompt.offer(1, 1, "A", "B", "\u202e", 1, 1400) == null, "empty body");
        require(PhonePrompt.offer(1, 1, "A", "é".repeat(33), "C", 1, 1) == null, "long sender");
        require(PhonePrompt.offer(1, 1, "A", "B", "猫".repeat(81), 1, 1) == null, "long body");
        PhonePrompt unicode = PhonePrompt.offer(1, 4294967295L, "Mod 1_A-b", "é".repeat(32),
                "猫".repeat(80), 3600, 1);
        require(unicode != null && unicode.seconds() == 3600 && unicode.body.length() == 80,
                "international text within UTF-8 limits");

        PhonePrompt.Stream stream = new PhonePrompt.Stream();
        PhonePrompt offer = stream.refresh(text(8, 45), 100, 75);
        require(offer.isOffer() && offer.remaining(200) == 1225, "frame and UI delay");
        require(offer.tap(PhonePrompt.Action.ANSWER) == null && offer.tap(PhonePrompt.Action.HANGUP) == null,
                "text cannot send call commands");
        PhonePrompt.Tap tap = offer.tap(PhonePrompt.Action.ACCEPT);
        require(stream.refresh(text(9, 44), 550, 0) == offer && offer.seconds() == 44,
                "countdown preserves tap target");
        require(tap.json.equals("{\"t\":\"phone_offer\",\"offer_id\":22,\"revision\":8,\"action\":\"accept\"}"),
                "revision at click");
        for (PhonePrompt.Action a : new PhonePrompt.Action[]{PhonePrompt.Action.DECLINE, PhonePrompt.Action.LATER})
            require(offer.tap(a).json.equals("{\"t\":\"phone_offer\",\"offer_id\":22,\"revision\":9,\"action\":\""
                    + a.wire + "\"}"), "text actions");
        PhonePrompt call = stream.refresh(ring(1), 600, 0);
        require(call != offer && !call.isOffer() && call.tap(PhonePrompt.Action.ACCEPT) == null
                && call.tap(PhonePrompt.Action.LATER) == null, "call owns the same numeric id");
        require(stream.refresh(text(8, 42), 700, 0) == null, "offer regressed across call");
        PhonePrompt resumed = stream.refresh(text(10, 41), 800, 0);
        require(resumed != null && resumed != tap.target, "old tap survived call");
        require(stream.refresh(PhonePrompt.offer(22, 11, "TRAP", "Ana", "Changed", 41, 1400),
                850, 0) == null, "offer terms changed under finger");
        require(stream.refresh(text(12, 41), 900, 1400) == null, "stalled offer");
        require(stream.refresh(text(13, 1), 1000, 0).remaining(2000) == 0, "offer time elapsed");
        require(stream.refresh(text(14, 1), 2400, 1000) == null, "text expired before its lease");
        System.out.println("Standby text offers, time limits, Unicode, revision and call priority passed");
    }

    public static void main(String[] args) {
        textOffers();
        for (Object invalid : new Object[]{null, -1, 0, 1L, 1.0, "1", true, 2147483648L}) {
            require(PhonePrompt.call(invalid, 1, "ringing", "M", 1) == null, "invalid call id");
            require(PhonePrompt.call(1, 1, "connected", "M", invalid) == null, "invalid deadline");
        }
        for (Object revision : new Object[]{null, -1, 0, 1.0, "1", true, 4294967296L})
            require(ring(revision) == null, "invalid revision");
        for (Object phase : new Object[]{null, "incoming", "ended", "ring", "CONNECTED", 1})
            require(PhonePrompt.call(1, 1, phase, "M", 1) == null, "invalid phase");
        for (Object name : new Object[]{null, 42, "  \u0000", "x".repeat(129)})
            require(PhonePrompt.call(1, 1, "ringing", name, 1) == null, "invalid caller");
        require(PhonePrompt.call(1, 1, "connected", "M", 1801) == null, "oversize lifetime");
        require(PhonePrompt.call(1, 1, "connected", "M", 1) != null, "minimum lifetime");
        PhonePrompt.Stream stream = new PhonePrompt.Stream();
        PhonePrompt call = stream.refresh(ring(1), 500, 125);
        require(call.name.equals("Marina") && !call.connected, "plain caller");
        require(call.remaining(600) == 1275, "body and UI delay included");
        PhonePrompt.Tap first = call.tap(PhonePrompt.Action.ANSWER);
        require(stream.refresh(ring(1), 700, 0) == call, "equal heartbeat replaced tap target");
        require(stream.refresh(ring(2), 950, 0) == call, "new heartbeat replaced tap target");
        require(call.remaining(2449) == 1, "heartbeat renews lifetime");
        require(first.json.equals("{\"t\":\"phone_call\",\"call_id\":22,\"revision\":1,\"action\":\"answer\"}"),
                "writer changed the offered revision after click");
        require(call.tap(PhonePrompt.Action.HANGUP) == null, "hangup while ringing");
        require(call.tap(PhonePrompt.Action.DECLINE).json.equals(
                "{\"t\":\"phone_call\",\"call_id\":22,\"revision\":2,\"action\":\"decline\"}"), "new revision");
        require(stream.refresh(ring(2), 2450, 0) != call, "expired target reused");
        require(stream.refresh(ring(1), 2500, 0) == null, "revision regressed");
        require(stream.refresh(ring(1), 2600, 0) == null, "repeated regression");
        require(stream.refresh(ring(3), 2800, 0) != null, "recovery");
        require(stream.refresh(PhonePrompt.call(22, 4, "connected", "Marina", 900), 2900, 0) == null,
                "phase must change id");
        require(stream.refresh(ring(4), 3000, 0) != null, "recovery after invalid phase");
        require(stream.refresh(PhonePrompt.call(22, 5, "ringing", "Other", 900), 3100, 0) == null,
                "caller changed under finger");
        require(stream.refresh(ring(6), 3200, 1500) == null, "stalled frame");
        PhonePrompt connected = stream.refresh(
                PhonePrompt.call(Integer.MAX_VALUE, 4294967295L, "connected", "Marina", 1800), 3300, 0);
        require(connected != call && connected.connected, "connected phase");
        require(connected.tap(PhonePrompt.Action.ANSWER) == null
                && connected.tap(PhonePrompt.Action.DECLINE) == null, "connected choices");
        require(connected.tap(PhonePrompt.Action.HANGUP).json.equals(
                "{\"t\":\"phone_call\",\"call_id\":2147483647,\"revision\":4294967295,\"action\":\"hangup\"}"),
                "hangup payload");
        require(stream.refresh(null, 3400, 0) == null, "withdrawn");
        System.out.println("Call validation, revision at tap, expiry and phase-specific actions passed");
    }
}
