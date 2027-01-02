// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"bufio"
	"bytes"
	"context"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"sync"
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

func TestTelemetryLargeHeading(t *testing.T) {
	env := SanitizeTelemetry(telemetryEnvelope{Driving: telemetryDriving{HeadingDeg: 1e30}}, true)
	if !(env.Driving.HeadingDeg >= 0 && env.Driving.HeadingDeg < 360) {
		t.Fatalf("invalid heading %v", env.Driving.HeadingDeg)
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

func TestProjectStatusJSON(t *testing.T) {
	now := time.UnixMilli(1700000000000)
	raw := []byte(`{
		"token": "SUPER_SECRET_TOKEN",
		"pin": "999999",
		"drive": {"vehicle": true, "vehicle_mps": 25.0, "ground_mps": 10.0, "bearing": 90.5, "road_m": 420, "turn": "left", "remaining_ms": 2000},
		"story_call": {"phase": "connected", "name": "Lucia"},
		"phone_call": {"phase": "ringing", "name": "Ignored"},
		"game_call": {"name": "AlsoIgnored"},
		"phone_offer": {"app": "WhatUp", "name": "Fixer", "remaining_ms": 30000},
		"notice": {"kind": "sms", "sender": "Boss", "message": "Meet at the pier"},
		"radio": {"station": "ViceDrive Night", "genre": "Synthwave"}
	}`)
	env, err := ProjectStatusJSON(raw, "pengvin", now)
	if err != nil {
		t.Fatalf("ProjectStatusJSON failed: %v", err)
	}
	if !env.Driving.Active || env.Driving.SpeedKPH != 90.0 || env.Driving.ETAMeters != 420 || env.Driving.Maneuver != "turn_left" {
		t.Fatalf("unexpected driving projection: %+v", env.Driving)
	}
	if !env.Call.Active || env.Call.Phase != "connected" || env.Call.Caller != "Lucia" {
		t.Fatalf("expected story_call priority, got %+v", env.Call)
	}
	if !env.Offer.Active || env.Offer.Title != "WhatUp: Fixer" || env.Offer.ExpiresMs != now.UnixMilli()+30000 {
		t.Fatalf("unexpected offer projection: %+v", env.Offer)
	}
	if env.Radio.Station != "ViceDrive Night" || env.Radio.Genre != "Synthwave" {
		t.Fatalf("unexpected radio projection: %+v", env.Radio)
	}
	redacted := SanitizeTelemetry(env, true)
	outBytes, _ := json.Marshal(redacted)
	outStr := string(outBytes)
	if strings.Contains(outStr, "SUPER_SECRET_TOKEN") || strings.Contains(outStr, "999999") {
		t.Fatalf("credential leaked in telemetry JSON: %s", outStr)
	}
	if redacted.Notice.Body != "[redacted]" {
		t.Fatalf("expected redacted notice body, got %q", redacted.Notice.Body)
	}
	unredacted := SanitizeTelemetry(env, false)
	if unredacted.Notice.Body != "Meet at the pier" {
		t.Fatalf("expected unredacted notice body, got %q", unredacted.Notice.Body)
	}

	// Fallback to ground_mps and game_call when vehicle_mps / story_call absent.
	raw2 := []byte(`{
		"drive": {"vehicle": true, "ground_mps": 10.0, "distance": 250, "turn": "keep_right"},
		"game_call": {"name": "Mom"},
		"game_messages": [{"sender": "Shop", "body": "Ready"}]
	}`)
	env2, err := ProjectStatusJSON(raw2, "vodka", now)
	if err != nil {
		t.Fatalf("ProjectStatusJSON fallback failed: %v", err)
	}
	if env2.Driving.SpeedKPH != 36.0 || env2.Driving.ETAMeters != 250 || env2.Driving.Maneuver != "keep_right" {
		t.Fatalf("unexpected driving fallback: %+v", env2.Driving)
	}
	if env2.Call.Phase != "ringing" || env2.Call.Caller != "Mom" {
		t.Fatalf("expected game_call fallback, got %+v", env2.Call)
	}
	if !env2.Notice.Active || env2.Notice.Source != "Shop" || env2.Notice.Body != "Ready" {
		t.Fatalf("expected game_messages fallback, got %+v", env2.Notice)
	}
}

func TestTelemetryServerEndpointsAndSecurity(t *testing.T) {
	// Disabled by default binds nothing.
	sDisabled := &relay{creds: credentials{Token: "0123456789abcdef", PIN: "1234"}}
	sDisabled.initializeTelemetry(context.Background(), "pengvin", telemetryOptions{})
	defer sDisabled.closeTelemetry()
	if info := sDisabled.telemetryInfo(); info.Active || info.Enabled {
		t.Fatalf("expected telemetry disabled by default: %+v", info)
	}

	// Non-loopback bind without token must be refused.
	if _, reason := validateTelemetryBindAddr("192.168.1.50:8771", ""); reason != "token_required_for_non_loopback" {
		t.Fatalf("expected non-loopback refusal, got %q", reason)
	}
	if _, reason := validateTelemetryBindAddr("192.168.1.50:8771", "secret"); reason != "" {
		t.Fatalf("expected non-loopback with token allowed, got %q", reason)
	}

	// Mock upstream /api/status.
	upstream := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		_, _ = w.Write([]byte(`{"drive":{"vehicle":true,"vehicle_mps":20,"road_m":500,"turn":"right"},"notice":{"kind":"sms","sender":"A","message":"Top secret"}}`))
	}))
	defer upstream.Close()
	s := &relay{creds: credentials{Token: "0123456789abcdef", PIN: "1234"}}
	s.connect("tcp4", strings.TrimPrefix(upstream.URL, "http://"))
	s.initializeTelemetry(context.Background(), "pengvin", telemetryOptions{
		enabled:  true,
		bindAddr: "127.0.0.1:0",
		token:    "tok-123",
		flagSet:  true,
	})
	defer s.closeTelemetry()

	info := s.telemetryInfo()
	if !info.Active {
		t.Fatalf("expected active telemetry server, got %+v", info)
	}

	// Reject POST with 405.
	reqPost, _ := http.NewRequest(http.MethodPost, info.SnapshotURL, nil)
	respPost, err := http.DefaultClient.Do(reqPost)
	if err != nil {
		t.Fatalf("POST snapshot err: %v", err)
	}
	respPost.Body.Close()
	if respPost.StatusCode != http.StatusMethodNotAllowed {
		t.Fatalf("expected 405 on POST, got %d", respPost.StatusCode)
	}

	// Reject missing token with 401.
	respNoAuth, err := http.Get(info.SnapshotURL)
	if err != nil {
		t.Fatalf("GET snapshot noauth err: %v", err)
	}
	respNoAuth.Body.Close()
	if respNoAuth.StatusCode != http.StatusUnauthorized {
		t.Fatalf("expected 401 without token, got %d", respNoAuth.StatusCode)
	}

	// Authorized snapshot returns redacted body + security headers.
	reqSnap, _ := http.NewRequest(http.MethodGet, info.SnapshotURL, nil)
	reqSnap.Header.Set("Authorization", "Bearer tok-123")
	respSnap, err := http.DefaultClient.Do(reqSnap)
	if err != nil {
		t.Fatalf("GET snapshot auth err: %v", err)
	}
	defer respSnap.Body.Close()
	if respSnap.StatusCode != http.StatusOK || respSnap.Header.Get("X-Content-Type-Options") != "nosniff" {
		t.Fatalf("unexpected snapshot status/headers: %d %v", respSnap.StatusCode, respSnap.Header)
	}
	var env telemetryEnvelope
	if err := json.NewDecoder(respSnap.Body).Decode(&env); err != nil {
		t.Fatalf("decode snapshot: %v", err)
	}
	if !env.Driving.Active || env.Driving.SpeedKPH != 72 || env.Notice.Body != "[redacted]" {
		t.Fatalf("unexpected snapshot env: %+v", env)
	}

	// Home Assistant endpoint.
	reqHA, _ := http.NewRequest(http.MethodGet, info.HAURL, nil)
	reqHA.Header.Set("Authorization", "Bearer tok-123")
	respHA, err := http.DefaultClient.Do(reqHA)
	if err != nil {
		t.Fatalf("GET ha err: %v", err)
	}
	defer respHA.Body.Close()
	var ha map[string]any
	if err := json.NewDecoder(respHA.Body).Decode(&ha); err != nil || ha["state"] != "driving" {
		t.Fatalf("unexpected HA reply: %v %+v", err, ha)
	}

	// OBS Overlay endpoint (same-origin HTML).
	respOv, err := http.Get(info.OverlayURL)
	if err != nil {
		t.Fatalf("GET overlay err: %v", err)
	}
	respOv.Body.Close()
	if respOv.StatusCode != http.StatusOK {
		t.Fatalf("expected 200 on overlay, got %d", respOv.StatusCode)
	}

	// SSE stream delivers initial telemetry frame.
	sseCtx, sseCancel := context.WithTimeout(context.Background(), 3*time.Second)
	defer sseCancel()
	reqSSE, _ := http.NewRequestWithContext(sseCtx, http.MethodGet, info.StreamURL, nil)
	reqSSE.Header.Set("Authorization", "Bearer tok-123")
	respSSE, err := http.DefaultClient.Do(reqSSE)
	if err != nil {
		t.Fatalf("GET stream err: %v", err)
	}
	defer respSSE.Body.Close()
	br := bufio.NewReader(respSSE.Body)
	line1, err := br.ReadString('\n')
	if err != nil || strings.TrimSpace(line1) != "event: telemetry" {
		t.Fatalf("expected SSE event line, got %q err=%v", line1, err)
	}
	line2, err := br.ReadString('\n')
	if err != nil || !strings.HasPrefix(line2, "data: ") {
		t.Fatalf("expected SSE data line, got %q err=%v", line2, err)
	}
}

