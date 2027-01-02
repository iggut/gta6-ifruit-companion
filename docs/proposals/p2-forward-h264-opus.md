# P2 — Forward H.264 / WebCodecs Stream (PC → Phone/Web) & Opus Call Audio

**Rank:** 2 of 8 (Very High Impact) · **Effort / Risk:** High / Medium · **Status:** Complete (Forward H.264 / `IFV1`: Rust host + Go relay + Android + Web + iOS contract) *(verified live on REDMAGIC 9 + Fold7 over Wi-Fi; Opus `libopus` bundling & macOS Xcode `VideoToolbox` remain phase 2)*

## 1. Goal, Impact & Prior Art
Reverse mirroring (Android → in-game tile) already uses GPU-scaled hardware H.264 and adaptive encrypted UDP (`docs/gpu-video.md`, `docs/adaptive-video.md`), yet the **forward** stream (PC → Phone/Web) still transmits full-frame MJPEG (`multipart/x-mixed-replace`), and story-call `IFCA` audio frames carry raw 24 kHz PCM16 (~384 kbps). Adding an optional Annex-B H.264 forward stream (decoded via `MediaCodec` on Android, `VideoToolbox` on iOS, and `WebCodecs` in browsers) plus optional Opus `IFCA` framing sharply lowers Wi-Fi/Tailscale bandwidth, cuts decode heat during 60 FPS motion and Camera Pro filming, reduces recording gaps, and opens the door to muxing live game audio into Camera Pro clips.

- **Prior art:** **`Genymobile/scrcpy`** (Annex-B H.264 packet framing with PTS + keyframe flags), **Sunshine + Moonlight** (low-latency IDR-on-demand recovery), **WebCodecs + WebTransport** (`VideoDecoder` rendering straight to canvas without `<video>` buffering).
- **Why ranked #2:** Largest measurable bandwidth/heat/smoothness win after connection reliability (P1), reusing `openh264 = "0.9.10"` already compiled into `pengvin/ifruit-companion/Cargo.toml`.

## 2. v1.1.0 Baseline in This Repo
- **Rust host:** `pengvin/ifruit-companion/Cargo.toml` already includes `openh264 = "0.9.10"`. `src/server.rs` publishes MJPEG parts (`multipart/x-mixed-replace; boundary=frame`) on `/stream` and binary `IFCA` 20 ms mono 24 kHz PCM16 audio frames (`docs/story-calls.md`) over `/api/ws`.
- **Go relay:** `pengvin/ifruit-companion/native/stream.go` handles latest-frame coalescing and `X-iFruit-Camera-Recovery` bursts for MJPEG. `native/relay.go` proxies `/stream`.
- **Android:** `android/src/com/gta6/ifruit/MjpegStream.java` decodes JPEG frames; `ShareAvc.java` and `AvcSurface.java` show existing `MediaCodec` H.264 patterns (reverse direction). `StoryCallAudio.java` consumes `IFCA` PCM16 packets.
- **Web:** `relay/ifruit-relay.py` embeds `WEB_COMPANION_HTML` (parsed MJPEG reader); must stay synced via `scripts/sync-relay.sh`.

## 3. Architecture, Wire & API Contracts

### Negotiation
- Clients opt in on `GET /stream` with request header `X-iFruit-Video: avc-v1` (and `Accept: application/octet-stream`).
- Host/relay responds with `X-iFruit-Video: avc-v1` if enabled and healthy, or `X-iFruit-Video: jpeg-v1` (v1.1.0 MJPEG) on any fallback.
- Older clients omitting the header **always** receive v1.1.0 MJPEG untouched.

### Forward Video Framing (`IFV1`, 24-byte fixed header, little-endian)
```text
Offset  Size  Field
0       4     magic = "IFV1"
4       2     flags (bit 0 = keyframe/IDR, bit 1 = annex-B NAL units, bit 2 = camera_mode)
6       1     codec (0 = JPEG, 1 = H.264)
7       1     reserved (0)
8       4     route_id (matches frame_routes / scoped_input semantics)
12      8     pts_us (monotonic capture timestamp in microseconds)
20      4     payload_len (bytes following header, max 2 MiB)
24      N     payload bytes
```

