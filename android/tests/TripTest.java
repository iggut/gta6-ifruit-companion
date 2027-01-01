package com.gta6.ifruit;

public final class TripTest {
    public static void main(String[] args) {
        if (GpsPlan.minutes(1200, 10) != 2 || GpsPlan.minutes(-1, 0) != 0
                || GpsPlan.minutes(720, 0) != 1 || GpsPlan.span(50) != 1500
                || GpsPlan.span(2) >= GpsPlan.span(20)
                || !GpsPlan.matches("Mission blip_car", "CAR mission")
                || GpsPlan.matches("Garage", "Garage job")) throw new AssertionError();
    }
}
