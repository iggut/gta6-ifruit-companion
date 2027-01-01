# P4 — One-Plug USB Transport Mode (Zero-Wi-Fi Fallback)

**Rank:** 4 of 8 (High Impact) · **Effort / Risk:** Medium / Medium · **Status:** Scaffolded

## 1. Goal, Impact & Prior Art
During Camera Pro filming, congested apartment Wi-Fi, or desktop desk-docked play, wireless latency spikes and packet bursts cause recording pauses and jitter. Letting a USB-plugged phone tunnel over **`adb reverse`** (Android) or **USB tethering / RNDIS** (Android/iOS) delivers deterministic sub-millisecond loopback transport with zero router configuration — while keeping the exact same authentication, pinned TLS cert, and protocol.

- **Prior art:** **`Genymobile/scrcpy`** (`adb reverse` zero-config USB tunnel), **`Kurei1/AudioSync`** (low-latency USB bridge), **`ersinkoc/phonebox`** (USB-first local companion deck), **`androidoreo8/DACIt`** (multi-transport Wi-Fi + USB fallback).
- **Why ranked #4:** Massive reliability win specifically for Camera Pro recording and Android→game screen sharing when Wi-Fi is poor, layered cleanly on top of **P1**'s endpoint selection & cert-pinning rules.

## 2. v1.1.0 Baseline in This Repo
- **Emulator-only today:** `adb reverse` is currently used only in test harnesses (`android/tests/source_copy_emulator.py`, `docs/camera-review.md`, `docs/camera-start.md`), never in the production Go relay or Android client.
- **Relay:** `pengvin/ifruit-companion/native/relay.go` serves on configured LAN/loopback ports; `native/tls.go` includes `"localhost"` in leaf cert DNSNames (`certHasIPsAndValidity`).
- **Android:** `android/src/com/gta6/ifruit/Config.java` stores one active `baseUrl`; `CompanionClient.java` and `WsClient.java` connect only to that URL.

## 3. Architecture, Wire & API Contracts

### Transport preference order (when already paired)
1. `USB_LOOPBACK` — `https://127.0.0.1:<port>` (or `http://` only if pairing itself is HTTP) when active tunnel confirmed.
2. `LAN_MDNS` — endpoint resolved by **P1** matching saved `cert_fp`.
3. `LAN_SAVED` — last saved LAN address.
4. `TAILSCALE` — `.ts.net` or `100.64.0.0/10` address.

### Security invariants
1. **Preserve TLS & cert pinning:** Rewriting a paired `https://192.168.1.20:9768` endpoint for USB produces `https://127.0.0.1:9768` (keeping the **exact** pinned certificate identity). Never downgrade an HTTPS pairing to plaintext HTTP over USB.
2. **Never auto-enable USB debugging:** Only invoke `adb reverse` when the user enables **USB mode** and `adb devices` explicitly reports a single `device` (authorized) — if `unauthorized` or multiple devices, show actionable instructions instead of guessing.
3. **Host-side cleanup:** Tear down only the `adb reverse` mappings created by Companion on relay exit (`adb reverse --remove tcp:<port>`), never `adb kill-server` or unrelated forwards.
4. **Loopback check:** `127.0.0.1` is accepted by the leaf cert's SAN check (`native/tls.go` already checks `"localhost"`; ensure `127.0.0.1` is included in IP SANs too so strict hostname verification passes).

## 4. Scaffolding Already Provided
- `pengvin/ifruit-companion/native/usb_transport.go` + `usb_transport_test.go`
  - `adbDevice` (`Serial`, `State`), `ParseAdbDevices(output string)` (handles `device`, `unauthorized`, `offline`, CRLF, header/blank lines)
  - `AdbReverseArgs(serial string, localPort, remotePort int) ([]string, error)` and `AdbReverseRemoveArgs(serial string, remotePort int) ([]string, error)`
  - `IsUsbTetherInterface(name string, ip net.IP) bool` (matches Linux/macOS/Windows USB tether patterns: `usb*`, `rndis*`, `enx*`, `enp*u*` with private/link-local IPv4)
  - `SelectUsbTransport(devices []adbDevice, preferredSerial string, tetherAddrs []net.IP)`
- `android/src/com/gta6/ifruit/UsbEndpoint.java` + `android/tests/UsbEndpointTest.java`
  - `Candidate.Kind` (`USB_LOOPBACK`, `LAN_MDNS`, `LAN_SAVED`, `TAILSCALE`)
  - `rewriteForUsbLoopback(String baseUrl, int localPort)` (preserves scheme, rejects invalid URLs/ports, prevents HTTP downgrade when `requireTls` is true)
  - `orderedCandidates(...)` returning deduplicated failover order.

## 5. Ordered Implementation Plan for Resuming Agents
1. **Go relay USB watcher (`native/usb_watcher.go`):**
   - Disabled by default; opt-in via `--usb` flag or desktop setup toggle **USB mode (ADB)**.
   - Locate `adb` cleanly (`exec.LookPath("adb")`; do not fail relay startup if missing).
   - Poll `adb devices` every 5 s while enabled; when one authorized device is selected via `SelectUsbTransport`, run `AdbReverseArgs` for the active relay port (and UDP note: ADB only forwards TCP — disable UDP datagram fast path over `USB_LOOPBACK` and use TCP/TLS cleanly, which is already sub-millisecond over USB).
   - Expose `"usb_ready": true` in desktop `/state` so setup UI shows connected/unauthorized/missing-adb status clearly.
   - Run `AdbReverseRemoveArgs` on device disconnect and relay shutdown.
2. **TLS SAN check (`native/tls.go`):**
   - Confirm generated `lan_https` certs include `127.0.0.1` in `IPAddresses` so Android/iOS hostname checks pass cleanly over `https://127.0.0.1:<port>`.
3. **Android failover integration (`CompanionClient.java` + `WsClient.java`):**
   - On connect/reconnect, build candidate list using `UsbEndpoint.orderedCandidates(...)` (probe `127.0.0.1:<port>/api/status` with a fast 350 ms timeout only when `UsbManager` / `ACTION_POWER_CONNECTED` or user USB toggle suggests USB attachment).
   - Show a compact **USB** badge in Setup / Control Centre when connected via `USB_LOOPBACK`.
   - When `USB_LOOPBACK` is active, skip UDP probe in `ShareLink` (since ADB tunnels TCP only) and fall back seamlessly to `LAN_MDNS` / `LAN_SAVED` on unplug.
4. **USB tethering / RNDIS path (optional phase 2):**
   - Use `IsUsbTetherInterface` in the relay to include USB tether IPs in mDNS announcements (P1) and desktop setup candidate addresses — works for both Android and iOS without `adb`.

## 6. Verification & Acceptance Criteria
- **Unit tests:** `go test -race ./...`, `bash android/tests/run.sh`.
- **Live Camera Pro A/B check (PengVIn + Vodka, REDMAGIC 9):** Record 60 s pan over router Wi-Fi vs. `USB_LOOPBACK`; verify TCP tunnel stays connected, unplug mid-session falls back to Wi-Fi without crash/re-pair, and `adb reverse --list` is clean after relay exit.
- **Security check:** Verify pinned cert mismatch over `127.0.0.1` is still rejected and HTTPS pairings never downgrade to HTTP.

## 7. Non-Goals & Rollback
- **Non-goals:** Bundling `adb` binaries inside the mod package, auto-enabling USB debugging, or using root/kernel drivers (macOS RNDIS).
- **Rollback:** Disable **USB mode** in desktop setup or unplug USB; clients immediately use normal LAN/mDNS/Tailscale paths.
