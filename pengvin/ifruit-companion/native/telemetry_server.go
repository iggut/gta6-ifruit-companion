// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"bytes"
	"context"
	"crypto/subtle"
	"encoding/json"
	"errors"
	"io"
	"log"
	"net"
	"net/http"
	"net/netip"
	"net/url"
	"os"
	"strings"
	"sync"
	"time"
)

const (
	telemetryPollActiveInterval = 150 * time.Millisecond
	telemetryPollIdleInterval   = 1000 * time.Millisecond
	telemetryKeepaliveInterval  = 15 * time.Second
	telemetryWebhookTimeout     = 3 * time.Second
)

type telemetryOptions struct {
	enabled       bool
	bindAddr      string
	includeBodies bool
	token         string
	webhookURL    string
	flagSet       bool
}

type telemetryFileConfig struct {
	Enabled      bool   `json:"enabled"`
	BindAddr     string `json:"bindAddr,omitempty"`
	RedactBodies bool   `json:"redactBodies"`
	Token        string `json:"token,omitempty"`
	WebhookURL   string `json:"webhookUrl,omitempty"`
}

type telemetryInfo struct {
	Enabled       bool   `json:"enabled"`
	Active        bool   `json:"active"`
	Locked        bool   `json:"locked"`
	BindAddr      string `json:"bindAddr"`
	RedactBodies  bool   `json:"redactBodies"`
	Subscribers   int    `json:"subscribers"`
	Reason        string `json:"reason"`
	WebhookActive bool   `json:"webhookActive"`
	StreamURL     string `json:"streamUrl,omitempty"`
	SnapshotURL   string `json:"snapshotUrl,omitempty"`
	HAURL         string `json:"haUrl,omitempty"`
	OverlayURL    string `json:"overlayUrl,omitempty"`
}

type telemetryState struct {
	mu           sync.Mutex
	ctx          context.Context
	runner       string
	enabled      bool
	locked       bool
	bindAddr     string
	redactBodies bool
	token        string
	webhookURL   string
	reason       string
	hub          *telemetryHub
	ln           net.Listener
	srv          *http.Server
	runCtx       context.Context
	cancelRun    context.CancelFunc
	lastSnap     telemetryEnvelope
	hasLastSnap  bool
	webhookCh    chan telemetryWebhookEvent
}

type telemetryWebhookEvent struct {
	Event       string            `json:"event"`
	TimestampMs int64             `json:"timestamp_ms"`
	Runner      string            `json:"runner"`
	Telemetry   telemetryEnvelope `json:"telemetry"`
}

func telemetryConfigPath(configPath string) string {
	if configPath == "" {
		return ""
	}
	return configPath + ".telemetry"
}

func loadTelemetryFileConfig(configPath string) (telemetryFileConfig, bool) {
	p := telemetryConfigPath(configPath)
	if p == "" {
		return telemetryFileConfig{}, false
	}
	data, err := os.ReadFile(p)
	if err != nil {
		return telemetryFileConfig{}, false
	}
	var cfg telemetryFileConfig
	if json.Unmarshal(data, &cfg) != nil {
		return telemetryFileConfig{}, false
	}
	return cfg, true
}

func saveTelemetryFileConfig(configPath string, cfg telemetryFileConfig) error {
	p := telemetryConfigPath(configPath)
	if p == "" {
		return nil
	}
	data, err := json.Marshal(cfg)
	if err != nil {
		return err
	}
	return writeFileAtomic(p, data, 0o600)
}

func isLoopbackHost(host string) bool {
	if strings.EqualFold(host, "localhost") {
		return true
	}
	addr, err := netip.ParseAddr(host)
	return err == nil && addr.Unmap().IsLoopback()
}