func TestTelemetryWebhookTransitions(t *testing.T) {
	if _, err := validateTelemetryWebhookURL("http://example.com/hook"); err == nil {
		t.Fatal("expected non-loopback HTTP webhook rejected")
	}
	if _, err := validateTelemetryWebhookURL("https://example.com/hook"); err != nil {
		t.Fatalf("expected HTTPS webhook allowed, got %v", err)
	}

	var mu sync.Mutex
	var got []string
	wh := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		var ev telemetryWebhookEvent
		if json.NewDecoder(r.Body).Decode(&ev) == nil {
			mu.Lock()
			got = append(got, ev.Event)
			mu.Unlock()
		}
		w.WriteHeader(http.StatusNoContent)
	}))
	defer wh.Close()

	s := &relay{creds: credentials{Token: "0123456789abcdef", PIN: "1234"}}
	s.initializeTelemetry(context.Background(), "pengvin", telemetryOptions{
		enabled:    true,
		bindAddr:   "127.0.0.1:0",
		webhookURL: wh.URL,
		flagSet:    true,
	})
	defer s.closeTelemetry()

	t0 := time.Now()
	s.publishTelemetryEnv(telemetryEnvelope{Runner: "pengvin"}, t0)
	s.publishTelemetryEnv(telemetryEnvelope{Runner: "pengvin", Driving: telemetryDriving{Active: true, SpeedKPH: 50}}, t0.Add(150*time.Millisecond))
	// Repeated driving update should not emit another driving_started.
	s.publishTelemetryEnv(telemetryEnvelope{Runner: "pengvin", Driving: telemetryDriving{Active: true, SpeedKPH: 60}}, t0.Add(300*time.Millisecond))
	s.publishTelemetryEnv(telemetryEnvelope{Runner: "pengvin", Call: telemetryCall{Active: true, Phase: "ringing", Caller: "N"}}, t0.Add(450*time.Millisecond))
	s.publishTelemetryEnv(telemetryEnvelope{Runner: "pengvin", Call: telemetryCall{Active: true, Phase: "connected", Caller: "N"}}, t0.Add(600*time.Millisecond))
	s.publishTelemetryEnv(telemetryEnvelope{Runner: "pengvin"}, t0.Add(750*time.Millisecond))

	deadline := time.Now().Add(2 * time.Second)
	for time.Now().Before(deadline) {
		mu.Lock()
		n := len(got)
		mu.Unlock()
		if n >= 5 {
			break
		}
		time.Sleep(25 * time.Millisecond)
	}
	mu.Lock()
	defer mu.Unlock()
	want := "driving_started,call_ringing,driving_ended,call_connected,call_ended"
	if strings.Join(got, ",") != want {
		t.Fatalf("unexpected webhook transitions: got=%v want=%s", got, want)
	}
}

