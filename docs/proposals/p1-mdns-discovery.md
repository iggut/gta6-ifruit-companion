# P1 — Zero-Config LAN Discovery (mDNS / DNS-SD) & Automatic IP Recovery

**Rank:** 1 of 8 (Highest Impact) · **Effort / Risk:** Low / Low · **Status:** Complete (Android + Go relay) *(verified live on REDMAGIC 9 + Fold7 over Wi-Fi; macOS Xcode build pending)*

## 1. Goal, Impact & Prior Art
When a gaming PC’s DHCP lease changes on home Wi-Fi, paired Android/iOS Companion clients lose their saved endpoint and require manually checking the desktop setup window or re-scanning a QR code. Adding zero-config LAN discovery lets **already-paired devices silently follow IP changes** (preserving pinned TLS cert identity and token/PIN authentication) and gives first-time setup a local PC picker alongside the existing QR flow.

- **Prior art:** **KDE Connect** (LAN UDP broadcast discovery + TLS certificate identity pinning), **Rockstar RDR2 Companion** (mDNS/Bonjour host discovery), **`bayazidzaman/ReviveLink`** (Android `NsdManager` `_adb-tls-pairing._tcp` wireless discovery), **`androidoreo8/DACIt`** (`_dacit._tcp.` DNS-SD discovery).
- **Why ranked #1:** Smallest surface area, zero new dependencies, zero gameplay-hook risk, and removes the single most common everyday reconnection friction for non-Tailscale LAN players.

## 2. v1.1.0 Baseline in This Repo
- **Go relay:** `pengvin/ifruit-companion/native/relay.go` binds HTTP/HTTPS and serves `/pair`, `/api/status`, `/api/ws`, and `/stream`; `native/tls.go` manages `lan_https` / `tailscale` / `http` modes and leaf cert generation (`parseLeafCert`); `native/devices.go` tracks per-device credentials (`deviceStore`). No mDNS/DNS-SD exists today.
- **Android:** `android/src/com/gta6/ifruit/Config.java` stores saved PC base URL, token, PIN, and cert fingerprint; `CompanionClient.java` / `WsClient.java` dial the saved endpoint directly. No `NsdManager` usage exists.
- **iOS:** `ios/Sources/SavedPCs.swift` persists `[SavedPC]` with `Pairing` and cert pinning (`Protocol.swift`); `Transport.swift` connects directly. No `NWBrowser` usage exists.

## 3. Architecture, Wire & API Contracts

### Service type & TXT records (RFC 6762 / 6763)
- **Service type:** `_ifruit._tcp.local.`
- **Protocol version:** `v=1`
- **Allowed TXT keys ONLY** (hard allowlist — **never** broadcast token, PIN, or pairing ticket):
  | Key | Format | Purpose |
  | --- | --- | --- |
  | `v` | `"1"` | Discovery schema version |
  | `runner` | `"pengvin"` \| `"vodka"` \| `"unknown"` | Human-friendly label in PC picker |
  | `tls_port` | `1..65535` (or `"0"` if HTTP-only) | Preferred HTTPS listener port |
  | `http_port` | `1..65535` (or `"0"` if disabled) | Optional plain HTTP listener port |
  | `cert_fp` | 64 lowercase hex chars (SHA-256 of leaf DER cert) | Primary identity anchor for exact-cert IP recovery |
  | `pub_fp` | 64 lowercase hex chars (SHA-256 of leaf SPKI DER) | Key-continuity anchor when DHCP IP change re-signs the leaf cert using the preserved ECDSA P-256 key |
  | `host_id` | `[A-Za-z0-9_-]{1,32}` | Stable opaque PC instance identifier |

### Security & privacy invariants
1. **No credentials in multicast:** Reject any TXT payload containing `token`, `pin`, `auth`, `secret`, `code`, or `key`.
2. **Pinned-cert identity check:** A client may **only** auto-update a saved PC’s IP/port when the advertised `cert_fp` matches the saved SHA-256 fingerprint using constant-time comparison (`MessageDigest.isEqual` on Android; equivalent on iOS).
3. **Private/link-local LAN only:** Reject public/routable IPs and unspecified/multicast addresses (`0.0.0.0`, `224.0.0.0/4`, etc.) as discovery targets.
4. **Never downgrade TLS:** If a saved pairing uses HTTPS, ignore discoveries with `tls_port == 0`.
5. **Backward compatibility:** Existing QR pairing and manual URL entry continue to work unchanged. HTTP-only pairings still require explicit user confirmation before updating IP (since no cert fingerprint anchors them).

