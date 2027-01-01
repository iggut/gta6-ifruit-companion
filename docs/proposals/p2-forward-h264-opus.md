# P2 — Forward H.264 / WebCodecs Stream (PC → Phone/Web) & Opus Call Audio

**Rank:** 2 of 8 (Very High Impact) · **Effort / Risk:** High / Medium · **Status:** Scaffolded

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

## 4. Scaffolding Already Provided
- `pengvin/ifruit-companion/src/forward_video.rs` (declared `#[allow(dead_code)] mod forward_video;` in `src/lib.rs`)
  - `IFV1_MAGIC`, `IFV1_HEADER_LEN = 24`, `MAX_FRAME_PAYLOAD`, `FLAG_KEYFRAME`, `FLAG_ANNEX_B`, `FLAG_CAMERA_MODE`
  - `ForwardCodec` (`Jpeg`, `H264`), `Ifv1Header`, `CodecPolicy` (`select_codec`), `encode_frame_packet` / `decode_frame_packet`
  - `IFCA` v2 helpers: `AudioCodec` (`Pcm16`, `Opus`), `IFCA_FLAG_SPEECH_ACTIVE`, `IFCA_FLAG_CODEC_OPUS`, `audio_codec_from_flags`, `encode_ifca_flags`
  - Full `#[cfg(test)]` suite covering round-trips, corruption/truncation rejection, hysteresis, and `IFCA` compatibility.
- `pengvin/ifruit-companion/native/forward_codec.go` + `forward_codec_test.go`
  - `NegotiateForwardVideo(acceptHeader, videoHeader string) forwardVideoMode`
  - `ParseIFV1Header([]byte)`, `CatchupGate` (`ShouldForward(hdr)` + `ResetForDrop()` IDR state machine)
- `android/src/com/gta6/ifruit/ForwardCodec.java` + `android/tests/ForwardCodecTest.java`
  - `Header` parser, `DecoderState` (IDR gating + error-count auto-fallback to MJPEG), `requestHeaders()`.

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

## 6. Verification & Acceptance Criteria
- **Unit tests:** `cargo test`, `go test -race`, `bash android/tests/run.sh`, `node --test relay/test_web.cjs` (once web reader added).
- **Fallback matrix:** Force decoder error, drop 5 packets mid-stream, connect a v1.1.0 client with no `X-iFruit-Video` header — every case renders cleanly without black screens or stuck frames.
- **Live benchmark (PengVIn + Vodka, REDMAGIC 9 + Fold7):** Compare MJPEG vs. `IFV1` H.264 over Wi-Fi and Tailscale during 60 s Camera Pro pan: measure Mbit/s, median/p95 frame age, phone temperature/current, desktop frame time, and clip gaps > 250 ms.

## 7. Non-Goals & Rollback
- **Non-goals:** Replacing the reverse Android→game H.264/UDP path, forcing WebRTC/TURN infrastructure for LAN users, or removing MJPEG fallback.
- **Rollback:** Disable **Forward H.264** toggle in Setup (or omit `X-iFruit-Video: avc-v1`); relay/host immediately serves v1.1.0 MJPEG.