func TestTelemetryAdminEndpointCSRFAndPersistence(t *testing.T) {
	dir := t.TempDir()
	cfgPath := filepath.Join(dir, "companion.json")
	_ = os.WriteFile(cfgPath, []byte(`{"token":"0123456789abcdef","pin":"1234"}`), 0o600)
	s := &relay{
		configPath: cfgPath,
		local:      "127.0.0.1:18767",
		creds:      credentials{Token: "0123456789abcdef", PIN: "1234"},
	}
	s.initializeTelemetry(context.Background(), "pengvin", telemetryOptions{bindAddr: "127.0.0.1:0"})
	defer s.closeTelemetry()

	// CSRF missing header -> 403.
	reqBad := httptest.NewRequest(http.MethodPost, "/telemetry?enabled=1", nil)
	reqBad.Host = s.local
	wBad := httptest.NewRecorder()
	s.admin(wBad, reqBad)
	if wBad.Code != http.StatusForbidden {
		t.Fatalf("expected 403 without CSRF headers, got %d", wBad.Code)
	}

	// Valid POST enables telemetry and persists config.
	reqOK := httptest.NewRequest(http.MethodPost, "/telemetry?enabled=1&redact=0", nil)
	reqOK.Host = s.local
	reqOK.Header.Set("Origin", "http://"+s.local)
	reqOK.Header.Set("X-iFruit-Setup", "1")
	wOK := httptest.NewRecorder()
	s.admin(wOK, reqOK)
	if wOK.Code != http.StatusOK {
		t.Fatalf("expected 200 on POST /telemetry, got %d: %s", wOK.Code, wOK.Body.String())
	}
	var info telemetryInfo
	if err := json.Unmarshal(wOK.Body.Bytes(), &info); err != nil || !info.Active || info.RedactBodies {
		t.Fatalf("unexpected telemetryInfo: %v %+v", err, info)
	}
	saved, ok := loadTelemetryFileConfig(cfgPath)
	if !ok || !saved.Enabled || saved.RedactBodies {
		t.Fatalf("expected persisted telemetry config, got ok=%v cfg=%+v", ok, saved)
	}
}