## 4. Implementation Shipped on `feature/1.2.0-proposals`
- **Go relay (`pengvin/ifruit-companion/native/`):**
  - `tls.go`: reuses existing `ifruit_key.pem` (P-256) and carries forward up to 16 prior private IPv4 SANs on IP changes so derived Android credentials and `pub_fp` stay identical across DHCP leases; atomic writes; `certSPKIFingerprint` / `tlsCertFingerprints`.
  - `mdns.go`: `_ifruit._tcp.local.` TXT/DNS-SD encoder & decoder (`v`, `runner`, `tls_port`, `http_port`, `cert_fp`, `pub_fp`, `host_id` — zero secrets), `DecodeDNSQuestions`, `matchesMDNSQuery`.
  - `mdns_broadcaster.go`: pure-Go fail-open UDP multicast responder (`224.0.0.251:5353`, `250 ms` reply cooldown, 15 s change check, TTL=0 goodbye on shutdown, persisted `.hostid` & `.mdns` toggle).
  - `main.go`, `relay.go`, `mobile_port.go`, `web_port.go`, `android.go`: `--no-mdns` / `IFRUIT_NO_MDNS=1`, `GET /network` `mdns` field, CSRF-protected `POST /mdns?enabled=0|1`, live refresh on web/Android port changes.
  - `assets/desktop.html`: bottom `<details id="lan-discovery">` toggle preserving existing Tab order.
  - Tests: `TestTLSKeyContinuityOnIPChange`, `TestMDNSQuestionDecoderAndMatcher`, `TestMDNSBroadcasterLoopbackLifecycle`, `TestMDNSHostIDPersistenceAndAdminToggle`.
- **Android (`android/src/com/gta6/ifruit/`):**
  - `LanDiscovery.java` + `LanDiscoveryTest.java`: two-pass constant-time resolution (`cert_fp` first, `pub_fp` continuity second), `isLanAutoDiscoverable` excluding HTTP/loopback/Tailscale.
  - `HttpWire.java` + `TransportTest.java`: `spkiDigest`, `beginRecovery`/`endRecovery` thread-local SPKI+leaf pinning, `lastVerifiedSpki` cache (verified against real TLS loopback sockets).
  - `Config.java` saves `spki`, `host_id`, and `lan_discovery` (default `true`). `recordVerifiedSpki` upgrades v1.1.0 pairings. `Pc.activateRecovered` preserves the selected profile’s name and reference when switching PCs.
  - `LanReconnect.java` handles failed status polls and WebSocket handshakes off the command queue. Both automatic recovery and the Nearby PCs picker confirm the candidate with the saved pairing before replacing a profile.
  - `LanRecovery.java` + `LanRecoveryTest.java`: single-flight, 8 s cooldown coordinator requiring verified `/api/status` probe before persisting a new host.
  - `NsdDiscovery.java`: API 29–35+ safe `NsdManager` browser (`registerServiceInfoCallback` on API 34+, `resolveService` on API 29–33) using a shared idle-reaping `ThreadPoolExecutor` with `DiscardPolicy` and an `active`-gated executor wrapper so late Android 14–16 `ConnectivityThread` unregister callbacks never throw `RejectedExecutionException`.
  - `MainActivity.java`, `HandsetService.java`, `activity_main.xml`: **Nearby PCs on LAN** picker in Setup, **Auto-find PC on LAN (mDNS)** checkbox, automatic foreground & background IP recovery on repeated failures.
- **iOS (`ios/`):**
  - `LanDiscovery.swift` + `LanDiscoveryTests.swift`: matching two-pass resolver + `isLanAutoDiscoverable`.
  - `Protocol.swift` and `SavedPCs.swift` store the optional `spkiFingerprint` and `hostID` fields. `SavedPCsTests.swift` checks that recovery can use a key learned during the current session.
  - `Transport.swift`: P-256 SPKI SHA-256 extraction & recovery pin verification.
  - `LanBrowser.swift` (excluded from portable `Package.swift`), `Companion.swift` reconnect wiring, `project.yml` `NSBonjourServices: [_ifruit._tcp]`.

## 5. Ordered Implementation Plan for Resuming Agents
1. **Go relay broadcaster (`native/mdns_broadcaster.go` + `relay.go`):**
   - Compute `cert_fp` from the active leaf cert via `sha256.Sum256(cert.Raw)` in `native/tls.go` (empty when `tlsModeHTTP`).
   - Persist a random 16-hex `host_id` alongside `configPath` (e.g. `configPath + ".hostid"`, mode `0600`).
   - Bind UDP multicast `224.0.0.251:5353` with `SO_REUSEADDR` (best-effort; fail open with a log line if blocked by firewall/sandbox/container).
   - Send gratuitous announcement on start, on detected local interface IP change (poll every 15 s), and in response to incoming PTR/SRV/TXT queries for `_ifruit._tcp.local.`. Send TTL=0 goodbye packet on graceful shutdown.
   - Add an opt-out flag/setting `--no-mdns` and desktop setup toggle.
