# P5 — Open Telemetry & Automation Feed (SSE / WS / Webhook / Home Assistant)

**Rank:** 5 of 8 (Medium-High Impact) · **Effort / Risk:** Low-Medium / Low · **Status:** Scaffolded

## 1. Goal, Impact & Prior Art
Companion already extracts the hardest telemetry in the entire GTA VI PC ecosystem — vehicle speed, heading, route/waypoint distance & turns, incoming/active calls, mod alerts, timed offers, and `ViceDrive` radio metadata — yet keeps it private to its own Android/iOS/web clients. Publishing a small, **opt-in, read-only** local telemetry feed immediately unlocks **OBS stream overlays**, **Home Assistant / Hue / WLED ambient lighting**, **SimHub dashboards & bass shakers**, and direct interoperability with **`scymicX`’s *iFruit Companion: Home Assistant*** mod.

- **Prior art:** **SimHub** (shared-memory/HTTP/WS telemetry fan-out), **`Funbit/ets2-telemetry-server` & `Nethercap/truck-companion`** (browser-friendly JSON telemetry feeds), **`EDCD/EDDI`** (event stream driving TTS/automation), **`richardvinger/f1-25-telemetry-for-home-assistant`** (game telemetry mapped directly to Home Assistant sensors), **`scymicX` *iFruit Companion: Home Assistant***.
- **Why ranked #5:** Tiny implementation cost in Go, zero risk to game rendering or input safety, and multiplies Companion’s value for streamers, sim rigs, and smart-home tinkerers.

## 2. v1.1.0 Baseline in This Repo
- **Go relay:** `pengvin/ifruit-companion/native/relay.go` already proxies authenticated `/api/status` and `/api/ws` snapshots. `native/devices.go` manages paired devices; no read-only external telemetry endpoint exists.
- **Rust host:** `src/server.rs` (`status_json()`) and `src/handset.rs` already assemble driving, call, offer, and notice snapshots. `src/mod_cards.rs` reads `vicedrive/stations.json`.

## 3. Architecture, Wire & API Contracts

### Strict opt-in & loopback-first defaults
- **Default:** `Enabled = false` (completely off until enabled in desktop setup or `--telemetry`).
- **Default bind:** `127.0.0.1:8771` (localhost only; explicit flag + read-only token required if bound to LAN).
- **Read-only:** Zero control/input endpoints exposed on this listener.
- **Privacy redaction:** `RedactMessageBodies = true` by default — emits caller/mod metadata and event kind without private message body text unless explicitly opted in. **Never** emits auth tokens, pairing codes, PINs, or `cert_fp` secrets.

### Envelope Schema (`ifruit.telemetry.v1`)
```json
{
  "schema": "ifruit.telemetry.v1",
  "seq": 42,
  "timestamp_ms": 1798829912345,
  "runner": "pengvin",
  "driving": { "active": true, "speed_kph": 92.5, "heading_deg": 184.0, "eta_m": 640, "maneuver": "turn_right" },
  "call": { "active": false, "phase": "idle", "caller": "" },
  "offer": { "active": false, "expires_ms": 0, "title": "" },
  "notice": { "active": true, "source": "The Contractor", "body": "[redacted]" },
  "radio": { "station": "ViceDrive Night", "genre": "Synthwave" }
}
```

### Delivery formats
- `GET /telemetry/v1/stream` — Server-Sent Events (`text/event-stream`) pushed at max `10 Hz` (configurable `MinInterval`, default `100 ms`).
- `GET /telemetry/v1/snapshot` — latest JSON envelope (`application/json`).
- **Home Assistant helper:** `FormatHomeAssistantPayload(env)` formats `{ "state": "driving|in_call|offer|standby", "attributes": { ... } }` ready for HA REST/MQTT integration or webhooks.
- **Backpressure:** Bounded per-subscriber channel (capacity 4); slow consumers drop oldest unread snapshot so game/relay threads **never** block.

## 4. Scaffolding Already Provided
- `pengvin/ifruit-companion/native/telemetry.go` + `telemetry_test.go`
  - `telemetryConfig` (`defaultTelemetryConfig()`), `telemetryEnvelope`, `telemetryDriving`, `telemetryCall`, `telemetryOffer`, `telemetryNotice`, `telemetryRadio`
  - `SanitizeTelemetry(env, redactBodies)` — strips forbidden fields, clamps numeric ranges, enforces body redaction
  - `telemetryHub` — race-safe non-blocking pub/sub with rate-limiting (`MinInterval`), bounded `MaxSubscribers`, drop-oldest queue
  - `FormatSSE(env)` and `FormatHomeAssistantPayload(env)`
  - Tests: opt-in default, redaction, rate-limiting, slow-consumer non-blocking drop-oldest, SSE framing, HA payload formatting (passes `go test -race`).

## 5. Ordered Implementation Plan for Resuming Agents
1. **Desktop setup & CLI flags (`native/main.go` + `relay.go`):**
   - Add `--telemetry` (bool, default `false`), `--telemetry-addr` (default `127.0.0.1:8771`), and `--telemetry-include-bodies` (bool, default `false`).
   - Add a **Local telemetry feed** toggle card in `native/assets/desktop.html` (showing copyable SSE URL + warning if user widens bind address beyond loopback).
2. **Bridge status snapshots into `telemetryHub` (`native/telemetry_server.go`):**
   - Project incoming host `/api/status` & `/api/ws` updates (already flowing through `relay.go`) into `telemetryEnvelope` — **zero Rust/game-hook changes required for phase 1!**
   - Serve `/telemetry/v1/snapshot` and `/telemetry/v1/stream` (SSE) on the dedicated loopback HTTP listener with `X-Content-Type-Options: nosniff` and no CORS wildcard unless explicitly configured.
3. **Optional webhook / MQTT forwarder (phase 2):**
   - Allow an explicit Home Assistant webhook URL (HTTPS or loopback HTTP only by default) firing only on discrete state transitions (`call_ringing`, `call_connected`, `offer_started`, `driving_started`, `arrived`) to avoid flooding HA logs.
4. **Example consumer templates (`docs/examples/`):**
   - Add a tiny single-file OBS browser overlay HTML (speedometer + maneuver arrow + call banner consuming `EventSource('http://127.0.0.1:8771/telemetry/v1/stream')`).
   - Add a copy-paste Home Assistant `rest:` / `sensor:` YAML snippet.

## 6. Verification & Acceptance Criteria
- **Unit tests:** `go test -race ./...` passes with concurrent publishers/subscribers.
- **Security check:** Confirm listener is **not** bound when `Enabled == false`; confirm tokens/PINs never appear in JSON; confirm `notice.body` is redacted by default.
- **Live check:** Enable `--telemetry`, play on PengVIn and Vodka, attach `curl -N http://127.0.0.1:8771/telemetry/v1/stream`, verify <= 10 Hz updates across driving, calls, and offers with zero impact on host frame times.

## 7. Non-Goals & Rollback
- **Non-goals:** Exposing control/input injection on the telemetry listener, cloud telemetry upload, or bundling an MQTT broker.
- **Rollback:** Leave `--telemetry` disabled (the default); no files or game hooks are modified.