func validateTelemetryBindAddr(addr, token string) (string, string) {
	addr = strings.TrimSpace(addr)
	if addr == "" {
		addr = defaultTelemetryConfig().BindAddr
	}
	host, port, err := net.SplitHostPort(addr)
	if err != nil || port == "" {
		return addr, "invalid_bind_addr"
	}
	ip, err := netip.ParseAddr(host)
	if err != nil {
		return addr, "invalid_bind_addr"
	}
	if !ip.Unmap().IsLoopback() && strings.TrimSpace(token) == "" {
		return addr, "token_required_for_non_loopback"
	}
	return addr, ""
}

func validateTelemetryWebhookURL(raw string) (string, error) {
	raw = strings.TrimSpace(raw)
	if raw == "" {
		return "", nil
	}
	u, err := url.Parse(raw)
	if err != nil || u.Host == "" {
		return "", errors.New("invalid webhook URL")
	}
	switch strings.ToLower(u.Scheme) {
	case "https":
		return u.String(), nil
	case "http":
		if isLoopbackHost(u.Hostname()) {
			return u.String(), nil
		}
		return "", errors.New("plaintext HTTP webhook allowed only for loopback")
	default:
		return "", errors.New("webhook URL must use https or loopback http")
	}
}

func mapTelemetryManeuver(turn string) string {
	switch strings.ToLower(strings.TrimSpace(turn)) {
	case "left":
		return "turn_left"
	case "right":
		return "turn_right"
	case "keep_left":
		return "keep_left"
	case "keep_right":
		return "keep_right"
	case "u_turn":
		return "u_turn"
	default:
		return cleanTelemetryText(turn, 40)
	}
}

func nonNegFloat(v any) (float64, bool) {
	f, ok := v.(float64)
	if !ok || f < 0 {
		return 0, false
	}
	return f, true
}

func anyFloat(v any) (float64, bool) {
	f, ok := v.(float64)
	return f, ok
}

func asString(v any) string {
	s, _ := v.(string)
	return s
}

func asMap(v any) map[string]any {
	m, _ := v.(map[string]any)
	return m
}

