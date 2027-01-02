// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"encoding/json"
	"math"
	"strings"
	"sync"
	"time"
)

const telemetrySchemaV1 = "ifruit.telemetry.v1"

type telemetryConfig struct {
	Enabled             bool
	BindAddr            string
	RedactMessageBodies bool
	MinInterval         time.Duration
	MaxSubscribers      int
}

func defaultTelemetryConfig() telemetryConfig {
	return telemetryConfig{
		Enabled:             false,
		BindAddr:            "127.0.0.1:8771",
		RedactMessageBodies: true,
		MinInterval:         100 * time.Millisecond,
		MaxSubscribers:      16,
	}
}

type telemetryDriving struct {
	Active     bool    `json:"active"`
	SpeedKPH   float64 `json:"speed_kph"`
	HeadingDeg float64 `json:"heading_deg"`
	ETAMeters  int     `json:"eta_m"`
	Maneuver   string  `json:"maneuver,omitempty"`
}

type telemetryCall struct {
	Active bool   `json:"active"`
	Phase  string `json:"phase"`
	Caller string `json:"caller,omitempty"`
}

type telemetryOffer struct {
	Active    bool   `json:"active"`
	ExpiresMs int64  `json:"expires_ms,omitempty"`
	Title     string `json:"title,omitempty"`
}

type telemetryNotice struct {
	Active bool   `json:"active"`
	Source string `json:"source,omitempty"`
	Body   string `json:"body,omitempty"`
}

type telemetryRadio struct {
	Station string `json:"station,omitempty"`
	Genre   string `json:"genre,omitempty"`
}

type telemetryEnvelope struct {
	Schema      string           `json:"schema"`
	Seq         uint64           `json:"seq"`
	TimestampMs int64            `json:"timestamp_ms"`
	Runner      string           `json:"runner"`
	Driving     telemetryDriving `json:"driving"`
	Call        telemetryCall    `json:"call"`
	Offer       telemetryOffer   `json:"offer"`
	Notice      telemetryNotice  `json:"notice"`
	Radio       telemetryRadio   `json:"radio"`
}

func cleanTelemetryText(s string, maxLen int) string {
	var b strings.Builder
	for _, r := range strings.TrimSpace(s) {
		if r < 0x20 || r == 0x7f {
			continue
		}
		b.WriteRune(r)
		if b.Len() >= maxLen {
			break
		}
	}
	return b.String()
}

// SanitizeTelemetry enforces schema, clamps numeric bounds, and redacts message bodies.
func SanitizeTelemetry(in telemetryEnvelope, redactBodies bool) telemetryEnvelope {
	out := in
	out.Schema = telemetrySchemaV1
	switch out.Runner {
	case "pengvin", "vodka", "unknown":
	default:
		out.Runner = "unknown"
	}
	if out.Driving.SpeedKPH < 0 {
		out.Driving.SpeedKPH = 0
	} else if out.Driving.SpeedKPH > 600 {
		out.Driving.SpeedKPH = 600
	}
	heading := math.Mod(out.Driving.HeadingDeg, 360)
	if math.IsNaN(heading) {
		heading = 0
	} else if heading < 0 {
		heading += 360
	}
	out.Driving.HeadingDeg = heading
	if out.Driving.ETAMeters < 0 {
		out.Driving.ETAMeters = 0
	}
	out.Driving.Maneuver = cleanTelemetryText(out.Driving.Maneuver, 40)
	out.Call.Phase = cleanTelemetryText(out.Call.Phase, 24)
	if out.Call.Phase == "" {
		out.Call.Phase = "idle"
	}
	out.Call.Caller = cleanTelemetryText(out.Call.Caller, 80)
	out.Offer.Title = cleanTelemetryText(out.Offer.Title, 80)
	out.Notice.Source = cleanTelemetryText(out.Notice.Source, 80)
	if redactBodies && out.Notice.Body != "" {
		out.Notice.Body = "[redacted]"
	} else {
		out.Notice.Body = cleanTelemetryText(out.Notice.Body, 240)
	}
	out.Radio.Station = cleanTelemetryText(out.Radio.Station, 80)
	out.Radio.Genre = cleanTelemetryText(out.Radio.Genre, 40)
	return out
}

