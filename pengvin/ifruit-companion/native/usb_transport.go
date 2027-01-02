// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"errors"
	"fmt"
	"net"
	"strings"
)

type adbDevice struct {
	Serial string
	State  string
}

type usbPlan struct {
	UseADB      bool
	Serial      string
	TetherAddrs []net.IP
	Reason      string
}

// ParseAdbDevices parses `adb devices` stdout cleanly without running external commands.
func ParseAdbDevices(output string) []adbDevice {
	var out []adbDevice
	for _, raw := range strings.Split(output, "\n") {
		line := strings.TrimSpace(raw)
		if line == "" || strings.HasPrefix(line, "List of devices") || strings.HasPrefix(line, "*") {
			continue
		}
		fields := strings.Fields(line)
		if len(fields) < 2 {
			continue
		}
		out = append(out, adbDevice{Serial: fields[0], State: fields[1]})
	}
	return out
}

func validSerial(serial string) bool {
	if serial == "" || len(serial) > 128 {
		return false
	}
	for i := 0; i < len(serial); i++ {
		c := serial[i]
		if c <= 0x20 || c == 0x7f {
			return false
		}
	}
	return true
}

// AdbReverseArgs returns the argv for establishing a TCP-only `adb reverse` mapping.
func AdbReverseArgs(serial string, localPort, remotePort int) ([]string, error) {
	if !validSerial(serial) {
		return nil, errors.New("invalid adb device serial")
	}
	if localPort < 1 || localPort > 65535 || remotePort < 1 || remotePort > 65535 {
		return nil, errors.New("port out of range")
	}
	return []string{
		"-s", serial, "reverse", "--no-rebind",
		fmt.Sprintf("tcp:%d", remotePort),
		fmt.Sprintf("tcp:%d", localPort),
	}, nil
}

// AdbReverseRemoveArgs returns argv to remove only Companion's own mapping.
func AdbReverseRemoveArgs(serial string, remotePort int) ([]string, error) {
	if !validSerial(serial) {
		return nil, errors.New("invalid adb device serial")
	}
	if remotePort < 1 || remotePort > 65535 {
		return nil, errors.New("port out of range")
	}
	return []string{"-s", serial, "reverse", "--remove", fmt.Sprintf("tcp:%d", remotePort)}, nil
}

// IsUsbTetherInterface identifies common USB tethering / RNDIS network interfaces.
func IsUsbTetherInterface(name string, ip net.IP) bool {
	if !isPrivateLanIPv4(ip) {
		return false
	}
	lower := strings.ToLower(strings.TrimSpace(name))
	if strings.HasPrefix(lower, "usb") || strings.HasPrefix(lower, "rndis") || strings.HasPrefix(lower, "enx") {
		return true
	}
	return strings.HasPrefix(lower, "enp") && strings.Contains(lower, "u")
}

// SelectUsbTransport picks an unambiguous authorized ADB device or falls back to tether IPs.
func SelectUsbTransport(devices []adbDevice, preferredSerial string, tetherAddrs []net.IP) usbPlan {
	var ready []adbDevice
	unauthorized := 0
	for _, d := range devices {
		switch d.State {
		case "device":
			ready = append(ready, d)
		case "unauthorized":
			unauthorized++
		}
	}
	if preferredSerial != "" {
		for _, d := range ready {
			if d.Serial == preferredSerial {
				return usbPlan{UseADB: true, Serial: d.Serial, TetherAddrs: tetherAddrs, Reason: "preferred_device"}
			}
		}
		return usbPlan{TetherAddrs: tetherAddrs, Reason: "selected_unavailable"}
	}
	if len(ready) == 1 {
		return usbPlan{UseADB: true, Serial: ready[0].Serial, TetherAddrs: tetherAddrs, Reason: "single_device"}
	}
	if len(ready) > 1 {
		return usbPlan{TetherAddrs: tetherAddrs, Reason: "multiple_devices"}
	}
	if unauthorized > 0 {
		return usbPlan{TetherAddrs: tetherAddrs, Reason: "unauthorized"}
	}
	if len(tetherAddrs) > 0 {
		return usbPlan{TetherAddrs: tetherAddrs, Reason: "tether_only"}
	}
	return usbPlan{Reason: "no_usb_device"}
}