// ProjectStatusJSON converts a PengVIn/Vodka /api/status payload into a telemetryEnvelope.
// It never emits credentials, tokens, PINs, certs, or pairing codes.
func ProjectStatusJSON(raw []byte, runner string, now time.Time) (telemetryEnvelope, error) {
	var o map[string]any
	if err := json.Unmarshal(raw, &o); err != nil {
		return telemetryEnvelope{}, err
	}
	env := telemetryEnvelope{
		Schema:      telemetrySchemaV1,
		TimestampMs: now.UnixMilli(),
		Runner:      runner,
		Call:        telemetryCall{Phase: "idle"},
	}

	// Driving telemetry (matches CompanionClient.java semantics).
	if nav := asMap(o["drive"]); nav != nil {
		vehicle, _ := nav["vehicle"].(bool)
		rem, hasRem := anyFloat(nav["remaining_ms"])
		if vehicle && (!hasRem || rem > 0) {
			env.Driving.Active = true
			if v, ok := nonNegFloat(nav["vehicle_mps"]); ok && v <= 150 {
				env.Driving.SpeedKPH = v * 3.6
			} else if g, ok := nonNegFloat(nav["ground_mps"]); ok && g <= 120 {
				env.Driving.SpeedKPH = g * 3.6
			}
			if b, ok := anyFloat(nav["bearing"]); ok {
				env.Driving.HeadingDeg = b
			}
			if r, ok := nonNegFloat(nav["road_m"]); ok && r >= 5 && r < 100000 {
				env.Driving.ETAMeters = int(r)
			} else if d, ok := nonNegFloat(nav["distance"]); ok && d < 100000 {
				env.Driving.ETAMeters = int(d)
			}
			env.Driving.Maneuver = mapTelemetryManeuver(asString(nav["turn"]))
		}
	}

	// Call priority: story_call > phone_call > game_call.
	if sc := asMap(o["story_call"]); sc != nil {
		phase := asString(sc["phase"])
		if phase == "" {
			phase = "ringing"
		}
		env.Call = telemetryCall{Active: true, Phase: phase, Caller: asString(sc["name"])}
	} else if pc := asMap(o["phone_call"]); pc != nil {
		phase := asString(pc["phase"])
		if phase == "" {
			phase = "ringing"
		}
		env.Call = telemetryCall{Active: true, Phase: phase, Caller: asString(pc["name"])}
	} else if gc := asMap(o["game_call"]); gc != nil {
		env.Call = telemetryCall{Active: true, Phase: "ringing", Caller: asString(gc["name"])}
	}

	// Offer telemetry.
	if off := asMap(o["phone_offer"]); off != nil {
		title := strings.TrimSpace(asString(off["app"]))
		name := strings.TrimSpace(asString(off["name"]))
		if title == "" {
			title = name
		} else if name != "" {
			title = title + ": " + name
		}
		env.Offer.Active = true
		env.Offer.Title = title
		if rem, ok := nonNegFloat(off["remaining_ms"]); ok {
			env.Offer.ExpiresMs = now.UnixMilli() + int64(rem)
		}
	}

	// Notice priority: notice (non-call) > last game_messages item > game_message.
	var picked map[string]any
	if n := asMap(o["notice"]); n != nil && asString(n["kind"]) != "call" {
		picked = n
	} else if arr, ok := o["game_messages"].([]any); ok && len(arr) > 0 {
		for i := len(arr) - 1; i >= 0; i-- {
			if m := asMap(arr[i]); m != nil && asString(m["kind"]) != "call" {
				picked = m
				break
			}
		}
	}
	if picked == nil {
		if m := asMap(o["game_message"]); m != nil && asString(m["kind"]) != "call" {
			picked = m
		}
	}
	if picked != nil {
		source := asString(picked["sender"])
		if source == "" {
			source = asString(picked["name"])
		}
		body := asString(picked["message"])
		if body == "" {
			body = asString(picked["body"])
		}
		if source != "" || body != "" {
			env.Notice = telemetryNotice{Active: true, Source: source, Body: body}
		}
	}

	// Radio metadata.
	if radio := asMap(o["radio"]); radio != nil {
		env.Radio = telemetryRadio{
			Station: asString(radio["station"]),
			Genre:   asString(radio["genre"]),
		}
	}
	return env, nil
}

func detectTelemetryTransitions(prev, cur telemetryEnvelope) []string {
	var events []string
	if !prev.Call.Active && cur.Call.Active {
		if cur.Call.Phase == "connected" {
			events = append(events, "call_connected")
		} else {
			events = append(events, "call_ringing")
		}
	} else if prev.Call.Active && cur.Call.Active && prev.Call.Phase != cur.Call.Phase {
		if cur.Call.Phase == "connected" {
			events = append(events, "call_connected")
		} else if cur.Call.Phase == "ringing" {
			events = append(events, "call_ringing")
		}
	} else if prev.Call.Active && !cur.Call.Active {
		events = append(events, "call_ended")
	}

	if !prev.Offer.Active && cur.Offer.Active {
		events = append(events, "offer_started")
	} else if prev.Offer.Active && !cur.Offer.Active {
		events = append(events, "offer_ended")
	}

	if !prev.Driving.Active && cur.Driving.Active {
		events = append(events, "driving_started")
	} else if prev.Driving.Active && !cur.Driving.Active {
		events = append(events, "driving_ended")
	}

	if cur.Notice.Active && (!prev.Notice.Active || prev.Notice.Source != cur.Notice.Source || prev.Notice.Body != cur.Notice.Body) {
		events = append(events, "notice_received")
	}
	return events
}

