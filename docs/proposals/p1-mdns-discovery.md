# P1 — Zero-Config LAN Discovery (mDNS / DNS-SD) & Automatic IP Recovery

**Rank:** 1 of 8 (Highest Impact) · **Effort / Risk:** Low / Low · **Status:** Scaffolded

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
  | `cert_fp` | 64 lowercase hex chars (SHA-256 of leaf DER cert) | Mandatory identity anchor for silent IP recovery |
  | `host_id` | `[A-Za-z0-9_-]{1,32}` | Stable opaque PC instance identifier |

### Security & privacy invariants
1. **No credentials in multicast:** Reject any TXT payload containing `token`, `pin`, `auth`, `secret`, `code`, or `key`.
2. **Pinned-cert identity check:** A client may **only** auto-update a saved PC’s IP/port when the advertised `cert_fp` matches the saved SHA-256 fingerprint using constant-time comparison (`MessageDigest.isEqual` on Android; equivalent on iOS).
3. **Private/link-local LAN only:** Reject public/routable IPs and unspecified/multicast addresses (`0.0.0.0`, `224.0.0.0/4`, etc.) as discovery targets.
4. **Never downgrade TLS:** If a saved pairing uses HTTPS, ignore discoveries with `tls_port == 0`.
5. **Backward compatibility:** Existing QR pairing and manual URL entry continue to work unchanged. HTTP-only pairings still require explicit user confirmation before updating IP (since no cert fingerprint anchors them).

## 4. Scaffolding Already Provided
- `pengvin/ifruit-companion/native/mdns.go` + `mdns_test.go`
  - `mdnsServiceType = "_ifruit._tcp.local."`, `mdnsProtocolVersion = 1`
  - `mdnsAdvertisement` with `Validate()`, `BuildTXTRecords()`, `ParseTXTRecords([]string)`
  - Pure-Go minimal RFC 6762/6763 packet codec: `EncodeDNSAnnouncement(ttl uint32) ([]byte, error)` and `DecodeDNSRecords([]byte) ([]dnsRecord, error)` (PTR/SRV/TXT/A)
  - Tests: round-trip encode/decode, forbidden secret-key rejection, malformed TXT rejection, public-IP rejection, fingerprint validation.
- `android/src/com/gta6/ifruit/LanDiscovery.java` + `android/tests/LanDiscoveryTest.java`
  - `DiscoveredHost`, `SavedEndpoint`, `parseTxt(Map<String, String>)`, `isPrivateLanIp(String)`
  - `resolveUpdatedHost(SavedEndpoint saved, List<DiscoveredHost> seen)` using constant-time `MessageDigest.isEqual`
  - Tests: DHCP IP recovery, cert mismatch rejection, public IP rejection, TLS downgrade rejection, multi-PC disambiguation.
- `ios/Sources/LanDiscovery.swift` + `ios/Tests/LanDiscoveryTests.swift`
  - Foundation-only `DiscoveredHost`, `SavedEndpointIdentity`, `LanDiscovery.parseTxt(_:)`, `LanDiscovery.match(saved:candidates:)`
  - Portable across macOS and Linux SwiftPM CI (no `Network.framework` import yet).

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
- **Unit tests:** `go test -race ./...`, `bash android/tests/run.sh`, `swift test` (macOS) — all pass.
- **Integration (local):** Run the Go relay with `--tls-mode=lan_https` and confirm `avahi-browse -r _ifruit._tcp` (Linux) or `dns-sd -B _ifruit._tcp` (macOS) resolves `v=1`, `tls_port`, `cert_fp`, and **no** token/PIN.
- **Physical Wi-Fi DHCP drift test:** Pair Fold7/REDMAGIC 9 on LAN IP `A`, restart relay bound to LAN IP `B` (same pinned cert/CA, same token/PIN), confirm client reconnects automatically within 10 s without QR re-scan.
- **Spoof rejection test:** Broadcast a competing `_ifruit._tcp.` instance with a different `cert_fp` (or public IP); confirm the client refuses to switch endpoints and logs a rejection.

## 7. Non-Goals & Rollback
- **Non-goals:** WAN discovery, mDNS-based authentication bypass, replacing Tailscale MagicDNS, or broadcasting credentials.
- **Rollback:** Set `--no-mdns` on the relay or disable **Auto-find on LAN** in Setup; v1.1.0 direct URL + QR pairing stays untouched.
