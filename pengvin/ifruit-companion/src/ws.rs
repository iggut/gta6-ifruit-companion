//! Zero-dependency RFC 6455 WebSocket endpoint for low-latency touch, gyro look, camera controls,
//! live stream config, and instant server-pushed status snapshots.
//!
//! Uses only crates already shared by PengVIn and Vodka (`axum`, `hyper`, `hyper-util`, `tokio`,
//! `serde`, `serde_json`) so neither workspace needs new dependencies or lockfile changes.

use std::future::poll_fn;
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

use axum::extract::{Request as HttpRequest, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use hyper_util::rt::TokioIo;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

use crate::server::{self, Bridge, Control, DEFAULT_BUTTON_MS, MAX_BUTTON_MS, MIN_BUTTON_MS};

const WS_GUID: &[u8] = b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const MAX_FRAME_LEN: usize = 8192;

#[derive(Deserialize)]
struct WsCommand {
    t: String,
    x: Option<f32>,
    y: Option<f32>,
    down: Option<u8>,
    cancel: Option<u8>,
    held_ms: Option<u32>,
    wheel: Option<i32>,
    dx: Option<f32>,
    dy: Option<f32>,
    action: Option<String>,
    #[cfg(unix)]
    text: Option<String>,
    call_id: Option<u32>,
    #[cfg(unix)]
    offer_id: Option<u32>,
    revision: Option<u32>,
    #[cfg(not(feature = "standalone"))]
    world: Option<bool>,
    #[cfg(not(feature = "standalone"))]
    roads: Option<[i16; 2]>,
    #[cfg(not(feature = "standalone"))]
    enabled: Option<bool>,
    #[cfg(not(feature = "standalone"))]
    claim_audio: Option<bool>,
    #[cfg(not(feature = "standalone"))]
    route: Option<String>,
    btn: Option<String>,
    route_id: Option<u32>,
    keys: Option<Vec<String>>,
    ms: Option<u64>,
    replace: Option<u8>,
    fps: Option<u32>,
    quality: Option<u8>,
    #[cfg(unix)]
    yaw: Option<f32>,
    #[cfg(unix)]
    pitch: Option<f32>,
    #[cfg(unix)]
    roll: Option<f32>,
    #[cfg(unix)]
    swing: Option<u8>,
    #[cfg(unix)]
    sx: Option<f32>,
    #[cfg(unix)]
    sy: Option<f32>,
    #[cfg(unix)]
    strength: Option<f32>,
}

/// Pure-Rust RFC 3174 SHA-1 digest (used solely for the RFC 6455 handshake accept key).
fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xefcd_ab89;
    let mut h2: u32 = 0x98ba_dcfe;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xc3d2_e1f0;

    let bit_len = (data.len() as u64) * 8;
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 80];
    for chunk in msg.as_chunks::<64>().0 {
        for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5a82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ed9_eba1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1b_bcdcu32),
                _ => (b ^ c ^ d, 0xca62_c1d6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    let mut out = [0u8; 20];
    out[0..4].copy_from_slice(&h0.to_be_bytes());
    out[4..8].copy_from_slice(&h1.to_be_bytes());
    out[8..12].copy_from_slice(&h2.to_be_bytes());
    out[12..16].copy_from_slice(&h3.to_be_bytes());
    out[16..20].copy_from_slice(&h4.to_be_bytes());
    out
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub(crate) fn accept_key(client_key: &str) -> String {
    let mut buf = Vec::with_capacity(client_key.len() + WS_GUID.len());
    buf.extend_from_slice(client_key.trim().as_bytes());
    buf.extend_from_slice(WS_GUID);
    base64_encode(&sha1(&buf))
}

// select! may drop the read future whenever a status push wins. Keep both the
// bytes and the cursor in session storage so the next poll resumes at the same byte.
#[derive(Default)]
struct FrameReader {
    bytes: Vec<u8>,
    filled: usize,
}

impl FrameReader {
    async fn fill<S: AsyncRead + Unpin>(
        &mut self,
        stream: &mut S,
        target: usize,
    ) -> io::Result<()> {
        if self.filled >= target {
            return Ok(());
        }
        self.bytes.resize(target, 0);
        while self.filled < target {
            let n = poll_fn(|cx| {
                let mut buf = ReadBuf::new(&mut self.bytes[self.filled..]);
                match Pin::new(&mut *stream).poll_read(cx, &mut buf) {
                    Poll::Ready(Ok(())) => Poll::Ready(Ok(buf.filled().len())),
                    Poll::Ready(Err(err)) => Poll::Ready(Err(err)),
                    Poll::Pending => Poll::Pending,
                }
            })
            .await?;
            if n == 0 {
                return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
            }
            self.filled += n;
        }
        Ok(())
    }
}

async fn write_all<S: AsyncWrite + Unpin>(stream: &mut S, src: &[u8]) -> io::Result<()> {
    let mut written = 0;
    while written < src.len() {
        let n = poll_fn(|cx| Pin::new(&mut *stream).poll_write(cx, &src[written..])).await?;
        if n == 0 {
            return Err(io::Error::from(io::ErrorKind::WriteZero));
        }
        written += n;
    }
    poll_fn(|cx| Pin::new(&mut *stream).poll_flush(cx)).await
}

fn encode_frame(opcode: u8, payload: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(payload.len() + 4);
    frame.push(0x80 | (opcode & 0x0f));
    if payload.len() < 126 {
        frame.push(payload.len() as u8);
    } else if payload.len() <= u16::MAX as usize {
        frame.push(126);
        frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    } else {
        frame.push(127);
        frame.extend_from_slice(&(payload.len() as u64).to_be_bytes());
    }
    frame.extend_from_slice(payload);
    frame
}

async fn send_frame<S: AsyncWrite + Unpin>(
    stream: &mut S,
    opcode: u8,
    payload: &[u8],
) -> io::Result<()> {
    let frame = encode_frame(opcode, payload);
    write_all(stream, &frame).await
}

enum WsFrame<'a> {
    Text(&'a str),
    Ping(&'a [u8]),
    Pong,
    Close,
    Ignore,
}

async fn read_frame<'a, S: AsyncRead + Unpin>(
    stream: &mut S,
    buf: &'a mut FrameReader,
) -> io::Result<WsFrame<'a>> {
    buf.fill(stream, 2).await?;
    let first = buf.bytes[0];
    let second = buf.bytes[1];
    let opcode = first & 0x0f;
    if second & 0x80 == 0 || first & 0xf0 != 0x80 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid websocket frame flags",
        ));
    }
    let (len, mask_at) = match second & 0x7f {
        126 => {
            buf.fill(stream, 4).await?;
            (u16::from_be_bytes([buf.bytes[2], buf.bytes[3]]) as u64, 4)
        }
        127 => {
            buf.fill(stream, 10).await?;
            let mut ext = [0; 8];
            ext.copy_from_slice(&buf.bytes[2..10]);
            (u64::from_be_bytes(ext), 10)
        }
        n => (u64::from(n), 2),
    };
    if opcode >= 0x8 && len > 125 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "control frame too large",
        ));
    }
    if len > MAX_FRAME_LEN as u64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "websocket frame too large",
        ));
    }
    let payload_at = mask_at + 4;
    buf.fill(stream, payload_at + len as usize).await?;
    // No suspension points remain. Commit this frame exactly once.
    buf.filled = 0;
    let (header, payload) = buf.bytes.split_at_mut(payload_at);
    for (i, byte) in payload.iter_mut().enumerate() {
        *byte ^= header[mask_at + (i & 3)];
    }
    match opcode {
        0x1 => std::str::from_utf8(payload)
            .map(WsFrame::Text)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid utf8")),
        0x8 => Ok(WsFrame::Close),
        0x9 => Ok(WsFrame::Ping(payload)),
        0xA => Ok(WsFrame::Pong),
        _ => Ok(WsFrame::Ignore),
    }
}

#[cfg(test)]
fn status_message(bridge: &Bridge) -> String {
    socket_status_message(bridge, None)
}

fn socket_status_message(bridge: &Bridge, socket: Option<u64>) -> String {
    let mut val = bridge.status_for_socket(socket);
    if let Value::Object(ref mut map) = val {
        map.insert("t".into(), json!("status"));
    }
    val.to_string()
}

fn rejection(command: &str, reason: &str) -> Option<String> {
    Some(json!({"t":"error", "command":command, "error":reason}).to_string())
}

#[cfg(test)]
fn handle_command(
    bridge: &Arc<Bridge>,
    touch: &server::TouchSession<'_>,
    text: &str,
) -> Option<String> {
    #[cfg(not(feature = "standalone"))]
    let (audio_tx, _) = tokio::sync::mpsc::channel(8);
    handle_command_with_audio(
        bridge,
        touch,
        text,
        #[cfg(not(feature = "standalone"))]
        &audio_tx,
    )
}