func (s *relay) initializeTelemetry(ctx context.Context, runner string, opts telemetryOptions) {
	cfg := defaultTelemetryConfig()
	enabled := opts.enabled
	bindAddr := opts.bindAddr
	if bindAddr == "" {
		bindAddr = cfg.BindAddr
	}
	redactBodies := !opts.includeBodies
	token := strings.TrimSpace(opts.token)
	webhookURL := strings.TrimSpace(opts.webhookURL)

	if saved, ok := loadTelemetryFileConfig(s.configPath); ok && !opts.flagSet {
		enabled = saved.Enabled
		if saved.BindAddr != "" {
			bindAddr = saved.BindAddr
		}
		redactBodies = saved.RedactBodies
		if token == "" {
			token = strings.TrimSpace(saved.Token)
		}
		if webhookURL == "" {
			webhookURL = strings.TrimSpace(saved.WebhookURL)
		}
	}

	if webhookURL != "" {
		if valid, err := validateTelemetryWebhookURL(webhookURL); err == nil {
			webhookURL = valid
		} else {
			log.Printf("Telemetry webhook disabled (%v)", err)
			webhookURL = ""
		}
	}

	cfg.Enabled = enabled
	cfg.BindAddr = bindAddr
	cfg.RedactMessageBodies = redactBodies

	st := &s.telemetry
	st.mu.Lock()
	st.ctx = ctx
	st.runner = runner
	st.enabled = enabled
	st.bindAddr = bindAddr
	st.redactBodies = redactBodies
	st.token = token
	st.webhookURL = webhookURL
	st.hub = newTelemetryHub(cfg)
	st.reason = "disabled"
	if enabled {
		s.startTelemetryLocked()
	}
	st.mu.Unlock()
}

func (s *relay) closeTelemetry() {
	st := &s.telemetry
	st.mu.Lock()
	defer st.mu.Unlock()
	s.stopTelemetryLocked()
}

func (s *relay) stopTelemetryLocked() {
	if st := &s.telemetry; st.cancelRun != nil {
		st.cancelRun()
		st.cancelRun = nil
	}
	s.telemetry.runCtx = nil
	if s.telemetry.srv != nil {
		_ = s.telemetry.srv.Close()
		s.telemetry.srv = nil
	}
	if s.telemetry.ln != nil {
		_ = s.telemetry.ln.Close()
		s.telemetry.ln = nil
	}
	// Do not close webhookCh here: concurrent publishers may hold a copy of ch
	// after releasing st.mu. runTelemetryWebhook exits via runCtx cancellation.
	s.telemetry.webhookCh = nil
	if !s.telemetry.enabled {
		s.telemetry.reason = "disabled"
	}
}

func (s *relay) startTelemetryLocked() {
	st := &s.telemetry
	s.stopTelemetryLocked()
	addr, reason := validateTelemetryBindAddr(st.bindAddr, st.token)
	if reason != "" {
		st.reason = reason
		log.Printf("Telemetry feed not started: %s (%s)", reason, addr)
		return
	}
	ln, err := net.Listen("tcp", addr)
	if err != nil {
		st.reason = "bind_failed"
		log.Printf("Telemetry feed bind failed on %s: %v", addr, err)
		return
	}
	st.bindAddr = ln.Addr().String()

	baseCtx := st.ctx
	if baseCtx == nil {
		baseCtx = context.Background()
	}
	runCtx, cancel := context.WithCancel(baseCtx)
	st.runCtx = runCtx
	st.cancelRun = cancel
	st.ln = ln
	st.reason = "active"

	if st.webhookURL != "" {
		ch := make(chan telemetryWebhookEvent, 8)
		st.webhookCh = ch
		go s.runTelemetryWebhook(runCtx, st.webhookURL, st.token, ch)
	}

	mux := http.NewServeMux()
	mux.HandleFunc("/", s.serveTelemetry)
	srv := &http.Server{Handler: mux, ReadHeaderTimeout: 5 * time.Second}
	st.srv = srv

	go func() {
		if err := srv.Serve(ln); err != nil && !errors.Is(err, http.ErrServerClosed) {
			log.Printf("Telemetry server stopped: %v", err)
		}
	}()
	go s.runTelemetryPoller(runCtx)
	log.Printf("Local read-only telemetry feed listening on http://%s/telemetry/v1/stream", st.bindAddr)
}

