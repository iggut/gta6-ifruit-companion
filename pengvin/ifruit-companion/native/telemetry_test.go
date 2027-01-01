// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"bytes"
	"encoding/json"
	"testing"
	"time"
)

func TestTelemetryDefaultsAndRedaction(t *testing.T) {
	cfg := defaultTelemetryConfig()
	if cfg.Enabled {
		t.Fatal("telemetry must be opt-in (disabled by default)")
	}
	if cfg.BindAddr != "127.0.0.1:8771" {
		t.Fatalf("unexpected default bind addr: %s", cfg.BindAddr)
	}
	if !cfg.RedactMessageBodies {
		t.Fatal("message bodies must be redacted by default")
	}

	env := SanitizeTelemetry(telemetryEnvelope{
		Runner:  "pengvin",
		Driving: telemetryDriving{Active: true, SpeedKPH: 9999, HeadingDeg: -45, ETAMeters: -5},
		Notice:  telemetryNotice{Active: true, Source: "Contractor", Body: "secret job detail"},
	}, true)
	if env.Driving.SpeedKPH != 600 || env.Driving.HeadingDeg != 315 || env.Driving.ETAMeters != 0 {
		t.Fatalf("unexpected clamped driving telemetry: %+v", env.Driving)
	}
	if env.Notice.Body != "[redacted]" {
		t.Fatalf("expected redacted body, got %q", env.Notice.Body)
	}
}

func TestTelemetryHubRateLimitAndNonBlocking(t *testing.T) {
	cfg := defaultTelemetryConfig()
	cfg.MinInterval = 50 * time.Millisecond
	hub := newTelemetryHub(cfg)
	ch, ok := hub.Subscribe()
	if !ok {
		t.Fatal("expected subscribe to succeed")
	}
	defer hub.Unsubscribe(ch)

	t0 := time.Unix(1000, 0)
	if !hub.Publish(telemetryEnvelope{Runner: "vodka"}, t0) {
		t.Fatal("first publish should succeed")
	}
	if hub.Publish(telemetryEnvelope{Runner: "vodka"}, t0.Add(10*time.Millisecond)) {
		t.Fatal("expected rate limit to skip fast publish")
	}
	for i := 1; i <= 10; i++ {
		if !hub.Publish(telemetryEnvelope{Runner: "vodka"}, t0.Add(time.Duration(i)*60*time.Millisecond)) {
			t.Fatalf("publish %d should succeed", i)
		}
	}
	var last telemetryEnvelope
	count := 0
	for len(ch) > 0 {
		last = <-ch
		count++
	}
	if count == 0 || last.Seq != 11 {
		t.Fatalf("expected drop-oldest to keep latest seq 11, got count=%d seq=%d", count, last.Seq)
	}
}

func TestTelemetrySSEAndHomeAssistant(t *testing.T) {
	env := SanitizeTelemetry(telemetryEnvelope{
		Runner:  "pengvin",
		Driving: telemetryDriving{Active: true, SpeedKPH: 88, ETAMeters: 320, Maneuver: "turn_left"},
		Radio:   telemetryRadio{Station: "ViceDrive Night"},
	}, true)
	sse, err := FormatSSE(env)
	if err != nil {
		t.Fatalf("FormatSSE failed: %v", err)
	}
	if !bytes.HasPrefix(sse, []byte("event: telemetry\ndata: ")) || !bytes.HasSuffix(sse, []byte("\n\n")) {
		t.Fatalf("unexpected SSE framing: %q", string(sse))
	}
	haBytes, err := FormatHomeAssistantPayload(env)
	if err != nil {
		t.Fatalf("FormatHomeAssistantPayload failed: %v", err)
	}
	var ha map[string]any
	if err := json.Unmarshal(haBytes, &ha); err != nil {
		t.Fatalf("invalid HA JSON: %v", err)
	}
	if ha["state"] != "driving" {
		t.Fatalf("expected driving state, got %v", ha["state"])
	}
}