fn handle_command_with_audio(
    bridge: &Arc<Bridge>,
    touch: &server::TouchSession<'_>,
    text: &str,
    #[cfg(not(feature = "standalone"))] audio_tx: &tokio::sync::mpsc::Sender<
        server::StoryAudioFrame,
    >,
) -> Option<String> {
    let Ok(cmd) = serde_json::from_str::<WsCommand>(text) else {
        return rejection("unknown", "invalid_command");
    };
    if server::reverse::active() && cmd.t != "ping" {
        return rejection(&cmd.t, "android_tile");
    }
    let duration = Duration::from_millis(
        cmd.ms
            .unwrap_or(DEFAULT_BUTTON_MS)
            .clamp(MIN_BUTTON_MS, MAX_BUTTON_MS),
    );
    let replace = cmd.replace.unwrap_or(0) != 0;
    let result = match cmd.t.as_str() {
        #[cfg(not(feature = "standalone"))]
        "phone_alert" => {
            // The common parser accepts extra keys. This command has no payload.
            if serde_json::from_str::<Value>(text).is_ok_and(|v| v == json!({"t":"phone_alert"}))
                && touch.phone_alert(std::time::Instant::now())
            {
                return None;
            }
            return rejection("phone_alert", "unavailable");
        }
        #[cfg(not(feature = "standalone"))]
        "gps" => {
            let now = std::time::Instant::now();
            let position = match (cmd.action.as_deref(), cmd.x, cmd.y) {
                (Some("map"), None, None) => {
                    return Some(
                        bridge
                            .gps
                            .snapshot(touch.id, now, cmd.world == Some(true), cmd.roads)
                            .to_string(),
                    );
                }
                (Some("set"), Some(x), Some(y)) => Some((x, y)),
                (Some("clear"), None, None) => None,
                (Some("teleport"), Some(x), Some(y)) => {
                    if bridge.gps.queue_teleport(
                        touch.id,
                        cmd.revision.unwrap_or_default(),
                        (x, y),
                        now,
                    ) {
                        return None;
                    }
                    return rejection("gps", "stale_map");
                }
                _ => return rejection("gps", "stale_map"),
            };
            if bridge
                .gps
                .queue(touch.id, cmd.revision.unwrap_or_default(), position, now)
            {
                return None;
            }
            return rejection("gps", "stale_map");
        }
        "ping" => return Some(r#"{"t":"pong"}"#.to_string()),
        #[cfg(unix)]
        "preview_step" => {
            if touch.browse(
                cmd.route_id.unwrap_or_default(),
                cmd.revision.unwrap_or_default(),
                cmd.action.as_deref().unwrap_or_default(),
            ) {
                return None;
            }
            return rejection("preview_step", "stale_route");
        }
        #[cfg(unix)]
        "catalog_search" => touch.catalog_search(cmd.route_id, cmd.text),
        #[cfg(unix)]
        "phone_text" => touch.phone_text(
            cmd.route_id,
            cmd.action.as_deref().unwrap_or_default(),
            cmd.text,
        ),
        #[cfg(unix)]
        "phone_offer" => touch.phone_offer(
            cmd.offer_id.unwrap_or_default(),
            cmd.revision.unwrap_or_default(),
            cmd.action.as_deref().unwrap_or_default(),
        ),
        #[cfg(not(feature = "standalone"))]
        "story_call" => {
            let now = std::time::Instant::now();
            let live = bridge.events.call_snapshot(now);
            let cid = cmd.call_id.unwrap_or_default();
            let calls = &bridge.story_call;
            let action = cmd.action.as_deref().unwrap_or_default();
            let result = match action {
                "ready" => {
                    let Some(enabled) = cmd.enabled else {
                        return rejection("story_call", "invalid_action");
                    };
                    calls.set_ready(touch.id, enabled);
                    true
                }
                "audio_claim" => calls.claim_audio(touch.id, cid, audio_tx.clone(), live, now),
                "audio_release" => calls.release_audio(touch.id, cid),
                "audio_ack" => {
                    return if calls.ack_audio(touch.id, cid, live, now) {
                        None
                    } else {
                        rejection("story_call", "audio_lease_lost")
                    };
                }
                "pc_audio" => match cmd.route.as_deref() {
                    Some("pc") => calls.release_audio(touch.id, cid),
                    Some("phone") => calls.claim_audio(touch.id, cid, audio_tx.clone(), live, now),
                    _ => return rejection("story_call", "invalid_action"),
                },
                "answer" | "decline" | "hangup" => {
                    let act = match action {
                        "answer" => server::StoryCallAction::Answer,
                        "decline" => server::StoryCallAction::Decline,
                        _ => server::StoryCallAction::Hangup,
                    };
                    calls.queue_action(
                        touch.id,
                        cid,
                        cmd.revision.unwrap_or_default(),
                        act,
                        cmd.claim_audio.unwrap_or(false).then(|| audio_tx.clone()),
                        live,
                        now,
                    )
                }
                _ => return rejection("story_call", "invalid_action"),
            };
            if result {
                bridge.notify_status();
                return None;
            }
            let reason = if matches!(action, "answer" | "decline" | "hangup") {
                "call_unavailable"
            } else {
                "audio_unavailable"
            };
            return rejection("story_call", reason);
        }
        "phone_call" => touch.phone_call(
            cmd.call_id.unwrap_or_default(),
            cmd.revision.unwrap_or_default(),
            cmd.action.as_deref().unwrap_or_default(),
        ),
        "touch" => touch.send(server::TouchEvent {
            x: cmd.x,
            y: cmd.y,
            down: cmd.down,
            wheel: cmd.wheel,
            cancel: cmd.cancel,
            held_ms: cmd.held_ms,
            route_id: cmd.route_id,
        }),
        "look" => {
            // Continuous gyro updates should never flood clients with errors.
            if let (Some(dx), Some(dy)) = (cmd.dx, cmd.dy)
                && dx.is_finite()
                && dy.is_finite()
            {
                let _ = server::apply_look(bridge, dx, dy, cmd.route_id);
            }
            return None;
        }
        #[cfg(unix)]
        "phone_motion" => {
            // Continuous gyro pose/swing updates are fire-and-forget.
            if let (Some(yaw), Some(pitch), Some(roll)) = (cmd.yaw, cmd.pitch, cmd.roll) {
                let swing = cmd.swing.unwrap_or(0) != 0;
                let sx = cmd.sx.unwrap_or(0.0);
                let sy = cmd.sy.unwrap_or(0.0);
                let strength = cmd.strength.unwrap_or(0.0);
                let _ = server::apply_phone_motion(
                    bridge,
                    yaw,
                    pitch,
                    roll,
                    swing,
                    sx,
                    sy,
                    strength,
                    cmd.route_id,
                );
            }
            return None;
        }
        "camera" => server::apply_camera_action(
            bridge,
            cmd.action.as_deref().unwrap_or_default(),
            None,
            cmd.route_id,
        ),
        "input" => bridge.try_button(
            cmd.btn.as_deref().unwrap_or_default(),
            duration,
            replace,
            cmd.route_id,
        ),
        "seq" => {
            let keys = cmd.keys.unwrap_or_default();
            if keys.is_empty() {
                return rejection("seq", "empty_keys");
            }
            if keys.len() > server::MAX_SEQ_KEYS {
                return rejection("seq", "too_many_keys");
            }
            let mut controls = Vec::with_capacity(keys.len());
            for name in &keys {
                let Some(key) = server::parse_button(name) else {
                    return rejection("seq", "invalid_button");
                };
                controls.push(Control::Button(key, duration));
            }
            bridge.try_sequence(&controls, replace, cmd.route_id)
        }
        "config" => {
            if cmd.fps.is_none() && cmd.quality.is_none() {
                return rejection("config", "missing_config");
            }
            server::apply_config(bridge, cmd.fps, cmd.quality);
            return None;
        }
        "unlock" | "lock" => {
            let control = if cmd.t == "unlock" {
                Control::Open
            } else {
                Control::Stow
            };
            let result = bridge.try_enqueue(&[control], false);
            bridge.notify_status();
            result
        }
        "resync" => {
            bridge.latest.send_if_modified(|frame| frame.is_some());
            return None;
        }
        "quick_messages" => {
            let result = server::apply_quick_messages(bridge);
            bridge.notify_status();
            result
        }
        _ => return rejection("unknown", "invalid_command"),
    };
    // Only errors need a reply. Successful commands remain fire-and-forget.
    result.err().and_then(|e| rejection(&cmd.t, e.1))
}

async fn run_session<S: AsyncRead + AsyncWrite + Unpin>(
    mut stream: S,
    bridge: Arc<Bridge>,
    preview: bool,
    _alert_epoch: Option<u64>,
) {
    let touch = server::TouchSession::new(&bridge);
    #[cfg(not(feature = "standalone"))]
    let touch = {
        let mut touch = touch;
        touch.alert_epoch = _alert_epoch;
        touch
    };
    let mut status_rx = bridge.status_tx.subscribe();
    let mut auth_rx = bridge.auth_tx.subscribe();
    let mut sounds = bridge.sounds.subscribe();
    let mut cards = preview.then(|| bridge.preview_tx.subscribe());
    #[cfg(not(feature = "standalone"))]
    let (audio_tx, mut audio_rx) = tokio::sync::mpsc::channel::<server::StoryAudioFrame>(8);
    if let Some(rx) = cards.as_mut()
        && rx.borrow().len() > 5
    {
        rx.mark_changed();
    }
    #[cfg(unix)]
    let mut weapon_hits = bridge.weapon_hits.subscribe();
    let mut frame_buf = FrameReader::default();
    // Push the current snapshot immediately on connect.
    let initial = socket_status_message(&bridge, Some(touch.id));
    if send_frame(&mut stream, 0x1, initial.as_bytes())
        .await
        .is_err()
    {
        return;
    }
    loop {
        if bridge.stopping.load(std::sync::atomic::Ordering::Relaxed) {
            let _ = send_frame(&mut stream, 0x8, &[]).await;
            break;
        }
        tokio::select! {
            frame = read_frame(&mut stream, &mut frame_buf) => {
                match frame {
                    Ok(WsFrame::Text(text)) => {
                        if let Some(reply) = handle_command_with_audio(
                            &bridge,
                            &touch,
                            text,
                            #[cfg(not(feature = "standalone"))]
                            &audio_tx,
                        )
                            && send_frame(&mut stream, 0x1, reply.as_bytes()).await.is_err()
                        {
                            break;
                        }
                    }
                    Ok(WsFrame::Ping(payload)) => {
                        if send_frame(&mut stream, 0xA, payload).await.is_err() {
                            break;
                        }
                    }
                    Ok(WsFrame::Pong | WsFrame::Ignore) => {}
                    Ok(WsFrame::Close) => {
                        let _ = send_frame(&mut stream, 0x8, &[]).await;
                        break;
                    }
                    Err(_) => break,
                }
            }
            sound = sounds.recv() => {
                // Audio never participates in status snapshots. A slow reader
                // skips old effects instead of hearing a burst on reconnect.
                match sound {
                    Ok(event) => {
                        if let Some(msg) = touch.sound_message(event)
                            && send_frame(&mut stream, 0x1, msg.as_bytes()).await.is_err()
                        {
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        sounds = sounds.resubscribe();
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
            image = async {
                let Some(rx) = cards.as_mut() else { return std::future::pending().await; };
                rx.changed().await.ok()?;
                Some(rx.borrow_and_update().clone())
            } => {
                let Some(image) = image else { break };
                if send_frame(&mut stream, 0x2, &image).await.is_err() { break; }
            }
            #[cfg(not(feature = "standalone"))]
            audio_pkt = audio_rx.recv() => {
                let Some(pkt) = audio_pkt else { break };
                let now = std::time::Instant::now();
                if bridge.story_call.may_send(touch.id, &pkt, bridge.events.call_snapshot(now), now)
                    && send_frame(&mut stream, 0x2, &pkt.bytes).await.is_err() {
                    break;
                }
            }
            #[cfg(unix)]
            hit = weapon_hits.recv() => {
                match hit {
                    Ok(strength) => {
                        let clamped = if strength.is_finite() {
                            strength.clamp(0.0, 1.0)
                        } else {
                            0.5
                        };
                        let msg = json!({"t":"weapon_hit", "strength": clamped}).to_string();
                        if send_frame(&mut stream, 0x1, msg.as_bytes()).await.is_err() {
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        weapon_hits = weapon_hits.resubscribe();
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
            changed = auth_rx.changed() => {
                let _ = changed;
                let _ = send_frame(&mut stream, 0x8, &[]).await;
                break;
            }
            changed = status_rx.changed() => {
                if changed.is_err() {
                    break;
                }
                let msg = socket_status_message(&bridge, Some(touch.id));
                if send_frame(&mut stream, 0x1, msg.as_bytes()).await.is_err() {
                    break;
                }
            }
        }
    }
}

fn origin_allowed(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else {
        // Native clients (Android WsClient, CLI tools) omit Origin.
        return true;
    };
    let Ok(origin) = origin.to_str() else {
        return false;
    };
    let origin = origin.trim();
    let rest = if origin.len() >= 7 && origin[..7].eq_ignore_ascii_case("http://") {
        &origin[7..]
    } else if origin.len() >= 8 && origin[..8].eq_ignore_ascii_case("https://") {
        &origin[8..]
    } else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or_default().trim();
    let Some(host) = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return false;
    };
    !authority.is_empty() && authority.eq_ignore_ascii_case(host)
}

fn valid_upgrade_headers(headers: &HeaderMap) -> Option<String> {
    let upgrade = headers
        .get(header::UPGRADE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let conn = headers
        .get(header::CONNECTION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    if !upgrade.eq_ignore_ascii_case("websocket")
        || !conn
            .split(',')
            .any(|part| part.trim().eq_ignore_ascii_case("upgrade"))
    {
        return None;
    }
    let key = headers
        .get(header::SEC_WEBSOCKET_KEY)?
        .to_str()
        .ok()?
        .trim();
    if key.is_empty() {
        return None;
    }
    Some(key.to_string())
}

pub async fn upgrade(State(bridge): State<Arc<Bridge>>, req: HttpRequest) -> Response {
    let epoch = bridge.auth_epoch.load(std::sync::atomic::Ordering::Acquire);
    if !bridge.raw_authorized(req.headers(), req.uri().query()) {
        return (
            StatusCode::UNAUTHORIZED,
            axum::Json(json!({"ok": false, "error": "unauthorized"})),
        )
            .into_response();
    }
    if !origin_allowed(req.headers()) {
        return (
            StatusCode::FORBIDDEN,
            axum::Json(json!({"ok": false, "error": "forbidden_origin"})),
        )
            .into_response();
    }
    let Some(key) = valid_upgrade_headers(req.headers()) else {
        return (
            StatusCode::BAD_REQUEST,
            axum::Json(json!({"ok": false, "error": "expected_websocket_upgrade"})),
        )
            .into_response();
    };
    let preview = req
        .headers()
        .get("x-ifruit-preview")
        .is_some_and(|v| v == "1");
    let accept = accept_key(&key);
    let Ok(accept_hdr) = HeaderValue::from_str(&accept) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let alert_epoch = bridge.raw_authorized(req.headers(), None).then_some(epoch);
    let on_upgrade = hyper::upgrade::on(req);
    tokio::spawn(async move {
        if let Ok(upgraded) = on_upgrade.await {
            run_session(TokioIo::new(upgraded), bridge, preview, alert_epoch).await;
        }
    });
    Response::builder()
        .status(StatusCode::SWITCHING_PROTOCOLS)
        .header(header::UPGRADE, "websocket")
        .header(header::CONNECTION, "Upgrade")
        .header(header::SEC_WEBSOCKET_ACCEPT, accept_hdr)
        .body(axum::body::Body::empty())
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    #[cfg(not(feature = "standalone"))]
    #[test]
    fn story_audio_ownership_is_socket_scoped_across_the_real_command_parser() {
        let b = Arc::new(Bridge::new(server::Config::test_config()));
        b.story_call.test_audio.store(true, Ordering::Relaxed);
        let first = server::TouchSession::new(&b);
        let other = server::TouchSession::new(&b);
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let now = std::time::Instant::now();
        b.events.sample(
            now,
            Some(server::handset::Call {
                object: 77,
                name: "Contact".to_string(),
                icon: 0,
                tone: 2,
            }),
            Some(15),
            vec![],
            None,
        );
        let (cid, revision, _) = b.events.call_snapshot(now).unwrap();
        let request = |touch: &server::TouchSession<'_>, json: Value| {
            handle_command_with_audio(&b, touch, &json.to_string(), &tx)
        };
        let answer = json!({"t":"story_call","action":"answer","call_id":cid,"revision":revision,"claim_audio":true});
        assert!(request(&first, answer.clone()).is_some());
        for session in [&first, &other] {
            assert!(
                request(
                    session,
                    json!({"t":"story_call","action":"ready","enabled":true})
                )
                .is_none()
            );
        }
        assert!(request(&first, answer.clone()).is_none());
        assert!(request(&other, answer).is_some());
        assert_eq!(
            b.status_for_socket(Some(first.id))["story_call"]["audio_owned"],
            false
        );
        assert_eq!(
            b.story_call
                .poll_key_edge(b.events.call_snapshot(now), 15, now),
            Some((0x26, true))
        );
        b.events.sample(now, None, Some(4), vec![], None);
        b.story_call.refresh_gates(false, true, cid, now);
        let status = |id| {
            serde_json::from_str::<Value>(&socket_status_message(&b, Some(id))).unwrap()["story_call"].clone()
        };
        assert_eq!(status(first.id)["audio_owned"], true);
        assert_eq!(status(other.id)["audio_owned"], false);
        assert_eq!(status(other.id)["audio_routed"], true);
        assert_eq!(b.status_json()["story_call"]["audio_owned"], false);
        for action in ["audio_ack", "audio_claim", "audio_release", "pc_audio"] {
            assert!(
                request(
                    &other,
                    json!({"t":"story_call","action":action,"call_id":cid,"route":"pc"})
                )
                .is_some()
            );
            assert!(
                request(
                    &first,
                    json!({"t":"story_call","action":action,"call_id":cid+1,"route":"pc"})
                )
                .is_some()
            );
            assert!(
                request(
                    &first,
                    json!({"t":"story_call","action":action,"route":"pc"})
                )
                .is_some()
            );
        }
        let mut pcm = [0u8; crate::story_call_audio::PACKET_LEN];
        pcm[..4].copy_from_slice(b"IFCA");
        pcm[4..8].copy_from_slice(&cid.to_le_bytes());
        b.forward_story_call_audio(
            Arc::from(pcm.as_slice()),
            b.story_call.generation().unwrap(),
        );
        let frame = rx.try_recv().unwrap();
        assert_eq!(frame.bytes.as_ref(), pcm.as_slice());
        assert!(
            request(
                &first,
                json!({"t":"story_call","action":"pc_audio","call_id":cid,"route":"pc"})
            )
            .is_none()
        );
        assert_eq!(status(first.id)["audio_routed"], false);
        assert!(
            !b.story_call
                .may_send(first.id, &frame, b.events.call_snapshot(now), now)
        );
        assert!(
            request(
                &other,
                json!({"t":"story_call","action":"audio_claim","call_id":cid})
            )
            .is_none()
        );
        assert_eq!(status(other.id)["audio_owned"], true);
        drop(other);
        assert_eq!(status(first.id)["audio_routed"], false);
        b.events.sample(now, None, Some(5), vec![], None);
        assert!(
            request(
                &first,
                json!({"t":"story_call","action":"audio_claim","call_id":cid})
            )
            .is_some()
        );
    }

    async fn read_exact<S: AsyncRead + Unpin>(stream: &mut S, dst: &mut [u8]) -> io::Result<()> {
        let mut buf = FrameReader::default();
        buf.fill(stream, dst.len()).await?;
        dst.copy_from_slice(&buf.bytes);
        Ok(())
    }

    fn encode_masked(opcode: u8, payload: &[u8], mask: [u8; 4]) -> Vec<u8> {
        let mut out = Vec::with_capacity(payload.len() + 8);
        out.push(0x80 | (opcode & 0x0f));
        if payload.len() < 126 {
            out.push(0x80 | payload.len() as u8);
        } else {
            out.push(0x80 | 126);
            out.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        }
        out.extend_from_slice(&mask);
        for (i, &b) in payload.iter().enumerate() {
            out.push(b ^ mask[i & 3]);
        }
        out
    }

    // Pause at a byte boundary until run_session writes the status we trigger.
    struct SplitSocket<'a> {
        bridge: &'a Bridge,
        bytes: &'a [u8],
        until_pause: usize,
        output: Vec<u8>,
    }

    impl AsyncRead for SplitSocket<'_> {
        fn poll_read(
            mut self: Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
            out: &mut ReadBuf<'_>,
        ) -> Poll<io::Result<()>> {
            if self.until_pause == 0 {
                self.bridge.ready.store(true, Ordering::Relaxed);
                self.bridge.notify_status();
                return Poll::Pending;
            }
            let n = self.until_pause.min(self.bytes.len()).min(out.remaining());
            out.put_slice(&self.bytes[..n]);
            self.bytes = &self.bytes[n..];
            self.until_pause -= n;
            Poll::Ready(Ok(()))
        }
    }

    impl AsyncWrite for SplitSocket<'_> {
        fn poll_write(
            mut self: Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
            bytes: &[u8],
        ) -> Poll<io::Result<usize>> {
            self.output.extend_from_slice(bytes);
            if self.until_pause == 0 {
                self.until_pause = usize::MAX;
            }
            Poll::Ready(Ok(bytes.len()))
        }

        fn poll_flush(
            self: Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
        ) -> Poll<io::Result<()>> {
            Poll::Ready(Ok(()))
        }

        fn poll_shutdown(
            self: Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
        ) -> Poll<io::Result<()>> {
            Poll::Ready(Ok(()))
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn status_push_preserves_every_frame_split_and_next_frame() {
        for padding in [0, 128] {
            let msg = format!(r#"{{"t":"input","btn":"A"}}{}"#, " ".repeat(padding));
            let mut wire = encode_masked(1, msg.as_bytes(), [1, 2, 3, 4]);
            let first_len = wire.len();
            wire.extend(encode_masked(9, b"next", [5, 6, 7, 8]));
            wire.extend(encode_masked(8, b"", [1, 2, 3, 4]));
            for split in 1..first_len {
                let bridge = Arc::new(Bridge::new(server::Config::test_config()));
                bridge.commands.lock().unwrap().ready = true;
                let mut stream = SplitSocket {
                    bridge: &bridge,
                    bytes: &wire,
                    until_pause: split,
                    output: Vec::new(),
                };
                let mut expected = encode_frame(1, status_message(&bridge).as_bytes());
                tokio::time::timeout(
                    Duration::from_secs(1),
                    run_session(&mut stream, Arc::clone(&bridge), false, None),
                )
                .await
                .unwrap();
                expected.extend(encode_frame(1, status_message(&bridge).as_bytes()));
                expected.extend(encode_frame(10, b"next"));
                expected.extend(encode_frame(8, b""));
                assert_eq!(stream.output, expected, "split at {split}");
                assert_eq!(
                    bridge.pop_command(),
                    Some(Control::Button(
                        0x0D,
                        Duration::from_millis(DEFAULT_BUTTON_MS)
                    ))
                );
                assert_eq!(bridge.pop_command(), None);
                assert!(stream.bytes.is_empty());
            }
        }
    }

    #[test]
    fn only_a_confirmed_call_end_can_return_to_the_open_phone() {
        let b = Bridge::new(server::Config::test_config());
        b.window_focused.store(true, Ordering::Release);
        b.ready.store(true, Ordering::Release);
        b.set_visible(true);
        let report = |phase: &str, revision, age| {
            b.calls.report(
                &json!({"owner":43,"name":"Harbor","phase":phase,"revision":revision}).to_string(),
                &b.notices,
                std::time::Instant::now() - std::time::Duration::from_secs(age),
            )
        };
        let marker = || b.status_json()["ended_call_id"].as_u64();
        report("ringing", 1, 2);
        report("closed", 2, 0);
        assert_eq!(marker(), None, "expired heartbeat");
        report("ringing", 3, 0);
        b.protect_call(true);
        let ringing = b.status_json()["phone_call"]["id"].as_u64().unwrap();
        report("connected", 4, 0);
        let connected = b.status_json()["phone_call"]["id"].as_u64().unwrap();
        assert_ne!(ringing, connected);
        report("closed", 3, 0);
        assert_eq!(marker(), None);
        report("closed", 5, 0);
        assert_eq!(marker(), None, "still protected");
        b.protect_call(false);
        assert_eq!(marker(), Some(connected));
        let other = b.latest.subscribe();
        assert_eq!(marker(), None);
        drop(other);
        b.set_visible(false);
        assert_eq!(marker(), None);
        b.set_visible(true);
        report("ringing", 6, 0);
        assert_eq!(marker(), None);
        assert_eq!(b.pop_command(), None);
    }

    #[test]
    fn only_a_protected_vise_call_can_request_the_viewer_to_yield() {
        let bridge = Arc::new(Bridge::new(server::Config::test_config()));
        bridge.window_focused.store(true, Ordering::Release);
        bridge.ready.store(true, Ordering::Release);
        bridge.set_visible(true);
        let viewer = bridge.latest.subscribe();
        let now = std::time::Instant::now();
        let report = |owner| {
            bridge.calls.report(
                &json!({"owner":owner,"name":"Harbor","phase":"ringing","revision":1}).to_string(),
                &bridge.notices,
                now,
            )
        };
        let requested = || bridge.status_json()["call_handoff"] == true;
        bridge.protect_call(true);
        assert!(!requested(), "native call alone");
        let protected = bridge.status_json();
        assert_eq!(protected["game_controls"], true);
        assert_eq!(protected["view_only"], true);
        assert_eq!(protected["touch"], false);
        assert!(protected["phone_call"].is_null());
        bridge.protect_call(false);
        assert!(bridge.status_json()["game_controls"].is_null());
        report(43);
        assert!(!requested(), "wait for the script thread to retire input");
        bridge.protect_call(true);
        assert!(requested());
        assert!(bridge.status_json()["game_controls"].is_null());
        assert!(bridge.status_json()["phone_call"].is_null());
        assert!(bridge.status_json()["view_only"] == true);
        let other = bridge.latest.subscribe();
        assert!(!requested(), "another stream would block the call");
        drop(other);
        for flag in [
            &bridge.camera_active,
            &bridge.app_screen,
            &bridge.stow_active,
        ] {
            flag.store(true, Ordering::Release);
            assert!(!requested());
            flag.store(false, Ordering::Release);
        }
        bridge.window_focused.store(false, Ordering::Release);
        assert!(!requested());
        bridge.window_focused.store(true, Ordering::Release);
        assert!(requested());
        report(44);
        assert!(!requested(), "competing owners");
        drop(viewer);
        assert!(bridge.status_json()["phone_call"].is_null());
        assert_eq!(bridge.pop_command(), None);
    }

    #[test]
    fn connection_retires_a_queued_cancel_without_sending_game_input() {
        use std::time::Instant;
        let bridge = Arc::new(Bridge::new(server::Config::test_config()));
        bridge.window_focused.store(true, Ordering::Release);
        bridge.ready.store(true, Ordering::Release);
        let socket = server::TouchSession::new(&bridge);
        let report = |phase: &str, revision: u32| {
            let body =
                json!({"owner":1, "dialer":7, "name":"Marina", "phase":phase, "revision":revision});
            bridge
                .calls
                .report(&body.to_string(), &bridge.notices, Instant::now());
            bridge.status_json()["phone_call"]["id"].as_u64().unwrap()
        };
        let cancel = |id: u64, revision: u32| {
            let cmd = json!({"t":"phone_call","call_id":id,"revision":revision,"action":"cancel"});
            handle_command(&bridge, &socket, &cmd.to_string())
        };
        let dialing = report("dialing", 1);
        assert!(cancel(dialing, 1).is_none());
        let connected = report("connected", 2);
        assert_ne!(dialing, connected);
        assert!(bridge.calls.take(true, Instant::now()).is_none());
        assert!(cancel(dialing, 1).is_some());
        assert!(cancel(connected, 2).is_some());
        assert_eq!(bridge.pop_command(), None);
    }

    #[test]
    fn vise_asi_delivers_scoped_call_input_once_and_drops_stale_actions() {
        let bridge = Arc::new(Bridge::new(server::Config::test_config()));
        bridge.window_focused.store(true, Ordering::Release);
        bridge.set_phone_events(true);
        let socket = server::TouchSession::new(&bridge);
        let report = |phase: &str, rev: u32| {
            let data = json!({"name":"Shop","owner":97,"phase":phase,"revision":rev});
            bridge.phone_event(
                b"ifruit:call_v1",
                data.to_string().as_bytes(),
                std::time::Instant::now(),
                false,
            );
            bridge.status_json()["phone_call"].clone()
        };
        let tap = |card: &Value, action: &str| {
            let cmd = json!({"t":"phone_call","call_id":card["id"],"revision":card["revision"],"action":action});
            handle_command(&bridge, &socket, &cmd.to_string())
        };
        let ringing = report("ringing", 1);
        assert_eq!(ringing["name"], "Shop");
        assert!(ringing.get("owner").is_none());
        assert!(tap(&ringing, "answer").is_none());
        assert!(tap(&ringing, "decline").is_some());
        let payload = bridge.take_call_input().unwrap();
        let data: Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(data["action"], "answer");
        assert_eq!(data["owner"], 97);
        assert_eq!(data["phase"], "ringing");
        assert!(data.get("name").is_none());
        assert!(bridge.take_call_input().is_none());
        let connected = report("connected", 2);
        assert!(tap(&ringing, "decline").is_some());
        assert!(tap(&connected, "hangup").is_none());
        bridge.window_focused.store(false, Ordering::Release);
        assert!(bridge.take_call_input().is_none());
        bridge.window_focused.store(true, Ordering::Release);
        assert!(bridge.take_call_input().is_none());
        assert_eq!(bridge.pop_command(), None);
        bridge.set_phone_events(false);
        assert!(report("ringing", 3).is_null());
        assert!(tap(&connected, "hangup").is_some());
    }

    #[cfg(unix)]
    #[test]
    fn connected_hangup_survives_a_native_visibility_cycle_without_a_viewer() {
        let bridge = Arc::new(Bridge::new(server::Config::test_config()));
        bridge.window_focused.store(true, Ordering::Release);
        bridge.ready.store(true, Ordering::Release);
        let socket = server::TouchSession::new(&bridge);
        bridge.set_visible(true);
        bridge.calls.report(
            &json!({"name":"Harbor","owner":43,"phase":"connected","revision":2}).to_string(),
            &bridge.notices,
            std::time::Instant::now(),
        );
        bridge.protect_call(true);
        let shown = bridge.status_json();
        let id = shown["phone_call"]["id"].as_u64().unwrap();
        // The game can put the native phone away and raise it again while
        // Android stays on the same connected standby card.
        bridge.set_visible(false);
        let hidden = bridge.status_json();
        assert_ne!(hidden["route_id"], shown["route_id"]);
        assert_eq!(hidden["phone_call"]["id"], id);
        let end = json!({"t":"phone_call","call_id":id,"revision":2,"action":"hangup"});
        assert!(handle_command(&bridge, &socket, &end.to_string()).is_none());
        bridge.set_visible(true);
        let restored = bridge.status_json();
        assert_ne!(restored["route_id"], hidden["route_id"]);
        assert_eq!(restored["phone_call"]["id"], id);

        let take = || {
            bridge
                .calls
                .take(bridge.call_available(), std::time::Instant::now())
        };
        let event: Value = serde_json::from_str(&take().unwrap()).unwrap();
        assert_eq!(event["name"], "ifruit:call_input_v1");
        assert_eq!(event["payload"]["owner"], 43);
        assert_eq!(event["payload"]["action"], "hangup");
        assert!(take().is_none());
        assert_eq!(bridge.pop_command(), None);
    }

    #[test]
    fn phone_call_commands_require_a_live_phase_and_cannot_enter_the_input_queue() {
        let bridge = Arc::new(Bridge::new(server::Config::test_config()));
        bridge.window_focused.store(true, Ordering::Release);
        bridge.ready.store(true, Ordering::Release);
        let socket = server::TouchSession::new(&bridge);
        let command = |id: u32, revision: u32, action: &str| {
            handle_command(
                &bridge,
                &socket,
                &json!({"t":"phone_call","call_id":id,"revision":revision,"action":action})
                    .to_string(),
            )
        };
        assert!(command(1, 1, "answer").is_some());
        let now = std::time::Instant::now();
        let report = |phase: &str, revision: u32| {
            bridge.calls.report(
                &json!({"owner":43,"name":"Harbor","phase":phase,"revision":revision}).to_string(),
                &bridge.notices,
                now,
            )
        };
        report("ringing", 1);
        let id = || bridge.status_json()["phone_call"]["id"].as_u64().unwrap() as u32;
        let first = id();
        assert_ne!(first, 0);
        assert_eq!(bridge.status_json()["phone_call"]["revision"], 1);
        assert!(command(first, 0, "answer").is_some());
        assert!(command(first, 2, "answer").is_some());
        assert!(command(first, 1, "hangup").is_some());
        assert!(command(first, 1, "UP").is_some());
        assert!(command(0, 1, "answer").is_some());
        assert!(command(first, 1, "answer").is_none());
        assert!(command(first, 1, "decline").is_some());
        report("connected", 2);
        assert_ne!(first, id());
        assert!(bridge.calls.take(true, now).is_none());
        assert!(command(first, 2, "answer").is_some());
        assert!(command(first, 2, "hangup").is_some());
        assert!(command(id(), 2, "decline").is_some());
        let second = id();
        let viewer = bridge.latest.subscribe();
        assert!(bridge.status_json()["phone_call"].is_null());
        assert!(command(second, 2, "hangup").is_some());
        drop(viewer);
        assert!(command(id(), 2, "hangup").is_none());
        drop(socket);
        assert!(bridge.calls.take(true, now).is_none());
        report("closed", 3);
        assert!(bridge.status_json()["phone_call"].is_null());
        assert_eq!(bridge.pop_command(), None);
    }

    #[test]
    fn offer_actions_use_the_current_standby_socket_and_never_enter_the_title_queue() {
        let bridge = Arc::new(Bridge::new(server::Config::test_config()));
        bridge.window_focused.store(true, Ordering::Release);
        bridge.ready.store(true, Ordering::Release);
        let original = bridge.status_snapshot().route_id;
        let announce = |revision| {
            bridge.offers.offer(
                &json!({"app":"TRAP","owner":92,"phase":"open","revision":revision,
            "name":"Harbor","body":"Test","seconds":12})
                .to_string(),
                std::time::Instant::now(),
            )
        };
        let current = || bridge.status_json()["phone_offer"]["id"].as_u64().unwrap() as u32;
        let send = |session: &server::TouchSession<'_>, id, revision, action: &str| {
            handle_command(
                &bridge,
                session,
                &json!({"t":"phone_offer","offer_id":id,"revision":revision,"action":action})
                    .to_string(),
            )
        };
        let take = || bridge.take_offer(true, std::time::Instant::now());
        let first = server::TouchSession::new(&bridge);
        let second = server::TouchSession::new(&bridge);
        announce(1);
        let old = current();
        assert!(send(&first, old, 1, "answer").is_some());
        assert!(send(&first, old, 0, "decline").is_some());
        assert!(send(&first, old, 1, "accept").is_none());
        drop(first);
        assert!(take().is_none());
        assert!(send(&second, old, 1, "later").is_none());
        let viewer = bridge.latest.subscribe();
        assert!(bridge.status_json()["phone_offer"].is_null());
        assert!(take().is_none());
        drop(viewer);
        announce(2);
        assert_ne!(old, current());
        assert!(send(&second, old, 2, "later").is_some());
        assert!(send(&second, current(), 2, "decline").is_none());
        announce(3);
        let mut event: Value = serde_json::from_str(&take().unwrap()).unwrap();
        let payload = event["payload"].as_object_mut().unwrap();
        assert!(payload.remove("received_ms").unwrap().as_u64().unwrap() <= 500);
        assert_eq!(
            event,
            json!({"name":"ifruit:offer_input_v1","payload":{"app":"TRAP","owner":92,"revision":2,"action":"decline"}})
        );
        assert!(take().is_none());
        assert_eq!(original, bridge.status_snapshot().route_id);
        assert_eq!(bridge.pop_command(), None);
    }

    #[test]
    fn phone_alert_requires_an_opted_in_live_game_and_an_empty_command() {
        let bridge = Arc::new(Bridge::new(server::Config::test_config()));
        bridge.window_focused.store(true, Ordering::Release);
        bridge.ready.store(true, Ordering::Release);
        let mut client = server::TouchSession::new(&bridge);
        client.alert_epoch = Some(0);
        let send = |body| handle_command(&bridge, &client, body);
        let alert = r#"{"t":"phone_alert"}"#;
        let now = std::time::Instant::now();
        assert!(send(alert).is_some());
        assert_ne!(bridge.status_json()["phone_alert"], true);
        bridge.alerts.heartbeat(br#"{"ready":true}"#, now);
        assert!(!bridge.alert_tick(true, now));
        assert_eq!(bridge.status_json()["phone_alert"], true);
        for extra in [
            r#"{"t":"phone_alert","text":"private"}"#,
            r#"{"t":"phone_alert","message":null}"#,
            r#"{"t":"phone_alert","source":"app"}"#,
            r#"{"t":"phone_alert","action":"open"}"#,
            r#"{"t":"phone_alert","t":"phone_alert"}"#,
        ] {
            let error = send(extra).unwrap();
            assert!(!error.contains("private"));
        }
        assert!(send(alert).is_none());
        assert!(send(alert).is_some());
        drop(client);
        assert!(!bridge.alert_tick(true, std::time::Instant::now()));
        let mut second = server::TouchSession::new(&bridge);
        assert!(handle_command(&bridge, &second, alert).is_some());
        second.alert_epoch = Some(0);
        assert!(handle_command(&bridge, &second, alert).is_none());
        assert!(bridge.alert_tick(true, std::time::Instant::now()));
        assert!(!bridge.alert_tick(true, std::time::Instant::now()));
        assert_ne!(bridge.status_json()["phone_alert"], true);
        assert!(handle_command(&bridge, &second, alert).is_some());
    }

    #[test]
    fn map_request_is_read_only_until_the_game_supplies_a_fix() {
        let bridge = Arc::new(Bridge::new(server::Config::test_config()));
        bridge.window_focused.store(true, Ordering::Release);
        bridge.ready.store(true, Ordering::Release);
        let client = server::TouchSession::new(&bridge);
        let poll = handle_command(&bridge, &client, r#"{"t":"gps","action":"map"}"#);
        let message: Value = serde_json::from_str(&poll.unwrap()).unwrap();
        assert_eq!(message, json!({"t":"gps","revision":0}));
        assert!(bridge.status_json()["interactive_gps"].as_bool().unwrap());
        for action in ["set", "clear", "other"] {
            let command = json!({"t":"gps","action":action,"revision":0,"x":80,"y":100});
            let reply = handle_command(&bridge, &client, &command.to_string()).unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(&reply).unwrap()["error"],
                "stale_map"
            );
        }
        assert_eq!(bridge.pop_command(), None);
    }

    #[test]
    fn a_ringing_phone_or_lost_focus_retires_an_offer_before_it_can_dispatch() {
        let bridge = Arc::new(Bridge::new(server::Config::test_config()));
        bridge.window_focused.store(true, Ordering::Release);
        bridge.ready.store(true, Ordering::Release);
        let socket = server::TouchSession::new(&bridge);
        let announce = |revision| {
            bridge.offers.offer(
                &json!({"app":"Another app","owner":19,"phase":"open","revision":revision,
                "name":"Harbor","body":"Test","seconds":12})
                .to_string(),
                std::time::Instant::now(),
            );
            let id = bridge.status_json()["phone_offer"]["id"].as_u64().unwrap() as u32;
            assert!(socket.phone_offer(id, revision, "accept").is_ok());
        };
        let check = || {
            assert!(bridge.status_json()["phone_offer"].is_null());
            assert!(bridge.take_offer(true, std::time::Instant::now()).is_none());
            assert!(bridge.offers.version(std::time::Instant::now()).is_none());
        };
        announce(1);
        bridge.window_focused.store(false, Ordering::Release);
        check();
        bridge.window_focused.store(true, Ordering::Release);
        announce(2);
        bridge.calls.report(
            r#"{"owner":342,"phase":"ringing","revision":1,"name":"Marina"}"#,
            &bridge.notices,
            std::time::Instant::now(),
        );
        assert_eq!(bridge.status_json()["phone_call"]["name"], "Marina");
        check();
        bridge.calls.report(
            r#"{"owner":342,"phase":"closed","revision":2,"name":"Marina"}"#,
            &bridge.notices,
            std::time::Instant::now(),
        );
        announce(3);
        bridge.notices.receive(
            "vise.phone.call_started",
            r#"{"id":"old","name":"Caller","direction":"in"}"#,
            std::time::Instant::now(),
        );
        // Older PhoneComms versions post a text before call_ended.
        bridge.notices.receive(
            "vise.phone.notify",
            r#"{"id":"other","name":"Radio","body":"Show starts soon"}"#,
            std::time::Instant::now(),
        );
        check();
        bridge.notices.receive(
            "vise.phone.call_ended",
            r#"{"id":"old","name":"Caller","direction":"in"}"#,
            std::time::Instant::now(),
        );
        announce(4);
        // The native audio cue can precede the visible call by a second.
        bridge.notices.title_ring(
            Some(-1),
            Some(crate::cues::Cue::Ring),
            std::time::Instant::now(),
        );
        check();
        assert_eq!(bridge.pop_command(), None);
    }

    #[test]
    fn rejected_press_cannot_become_a_tap_when_a_direct_page_renews() {
        use std::time::Instant;

        let bridge = Arc::new(Bridge::new(server::Config::test_config()));
        let _viewer = bridge.latest.subscribe();
        for flag in [&bridge.ready, &bridge.visible, &bridge.window_focused] {
            flag.store(true, Ordering::Release);
        }
        bridge.switch_route(crate::mirror::Route::Direct {
            app: 43,
            screen: 6,
            stamp: 82,
            landscape: false,
            ticket: 0,
        });
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        let route = bridge.status_snapshot().route_id;
        let generation = crate::mirror::DIRECT | 82;
        let renew = |at| {
            bridge
                .handset
                .lock()
                .unwrap()
                .refresh_provider(Some((generation, false)), at)
        };
        let poll = || {
            bridge
                .handset
                .lock()
                .unwrap()
                .poll_provider(generation, false, Instant::now())
        };
        let socket = server::TouchSession::new(&bridge);
        let finger = |y: f32, down| {
            let cmd = json!({"t":"touch","x":0.4,"y":y,"down":down,"route_id":route});
            assert!(handle_command(&bridge, &socket, &cmd.to_string()).is_none());
        };
        // During a hitch the input lease can expire while the last frame
        // is still visible. The next tick renews the same layout stamp.
        renew(Instant::now() - Duration::from_millis(500));
        assert!(!bridge.status_snapshot().menu_touch);
        finger(0.7, 1);
        renew(Instant::now());
        assert!(bridge.status_snapshot().menu_touch);
        finger(0.3, 1); // MOVE uses the same wire format as DOWN.
        finger(0.3, 0);
        assert_eq!(poll(), 0, "swipe selected the row under its lift");
        finger(0.3, 1);
        finger(0.3, 0);
        assert_eq!(poll() & 0xff, 1, "fresh tap after the ignored lift");
    }

    #[test]
    fn editor_click_requires_a_timely_return_to_the_same_app() {
        use crate::cues::Cue;
        use crate::mirror::Route;
        use std::time::Instant;
        let bridge = Bridge::new(server::Config::test_config());
        let _viewer = bridge.latest.subscribe();
        bridge.visible.store(true, Ordering::Release);
        bridge.ready.store(true, Ordering::Release);
        let page = Route::Editor {
            app: 43,
            screen: 6,
            landscape: false,
            clear: true,
            ticket: 91,
        };
        let app = |id, screen, landscape| Route::Managed {
            app: id,
            screen,
            landscape,
            ticket: 15,
        };
        let same = app(43, 6, false);
        let send = |action: &str, accepted: bool| {
            bridge.switch_route(page);
            let socket = server::TouchSession::new(&bridge);
            assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
            let route = Some(bridge.status_snapshot().route_id);
            let text = (action == "insert").then(|| "test".to_owned());
            assert!(socket.phone_text(route, action, text).is_ok());
            bridge.dispatch_editor(page, |_, _| accepted);
            socket
        };
        for (action, expected) in [
            ("accept", Some(Cue::Select)),
            ("back", Some(Cue::Back)),
            ("insert", None),
            ("clear", None),
        ] {
            let _socket = send(action, true);
            let now = Instant::now();
            assert_eq!(bridge.editor_cue(same, now), expected);
            assert_eq!(bridge.editor_cue(same, now), None);
        }
        for next in [
            app(21, 6, false),
            app(43, 5, false),
            app(43, 6, true),
            Route::Native,
            Route::Protected,
            page,
        ] {
            let _socket = send("back", true);
            assert_eq!(bridge.editor_cue(next, Instant::now()), None);
            assert_eq!(bridge.editor_cue(same, Instant::now()), None);
        }
        let _socket = send("accept", false);
        assert_eq!(bridge.editor_cue(same, Instant::now()), None);
        drop(send("accept", true));
        assert_eq!(bridge.editor_cue(same, Instant::now()), None);
        let _socket = send("back", true);
        assert_eq!(
            bridge.editor_cue(same, Instant::now() + Duration::from_millis(251)),
            None
        );
        let _socket = send("accept", true);
        bridge.switch_route(Route::Protected);
        assert_eq!(bridge.editor_cue(same, Instant::now()), None);
    }

    #[test]
    fn editor_requires_visible_field_and_owns_only_one_insertion() {
        let bridge = Arc::new(Bridge::new(server::Config::test_config()));
        let viewer = bridge.latest.subscribe();
        bridge.visible.store(true, Ordering::Release);
        bridge.ready.store(true, Ordering::Release);
        // A registered app holds exclusive focus. Normal title input stays off.
        let socket = server::TouchSession::new(&bridge);
        let send = |command: Value| handle_command(&bridge, &socket, &command.to_string());
        let take = |page| {
            let mut result = None;
            bridge.dispatch_editor(page, |action, text| {
                result = Some((action, text.to_owned()));
                true
            });
            result
        };
        let insert = |route, text: &str| json!({"t":"phone_text","action":"insert","route_id":route,"text":text});
        let status = || serde_json::from_str::<Value>(&status_message(&bridge)).unwrap();
        assert!(send(insert(1, "wrong app")).is_some());
        let page = crate::mirror::Route::Editor {
            app: 43,
            screen: 6,
            landscape: false,
            clear: false,
            ticket: 91,
        };
        bridge.switch_route(page);
        let route = bridge.status_snapshot().route_id;
        assert!(send(insert(route, "waiting")).is_some());
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        assert_eq!(status()["text_input"], true);
        assert_eq!(status()["text_clear"], false);
        assert_eq!(status()["view_only"], true);
        for command in [
            insert(route - 1, "stale"),
            insert(route, "a\nb"),
            insert(route, &"a".repeat(65)),
            json!({"t":"phone_text","action":"insert","text":"no route"}),
            json!({"t":"phone_text","action":"submit","route_id":route,"text":"two actions"}),
            json!({"t":"phone_text","action":"accept","route_id":route,"text":"two actions"}),
            json!({"t":"phone_text","action":"clear","route_id":route}),
            json!({"t":"phone_text","action":"back","route_id":route,"text":"two actions"}),
            json!({"t":"input","btn":"A","route_id":route}),
            json!({"t":"input","btn":"APP_FIRST","route_id":route}),
        ] {
            assert!(send(command).is_some());
        }
        assert!(send(insert(route, "café 水")).is_none());
        assert!(send(insert(route, "overwrite")).is_some());
        assert_eq!(take(page), Some((1, "café 水".to_owned())));
        assert_eq!(take(page), None);
        let accept = json!({"t":"phone_text","action":"accept","route_id":route});
        assert!(send(accept.clone()).is_none());
        assert_eq!(take(page), Some((2, String::new())));
        assert!(send(accept).is_none());
        drop(socket);
        assert_eq!(take(page), None);
        let socket = server::TouchSession::new(&bridge);
        let cancel = json!({"t":"phone_text","action":"back","route_id":route}).to_string();
        assert!(handle_command(&bridge, &socket, &cancel).is_none());
        assert_eq!(take(page), Some((3, String::new())));
        assert!(handle_command(&bridge, &socket, &cancel).is_none());
        bridge.switch_route(crate::mirror::Route::Native);
        assert_eq!(take(page), None);
        assert_eq!(status()["text_input"], false);
        assert!(handle_command(&bridge, &socket, &cancel).is_some());
        let clearable = crate::mirror::Route::Editor {
            app: 43,
            screen: 6,
            landscape: false,
            clear: true,
            ticket: 92,
        };
        bridge.switch_route(clearable);
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        let clear = |id| json!({"t":"phone_text","action":"clear","route_id":id}).to_string();
        let current = bridge.status_snapshot().route_id;
        assert_eq!(status()["text_clear"], true);
        assert!(handle_command(&bridge, &socket, &clear(route)).is_some());
        assert!(handle_command(&bridge, &socket, &clear(current)).is_none());
        assert_eq!(take(clearable), Some((4, String::new())));
        assert_eq!(take(clearable), None);
        drop(viewer);
        assert_eq!(bridge.pop_command(), None);
    }

    #[test]
    fn app_controls_require_a_scoped_registered_page_and_an_idle_touch() {
        let bridge = Arc::new(Bridge::new(server::Config::test_config()));
        let viewer = bridge.latest.subscribe();
        for flag in [&bridge.ready, &bridge.visible, &bridge.window_focused] {
            flag.store(true, Ordering::Release);
        }
        let page = crate::mirror::Route::Direct {
            app: 43,
            screen: 6,
            stamp: 82,
            landscape: true,
            ticket: 8 | 4,
        };
        bridge.switch_route(page);
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        let route = bridge.status_snapshot().route_id;
        let socket = server::TouchSession::new(&bridge);
        let send = |command: Value| handle_command(&bridge, &socket, &command.to_string());
        let turn = || send(json!({"t":"input","btn":"APP_PORTRAIT","route_id":route}));
        assert!(turn().is_some());
        bridge.handset.lock().unwrap().refresh_provider(
            Some((crate::mirror::DIRECT | 82, true)),
            std::time::Instant::now(),
        );
        assert_eq!(
            serde_json::from_str::<Value>(&status_message(&bridge)).unwrap()["app_controls"],
            4
        );
        assert!(send(json!({"t":"input","btn":"APP_FIRST","route_id":route})).is_some());
        assert!(send(json!({"t":"seq","keys":["APP_PORTRAIT"],"route_id":route})).is_some());
        assert!(send(json!({"t":"touch","x":0.2,"y":0.3,"down":1,"route_id":route})).is_none());
        assert!(turn().is_some());
        assert!(send(json!({"t":"touch","down":0,"cancel":1,"route_id":route})).is_none());
        assert!(turn().is_none());
        assert_eq!(bridge.take_app_action(page), Some(5));
        assert!(turn().is_none());
        drop(viewer);
        assert_eq!(bridge.take_app_action(page), None);
        assert!(turn().is_some());
        assert_eq!(bridge.pop_command(), None);
    }

    #[test]
    fn status_reports_the_active_attachment_orientation_with_its_route() {
        let bridge = Bridge::new(server::Config::test_config());
        let _viewer = bridge.latest.subscribe();
        bridge.visible.store(true, Ordering::Release);
        let status = || serde_json::from_str::<Value>(&status_message(&bridge)).unwrap();
        let native = status();
        assert_eq!(native["landscape"], false);
        bridge.switch_route(crate::mirror::Route::Attached(
            crate::phone_display::Display {
                id: 12,
                generation: 2,
                width: 1000,
                height: 500,
                readable: true,
            },
        ));
        let wide = status();
        assert_ne!(native["route_id"], wide["route_id"]);
        assert_eq!(wide["landscape"], true);
        bridge.switch_route(crate::mirror::Route::Layer);
        assert_eq!(status()["landscape"], false);
    }

    #[test]
    fn back_only_rejects_even_a_single_key_sequence() {
        let bridge = Arc::new(Bridge::new(server::Config::test_config()));
        let _viewer = bridge.latest.subscribe();
        bridge.ready.store(true, Ordering::Release);
        bridge.window_focused.store(true, Ordering::Release);
        bridge.visible.store(true, Ordering::Release);
        let screen = crate::phone_display::Display {
            id: 13,
            generation: 1,
            width: 690,
            height: 1206,
            readable: true,
        };
        bridge.switch_route(crate::mirror::Route::Attached(screen));
        let now = std::time::Instant::now();
        let probe = bridge
            .handset
            .lock()
            .unwrap()
            .tick(Some(screen), now)
            .unwrap();
        bridge.acknowledge_page(
            serde_json::from_value(json!({
                "app":"shop","target":screen.id,"challenge":probe["challenge"],
                "revision":1,"open":true,"back_only":true
            }))
            .unwrap(),
        );
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        let route = bridge.status_snapshot().route_id;
        let socket = server::TouchSession::new(&bridge);
        let send = |command: Value| handle_command(&bridge, &socket, &command.to_string());
        assert!(send(json!({"t":"seq","keys":["B"],"route_id":route})).is_some());
        assert!(send(json!({"t":"input","btn":"A","route_id":route})).is_some());
        assert!(send(json!({"t":"input","btn":"B","route_id":route})).is_none());
        assert_eq!(
            bridge
                .handset
                .lock()
                .unwrap()
                .tick(Some(screen), now)
                .unwrap()["kind"],
            "back"
        );
        assert!(bridge.pop_command().is_none());
    }

    #[test]
    fn command_rejections_report_reason_without_echoing_the_request() {
        let bridge = Arc::new(Bridge::new(server::Config::test_config()));
        let touch = server::TouchSession::new(&bridge);
        let expect = |request: &str, command: &str, reason: &str| {
            let reply = handle_command(&bridge, &touch, request).expect("error response");
            let reply: Value = serde_json::from_str(&reply).unwrap();
            assert_eq!(reply, json!({"t":"error","command":command,"error":reason}));
        };
        expect(r#"{"t":"unlock"}"#, "unlock", "loading");
        expect(
            r#"{"t":"input","btn":"UP","route_id":32}"#,
            "input",
            "stale_route",
        );
        expect(
            r#"{"t":"seq","keys":["UP","A"],"route_id":32}"#,
            "seq",
            "stale_route",
        );
        expect(
            r#"{"t":"touch","x":0.1,"y":0.2,"down":1,"cancel":1}"#,
            "touch",
            "invalid_cancel",
        );
        assert!(
            handle_command(
                &bridge,
                &touch,
                r#"{"t":"touch","x":0.1,"y":0.2,"down":0,"cancel":1}"#
            )
            .is_none()
        );
        bridge.ready.store(true, Ordering::Relaxed);
        expect(r#"{"t":"input","btn":"B"}"#, "input", "unfocused");
        expect(r#"{"t":"camera","action":"take"}"#, "camera", "unfocused");
        bridge.window_focused.store(true, Ordering::Relaxed);
        bridge.camera_active.store(true, Ordering::Relaxed);
        bridge.visible.store(true, Ordering::Relaxed);
        expect(r#"{"t":"camera","action":"take"}"#, "camera", "unfocused");
        assert!(handle_command(&bridge, &touch, r#"{"t":"look","dx":1,"dy":2}"#).is_none());
        let mut pending = bridge.commands.lock().unwrap();
        pending.ready = true;
        pending.queue.resize(
            server::MAX_QUEUE_LEN,
            Control::Button(0x1b, Duration::from_millis(55)),
        );
        drop(pending);
        expect(r#"{"t":"seq","keys":["A"]}"#, "seq", "busy");
        expect(r#"{"t":"input","btn":"A"}"#, "input", "busy");
        expect(r#"{"t":"seq","keys":["A","bad"]}"#, "seq", "invalid_button");
        assert_eq!(
            bridge.commands.lock().unwrap().queue.len(),
            server::MAX_QUEUE_LEN
        );
    }

    #[test]
    fn camera_and_look_cannot_cross_a_websocket_route_change() {
        let bridge = Arc::new(Bridge::new(server::Config::test_config()));
        bridge.window_focused.store(true, Ordering::Relaxed);
        bridge.ready.store(true, Ordering::Relaxed);
        bridge.visible.store(true, Ordering::Relaxed);
        bridge.commands.lock().unwrap().ready = true;
        let latest = crate::LatestRgba::with_route(bridge.capture_route());
        let _viewer = bridge.latest.subscribe();
        let touch = server::TouchSession::new(&bridge);
        bridge.set_camera_mode(true, &latest);
        let old = bridge.status_snapshot().route_id;
        bridge.set_camera_mode(false, &latest);
        bridge.set_camera_mode(true, &latest);
        bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]);
        let current = bridge.status_snapshot().route_id;
        for action in ["exit", "selfie", "light", "take", "zoom_in"] {
            let req = json!({"t":"camera","action":action,"route_id":old});
            let reply = handle_command(&bridge, &touch, &req.to_string()).unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(&reply).unwrap()["error"],
                "stale_route"
            );
        }
        let stale = json!({"t":"look","dx":8,"dy":12,"route_id":old});
        assert!(handle_command(&bridge, &touch, &stale.to_string()).is_none());
        assert!(bridge.pop_command().is_none());
        let ok = json!({"t":"camera","action":"exit","route_id":current});
        assert!(handle_command(&bridge, &touch, &ok.to_string()).is_none());
        assert!(matches!(
            bridge.pop_command(),
            Some(Control::Button(0x1b, _))
        ));
    }

    #[test]
    fn rfc6455_accept_key_matches_standard_vector() {
        assert_eq!(
            accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn frame_decoder_handles_short_and_extended_and_rejects_bad_frames() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = FrameReader::default();
            let short = read_frame(&mut sock, &mut buf).await.unwrap();
            assert!(matches!(short, WsFrame::Text("hello")));
            let long = read_frame(&mut sock, &mut buf).await.unwrap();
            assert!(matches!(long, WsFrame::Text(text) if text.len() == 300));
            // Non-zero RSV bits must be rejected.
            assert!(read_frame(&mut sock, &mut buf).await.is_err());
        });
        let mut client = tokio::net::TcpStream::connect(addr).await.unwrap();
        write_all(&mut client, &encode_masked(0x1, b"hello", [1, 2, 3, 4]))
            .await
            .unwrap();
        let long_msg = vec![b'a'; 300];
        write_all(&mut client, &encode_masked(0x1, &long_msg, [5, 6, 7, 8]))
            .await
            .unwrap();
        let mut bad_rsv = encode_masked(0x1, b"rsv", [1, 2, 3, 4]);
        bad_rsv[0] = 0x91;
        write_all(&mut client, &bad_rsv).await.unwrap();
        server.await.unwrap();

        // Separate connection: oversized Ping control frame and unmasked frame must be rejected.
        let listener2 = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr2 = listener2.local_addr().unwrap();
        let server2 = tokio::spawn(async move {
            let (mut sock, _) = listener2.accept().await.unwrap();
            let mut buf = FrameReader::default();
            assert!(read_frame(&mut sock, &mut buf).await.is_err());
        });
        let mut client2 = tokio::net::TcpStream::connect(addr2).await.unwrap();
        let big_ping = vec![b'p'; 126];
        write_all(&mut client2, &encode_masked(0x9, &big_ping, [1, 2, 3, 4]))
            .await
            .unwrap();
        server2.await.unwrap();

        let listener3 = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr3 = listener3.local_addr().unwrap();
        let server3 = tokio::spawn(async move {
            let (mut sock, _) = listener3.accept().await.unwrap();
            let mut buf = FrameReader::default();
            assert!(read_frame(&mut sock, &mut buf).await.is_err());
        });
        let mut client3 = tokio::net::TcpStream::connect(addr3).await.unwrap();
        write_all(&mut client3, &encode_frame(0x1, b"bad"))
            .await
            .unwrap();
        server3.await.unwrap();
    }

    #[test]
    fn origin_check_allows_native_and_same_host_and_blocks_cross_origin() {
        let headers = HeaderMap::new();
        assert!(origin_allowed(&headers));

        let mut same = HeaderMap::new();
        same.insert(header::HOST, HeaderValue::from_static("100.64.0.9:8768"));
        same.insert(
            header::ORIGIN,
            HeaderValue::from_static("http://100.64.0.9:8768"),
        );
        assert!(origin_allowed(&same));

        let mut cross = HeaderMap::new();
        cross.insert(header::HOST, HeaderValue::from_static("100.64.0.9:8768"));
        cross.insert(
            header::ORIGIN,
            HeaderValue::from_static("https://evil.example"),
        );
        assert!(!origin_allowed(&cross));

        let mut missing_host = HeaderMap::new();
        missing_host.insert(
            header::ORIGIN,
            HeaderValue::from_static("http://100.64.0.9:8768"),
        );
        assert!(!origin_allowed(&missing_host));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn command_dispatch_updates_config_lock_status_and_replies_to_ping() {
        let bridge = Arc::new(Bridge::new(server::Config::test_config()));
        let touch = server::TouchSession::new(&bridge);
        let mut rx = bridge.status_tx.subscribe();
        assert_eq!(
            handle_command(&bridge, &touch, r#"{"t":"ping"}"#).as_deref(),
            Some(r#"{"t":"pong"}"#)
        );
        assert!(
            handle_command(&bridge, &touch, r#"{"t":"config","fps":30,"quality":82}"#).is_none()
        );
        assert_eq!(bridge.stream_fps.load(Ordering::Relaxed), 30);
        assert_eq!(bridge.jpeg_quality.load(Ordering::Relaxed), 82);
        assert!(rx.has_changed().unwrap());
        let _ = rx.borrow_and_update();

        // Lock notifies status subscribers immediately when ready and visible.
        bridge.ready.store(true, Ordering::Relaxed);
        bridge.commands.lock().unwrap().ready = true;
        bridge.visible.store(true, Ordering::Relaxed);
        bridge.notify_status();
        let _ = rx.borrow_and_update();
        assert!(handle_command(&bridge, &touch, r#"{"t":"lock"}"#).is_none());
        assert!(bridge.stow_active.load(Ordering::Relaxed));
        assert!(rx.has_changed().unwrap());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn session_pushes_initial_status_and_handles_ping_and_close() {
        check_session(false).await;
        check_session(true).await;
    }

    async fn check_session(preview: bool) {
        let bridge = Arc::new(Bridge::new(server::Config::test_config()));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let b = Arc::clone(&bridge);
        let task = tokio::spawn(async move {
            let (sock, _) = listener.accept().await.unwrap();
            run_session(sock, b, preview, None).await;
        });
        let mut client = tokio::net::TcpStream::connect(addr).await.unwrap();
        // Read initial status frame.
        let mut hdr = [0u8; 2];
        read_exact(&mut client, &mut hdr).await.unwrap();
        assert_eq!(hdr[0], 0x81);
        let len = match hdr[1] {
            126 => {
                let mut ext = [0u8; 2];
                read_exact(&mut client, &mut ext).await.unwrap();
                u16::from_be_bytes(ext) as usize
            }
            n => n as usize,
        };
        let mut body = vec![0u8; len];
        read_exact(&mut client, &mut body).await.unwrap();
        let val: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(val["t"], "status");
        assert_eq!(val["ws"], true);

        assert_eq!(bridge.preview_tx.receiver_count(), usize::from(preview));
        // Older clients must get the sound next, with no binary traffic.
        for packet in [b"IFPV1example".as_slice(), b"IFPV1"] {
            bridge
                .preview_tx
                .send_replace(axum::body::Bytes::from_static(packet));
            if preview {
                read_exact(&mut client, &mut hdr).await.unwrap();
                assert_eq!(hdr, [0x82, packet.len() as u8]);
                let mut payload = vec![0; packet.len()];
                read_exact(&mut client, &mut payload).await.unwrap();
                assert_eq!(payload, packet);
            }
        }

        // A phone alert is independent from the input channel and the
        // status snapshot. It also reaches a stowed Android WebSocket.
        bridge.window_focused.store(true, Ordering::Release);
        bridge.phone_sound(server::cues::Cue::Message);
        read_exact(&mut client, &mut hdr).await.unwrap();
        assert_eq!(hdr[0], 0x81);
        let mut cue = vec![0; hdr[1] as usize];
        read_exact(&mut client, &mut cue).await.unwrap();
        let cue = serde_json::from_slice::<Value>(&cue).unwrap();
        let id = cue["id"].as_u64().unwrap();
        assert!((1..=i32::MAX as u64).contains(&id));
        assert_eq!(cue, json!({"t":"phone_sound", "id":id, "cue":"message"}));

        // A rejected action gets one reason on the same socket. The next
        // command must still run, with no retry of the rejected action.
        write_all(
            &mut client,
            &encode_masked(0x1, br#"{"t":"input","btn":"B"}"#, [1, 2, 3, 4]),
        )
        .await
        .unwrap();
        read_exact(&mut client, &mut hdr).await.unwrap();
        assert_eq!(hdr[0], 0x81);
        let mut error = vec![0; hdr[1] as usize];
        read_exact(&mut client, &mut error).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&error).unwrap(),
            json!({"t":"error", "command":"input", "error":"loading"})
        );
        assert!(bridge.pop_command().is_none());

        // Send app-level ping and receive pong.
        write_all(
            &mut client,
            &encode_masked(0x1, br#"{"t":"ping"}"#, [9, 8, 7, 6]),
        )
        .await
        .unwrap();
        read_exact(&mut client, &mut hdr).await.unwrap();
        assert_eq!(hdr[0], 0x81);
        let mut pong = vec![0u8; hdr[1] as usize];
        read_exact(&mut client, &mut pong).await.unwrap();
        assert_eq!(pong, br#"{"t":"pong"}"#);

        // Send close frame and ensure session exits cleanly.
        write_all(&mut client, &encode_masked(0x8, &[], [1, 2, 3, 4]))
            .await
            .unwrap();
        task.await.unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn phone_motion_gating_and_weapon_hit_push() {
        let bridge = Arc::new(Bridge::new(
            server::Config::load_or_create(
                &std::env::temp_dir().join("ifruit-weapon-ws-test.json"),
            )
            .unwrap()
            .0,
        ));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let task = tokio::spawn({
            let bridge = Arc::clone(&bridge);
            async move {
                let (server_end, _) = listener.accept().await.unwrap();
                run_session(server_end, bridge, false, None).await;
            }
        });
        let mut client = tokio::net::TcpStream::connect(addr).await.unwrap();

        // Read initial status snapshot: phone_weapon defaults to false.
        let mut hdr = [0u8; 2];
        read_exact(&mut client, &mut hdr).await.unwrap();
        let len = match hdr[1] {
            126 => {
                let mut ext = [0u8; 2];
                read_exact(&mut client, &mut ext).await.unwrap();
                u16::from_be_bytes(ext) as usize
            }
            n => n as usize,
        };
        let mut body = vec![0u8; len];
        read_exact(&mut client, &mut body).await.unwrap();
        let initial: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(initial["phone_weapon"], false);

        // Motion while disabled/unhooked is ignored silently.
        let motion = br#"{"t":"phone_motion","yaw":0.5,"pitch":0.2,"roll":-0.3,"swing":1,"sx":1.0,"sy":0.0,"strength":0.9}"#;
        write_all(&mut client, &encode_masked(0x1, motion, [2, 3, 4, 5]))
            .await
            .unwrap();
        assert!(bridge.weapon.take_pending_hit().is_none());

        // Enable all gates and confirm motion records a swing hit.
        bridge.ready.store(true, Ordering::Release);
        bridge.window_focused.store(true, Ordering::Release);
        bridge.visible.store(true, Ordering::Release);
        bridge.phone_weapon_enabled.store(true, Ordering::Release);
        bridge.phone_weapon_hooked.store(true, Ordering::Release);
        assert!(bridge.status_snapshot().phone_weapon);
        write_all(&mut client, &encode_masked(0x1, motion, [6, 7, 8, 9]))
            .await
            .unwrap();
        // Ping acts as a barrier so the server has processed the motion frame.
        write_all(
            &mut client,
            &encode_masked(0x1, br#"{"t":"ping"}"#, [1, 1, 1, 1]),
        )
        .await
        .unwrap();
        read_exact(&mut client, &mut hdr).await.unwrap();
        let mut pong = vec![0u8; hdr[1] as usize];
        read_exact(&mut client, &mut pong).await.unwrap();
        assert_eq!(pong, br#"{"t":"pong"}"#);
        let hit = bridge.weapon.take_pending_hit().unwrap();
        assert!((hit.0 - 1.0).abs() < 1e-5);
        assert!((hit.2 - 0.9).abs() < 1e-5);

        // Server pushes weapon_hit notification on broadcast.
        let _ = bridge.weapon_hits.send(0.75);
        read_exact(&mut client, &mut hdr).await.unwrap();
        let mut msg = vec![0u8; hdr[1] as usize];
        read_exact(&mut client, &mut msg).await.unwrap();
        let val: Value = serde_json::from_slice(&msg).unwrap();
        assert_eq!(val["t"], "weapon_hit");
        assert!((val["strength"].as_f64().unwrap() - 0.75).abs() < 1e-5);

        write_all(&mut client, &encode_masked(0x8, &[], [1, 2, 3, 4]))
            .await
            .unwrap();
        task.await.unwrap();
        let _ = std::fs::remove_file(std::env::temp_dir().join("ifruit-weapon-ws-test.json"));
    }
}