func (s *relay) telemetryInfo() telemetryInfo {
	st := &s.telemetry
	st.mu.Lock()
	defer st.mu.Unlock()
	active := st.ln != nil && st.srv != nil
	subs := 0
	if st.hub != nil {
		subs = st.hub.SubscriberCount()
	}
	info := telemetryInfo{
		Enabled:       st.enabled,
		Active:        active,
		Locked:        st.locked,
		BindAddr:      st.bindAddr,
		RedactBodies:  st.redactBodies,
		Subscribers:   subs,
		Reason:        st.reason,
		WebhookActive: active && st.webhookURL != "",
	}
	if active {
		base := "http://" + st.bindAddr
		info.StreamURL = base + "/telemetry/v1/stream"
		info.SnapshotURL = base + "/telemetry/v1/snapshot"
		info.HAURL = base + "/telemetry/v1/home-assistant"
		info.OverlayURL = base + "/telemetry/v1/overlay"
	}
	return info
}

func (s *relay) changeTelemetry(w http.ResponseWriter, r *http.Request) {
	q := r.URL.Query()
	st := &s.telemetry
	st.mu.Lock()
	cfg := telemetryFileConfig{
		Enabled: st.enabled, BindAddr: st.bindAddr, RedactBodies: st.redactBodies,
		Token: st.token, WebhookURL: st.webhookURL,
	}
	if en := q.Get("enabled"); en != "" {
		cfg.Enabled = en == "1" || strings.EqualFold(en, "true")
	}
	if rb := q.Get("redact"); rb != "" {
		cfg.RedactBodies = rb == "1" || strings.EqualFold(rb, "true")
	}
	if addr := strings.TrimSpace(q.Get("addr")); addr != "" {
		cfg.BindAddr = addr
	}
	if q.Has("webhook") {
		valid, err := validateTelemetryWebhookURL(q.Get("webhook"))
		if err != nil {
			st.mu.Unlock()
			http.Error(w, err.Error(), http.StatusBadRequest)
			return
		}
		cfg.WebhookURL = valid
	}
	if _, reason := validateTelemetryBindAddr(cfg.BindAddr, cfg.Token); cfg.Enabled && reason != "" {
		st.mu.Unlock()
		http.Error(w, reason, http.StatusBadRequest)
		return
	}
	// Commit only a complete, validated update. Serialize persistence with toggles.
	if err := saveTelemetryFileConfig(s.configPath, cfg); err != nil {
		st.mu.Unlock()
		http.Error(w, "could not save telemetry setting", http.StatusServiceUnavailable)
		return
	}
	st.enabled, st.bindAddr, st.webhookURL = cfg.Enabled, cfg.BindAddr, cfg.WebhookURL
	st.redactBodies = cfg.RedactBodies
	if st.hub != nil {
		st.hub.SetRedactBodies(st.redactBodies)
	}
	if st.redactBodies && st.hasLastSnap {
		st.lastSnap = SanitizeTelemetry(st.lastSnap, true)
	}
	if st.enabled {
		s.startTelemetryLocked()
	} else {
		s.stopTelemetryLocked()
	}
	st.mu.Unlock()
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(s.telemetryInfo())
}

func (s *relay) telemetryAuthorized(r *http.Request) bool {
	s.telemetry.mu.Lock()
	tok := s.telemetry.token
	s.telemetry.mu.Unlock()
	if tok == "" {
		return true
	}
	want := []byte("Bearer " + tok)
	got := []byte(r.Header.Get("Authorization"))
	return subtle.ConstantTimeCompare(got, want) == 1
}

func (s *relay) setTelemetryHeaders(w http.ResponseWriter) {
	h := w.Header()
	h.Set("Cache-Control", "no-store")
	h.Set("Referrer-Policy", "no-referrer")
	h.Set("X-Content-Type-Options", "nosniff")
}