2. **Android `NsdManager` adapter (`android/src/com/gta6/ifruit/NsdDiscovery.java`):**
   - Wrap `android.net.nsd.NsdManager` (available since API 16, compatible with `minSdk 29`).
   - Discover `_ifruit._tcp.`, resolve TXT map + host IPv4 (`NsdServiceInfo.getAttributes()` + `getHost()`), and feed parsed `LanDiscovery.DiscoveredHost` records into `LanDiscovery.resolveUpdatedHost(...)`.
   - Hook into `CompanionClient` / `WsClient` reconnect backoff: only trigger a 4-second discovery burst after a connection failure on a non-Tailscale LAN host.
   - Keep `CHANGE_WIFI_MULTICAST_STATE` optional; if absent, degrade cleanly to saved host. Add the permission in `AndroidManifest.xml` only if testing shows Android drops multicast replies without `WifiManager.MulticastLock`.
   - Add a **Nearby PCs** section inside the Setup dialog showing discovered `runner` + instance name; tapping pre-fills the address and opens normal QR/code verification (never skips pairing auth).
3. **iOS `NWBrowser` adapter (`ios/Sources/LanBrowser.swift`):**
   - Exclude `LanBrowser.swift` in `ios/Package.swift` (like `Transport.swift`) so portable CI stays clean.
   - Use `Network.NWBrowser` with `.bonjourWithTXTRecord(type: "_ifruit._tcp.", domain: nil)`.
   - Feed results into `LanDiscovery.match(saved:candidates:)` and add `NSLocalNetworkUsageDescription` + `NSBonjourServices` (`_ifruit._tcp`) to `ios/project.yml`.
4. **TLS SAN refresh check (`native/tls.go`):**
   - When the host's LAN IP changes, verify `certHasIPsAndValidity(...)` regenerates the leaf cert only if necessary — **note:** rotating the leaf cert changes `cert_fp`! For stable mDNS recovery across DHCP changes, either keep a local CA cert pinned (preferred v1.2.0 upgrade) or persist the `cert_fp` match against the leaf cert while keeping SANs covering the active LAN subnet/hostname. Document the migration clearly before changing `tls.go`.

## 6. Verification & Acceptance Criteria
- **Unit tests:** `go test -race ./...`, `bash android/tests/run.sh`, `swift test` (macOS) — Go & Android suites pass; `swift` unavailable on Linux host.
- **Integration (local):** Run the Go relay with `--tls-mode=lan_https` and confirm `GET /network` exposes `mdns` and `POST /mdns?enabled=0|1` toggles safely without secrets.
- **Physical Wi-Fi verification (2027-01-01, side-by-side `com.gta6.ifruit.preview`, `IFRUIT_ANDROID_PORT=53317` on `192.168.2.37`):**
  - **Devices:** REDMAGIC 9 (`NX769J`, `192.168.2.124`) and Fold7 (`SM-F966W`, `192.168.2.56`); production `com.gta6.ifruit` (and `com.gta6.ifruit.qa` on Fold7) left untouched.
  - **mDNS discovery:** Both phones discovered `Vodka · 192.168.2.37:<port>` in `< 2 s` without requiring `CHANGE_WIFI_MULTICAST_STATE` / `MulticastLock`. Live testing caught and fixed a real Android 14–16 `ConnectivityThread` `RejectedExecutionException` crash in `NsdDiscovery.stop()` (fixed via shared idle-reaping `ThreadPoolExecutor` + `DiscardPolicy`).
  - **Phase 1 (Pair + HTTPS/WS):** Sequential pairing succeeded for both `NX769J` and `SM-F966W` (`active: true` for both, `ws['r1'] = 2`).
  - **Phase 2 (Spoof rejection):** Competing relay with a different P-256 key on the same IP/port for 6 s received `0` client HTTP hits, `0` WebSocket connections, and `[]` paired devices.
  - **Phase 3 (SPKI cert-rotation auto-recovery):** Re-signed `ifruit_cert.pem` with the same `ifruit_key.pem` and added IP SAN `192.168.2.99` (`old_cert_sha=597b92ffbfc8` → `new_cert_sha=8fea4d4cdd5d`); both phones auto-recovered without QR re-scan (`active: true` for both, `ws['r2'] = 2`, `hits['r2'] = 11`).
  - **Phase 4 (Crash logs):** Zero `com.gta6.ifruit.preview` crashes on either device (`adb logcat -d -b crash`).
- **Remaining:** `swift test` and Xcode build for `ios/Sources/LanBrowser.swift` on macOS.

## 7. Non-Goals & Rollback
- **Non-goals:** WAN discovery, mDNS-based authentication bypass, replacing Tailscale MagicDNS, or broadcasting credentials.
- **Rollback:** Set `--no-mdns` on the relay or disable **Auto-find on LAN** in Setup; v1.1.0 direct URL + QR pairing stays untouched.
