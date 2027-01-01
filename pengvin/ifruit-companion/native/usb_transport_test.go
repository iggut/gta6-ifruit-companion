// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"net"
	"slices"
	"testing"
)

func TestParseAdbDevicesAndSelect(t *testing.T) {
	sample := "List of devices attached\r\n" +
		"* daemon started successfully\r\n" +
		"R5CW123456\tdevice\r\n" +
		"OLD999\tunauthorized\r\n"
	devs := ParseAdbDevices(sample)
	if len(devs) != 2 {
		t.Fatalf("expected 2 devices, got %+v", devs)
	}
	plan := SelectUsbTransport(devs, "", nil)
	if !plan.UseADB || plan.Serial != "R5CW123456" {
		t.Fatalf("unexpected plan: %+v", plan)
	}

	multi := []adbDevice{{Serial: "A", State: "device"}, {Serial: "B", State: "device"}}
	if p := SelectUsbTransport(multi, "", nil); p.UseADB || p.Reason != "multiple_devices" {
		t.Fatalf("expected ambiguity refusal, got %+v", p)
	}
	if p := SelectUsbTransport(multi, "B", nil); !p.UseADB || p.Serial != "B" {
		t.Fatalf("expected preferred serial B, got %+v", p)
	}
	if p := SelectUsbTransport([]adbDevice{{Serial: "X", State: "unauthorized"}}, "", nil); p.UseADB || p.Reason != "unauthorized" {
		t.Fatalf("expected unauthorized state, got %+v", p)
	}
}

func TestAdbReverseArgsAndTetherInterfaces(t *testing.T) {
	args, err := AdbReverseArgs("R5CW123456", 9768, 9768)
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	want := []string{"-s", "R5CW123456", "reverse", "tcp:9768", "tcp:9768"}
	if !slices.Equal(args, want) {
		t.Fatalf("got %v, want %v", args, want)
	}
	if _, err := AdbReverseArgs("", 9768, 9768); err == nil {
		t.Fatal("expected empty serial error")
	}
	if _, err := AdbReverseRemoveArgs("R5CW123456", 0); err == nil {
		t.Fatal("expected invalid port error")
	}
	if !IsUsbTetherInterface("usb0", net.ParseIP("192.168.42.10")) {
		t.Fatal("expected usb0 private IPv4 to match")
	}
	if !IsUsbTetherInterface("enp0s20f0u2", net.ParseIP("10.0.0.5")) {
		t.Fatal("expected enp*u* private IPv4 to match")
	}
	if IsUsbTetherInterface("usb0", net.ParseIP("8.8.8.8")) {
		t.Fatal("expected public IP to be rejected")
	}
	if IsUsbTetherInterface("wlan0", net.ParseIP("192.168.1.5")) {
		t.Fatal("expected wlan0 to be rejected")
	}
}