func (s *relay) serveTelemetry(w http.ResponseWriter, r *http.Request) {
	s.setTelemetryHeaders(w)
	if r.Method != http.MethodGet {
		w.Header().Set("Allow", "GET")
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
		return
	}
	switch r.URL.Path {
	case "/telemetry/v1/overlay":
		w.Header().Set("Content-Type", "text/html; charset=utf-8")
		w.Header().Set("Content-Security-Policy", "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; frame-ancestors *")
		_, _ = io.WriteString(w, telemetryOverlayHTML)
		return
	case "/telemetry/v1/snapshot":
		if !s.telemetryAuthorized(r) {
			http.Error(w, "unauthorized", http.StatusUnauthorized)
			return
		}
		env := s.freshTelemetrySnapshot(r.Context())
		w.Header().Set("Content-Type", "application/json")
		_ = json.NewEncoder(w).Encode(env)
		return
	case "/telemetry/v1/home-assistant":
		if !s.telemetryAuthorized(r) {
			http.Error(w, "unauthorized", http.StatusUnauthorized)
			return
		}
		env := s.freshTelemetrySnapshot(r.Context())
		body, err := FormatHomeAssistantPayload(env)
		if err != nil {
			http.Error(w, "encode failed", http.StatusInternalServerError)
			return
		}
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write(body)
		return
	case "/telemetry/v1/stream":
		if !s.telemetryAuthorized(r) {
			http.Error(w, "unauthorized", http.StatusUnauthorized)
			return
		}
		s.serveTelemetrySSE(w, r)
		return
	default:
		http.NotFound(w, r)
	}
}

func (s *relay) serveTelemetrySSE(w http.ResponseWriter, r *http.Request) {
	flusher, ok := w.(http.Flusher)
	if !ok {
		http.Error(w, "streaming unsupported", http.StatusInternalServerError)
		return
	}
	ch, ok := s.telemetry.hub.Subscribe()
	if !ok {
		http.Error(w, "too many subscribers", http.StatusServiceUnavailable)
		return
	}
	defer s.telemetry.hub.Unsubscribe(ch)

	h := w.Header()
	h.Set("Content-Type", "text/event-stream")
	h.Set("Connection", "keep-alive")
	h.Set("X-Accel-Buffering", "no")

	// Push latest snapshot immediately.
	if frame, err := FormatSSE(s.freshTelemetrySnapshot(r.Context())); err == nil {
		_, _ = w.Write(frame)
		flusher.Flush()
	}

	keepalive := time.NewTicker(telemetryKeepaliveInterval)
	defer keepalive.Stop()
	for {
		select {
		case <-r.Context().Done():
			return
		case env, open := <-ch:
			if !open {
				return
			}
			frame, err := FormatSSE(env)
			if err != nil {
				continue
			}
			if _, err := w.Write(frame); err != nil {
				return
			}
			flusher.Flush()
		case <-keepalive.C:
			if _, err := io.WriteString(w, ": keepalive\n\n"); err != nil {
				return
			}
			flusher.Flush()
		}
	}
}

func (s *relay) freshTelemetrySnapshot(ctx context.Context) telemetryEnvelope {
	st := &s.telemetry
	st.mu.Lock()
	hub := st.hub
	runner := st.runner
	redact := st.redactBodies
	st.mu.Unlock()
	if hub == nil {
		return SanitizeTelemetry(telemetryEnvelope{Runner: runner}, true)
	}
	last := hub.LastPublishTime()
	if last.IsZero() || time.Since(last) > 250*time.Millisecond {
		if env, ok := s.pollUpstreamStatus(ctx); ok {
			s.publishTelemetryEnv(env, time.Now())
		}
	}
	cur := hub.Latest()
	if cur.Schema == "" {
		return SanitizeTelemetry(telemetryEnvelope{Runner: runner}, redact)
	}
	return cur
}

