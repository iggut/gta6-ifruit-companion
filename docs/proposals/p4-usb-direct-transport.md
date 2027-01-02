# P4 — One-Plug USB Transport Mode (Zero-Wi-Fi Fallback)

**Rank:** 4 of 8 (High Impact) · **Effort / Risk:** Medium / Medium · **Status:** Complete (Android `adb reverse` USB loopback; USB tethering / RNDIS & iOS USB pending phase 2)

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
1. `USB_LOOPBACK` — `https://127.0.0.1:<port>` after a successful pinned HTTPS status check. Automatic USB probing skips HTTP and unpinned pairings.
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

## 5. Implementation Status (v1.2.0 Branch)
1. **Go relay USB watcher (`native/usb_watcher.go`, commit `a6b7083`):**
   - Disabled by default; opt-in via `-usb` / `IFRUIT_USB=1`, optional `-usb-serial` / `IFRUIT_USB_SERIAL`, or desktop setup toggle **USB mode (ADB)** (`<details id="usb-transport">` in `native/assets/desktop.html`).
   - Polls `adb devices` every 5 s while enabled, exposes `usb` status on `GET /network`, persists opt-in state across restarts (`.usb`), and exposes CSRF-protected `POST /usb`.
   - Because `mobile_port.go` binds Android HTTPS to the LAN IP rather than loopback, `usbWatcher` opens an ephemeral local TCP splice (`127.0.0.1:0` → `<lan-ip>:<port>`) and passes that ephemeral port to `adb reverse --no-rebind tcp:<androidPort> tcp:<localPort>`.
   - Uses `adb reverse --no-rebind` and checks both ports in `adb reverse --list` before removing a mapping. The watcher restores missing tunnels, closes connected streams on shutdown, and leaves replacement tunnels alone.
   - Selecting a specific phone waits for that phone to return. Choose **Automatic** to use the only authorized phone again.
2. **TLS SAN check (`native/tls.go`):**
   - Verified generated `lan_https` leaf certs already include `127.0.0.1` in `IPAddresses` SANs (`TestTLSCertIncludesLoopbackSAN`).
3. **Android failover integration (`HttpWire.java`, `UsbEndpoint.java`, `Config.java`, `ShareLink.java`, `MainActivity.java`, commit `ae73acc`):**
   - `Config.java` adds `usb_transport` (default `true`, toggleable via `chkUsbTransport`).
   - `HttpWire.java` supports `Pin.usbOrigin` / `setUsbAlias` / `beginUsbProbe` / `endUsbProbe` and `Endpoint.isLoopback()` so pinned cert verification stays strict over `https://127.0.0.1:<port>`.
   - `MainActivity.java` runs a fast 400 ms USB loopback probe, prefixes stats with `"USB · "`, and falls back to Wi-Fi via `failoverFromUsb()` without re-pairing.
   - `ShareLink.java` checks for a pinned USB tunnel at share startup and uses TCP over ADB. If no tunnel is available it uses the saved endpoint. Unplugging during screen sharing ends that share. Start a new share to use Wi-Fi.
4. **Live-hardware fixes (Step D3):**
   - **`native/android.go` (`allowedHost`):** Allows `Host: 127.0.0.1:<port>` on the Android HTTPS listener **only** while `a.parent.usbActive()` is true (still requiring TLS, empty `Origin`, pinned cert, and auth).
   - **`native/usb_watcher.go` (`clearMapping` + `usbActive`) & `MainActivity.java` (`failoverFromUsb`):** Reordered `clearMapping` to close `oldBridge` before clearing `Active` (avoiding spurious HTTP `403` during teardown), and wired `failoverFromUsb()` on USB HTTP `403` as well as `consecutivePollFailures >= 2`.
   - **`native/main.go` (`signal.NotifyContext`):** Handled `os.Interrupt` and `syscall.SIGTERM` so relay shutdown unwinds `defer s.closeUSB()` and removes the `adb reverse` mapping cleanly.
5. **USB tethering / RNDIS path (implemented for relay + mDNS + desktop setup):**
   - `usb_watcher.go`, `mdns_broadcaster.go`, `relay.go`, `mobile_port.go`, and `assets/desktop.html` expose detected `TetherAddrs` even when ADB mode is off, advertise them alongside LAN IPv4s in `_ifruit._tcp.local.` mDNS records (`mergeMulticastIPv4s`) and self-signed TLS SANs, refresh mDNS automatically when a tether interface appears/disappears, and show one-click **"Use USB tether IP"** buttons in desktop setup (`POST /interface?address=<ip>`).

## 6. Verification & Live Results
- **Unit & race tests:** `go test -race ./...` (including `TestAndroidAllowedHostForUSB` and `TestUSBAdminEndpointCSRFAndPersistence`), `bash android/tests/run.sh` (`UsbEndpointTest`, `TransportTest#usbLoopbackPin`), `bash scripts/check.sh`, and `./android/build.sh` all pass.
- **Live physical-device check (REDMAGIC 9 `NX769J`, serial `FY240261034F`, Android 17 / API 37, side-by-side `com.gta6.ifruit.preview`, `lan_https` on Android port `53317`):**
  - **Phase 1 (Tunnel setup):** `usb.enabled=true`, `usb.active=true`, `serial="FY240261034F"`, `remotePort=53317`, `reason="preferred_device"`; `adb reverse --list` confirmed `UsbFfs tcp:53317 tcp:41537`.
  - **Phase 2a/2b (LAN pair → USB auto-connect):** Paired over LAN, restarted preview app → `I iFruitUsb: Connected over USB loopback https://127.0.0.1:53317` with active device verified on relay.
  - **Phase 3 (Mid-session teardown → Wi-Fi failover):** `POST /usb?enabled=0` returned `active=false`, immediately removed `tcp:53317` from `adb reverse --list`, and Android logged `I iFruitUsb: USB tunnel lost; failing over to Wi-Fi` (~556 ms from USB connect log), keeping the device active and opening a new `/api/ws` over Wi-Fi with zero re-pairing.
  - **Phase 4 (Relay exit cleanup):** Re-enabled USB, terminated relay with `SIGTERM` → `adb reverse --list` empty (`''`); crash log clean.
- **Not yet tested:** Long-form 60 s Camera Pro live-game A/B recording (PengVIn + Vodka), USB tethering / RNDIS, and iOS USB.

## 7. Non-Goals & Rollback
- **Non-goals:** Bundling `adb` binaries inside the mod package, auto-enabling USB debugging, or using root/kernel drivers (macOS RNDIS).
- **Rollback:** Disable **USB mode** in desktop setup or unplug USB to reconnect the viewer to the saved endpoint. Restart an interrupted screen share.