### Relay catch-up invariant
- Unlike MJPEG, P-frames **cannot** be dropped arbitrarily without corrupting reference state.
- On backpressure, relay switches a slow subscriber into `awaitingKeyframe = true`, drops non-keyframe packets, requests an IDR from the host, and resumes forwarding cleanly at the next `keyframe` packet (or falls back to JPEG).

### Audio Framing (`IFCA` v2 backward compatibility)
- Existing v1.1.0 `IFCA` layout: `magic[4]="IFCA"`, `call_id u32 LE`, `seq u16 LE`, `flags u16 LE`, `payload`.
- Bit 0 remains `FLAG_SPEECH_ACTIVE`.
- Reserve bit 1 (`FLAG_CODEC_OPUS = 1 << 1`): `0` = raw 24 kHz mono PCM16 (480 samples = 960 bytes, v1.1.0 default); `1` = Opus packet (20 ms frame, negotiated only when client sends `claim_audio: true` + `audio_codec: "opus"`).

### Codec switching policy (hysteresis)
- Stay on **JPEG** for static screens or low frame rate (`< 12 fps`) where single-frame sharpness and zero decoder latency win.
- Switch to **H.264** when `client_supports_avc && (camera_active || motion_fps >= 18)` and `consecutive_drops < 3`.
- Drop back to **JPEG** immediately on encoder/decoder error, `>= 3` consecutive drops, or sustained idle screens (cooldown prevents flapping).

## 4. Implementation Shipped on `feature/1.2.0-proposals`
- **Rust host (`pengvin/ifruit-companion/src/`):**
  - `forward_video.rs`: `IFV1` header/packet framing, `CodecPolicy` hysteresis, and backward-compatible `IFCA` v2 flags/helpers (`AudioCodec`, `IFCA_FLAG_CODEC_OPUS` — ready for phase-2 `libopus` without changing wire format).
  - `forward_video_enc.rs`: `ForwardH264Encoder` wrapping the bundled `openh264 = "0.9.10"` crate (zero new Cargo deps; reusable `YUVBuffer` + Annex-B output buffer; `UsageType::CameraVideoRealTime`, `RateControlMode::Bitrate` 2.5 Mbps, `SpsPpsStrategy::ConstantId`, intra period 60, `num_threads(2)`, on-demand `force_intra_frame`). Unit tests encode & decode back `512x1024` and `512x512`.
  - `server.rs`, `lib.rs`, `ws.rs`, `vodka/asi/src/lib.rs`, `vodka/asi/src/phone_companion.rs`, `vodka/standalone/runtime.rs`: `Bridge` tracks `avc_viewers`, `idr_requested`, `latest_ifv1` with unified `has_viewer()` / `clear_frames()` / `replay_frames()`. Both PengVIn and Vodka ASI run **zero H.264 work** when `avc_viewers == 0` and lazily initialize `ForwardH264Encoder(512, 1024)` when an `IFV1` viewer connects. `/stream` negotiates `ifv1` (`avc-v1`) only when both `X-iFruit-Video: avc-v1` and `Accept: application/octet-stream` are present; default `jpeg-v1` is untouched. `/api/resync?idr=1` triggers on-demand IDR.
- **Go relay (`pengvin/ifruit-companion/native/`):**
  - `forward_codec.go` + `relay.go`: `readIFV1Packet`, `startIFV1Stream` (bounded `cap=4`, `catchupGate` suppressing P-frames after congestion drop until next keyframe/JPEG, async `POST /api/resync?idr=1` rate-limited to max 1/500 ms). `Rewrite` allowlists `X-iFruit-Video: avc-v1` only with `Accept: application/octet-stream`; `ModifyResponse` leaves `jpeg-v1` untouched.