func (s *relay) pollUpstreamStatus(ctx context.Context) (telemetryEnvelope, bool) {
	if s.proxy == nil || s.proxy.Transport == nil {
		return telemetryEnvelope{}, false
	}
	s.telemetry.mu.Lock()
	runner := s.telemetry.runner
	s.telemetry.mu.Unlock()
	pctx, cancel := context.WithTimeout(ctx, 1500*time.Millisecond)
	defer cancel()
	req, err := http.NewRequestWithContext(pctx, http.MethodGet, "http://game/api/status", nil)
	if err != nil {
		return telemetryEnvelope{}, false
	}
	req.Header.Set("Authorization", "Bearer "+s.creds.Token+":"+s.creds.PIN)
	resp, err := s.proxy.Transport.RoundTrip(req)
	if err != nil {
		return telemetryEnvelope{}, false
	}
	defer resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		return telemetryEnvelope{}, false
	}
	body, err := io.ReadAll(io.LimitReader(resp.Body, 1<<20))
	if err != nil {
		return telemetryEnvelope{}, false
	}
	env, err := ProjectStatusJSON(body, runner, time.Now())
	if err != nil {
		return telemetryEnvelope{}, false
	}
	return env, true
}

func (s *relay) publishTelemetryEnv(env telemetryEnvelope, now time.Time) {
	st := &s.telemetry
	st.mu.Lock()
	hub := st.hub
	if hub == nil || !hub.Publish(env, now) {
		st.mu.Unlock()
		return
	}
	sanitized := hub.Latest()
	var events []string
	if st.hasLastSnap {
		events = detectTelemetryTransitions(st.lastSnap, sanitized)
	}
	st.lastSnap = sanitized
	st.hasLastSnap = true
	ch := st.webhookCh
	rctx := st.runCtx
	st.mu.Unlock()

	if ch != nil && rctx != nil && len(events) > 0 {
		for _, ev := range events {
			payload := telemetryWebhookEvent{
				Event:       ev,
				TimestampMs: now.UnixMilli(),
				Runner:      sanitized.Runner,
				Telemetry:   sanitized,
			}
			select {
			case <-rctx.Done():
				return
			case ch <- payload:
			default:
				select {
				case <-rctx.Done():
					return
				case <-ch:
				default:
				}
				select {
				case <-rctx.Done():
					return
				case ch <- payload:
				default:
				}
			}
		}
	}
}

func (s *relay) runTelemetryPoller(ctx context.Context) {
	for {
		s.telemetry.mu.Lock()
		hub := s.telemetry.hub
		s.telemetry.mu.Unlock()
		interval := telemetryPollIdleInterval
		if hub != nil && hub.SubscriberCount() > 0 {
			interval = telemetryPollActiveInterval
		}
		timer := time.NewTimer(interval)
		select {
		case <-ctx.Done():
			timer.Stop()
			return
		case <-timer.C:
			if env, ok := s.pollUpstreamStatus(ctx); ok {
				s.publishTelemetryEnv(env, time.Now())
			}
		}
	}
}

func (s *relay) runTelemetryWebhook(ctx context.Context, target, token string, ch <-chan telemetryWebhookEvent) {
	client := &http.Client{Timeout: telemetryWebhookTimeout}
	for {
		select {
		case <-ctx.Done():
			return
		case ev, open := <-ch:
			if !open {
				return
			}
			data, err := json.Marshal(ev)
			if err != nil {
				continue
			}
			rctx, cancel := context.WithTimeout(ctx, telemetryWebhookTimeout)
			req, err := http.NewRequestWithContext(rctx, http.MethodPost, target, bytes.NewReader(data))
			if err != nil {
				cancel()
				continue
			}
			req.Header.Set("Content-Type", "application/json")
			if token != "" {
				req.Header.Set("Authorization", "Bearer "+token)
			}
			resp, err := client.Do(req)
			if err == nil && resp != nil {
				_, _ = io.Copy(io.Discard, resp.Body)
				_ = resp.Body.Close()
			}
			cancel()
		}
	}
}