func TestTelemetryConcurrentPublishAndToggleStop(t *testing.T) {
	wh := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(http.StatusOK)
	}))
	defer wh.Close()

	s := &relay{
		configPath: filepath.Join(t.TempDir(), "companion.json"),
		local:      "127.0.0.1:18767",
		creds:      credentials{Token: "0123456789abcdef", PIN: "1234"},
	}
	s.initializeTelemetry(context.Background(), "pengvin", telemetryOptions{
		enabled:    true,
		bindAddr:   "127.0.0.1:0",
		webhookURL: wh.URL,
		flagSet:    true,
	})
	defer s.closeTelemetry()

	stop := make(chan struct{})
	done := make(chan struct{}, 2)
	go func() {
		defer func() { done <- struct{}{} }()
		base := time.Now()
		for i := 0; ; i++ {
			select {
			case <-stop:
				return
			default:
			}
			active := i%2 == 0
			s.publishTelemetryEnv(telemetryEnvelope{
				Runner:  "pengvin",
				Driving: telemetryDriving{Active: active, SpeedKPH: float64(i % 180)},
				Call:    telemetryCall{Active: active, Phase: "ringing", Caller: "N"},
			}, base.Add(time.Duration(i)*120*time.Millisecond))
		}
	}()
	go func() {
		defer func() { done <- struct{}{} }()
		for {
			select {
			case <-stop:
				return
			default:
			}
			_ = s.freshTelemetrySnapshot(context.Background())
		}
	}()

	for i := 0; i < 12; i++ {
		en := "1"
		redact := "0"
		if i%2 == 1 {
			en = "0"
			redact = "1"
		}
		req := httptest.NewRequest(http.MethodPost, "/telemetry?enabled="+en+"&redact="+redact, nil)
		req.Host = s.local
		req.Header.Set("Origin", "http://"+s.local)
		req.Header.Set("X-iFruit-Setup", "1")
		w := httptest.NewRecorder()
		s.admin(w, req)
		if w.Code != http.StatusOK {
			close(stop)
			t.Fatalf("toggle %d failed: %d", i, w.Code)
		}
	}
	close(stop)
	<-done
	<-done
}

