# P5 — Open Telemetry & Automation Feed (SSE / WS / Webhook / Home Assistant)

**Rank:** 5 of 8 (Medium-High Impact) · **Effort / Risk:** Low-Medium / Low · **Status:** Complete (Go relay SSE/JSON/HA/OBS overlay + webhook + desktop UI + examples)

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

## 5. Implementation Status (v1.2.0 Branch)
1. **Dedicated telemetry server & projection (`native/telemetry_server.go`, `native/telemetry.go`):**
   - Strictly opt-in (`Enabled = false` by default), default bind `127.0.0.1:8771`, `RedactMessageBodies = true`.
   - CLI / env flags in `native/main.go`: `-telemetry` (`IFRUIT_TELEMETRY=1`), `-telemetry-addr` (`IFRUIT_TELEMETRY_ADDR`), `-telemetry-include-bodies` (`IFRUIT_TELEMETRY_INCLUDE_BODIES=1`), `-telemetry-token` (`IFRUIT_TELEMETRY_TOKEN`), `-telemetry-webhook` (`IFRUIT_TELEMETRY_WEBHOOK`).
   - Validates settings before saving UI toggles atomically at `<configPath>.telemetry` (`0600`). Enabling redaction also replaces cached and queued notice bodies before the next poll.
   - Security: `GET`-only (`405` otherwise), `Cache-Control: no-store`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, no CORS wildcard; refuses non-loopback binds without `-telemetry-token` (`token_required_for_non_loopback`); validates webhooks (`https://` or loopback `http://` only); constant-time bearer auth when token configured.
   - Endpoints:
     - `GET /telemetry/v1/snapshot` — sanitized `ifruit.telemetry.v1` JSON.
     - `GET /telemetry/v1/stream` — SSE stream (`event: telemetry`, initial frame, ≤ 10 Hz, 15 s `: keepalive`, `503` when subscriber cap reached).
     - `GET /telemetry/v1/home-assistant` — Home Assistant REST sensor JSON (`FormatHomeAssistantPayload`).
     - `GET /telemetry/v1/overlay` — built-in same-origin OBS Browser Source HTML overlay (uses `EventSource` when open on loopback, or `#token=<your-token>` Bearer `fetch` streaming when `-telemetry-token` is configured — tokens are never placed in query strings or `GET /network` URLs).
   - Race-safe lifecycle: `stopTelemetryLocked()` cancels `runCtx` and clears `webhookCh` without closing it while concurrent publishers guard sends with `rctx.Done()`; all hub/runner/redaction reads take `st.mu`.
   - Projects PengVIn/Vodka `/api/status` via `ProjectStatusJSON` (driving `vehicle_mps`/`ground_mps`/`bearing`/`road_m`/`turn`, call priority `story_call` > `phone_call` > `game_call`, `phone_offer`, `notice`/`game_messages`/`game_message`, `radio`) using an internal read-only poller (`150 ms` active, `1000 ms` idle) — zero Rust/game-hook changes required and never exposes credentials.
   - Non-blocking discrete state-transition webhook forwarder (`call_ringing`, `call_connected`, `call_ended`, `offer_started`, `offer_ended`, `driving_started`, `driving_ended`, `notice_received`).
2. **Relay & Desktop setup UI (`native/relay.go`, `native/assets/desktop.html`):**
   - Exposes `telemetry` metadata in `GET /network` and CSRF-protected `POST /telemetry`.
   - Adds `<details id="telemetry-feed">` card with enable toggle, message-body redaction toggle, and live endpoint URLs rendered safely via DOM nodes.
3. **Example consumer templates (`docs/examples/`):**
   - `docs/examples/obs-telemetry-overlay.html` — standalone transparent OBS Browser Source overlay.
   - `docs/examples/home-assistant.yaml` — copy-paste Home Assistant `rest:` sensor and sample automations.

## 6. Verification & Live Results
- **Unit & race tests (`native/telemetry_test.go`):** `TestTelemetryDefaultsAndRedaction`, `TestTelemetryHubRateLimitAndNonBlocking`, `TestTelemetrySSEAndHomeAssistant`, `TestProjectStatusJSON`, `TestTelemetryServerEndpointsAndSecurity`, `TestTelemetryWebhookTransitions`, and `TestTelemetryAdminEndpointCSRFAndPersistence` all pass under `go test -race -timeout 45s ./...` (`14.612s`).
- **Native integration tests:** `python3 scripts/test-native.py` passed all 8 scenarios.
- **Live end-to-end relay check:** Launched compiled relay with `-telemetry` against a mock `/api/status` server cycling through standby → driving (`90 km/h`, `ViceDrive Night`) → offer (`Contractor`) → ringing call (`Lucia`) → connected call (`Lucia`) → notice (`Boss`, redacted) → standby:
  - SSE stream delivered `17` events at `4.89 Hz` (≤ 10 Hz cap).
  - Verified `drive=True`, `offer=True`, `ring=True`, `conn=True`, `redacted=True`, `leaked=False`.
  - Verified `/overlay`, `/home-assistant`, `/network` metadata, and clean `SIGTERM` shutdown closing the telemetry listener.
- **Not yet tested:** Live in-game PengVIn/Vodka session capture with OBS/Home Assistant attached.

## 7. Non-Goals & Rollback
- **Non-goals:** Exposing control/input injection on the telemetry listener, cloud telemetry upload, or bundling an MQTT broker.
- **Rollback:** Leave `--telemetry` disabled (the default); no files or game hooks are modified.