const telemetryOverlayHTML = `<!doctype html>
<html lang="en"><meta charset="utf-8"><title>iFruit Telemetry Overlay</title>
<style>
*{box-sizing:border-box}body{margin:0;padding:18px;background:transparent;color:#f4f7ff;font:600 16px/1.35 system-ui,-apple-system,sans-serif;text-shadow:0 2px 10px rgba(0,0,0,.75)}
.card{display:inline-flex;flex-direction:column;gap:8px;min-width:240px;padding:14px 18px;border-radius:16px;background:rgba(12,16,28,.78);border:1px solid rgba(119,233,219,.35);backdrop-filter:blur(8px)}
.row{display:flex;align-items:baseline;gap:12px}.speed{font-size:40px;line-height:1;font-variant-numeric:tabular-nums;color:#77e9db}.unit{font-size:14px;color:#b6c4d6}
.meta{font-size:14px;color:#e5f1ff}.pill{display:inline-block;padding:3px 10px;border-radius:999px;background:#26374b;color:#ffcaab;font-size:13px}.pill[hidden]{display:none}
</style>
<div class="card">
<div class="row"><span class="speed" id="speed">--</span><span class="unit">km/h</span><span class="meta" id="eta"></span></div>
<div class="meta" id="maneuver">Standby</div>
<div class="pill" id="call" hidden></div>
<div class="pill" id="offer" hidden></div>
<div class="pill" id="notice" hidden></div>
<div class="meta" id="radio" hidden></div>
</div>
<script>
const el=id=>document.getElementById(id);
const labels={turn_left:'Turn left',turn_right:'Turn right',keep_left:'Keep left',keep_right:'Keep right',u_turn:'U-turn'};
function render(d){
 const dr=d.driving||{};
 el('speed').textContent=dr.active?Math.round(dr.speed_kph||0):'--';
 el('eta').textContent=dr.active&&dr.eta_m>0?(dr.eta_m>=1000?(dr.eta_m/1000).toFixed(1)+' km':dr.eta_m+' m'):'';
 el('maneuver').textContent=dr.active?(labels[dr.maneuver]||'Driving'):'Standby';
 const c=d.call||{};el('call').hidden=!c.active;el('call').textContent=c.active?((c.phase||'Call')+(c.caller?' · '+c.caller:'')):'';
 const o=d.offer||{};el('offer').hidden=!o.active;el('offer').textContent=o.active?('Offer · '+(o.title||'Active')):'';
 const n=d.notice||{};el('notice').hidden=!n.active;el('notice').textContent=n.active?((n.source||'Notice')+(n.body?' · '+n.body:'')):'';
 const r=d.radio||{};el('radio').hidden=!r.station;el('radio').textContent=r.station?('♪ '+r.station+(r.genre?' · '+r.genre:'')):'';
}
const tok=new URLSearchParams(location.hash.slice(1)).get('token')||'';
async function streamWithBearer(){
 while(true){
  try{
   const res=await fetch('/telemetry/v1/stream',{headers:{Authorization:'Bearer '+tok},cache:'no-store'});
   if(!res.ok||!res.body)throw new Error('HTTP '+res.status);
   const reader=res.body.getReader(),dec=new TextDecoder();let buf='';
   while(true){
    const {done,value}=await reader.read();if(done)break;
    buf+=dec.decode(value,{stream:true});
    const parts=buf.split('\n\n');buf=parts.pop()||'';
    for(const part of parts){
     for(const line of part.split('\n')){
      if(line.startsWith('data: ')){try{render(JSON.parse(line.slice(6)));}catch{}}
     }
    }
   }
  }catch{}
  await new Promise(r=>setTimeout(r,1500));
 }
}
if(tok){streamWithBearer();}else{const es=new EventSource('/telemetry/v1/stream');es.addEventListener('telemetry',e=>{try{render(JSON.parse(e.data));}catch{}});}
</script></html>`