func TestTelemetryOverlaySupportsBearerTokenHash(t *testing.T) {
	secret := "super-secret-telemetry-tok"
	s := &relay{
		configPath: filepath.Join(t.TempDir(), "companion.json"),
		local:      "127.0.0.1:18767",
		creds:      credentials{Token: "0123456789abcdef", PIN: "1234"},
	}
	s.initializeTelemetry(context.Background(), "pengvin", telemetryOptions{
		enabled:  true,
		bindAddr: "127.0.0.1:0",
		token:    secret,
		flagSet:  true,
	})
	defer s.closeTelemetry()

	info := s.telemetryInfo()
	if strings.Contains(info.OverlayURL, secret) || strings.Contains(info.StreamURL, secret) {
		t.Fatalf("telemetry URLs must never embed secret token: %+v", info)
	}
	resp, err := http.Get(info.OverlayURL)
	if err != nil {
		t.Fatalf("GET overlay failed: %v", err)
	}
	defer resp.Body.Close()
	bodyBytes := make([]byte, 0, 4096)
	tmp := make([]byte, 1024)
	for {
		n, rerr := resp.Body.Read(tmp)
		bodyBytes = append(bodyBytes, tmp[:n]...)
		if rerr != nil {
			break
		}
	}
	body := string(bodyBytes)
	if !strings.Contains(body, "location.hash") || !strings.Contains(body, "Authorization:'Bearer '+tok") {
		t.Fatalf("overlay missing #token= Bearer fetch support")
	}
}

func TestTelemetryRedactionAppliesToCachedAndQueuedNotices(t *testing.T) {
	cfg := defaultTelemetryConfig()
	cfg.RedactMessageBodies = false
	hub := newTelemetryHub(cfg)
	ch, ok := hub.Subscribe()
	if !ok {
		t.Fatal("subscribe failed")
	}
	defer hub.Unsubscribe(ch)
	notice := telemetryNotice{Active: true, Body: "Meet at the pier"}
	hub.Publish(telemetryEnvelope{Notice: notice}, time.Now())
	hub.SetRedactBodies(true)
	if got := hub.Latest().Notice.Body; got != "[redacted]" {
		t.Error("cached notice was not redacted immediately")
	}
	select {
	case env := <-ch:
		if env.Notice.Body != "[redacted]" {
			t.Error("unredacted notice left in stream queue")
		}
	default:
	}
}

func TestRejectedTelemetrySettingsLeaveFeedUnchanged(t *testing.T) {
	s := &relay{}
	s.initializeTelemetry(context.Background(), "pengvin", telemetryOptions{bindAddr: "127.0.0.1:0"})
	defer s.closeTelemetry()
	before := s.telemetryInfo()
	w := httptest.NewRecorder()
	s.changeTelemetry(w, httptest.NewRequest(http.MethodPost, "/telemetry?enabled=1&redact=0&webhook=bad", nil))
	if w.Code != http.StatusBadRequest || before != s.telemetryInfo() {
		t.Fatal("rejected settings changed the active feed configuration")
	}
	s.publishTelemetryEnv(telemetryEnvelope{Notice: telemetryNotice{Active: true, Body: "Example"}}, time.Now())
	if s.telemetry.hub.Latest().Notice.Body != "[redacted]" {
		t.Fatal("redaction changed")
	}
}