- **Android (`android/src/com/gta6/ifruit/`):**
  - `ForwardCodec.java`: `IFV1` parser + `DecoderState(3)` IDR gate & fallback state machine.
  - `ForwardVideoDecoder.java`: hardware `MediaCodec` (`video/avc`, `COLOR_FormatYUV420Flexible`) + pure-Java `yuv420ToArgb` (BT.601 with `+512` rounding bias, supporting I420/NV12/NV21 & padded strides).
  - `HttpWire.java`, `Config.java`, `MjpegStream.java`, `MainActivity.java`, `activity_main.xml`: opt-in `Low-bandwidth H.264 video (beta)` toggle (default `false`), `IFV1` reader & mixed-codec dispatch, async `/api/resync?idr=1`, clean camera-mode handoff onto the MJPEG `Reader` during Camera Pro recording/pacing (restoring `IFV1` on exit without setting `avcFailed`), and automatic fallback to `jpeg-v1` after persistent corrupt headers or undecodable frames (`avcErrors` across reconnects + `avcNullStreak`).
- **Web (`relay/ifruit-relay.py`, synced via `scripts/sync-relay.sh`):**
  - Feature-detected `WebCodecs` (`VideoDecoder` + `EncodedVideoChunk`) behind explicit opt-in `localStorage.getItem('ifruit_avc') === '1'`, streaming `parseIfv1Header` + `ifv1Reader`, `frame.close()` in `finally`, automatic fallback to `jpeg-v1` on any error. Covered by `relay/test_web.cjs` (92/92 tests passing). The optional Python relay strips `X-iFruit-Video` before `proxy_mjpeg_latest` (and passes through raw `ifv1` responses if ever received) so WebCodecs clients never break behind Python relay.
- **iOS (`ios/Sources/ForwardCodec.swift` & `ios/Tests/ForwardCodecTests.swift`):**
  - Portable Foundation-only `IFV1` / `IFCA` v2 contract & `ForwardDecoderState` (excluded from Apple-only frameworks so `Package.swift` stays portable; `swift test` and `VideoToolbox` Xcode build pending macOS).

## 5. Ordered Implementation Plan for Resuming Agents
1. **Host H.264 encoder wrapper (`src/forward_video_enc.rs`):**
   - Reuse existing `openh264` crate (do **not** add FFmpeg/x264 to `Cargo.toml`) configured for low-latency Annex-B Baseline/Main, `512x1024` (phone) or `512x512` (camera viewfinder), zero B-frames, intra-refresh disabled in favor of on-demand `force_intra_frame()`.
   - Gate encoding strictly behind `has_avc_viewer()` so MJPEG-only sessions pay **zero** CPU cost.
   - Add `/stream` header negotiation in `src/server.rs` returning `IFV1` frames when `X-iFruit-Video: avc-v1` is requested.
2. **Go relay fan-out (`native/stream.go` + `relay.go`):**
   - Branch on `resp.Header.Get("X-iFruit-Video") == "avc-v1"` without changing the existing MJPEG path.
   - Use `CatchupGate` per slow viewer and coalesce upstream IDR requests (rate-limit to max 1/500 ms).
   - Add `POST /api/resync?idr=1` or internal control channel signal for instant IDR recovery on new subscriber join.
3. **Android `MediaCodec` forward decoder (`ForwardVideoDecoder.java`):**
   - Mirror `AvcSurface` / `ShareAvc` patterns; render decoded H.264 straight to a `TextureView`/`Surface` layered with `PhoneScreen` (respecting `EdgeFill`, rotation, and `route_id` matching).
   - Wire `ForwardCodec.DecoderState` so 3 consecutive codec errors transparently reopen `/stream` in `jpeg-v1` mode with a toast/log line.
   - Feed raw `IFV1` Annex-B samples directly into `CameraClip` (`MediaMuxer`) during Camera Pro recording to eliminate double-encode CPU/battery burn.
4. **Web client `WebCodecs` decoder (`relay/ifruit-relay.py` → `scripts/sync-relay.sh`):**
   - Feature-detect `typeof VideoDecoder === 'function'`. If present and user enables **Low-bandwidth video**, parse `IFV1`, feed `EncodedVideoChunk` into `VideoDecoder`, and draw `VideoFrame` onto `<canvas>`; immediately `frame.close()`. Fall back to MJPEG on any error or unsupported browser.
5. **iOS `VideoToolbox` decoder (`ios/Sources/ForwardVideoDecoder.swift`):**
   - Parse `IFV1`, extract SPS/PPS from Annex-B keyframes, feed `VTDecompressionSession` outputting `CVPixelBuffer` to a `CALayer` / `MTKView`.