// FormatSSE renders a single Server-Sent Events frame.
func FormatSSE(env telemetryEnvelope) ([]byte, error) {
	data, err := json.Marshal(env)
	if err != nil {
		return nil, err
	}
	out := make([]byte, 0, len(data)+32)
	out = append(out, "event: telemetry\ndata: "...)
	out = append(out, data...)
	out = append(out, "\n\n"...)
	return out, nil
}

// FormatHomeAssistantPayload maps telemetry onto a Home Assistant sensor state + attributes JSON.
func FormatHomeAssistantPayload(env telemetryEnvelope) ([]byte, error) {
	state := "standby"
	switch {
	case env.Call.Active:
		state = "in_call"
	case env.Offer.Active:
		state = "offer"
	case env.Driving.Active:
		state = "driving"
	}
	payload := map[string]any{
		"state": state,
		"attributes": map[string]any{
			"schema":      telemetrySchemaV1,
			"runner":      env.Runner,
			"speed_kph":   env.Driving.SpeedKPH,
			"heading_deg": env.Driving.HeadingDeg,
			"eta_m":       env.Driving.ETAMeters,
			"maneuver":    env.Driving.Maneuver,
			"call_phase":  env.Call.Phase,
			"station":     env.Radio.Station,
		},
	}
	return json.Marshal(payload)
}

type telemetryHub struct {
	mu      sync.Mutex
	cfg     telemetryConfig
	seq     uint64
	lastPub time.Time
	latest  telemetryEnvelope
	subs    map[chan telemetryEnvelope]struct{}
}

func newTelemetryHub(cfg telemetryConfig) *telemetryHub {
	if cfg.MaxSubscribers <= 0 {
		cfg.MaxSubscribers = 16
	}
	if cfg.MinInterval < 0 {
		cfg.MinInterval = 0
	}
	return &telemetryHub{
		cfg:  cfg,
		subs: make(map[chan telemetryEnvelope]struct{}),
	}
}

func (h *telemetryHub) Subscribe() (<-chan telemetryEnvelope, bool) {
	h.mu.Lock()
	defer h.mu.Unlock()
	if len(h.subs) >= h.cfg.MaxSubscribers {
		return nil, false
	}
	ch := make(chan telemetryEnvelope, 4)
	h.subs[ch] = struct{}{}
	return ch, true
}

func (h *telemetryHub) Unsubscribe(ch <-chan telemetryEnvelope) {
	h.mu.Lock()
	defer h.mu.Unlock()
	for sub := range h.subs {
		if sub == ch {
			delete(h.subs, sub)
			close(sub)
			break
		}
	}
}

func (h *telemetryHub) Latest() telemetryEnvelope {
	h.mu.Lock()
	defer h.mu.Unlock()
	return h.latest
}

func (h *telemetryHub) SubscriberCount() int {
	h.mu.Lock()
	defer h.mu.Unlock()
	return len(h.subs)
}

func (h *telemetryHub) SetRedactBodies(redact bool) {
	h.mu.Lock()
	defer h.mu.Unlock()
	if redact && !h.cfg.RedactMessageBodies && h.latest.Schema != "" {
		// The next snapshot or SSE subscription may arrive before another poll.
		h.latest = SanitizeTelemetry(h.latest, true)
		for ch := range h.subs {
			// Only the hub can publish or close a subscription under this lock.
		drain:
			for {
				select {
				case <-ch:
				default:
					break drain
				}
			}
			ch <- h.latest
		}
	}
	h.cfg.RedactMessageBodies = redact
}

func (h *telemetryHub) LastPublishTime() time.Time {
	h.mu.Lock()
	defer h.mu.Unlock()
	return h.lastPub
}

// Publish is non-blocking and enforces rate-limiting plus slow-consumer drop-oldest.
func (h *telemetryHub) Publish(env telemetryEnvelope, now time.Time) bool {
	h.mu.Lock()
	defer h.mu.Unlock()
	if !h.lastPub.IsZero() && now.Sub(h.lastPub) < h.cfg.MinInterval {
		return false
	}
	h.seq++
	sanitized := SanitizeTelemetry(env, h.cfg.RedactMessageBodies)
	sanitized.Seq = h.seq
	sanitized.TimestampMs = now.UnixMilli()
	h.lastPub = now
	h.latest = sanitized
	for ch := range h.subs {
		select {
		case ch <- sanitized:
		default:
			select {
			case <-ch:
			default:
			}
			select {
			case ch <- sanitized:
			default:
			}
		}
	}
	return true
}
