package com.gta6.ifruit;

final class PhoneAlertPolicyTest {
    public static void main(String[] args) {
        PhoneAlertPolicy first = new PhoneAlertPolicy("chosen", 1000);
        assert !first.accept("other", 1, 9900, 9900, false, false, 10000);
        assert !first.accept("chosen", 2, 1000, 1000, false, false, 1200); // before consent
        assert !first.accept("chosen", 3, 9900, 900, false, false, 10000); // old update
        assert !first.accept("chosen", 8, 9900, 6000, false, false, 10000);
        assert !first.accept("chosen", 4, 7100, 7100, false, false, 10101);
        assert !first.accept("chosen", 5, 10100, 10100, false, false, 10000);
        assert !first.accept("chosen", 6, 9900, 9900, true, false, 10000); // ongoing
        assert !first.accept("chosen", 7, 9900, 9900, false, true, 10000); // group
        assert !first.accept("chosen", 7, 9950, 9950, false, false, 10000); // now ungrouped
        assert first.accept("chosen", 1, 9900, 9900, false, false, 10000);
        first.removed("other", 1);
        assert !first.accept("chosen", 1, 49900, 49900, false, false, 50000); // update
        first.removed("chosen", 1);
        assert first.accept("chosen", 1, 59900, 59900, false, false, 60000); // new post
        assert PhoneAlertPolicy.reserve(10, 50);
        assert !PhoneAlertPolicy.reserve(90, 30049); // too late to send this queued event
        PhoneAlertPolicy second = new PhoneAlertPolicy("another", 20000);
        assert second.accept("another", 1, 49900, 49900, false, false, 50000);
        assert !PhoneAlertPolicy.reserve(30040, 30049); // cooldown crosses sessions
        assert !PhoneAlertPolicy.reserve(30040, 30050); // arrived during cooldown
        assert PhoneAlertPolicy.reserve(30050, 30050);
        assert !PhoneAlertPolicy.reserve(60051, 60050);
        System.out.println("Phone alert selection, freshness, duplicate and throttle checks passed");
    }
}