6. **Optional Opus for `IFCA` (phase 2):**
   - Only add an Opus crate/dependency after evaluating pure-Rust or bundled `libopus` packaging across PengVIn (Linux) and Vodka (Windows MinGW/MSVC). Keep PCM16 as default until both runners and clients pass call-quality checks.

## 6. Verification & Measured Benchmarks (2027-01-01)
- **Automated suites:** `bash scripts/check.sh` passes across Go `-race` (`14.553s`), `scripts/test-native.py`, Rust `clippy --locked -D warnings` + 423 tests, Python/Node web (92/92 tests including WebCodecs mock + fallback), 82 PengVIn helper tests, and all Android JVM/transport/privacy/AR tests.
  - Note: `swift` is not installed on this Linux host, so `ios/Tests/ForwardCodecTests.swift` and a `VideoToolbox` Xcode build were not executed here.
- **Host encode benchmark (`512x1024`, 120 moving checkerboard+bar frames, release build):**
  - `openh264` (`ForwardH264Encoder` settings): **`380,035 B`** total (`idr_avg = 8,384 B`, `p_avg = 3,078 B`), **`2.60 ms/frame`**
  - `image` JPEG q62: **`2,725,897 B`** total (`avg = 22,716 B`), **`6.39 ms/frame`**
  - **Result:** **86.1% smaller (`7.17×`)** and **2.46× faster** than pure-Rust `image` JPEG encode.
- **Physical-phone live Wi-Fi benchmark (side-by-side `com.gta6.ifruit.preview`, `IFRUIT_ANDROID_PORT=53317` on `192.168.2.37` via compiled Go relay):**
  - **Devices:** REDMAGIC 9 (`NX769J`, `192.168.2.124`) and Fold7 (`SM-F966W`, `192.168.2.56`); production `com.gta6.ifruit` (and `com.gta6.ifruit.qa` on Fold7) untouched.
  - **Hardware decoder:** Both phones opened Qualcomm `c2.qti.avc.decoder (512x1024)` and decoded smoothly at exact 30.0 FPS (REDMAGIC 9: `1,080` frames; Fold7: `450` frames). Screencaps on both devices confirmed crisp, correctly colored `512x1024` moving video with edge fill.
  - **Simultaneous 2-phone Wi-Fi throughput (5.00 s window, 30 FPS/phone):**
    - `jpeg-v1` baseline: `299 frames`, `6,820,108 B`, **`1,332.0 KB/s`** (`59.8 agg fps`)
    - `IFV1 avc-v1`: `299 frames`, `955,330 B`, **`186.6 KB/s`** (`59.8 agg fps`)
    - **Measured Wi-Fi savings:** **`86.0%` (`7.14×` smaller)**.
  - **Corrupt-stream resilience & fallback:**
    - Mid-stream corrupt `IFV1` H.264 payloads (`0xDEADBEEF`): `c2.qti.avc.decoder` performed hardware error concealment with zero crashes.
    - Cold-start corrupt `IFV1` H.264 payloads from frame 0: both phones automatically tripped MJPEG fallback (`fallback_jpeg_streams = 2`, `idr_requests = 2`) and resumed streaming on `jpeg-v1` with zero crashes (`adb logcat -d -b crash` clean on both phones).
- **Phase 2 remaining (out of scope for this commit):**
  - Opus audio payload encoding/decoding (`IFCA` v2 wire flags/helpers are already in place; bundling `libopus` across PengVIn Linux & Vodka Windows remains phase 2).
  - Live-game end-to-end Camera Pro / Tailscale benchmark and iOS `VideoToolbox` Xcode build on macOS.

## 7. Non-Goals & Rollback
- **Non-goals:** Replacing the reverse Android→game H.264/UDP path, forcing WebRTC/TURN infrastructure for LAN users, or removing MJPEG fallback.
- **Rollback:** Disable **Forward H.264** toggle in Setup (or omit `X-iFruit-Video: avc-v1`); relay/host immediately serves v1.1.0 MJPEG.
