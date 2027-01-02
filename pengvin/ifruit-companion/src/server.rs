#[path = "camera_motion.rs"]
pub(crate) mod camera_motion;
#[path = "cues.rs"]
pub(crate) mod cues;
#[path = "handset.rs"]
pub(crate) mod handset;
#[path = "notice.rs"]
#[cfg_attr(windows, allow(dead_code))]
pub(crate) mod notice;
#[cfg(not(feature = "standalone"))]
#[path = "phone_alert.rs"]
pub(crate) mod phone_alert;
#[cfg(windows)]
#[path = "vise/standby.rs"]
#[allow(dead_code)]
mod standby;
#[cfg(unix)]
use crate::vise::Actions;
#[cfg(windows)]
use standby::Actions;
#[path = "reverse.rs"]
pub(crate) mod reverse;

use std::collections::VecDeque;
use std::convert::Infallible;
use std::fs::{self, OpenOptions};
#[cfg(unix)]
use std::io::Read;
use std::io::{ErrorKind, Write};
#[cfg(windows)]
use std::net::{Ipv4Addr, TcpListener as Listener};
#[cfg(unix)]
use std::os::unix::fs::{FileTypeExt, OpenOptionsExt, PermissionsExt};
#[cfg(unix)]
use std::os::unix::net::{UnixListener as Listener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
#[cfg(windows)]
use tokio::net::TcpListener as AsyncListener;
#[cfg(unix)]
use tokio::net::UnixListener as AsyncListener;

use axum::body::{Body, Bytes};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use hyper::server::conn::http1;
use hyper_util::{rt::TokioIo, service::TowerToHyperService};
use serde::Deserialize;
use serde_json::{Value, json};
use subtle::ConstantTimeEq;
use tokio::sync::{oneshot, watch};
use tokio_stream::{StreamExt, wrappers::WatchStream};

#[cfg(unix)]
use crate::mirror::Route;
use crate::{HEIGHT, WIDTH};

#[cfg(windows)]
pub const VERSION: &str = match option_env!("IFRUIT_PLUGIN_VERSION") {
    Some(version) => version,
    None => "1.2.0",
};
#[cfg(unix)]
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MAX_QUEUE_LEN: usize = 32;
pub const MAX_SEQ_KEYS: usize = 16;
pub const DEFAULT_BUTTON_MS: u64 = 55;
pub const MIN_BUTTON_MS: u64 = 30;
pub const MAX_BUTTON_MS: u64 = 180;

#[derive(Deserialize, serde::Serialize)]
pub struct Config {
    token: String,
    pin: String,
}

impl Config {
    pub fn load_or_create(path: &Path) -> Result<(Self, bool), String> {
        match fs::File::open(path) {
            Ok(file) => {
                let config: Self = serde_json::from_reader(file)
                    .map_err(|e| format!("read companion config: {e}"))?;
                if config.token.len() < 16 || config.pin.is_empty() {
                    return Err("companion config requires a pairing token and PIN".into());
                }
                Ok((config, false))
            }
            Err(err) if err.kind() == ErrorKind::NotFound => {
                let config = Self::generate()?;
                if let Some(parent) = path.parent()
                    && !parent.as_os_str().is_empty()
                {
                    fs::create_dir_all(parent)
                        .map_err(|e| format!("create {}: {e}", parent.display()))?;
                }
                let json = serde_json::to_string_pretty(&config)
                    .map_err(|e| format!("serialize companion config: {e}"))?;
                let mut options = OpenOptions::new();
                options.write(true).create_new(true);
                #[cfg(unix)]
                options.mode(0o600);
                let mut file = options
                    .open(path)
                    .map_err(|e| format!("create {}: {e}", path.display()))?;
                file.write_all(json.as_bytes())
                    .and_then(|()| file.write_all(b"\n"))
                    .map_err(|e| format!("write {}: {e}", path.display()))?;
                Ok((config, true))
            }
            Err(err) => Err(format!("open {}: {err}", path.display())),
        }
    }

    #[cfg(test)]
    pub fn test_config() -> Self {
        Self {
            token: "0123456789abcdef".into(),
            pin: "1234".into(),
        }
    }

    fn generate() -> Result<Self, String> {
        let mut entropy = [0u8; 10];
        #[cfg(unix)]
        fs::File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(&mut entropy))
            .map_err(|e| format!("read /dev/urandom: {e}"))?;
        #[cfg(windows)]
        {
            #[link(name = "bcrypt")]
            unsafe extern "system" {
                fn BCryptGenRandom(algorithm: usize, bytes: *mut u8, len: u32, flags: u32) -> i32;
            }
            // BCRYPT_USE_SYSTEM_PREFERRED_RNG accepts a null algorithm handle.
            let status =
                unsafe { BCryptGenRandom(0, entropy.as_mut_ptr(), entropy.len() as u32, 2) };
            if status < 0 {
                return Err(format!("companion system randomness failed: {status:#x}"));
            }
        }
        let token = entropy[..8]
            .iter()
            .fold(String::with_capacity(16), |mut out, byte| {
                use std::fmt::Write as _;
                let _ = write!(out, "{byte:02x}");
                out
            });
        let pin = format!(
            "{:04}",
            u16::from_le_bytes([entropy[8], entropy[9]]) % 10_000
        );
        Ok(Self { token, pin })
    }
}

#[derive(Deserialize, Default)]
struct Request {
    key: Option<String>,
    t: Option<String>,
    pin: Option<String>,
    btn: Option<String>,
    route_id: Option<u32>,
    keys: Option<String>,
    ms: Option<u64>,
    replace: Option<u8>,
    x: Option<f32>,
    y: Option<f32>,
    down: Option<u8>,
    cancel: Option<u8>,
    held_ms: Option<u32>,
    wheel: Option<i32>,
    action: Option<String>,
    dx: Option<f32>,
    dy: Option<f32>,
    fps: Option<u32>,
    quality: Option<u8>,
    name: Option<String>,
    download: Option<u8>,
    idr: Option<u8>,
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    vk: Option<u32>,
}

fn ct_pair_eq(token: &str, pin: &str, config: &Config) -> bool {
    bool::from(
        token.as_bytes().ct_eq(config.token.as_bytes())
            & pin.as_bytes().ct_eq(config.pin.as_bytes()),
    )
}

fn header_credentials(headers: &HeaderMap) -> Option<(&str, &str)> {
    if let Some(auth) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        && let Some(rest) = auth
            .strip_prefix("Bearer ")
            .or_else(|| auth.strip_prefix("bearer "))
    {
        let rest = rest.trim();
        if let Some((t, p)) = rest.split_once(':') {
            return Some((t.trim(), p.trim()));
        }
        return Some((rest, ""));
    }
    let token = headers
        .get("x-ifruit-token")
        .and_then(|v| v.to_str().ok())?
        .trim();
    let pin = headers
        .get("x-ifruit-pin")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .unwrap_or_default();
    Some((token, pin))
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
                    && let Ok(val) = u8::from_str_radix(hex, 16)
                {
                    out.push(val);
                    i += 3;
                    continue;
                }
                out.push(bytes[i]);
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn request_authorized(headers: &HeaderMap, query: &Request, config: &Config) -> bool {
    if let Some((token, pin)) = header_credentials(headers) {
        return ct_pair_eq(token, pin, config);
    }
    ct_pair_eq(
        query.t.as_deref().unwrap_or_default(),
        query.pin.as_deref().unwrap_or_default(),
        config,
    )
}

pub(crate) fn raw_request_authorized(
    headers: &HeaderMap,
    raw_query: Option<&str>,
    config: &Config,
) -> bool {
    if let Some((token, pin)) = header_credentials(headers) {
        return ct_pair_eq(token, pin, config);
    }
    let (mut token, mut pin) = (String::new(), String::new());
    if let Some(q) = raw_query {
        for part in q.split('&') {
            if let Some((k, v)) = part.split_once('=') {
                if k == "t" {
                    token = percent_decode(v);
                } else if k == "pin" {
                    pin = percent_decode(v);
                }
            }
        }
    }
    ct_pair_eq(&token, &pin, config)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Open,
    Stow,
    Button(u8, Duration),
}

impl Control {
    pub fn key(self, visible: bool) -> Option<(u8, Duration)> {
        match self {
            Self::Open if !visible => Some((0x26, Duration::from_millis(80))),
            Self::Stow if visible => Some((0x1B, Duration::from_millis(65))),
            Self::Button(key, duration) if visible || key == 0x26 => Some((key, duration)),
            _ => None,
        }
    }

    pub fn is_button(self) -> bool {
        matches!(self, Self::Button(_, _))
    }
}

pub fn parse_button(name: &str) -> Option<u8> {
    match name.trim() {
        "UP" => Some(0x26),
        "DOWN" => Some(0x28),
        "LEFT" => Some(0x25),
        "RIGHT" => Some(0x27),
        "A" => Some(0x0D),
        // PengVIn RICO (config/key-binds.rdr2.txt):
        // INPUT_GAME_MENU_CANCEL / INPUT_FRONTEND_CANCEL = Esc (0x1B)
        // INPUT_FRONTEND_X / INPUT_GAME_MENU_OPTION = F
        // INPUT_FRONTEND_Y / INPUT_GAME_MENU_EXTRA_OPTION = Space (0x20)
        // INPUT_FRONTEND_LB / INPUT_GAME_MENU_TAB_LEFT = Q
        // INPUT_FRONTEND_RB / INPUT_GAME_MENU_TAB_RIGHT = E
        "B" => Some(0x1B),
        "X" => Some(b'F'),
        "Y" => Some(0x20),
        "LB" => Some(b'Q'),
        "RB" => Some(b'E'),
        _ => None,
    }
}

pub fn parse_key_seq(raw: &str, ms: u64) -> Result<Vec<Control>, &'static str> {
    let duration = Duration::from_millis(ms.clamp(MIN_BUTTON_MS, MAX_BUTTON_MS));
    let mut out = Vec::new();
    for part in raw.split(',') {
        let name = part.trim();
        if name.is_empty() {
            continue;
        }
        if out.len() >= MAX_SEQ_KEYS {
            return Err("too_many_keys");
        }
        let Some(key) = parse_button(name) else {
            return Err("invalid_button");
        };
        out.push(Control::Button(key, duration));
    }
    if out.is_empty() {
        return Err("empty_keys");
    }
    Ok(out)
}

pub fn enqueue_controls(
    queue: &mut VecDeque<Control>,
    controls: &[Control],
    replace: bool,
) -> bool {
    if replace {
        queue.retain(|c| !c.is_button());
    }
    if queue.len() + controls.len() > MAX_QUEUE_LEN {
        return false;
    }
    queue.extend(controls.iter().copied());
    true
}

#[cfg(unix)]
struct EditorRequest {
    owner: u64,
    action: u8,
    text: String,
    at: Instant,
}

#[derive(Clone, Copy)]
pub(crate) struct WakeSelection {
    // Opaque UI identities for equality only. Never expose these on the wire.
    pub identity: [u64; 4],
    pub centre: [i32; 2],
    pub painted_us: u64,
}

struct HomeWait {
    started: Instant,
    selection: Option<(WakeSelection, u64)>,
    confirmed: bool,
}

impl HomeWait {
    fn ready(&mut self, now: Instant, live: bool, sample: Option<WakeSelection>) -> bool {
        // Distinct paints of one selection, not repeated reads of one sample.
        // A focus change, missing view or stalled paint clock loses that proof.
        let sample = sample.filter(|_| live);
        self.selection = sample.map(|current| {
            let since = match self.selection {
                Some((last, since))
                    if current.identity == last.identity
                        && current.centre == last.centre
                        && current.painted_us >= last.painted_us
                        && current.painted_us - last.painted_us <= 80_000 =>
                {
                    since
                }
                _ => current.painted_us,
            };
            (current, since)
        });
        let stable = self
            .selection
            .is_some_and(|(last, since)| last.painted_us - since >= 120_000);
        let elapsed = now.saturating_duration_since(self.started);
        // Keep the conservative path for button-only pages and absent hooks.
        let eligible = live
            && (elapsed >= Duration::from_millis(900)
                || (stable && elapsed >= Duration::from_millis(450)));
        let ready = eligible && self.confirmed;
        self.confirmed = eligible;
        ready
    }
}

pub struct PendingControls {
    #[cfg(unix)]
    editor: Option<Route>,
    #[cfg(unix)]
    insertion: Option<EditorRequest>,
    #[cfg(unix)]
    editor_feedback: Option<(u64, cues::Cue, Instant)>,
    route_id: Arc<AtomicU32>,
    pub(crate) call_only: bool,
    #[cfg(unix)]
    readable_attachment: bool,
    #[cfg(unix)]
    pub(crate) photo: Option<crate::gallery::Press>,
    #[cfg(unix)]
    pub(crate) browse: Option<crate::preview::Step>,
    landscape: bool,
    #[cfg(unix)]
    app_ticket: u64,
    // Separate from Control so no app-only command can become a game key.
    #[cfg(unix)]
    app_action: Option<(u8, Instant)>,
    #[cfg(unix)]
    list_back: Option<Instant>,
    pub queue: VecDeque<Control>,
    pub(crate) camera_exit_until: Option<Instant>,
    pub ready: bool,
    pub opening_until: Option<Instant>,
    // VISE can paint the home screen while its opening animation still
    // dispatches Select to the previously focused widget.
    home_wait: Option<HomeWait>,
    pub quick_messages_until: Option<Instant>,
    pub quick_messages_select_at: Option<Instant>,
}

impl PendingControls {
    // A single camera Exit and a single controller Back target the same
    // key. Preserve deliberate sequences and the separate lock/stow path.
    fn pending_camera_exit(&self) -> Option<Json<Value>> {
        (self.camera_exit_until.is_some()
            || self
                .queue
                .iter()
                .any(|c| matches!(c, Control::Button(0x1b, _))))
        .then(|| Json(json!({"ok": true, "queued": self.queue.len(), "coalesced": true})))
    }

    pub(crate) fn route(&self) -> u32 {
        self.route_id.load(Ordering::Acquire)
    }
    #[cfg(unix)]
    fn next_route(&mut self) {
        self.photo = None;
        self.browse = None;
        self.app_action = None;
        self.insertion = None;
        self.editor_feedback = None;
        self.advance_route();
    }

    #[cfg(any(windows, test))]
    pub(crate) fn begin_home_wait(&mut self, now: Instant) {
        #[cfg(windows)]
        crate::phone_touch::CHECK_WAKE.store(true, Ordering::Relaxed);
        self.home_wait = Some(HomeWait {
            started: now,
            selection: None,
            confirmed: false,
        });
    }

    pub(crate) fn poll_home_wait(&mut self, now: Instant, interactive: bool) {
        let Some(wait) = &mut self.home_wait else {
            return;
        };
        #[cfg(windows)]
        let sample = crate::phone_touch::wake_selection();
        #[cfg(unix)]
        let sample = None;
        if wait.ready(now, interactive, sample) {
            self.end_home_wait();
        }
    }

    fn end_home_wait(&mut self) {
        #[cfg(windows)]
        crate::phone_touch::CHECK_WAKE.store(false, Ordering::Relaxed);
        self.home_wait = None;
    }

    pub(crate) fn advance_route(&mut self) {
        self.end_home_wait();
        self.camera_exit_until = None;
        // Writers hold commands. The capture callbacks only need the ID.
        self.route_id
            .store(self.route().wrapping_add(1).max(1), Ordering::Release);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatusSnapshot {
    handset_epoch: u64,
    #[cfg(not(feature = "standalone"))]
    story_audio: Option<u64>,
    #[cfg(not(feature = "standalone"))]
    phone_alert: bool,
    pub visible: bool,
    pub camera: bool,
    pub cell_cam: bool,
    pub viewer: bool,
    pub ready: bool,
    pub first_person: bool,
    pub third_person_phone: bool,
    pub phone_weapon: bool,
    pub stowing: bool,
    pub touch: bool,
    pub view_only: bool,
    pub native_waiting: bool,
    game_controls: bool,
    pub menu_touch: bool,
    pub confirm_touch: bool,
    #[cfg(unix)]
    pub(crate) catalog_search: Option<crate::vise::CatalogBox>,
    pub gallery: bool,
    pub tap_select: bool,
    pub swipe_pages: bool,
    pub back_only: bool,
    pub key_capture: bool,
    pub managed_app: bool,
    pub landscape: bool,
    pub app_controls: u8,
    pub text_input: bool,
    pub text_clear: bool,
    pub route_id: u32,
    notice_id: Option<u32>,
    call_version: Option<(u32, u32)>,
    call_handoff: bool,
    ended_call_id: Option<u32>,
    #[cfg(unix)]
    offer_version: Option<(u32, u32)>,
    pub stream_fps: u32,
    pub jpeg_quality: u8,
    pub has_frames: bool,
}

/// One command result serves both the HTTP route and the WebSocket error reply.
#[derive(Debug)]
pub(crate) struct CommandError(StatusCode, pub &'static str);
pub(crate) type CommandResult = Result<Json<Value>, CommandError>;

impl IntoResponse for CommandError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"ok": false, "error": self.1}))).into_response()
    }
}

#[derive(Default)]
struct Pointer {
    owner: Option<u64>,
    // A dragged finger sends down=1 repeatedly, with no separate move opcode.
    // After a handoff, wait for its lift before considering a fresh press.
    // A manual Back can leave the same route in place. In that case even
    // a scoped move from this owner is stale until the lift or cancel.
    interrupted: Option<(u64, Option<u32>)>,
}

impl Pointer {
    fn interrupt(&mut self, route: Option<u32>) -> bool {
        if let Some(owner) = self.owner.take() {
            self.interrupted = Some((owner, route));
            return true;
        }
        false
    }

    fn interrupted(&self, id: u64) -> bool {
        self.interrupted.is_some_and(|(owner, _)| owner == id)
    }
}

#[cfg(not(feature = "standalone"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StoryCallAction {
    Answer,
    Decline,
    Hangup,
}

#[cfg(not(feature = "standalone"))]
type StorySnapshot = (u32, u32, bool);

#[cfg(not(feature = "standalone"))]
#[derive(Clone, Copy)]
struct PendingStoryAction {
    socket: u64,
    call_id: u32,
    revision: u32,
    action: StoryCallAction,
    expires_at: Instant,
}

#[cfg(not(feature = "standalone"))]
impl PendingStoryAction {
    fn matches(&self, live: Option<StorySnapshot>) -> bool {
        live.is_some_and(|(id, rev, connected)| {
            self.call_id != 0
                && id == self.call_id
                && self.revision != 0
                && self.revision <= rev
                && connected == (self.action == StoryCallAction::Hangup)
        })
    }

    fn key(&self) -> u8 {
        match self.action {
            StoryCallAction::Answer => 0x26,                            // VK_UP
            StoryCallAction::Decline | StoryCallAction::Hangup => 0x1b, // VK_ESCAPE
        }
    }

    fn mobile_state(&self) -> i32 {
        match self.action {
            StoryCallAction::Answer | StoryCallAction::Decline => 15,
            StoryCallAction::Hangup => 4,
        }
    }
}

/// A socket can release and reclaim the same call between two writes. Carry
/// the lease generation through its egress queue so already queued PCM expires.
#[cfg(not(feature = "standalone"))]
pub(crate) struct StoryAudioFrame {
    pub(crate) bytes: Arc<[u8]>,
    generation: u64,
    queued: Instant,
}

#[cfg(not(feature = "standalone"))]
type StorySender = tokio::sync::mpsc::Sender<StoryAudioFrame>;

#[cfg(not(feature = "standalone"))]
struct StoryLease {
    socket: u64,
    call_id: u32,
    sender: StorySender,
    until: Instant,
    connected: bool,
    generation: u64,
}

#[cfg(not(feature = "standalone"))]
#[derive(Default)]
struct StoryCallInner {
    ready_sockets: std::collections::HashSet<u64>,
    lease: Option<StoryLease>,
    generation: u64,
    pending: Option<PendingStoryAction>,
    active: Option<(PendingStoryAction, Instant)>,
    retry_release: Option<u8>,
}

#[cfg(not(feature = "standalone"))]
impl StoryCallInner {
    fn release(&mut self) {
        if let Some(owner) = self.lease.take() {
            if self.pending.is_some_and(|req| {
                req.socket == owner.socket
                    && req.call_id == owner.call_id
                    && req.action == StoryCallAction::Answer
            }) {
                self.pending = None;
            }
            crate::story_call_audio::set_call_routing(false, 0, 0);
        }
    }

    fn expire(&mut self, now: Instant) {
        if self
            .lease
            .as_ref()
            .is_some_and(|l| now >= l.until || l.sender.is_closed())
        {
            self.release();
        }
        if self.pending.is_some_and(|req| now >= req.expires_at) {
            self.pending = None;
        }
    }

    fn reserve(
        &mut self,
        socket: u64,
        call_id: u32,
        sender: StorySender,
        connected: bool,
        now: Instant,
    ) -> Option<u64> {
        self.expire(now);
        if call_id == 0 || !self.ready_sockets.contains(&socket) || sender.is_closed() {
            return None;
        }
        if let Some(l) = &self.lease {
            // Repeated claims are idempotent, never renew a lease without an ACK.
            return (connected && l.connected && l.socket == socket && l.call_id == call_id)
                .then_some(l.generation);
        }
        self.generation = self.generation.wrapping_add(1).max(1);
        self.lease = Some(StoryLease {
            socket,
            call_id,
            sender,
            connected,
            generation: self.generation,
            until: now
                + if connected {
                    StoryCallState::LEASE_TTL
                } else {
                    StoryCallState::RING_ACTION_TTL
                },
        });
        Some(self.generation)
    }

    fn poll_key(
        &mut self,
        live: Option<StorySnapshot>,
        mobile: i32,
        now: Instant,
        edge: bool,
    ) -> Option<(u8, bool)> {
        if let Some(key) = self.retry_release.take() {
            return Some((key, false));
        }
        self.expire(now);
        if let Some((press, until)) = self.active {
            if now >= until
                || !press.matches(live)
                || press.mobile_state() != mobile
                || !self.ready_sockets.contains(&press.socket)
            {
                self.active = None;
                return Some((press.key(), false));
            }
            return (!edge).then_some((press.key(), true));
        }
        let req = self.pending?;
        if req.matches(live) && mobile == -1 && req.action != StoryCallAction::Hangup {
            // The native screen may not be actionable until several seconds after the ring.
            return None;
        }
        self.pending = None;
        if !req.matches(live)
            || req.mobile_state() != mobile
            || !self.ready_sockets.contains(&req.socket)
        {
            if req.action == StoryCallAction::Answer {
                self.release();
            }
            return None;
        }
        // A late prompt can arrive just before the queue deadline. Give a
        // dispatched Answer its own short window for the game to connect.
        if req.action == StoryCallAction::Answer {
            self.lease.as_mut()?.until = now + StoryCallState::LEASE_TTL;
        }
        // The on-screen End prompt is a hold. Stop as soon as the call,
        // input focus or mobile state changes, even before the deadline.
        let hold_ms = if req.action == StoryCallAction::Hangup {
            1200
        } else {
            95
        };
        self.active = Some((req, now + Duration::from_millis(hold_ms)));
        Some((req.key(), true))
    }
}

/// Exclusive, fail-open story call audio lease and scoped action queue.
#[cfg(not(feature = "standalone"))]
#[derive(Default)]
pub(crate) struct StoryCallState {
    inner: Mutex<StoryCallInner>,
    #[cfg(test)]
    pub(crate) test_audio: AtomicBool,
}

#[cfg(not(feature = "standalone"))]
impl StoryCallState {
    const LEASE_TTL: Duration = Duration::from_millis(1500);
    const RING_ACTION_TTL: Duration = Duration::from_secs(7);
    const ACTION_TTL: Duration = Duration::from_millis(900);

    fn inner(&self) -> std::sync::MutexGuard<'_, StoryCallInner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn supported(&self) -> bool {
        #[cfg(test)]
        if self.test_audio.load(Ordering::Relaxed) {
            return true;
        }
        crate::story_call_audio::hook_ready()
    }

    pub(crate) fn set_ready(&self, socket: u64, enabled: bool) {
        if enabled {
            self.inner().ready_sockets.insert(socket);
        } else {
            self.disconnect(socket);
        }
    }

    pub(crate) fn has_ready(&self) -> bool {
        !self.inner().ready_sockets.is_empty()
    }

    pub(crate) fn generation(&self) -> Option<u64> {
        self.inner()
            .lease
            .as_ref()
            .filter(|l| l.connected)
            .map(|l| l.generation)
    }

    fn owner(&self, call_id: u32, now: Instant) -> Option<u64> {
        let s = self.inner();
        let lease = s.lease.as_ref()?;
        (lease.call_id == call_id
            && lease.connected
            && now < lease.until
            && !lease.sender.is_closed()
            && self.supported())
        .then_some(lease.socket)
    }

    pub(crate) fn claim_audio(
        &self,
        socket: u64,
        call_id: u32,
        tx: StorySender,
        live: Option<StorySnapshot>,
        now: Instant,
    ) -> bool {
        if !self.supported() || !matches!(live, Some((id, _, true)) if id == call_id) {
            return false;
        }
        let mut s = self.inner();
        let Some(generation) = s.reserve(socket, call_id, tx, true, now) else {
            return false;
        };
        crate::story_call_audio::set_call_routing(true, call_id, generation);
        true
    }

    pub(crate) fn release_audio(&self, socket: u64, call_id: u32) -> bool {
        let mut s = self.inner();
        if !s
            .lease
            .as_ref()
            .is_some_and(|l| l.socket == socket && l.call_id == call_id)
        {
            return false;
        }
        s.release();
        true
    }

    pub(crate) fn ack_audio(
        &self,
        socket: u64,
        call_id: u32,
        live: Option<StorySnapshot>,
        now: Instant,
    ) -> bool {
        let mut s = self.inner();
        s.expire(now);
        if let Some(lease) = &mut s.lease
            && lease.socket == socket
            && lease.call_id == call_id
            && lease.connected
            && matches!(live, Some((id, _, true)) if id == call_id)
        {
            lease.until = now + Self::LEASE_TTL;
            return true;
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn queue_action(
        &self,
        socket: u64,
        call_id: u32,
        revision: u32,
        action: StoryCallAction,
        audio: Option<StorySender>,
        live: Option<StorySnapshot>,
        now: Instant,
    ) -> bool {
        let answer = action == StoryCallAction::Answer;
        let req = PendingStoryAction {
            socket,
            call_id,
            revision,
            action,
            expires_at: now
                + if action != StoryCallAction::Hangup {
                    Self::RING_ACTION_TTL
                } else {
                    Self::ACTION_TTL
                },
        };
        if !req.matches(live) {
            return false;
        }
        let mut s = self.inner();
        s.expire(now);
        if !s.ready_sockets.contains(&socket)
            || s.pending.is_some_and(|p| p.socket != socket)
            || s.lease
                .as_ref()
                .is_some_and(|l| l.socket != socket || l.call_id != call_id)
        {
            return false;
        }
        if answer {
            let Some(sender) = audio else {
                return false;
            };
            if !self.supported() || s.reserve(socket, call_id, sender, false, now).is_none() {
                return false;
            }
        } else if action == StoryCallAction::Decline {
            // Cancel a queued answer. During a connected call the game decides
            // when End takes effect, so keep routing until it confirms the end.
            s.release();
        }
        s.pending = Some(req);
        true
    }

    /// PengVIn injects one down and one up. Always retry a rejected release,
    /// even when focus or the live call changed during the key press.
    #[cfg_attr(windows, allow(dead_code))]
    pub(crate) fn poll_key_edge(
        &self,
        live: Option<StorySnapshot>,
        mobile: i32,
        now: Instant,
    ) -> Option<(u8, bool)> {
        self.inner().poll_key(live, mobile, now, true)
    }

    #[cfg_attr(windows, allow(dead_code))]
    pub(crate) fn key_failed(&self, key: u8, down: bool) {
        let mut s = self.inner();
        if !down {
            s.retry_release = Some(key);
        } else if let Some((press, _)) = s.active.take()
            && press.action == StoryCallAction::Answer
            && s.lease
                .as_ref()
                .is_some_and(|l| l.socket == press.socket && l.call_id == press.call_id)
        {
            s.release();
        }
    }

    /// Vodka polls a virtual gamepad on every script tick.
    #[cfg_attr(unix, allow(dead_code))]
    pub(crate) fn poll_key_level(
        &self,
        live: Option<StorySnapshot>,
        mobile: i32,
        now: Instant,
    ) -> Option<u8> {
        let (key, down) = self.inner().poll_key(live, mobile, now, false)?;
        down.then_some(key)
    }

    pub(crate) fn refresh_gates(&self, ringing: bool, connected: bool, call_id: u32, now: Instant) {
        let mut s = self.inner();
        s.expire(now);
        // Only a key actually dispatched for this ring may reserve audio across
        // the transition. A PC answer while the phone command was waiting wins.
        let waiting = s
            .pending
            .is_some_and(|p| p.action == StoryCallAction::Answer);
        if s.lease.as_ref().is_some_and(|l| {
            l.call_id != call_id
                || !(ringing || connected)
                || l.connected && !connected
                || connected && waiting
                || !self.supported()
        }) {
            s.release();
        }
        if s.pending.is_some_and(|p| {
            p.call_id != call_id
                || !(ringing || connected)
                || connected != (p.action == StoryCallAction::Hangup)
        }) {
            s.pending = None;
        }
        if let Some(l) = &mut s.lease
            && connected
            && !l.connected
        {
            l.connected = true;
            l.until = now + Self::LEASE_TTL;
        }
        if let Some(l) = &s.lease
            && l.connected
        {
            crate::story_call_audio::set_call_routing(true, call_id, l.generation);
        } else {
            crate::story_call_audio::set_call_routing(false, 0, 0);
        }
        crate::story_call_audio::set_ring_mute(ringing && !s.ready_sockets.is_empty());
    }

    fn forward(
        &self,
        packet: Arc<[u8]>,
        generation: u64,
        live: Option<StorySnapshot>,
        now: Instant,
    ) {
        if packet.len() != crate::story_call_audio::PACKET_LEN
            || !packet.starts_with(crate::story_call_audio::PACKET_MAGIC)
        {
            return;
        }
        let cid = u32::from_le_bytes(packet[4..8].try_into().unwrap());
        let mut s = self.inner();
        s.expire(now);
        let Some(lease) = &s.lease else {
            return;
        };
        if !lease.connected || lease.call_id != cid || lease.generation != generation {
            return;
        }
        if !matches!(live, Some((id, _, true)) if id == cid)
            || lease
                .sender
                .try_send(StoryAudioFrame {
                    bytes: packet,
                    generation,
                    queued: now,
                })
                .is_err()
        {
            // A full queue already represents 160 ms of latency. Further
            // muting would discard dialogue while the receiver catches up.
            s.release();
        }
    }

    pub(crate) fn may_send(
        &self,
        socket: u64,
        frame: &StoryAudioFrame,
        live: Option<StorySnapshot>,
        now: Instant,
    ) -> bool {
        let mut s = self.inner();
        s.expire(now);
        let Some(lease) = &s.lease else {
            return false;
        };
        if lease.socket != socket || lease.generation != frame.generation || !lease.connected {
            return false;
        }
        if !matches!(live, Some((id, _, true)) if id == lease.call_id)
            || now.saturating_duration_since(frame.queued) >= Duration::from_millis(200)
        {
            s.release();
            return false;
        }
        true
    }

    pub(crate) fn disconnect(&self, socket: u64) {
        let mut s = self.inner();
        s.ready_sockets.remove(&socket);
        if s.pending.is_some_and(|p| p.socket == socket) {
            s.pending = None;
        }
        if s.lease.as_ref().is_some_and(|l| l.socket == socket) {
            s.release();
        }
        if s.ready_sockets.is_empty() {
            crate::story_call_audio::set_ring_mute(false);
        }
    }

    pub(crate) fn fail_open(&self) {
        let mut s = self.inner();
        s.ready_sockets.clear();
        s.pending = None;
        s.release();
        crate::story_call_audio::set_call_routing(false, 0, 0);
        crate::story_call_audio::set_ring_mute(false);
    }
}

pub struct Bridge {
    pub(crate) events: handset::Handset,
    #[cfg(not(feature = "standalone"))]
    pub(crate) story_call: StoryCallState,
    #[cfg(not(feature = "standalone"))]
    pub(crate) gps: crate::phone_touch::observer::gps_map::Map,
    #[cfg(not(feature = "standalone"))]
    pub(crate) alerts: phone_alert::Alerts,
    pub(crate) sounds: cues::Sounds,
    pub(crate) config: RwLock<Config>,
    config_path: Option<PathBuf>,
    pub(crate) auth_epoch: AtomicU64,
    pub(crate) auth_tx: watch::Sender<u64>,
    // Enable both capabilities only for capture backends which stamp every
    // picture at capture time. The standalone Windows source kit does not.
    pub(crate) frame_routes: bool,
    pub commands: Mutex<PendingControls>,
    // The HTTP fallback can take over a gesture before the old socket closes.
    pointer: Mutex<Pointer>,
    #[cfg(unix)]
    pub(crate) grid: Mutex<crate::grid::Grid>,
    #[cfg(unix)]
    pub(crate) gallery: Mutex<crate::gallery::Gallery>,
    pub ready: AtomicBool,
    pub window_focused: AtomicBool,
    pub visible: Arc<AtomicBool>,
    pub interactive: AtomicBool,
    // A third-party page can cover the still-live home screen. Only a
    // positively identified phone app may receive scoped menu presses.
    pub app_screen: AtomicBool,
    #[cfg(unix)]
    pub(crate) vise_overlay: AtomicBool,
    #[cfg(unix)]
    pub(crate) palmshift_search: AtomicBool,
    #[cfg(unix)]
    pub(crate) trap_route: crate::vise::TrapRoute,
    pub(crate) notices: notice::Notices,
    notice_support: AtomicBool,
    pub(crate) calls: Actions,
    #[cfg(unix)]
    pub(crate) offers: crate::vise::Actions,
    #[cfg(unix)]
    managed_app: AtomicU32,
    #[cfg(unix)]
    pub(crate) handset: Mutex<crate::vise::Session>,
    #[cfg(unix)]
    pub(crate) surface: Mutex<crate::provider::Surface>,
    pub cell_cam_active: AtomicBool,
    pub camera_active: AtomicBool,
    pub camera: crate::camera::Controller,
    pub first_person_active: AtomicBool,
    pub stay_third_person: AtomicBool,
    pub third_person_hooked: AtomicBool,
    pub phone_weapon_enabled: AtomicBool,
    pub phone_weapon_hooked: AtomicBool,
    #[cfg(unix)]
    pub(crate) weapon: Arc<crate::phone_weapon::WeaponState>,
    #[cfg(unix)]
    pub(crate) weapon_hits: tokio::sync::broadcast::Sender<f32>,
    pub stow_active: AtomicBool,
    pub suppress_latch: AtomicBool,
    pub suppress_until_ms: AtomicU64,
    /// When a /stream viewer last was attached (covers stream reconnect gaps).
    pub viewer_last_ms: AtomicU64,
    #[cfg_attr(windows, allow(dead_code))]
    pub phone_interaction_hash: AtomicU32,
    pub stream_fps: AtomicU32,
    pub jpeg_quality: AtomicU8,
    pub stopping: AtomicBool,
    frames: AtomicU64,
    pub back_presses: AtomicU64,
    pub latest: watch::Sender<Option<Bytes>>,
    pub latest_ifv1: watch::Sender<Option<Bytes>>,
    pub avc_viewers: std::sync::atomic::AtomicUsize,
    pub idr_requested: AtomicBool,
    published_route: AtomicU32,
    #[cfg(unix)]
    pub(crate) preview: crate::preview::Preview,
    pub(crate) preview_tx: watch::Sender<Bytes>,
    pub status_tx: watch::Sender<StatusSnapshot>,
}

impl Bridge {
    #[cfg(test)]
    pub fn new(config: Config) -> Self {
        Self::create(config, None)
    }

    pub fn with_config_path(config: Config, path: PathBuf) -> Self {
        Self::create(config, Some(path))
    }

    fn create(config: Config, config_path: Option<PathBuf>) -> Self {
        let (latest, _) = watch::channel(None);
        let (latest_ifv1, _) = watch::channel(None);
        let (auth_tx, _) = watch::channel(0);
        #[cfg(unix)]
        let (weapon_hits, _) = tokio::sync::broadcast::channel(8);
        let initial_status = StatusSnapshot {
            handset_epoch: 0,
            #[cfg(not(feature = "standalone"))]
            story_audio: None,
            #[cfg(not(feature = "standalone"))]
            phone_alert: false,
            visible: false,
            camera: false,
            cell_cam: false,
            viewer: false,
            ready: false,
            first_person: false,
            third_person_phone: false,
            phone_weapon: false,
            stowing: false,
            touch: false,
            view_only: false,
            native_waiting: false,
            game_controls: false,
            menu_touch: false,
            confirm_touch: false,
            #[cfg(unix)]
            catalog_search: None,
            gallery: false,
            tap_select: false,
            swipe_pages: false,
            back_only: false,
            key_capture: false,
            managed_app: false,
            text_input: false,
            text_clear: false,
            landscape: false,
            app_controls: 0,
            route_id: 1,
            notice_id: cfg!(unix).then_some(0),
            call_version: None,
            call_handoff: false,
            ended_call_id: None,
            #[cfg(unix)]
            offer_version: None,
            stream_fps: 60,
            jpeg_quality: 62,
            has_frames: false,
        };
        let (status_tx, _) = watch::channel(initial_status);
        Self {
            events: Default::default(),
            #[cfg(not(feature = "standalone"))]
            story_call: Default::default(),
            #[cfg(not(feature = "standalone"))]
            gps: {
                let map = crate::phone_touch::observer::gps_map::Map::default();
                if let Some(dir) = config_path.as_ref().and_then(|p| p.parent()) {
                    map.set_cache_dir(dir.join("gps-cache"));
                }
                map
            },
            #[cfg(not(feature = "standalone"))]
            alerts: Default::default(),
            config: RwLock::new(config),
            config_path,
            auth_epoch: AtomicU64::new(0),
            auth_tx,
            pointer: Mutex::default(),
            #[cfg(unix)]
            grid: Mutex::default(),
            #[cfg(unix)]
            gallery: Mutex::default(),
            frame_routes: cfg!(unix),
            commands: Mutex::new(PendingControls {
                route_id: Arc::new(AtomicU32::new(1)),
                call_only: false,
                #[cfg(unix)]
                readable_attachment: false,
                #[cfg(unix)]
                photo: None,
                #[cfg(unix)]
                browse: None,
                landscape: false,
                #[cfg(unix)]
                app_ticket: 0,
                #[cfg(unix)]
                editor: None,
                #[cfg(unix)]
                insertion: None,
                #[cfg(unix)]
                editor_feedback: None,
                #[cfg(unix)]
                app_action: None,
                #[cfg(unix)]
                list_back: None,
                queue: VecDeque::with_capacity(MAX_QUEUE_LEN),
                camera_exit_until: None,
                ready: false,
                opening_until: None,
                home_wait: None,
                quick_messages_until: None,
                quick_messages_select_at: None,
            }),
            latest,
            latest_ifv1,
            avc_viewers: std::sync::atomic::AtomicUsize::new(0),
            idr_requested: AtomicBool::new(false),
            published_route: AtomicU32::new(0),
            status_tx,
            sounds: cues::Sounds::default(),
            #[cfg(unix)]
            preview: crate::preview::Preview::default(),
            preview_tx: watch::channel(Bytes::from_static(b"IFPV1")).0,
            ready: AtomicBool::new(false),
            window_focused: AtomicBool::new(false),
            visible: Arc::new(AtomicBool::new(false)),
            interactive: AtomicBool::new(false),
            app_screen: AtomicBool::new(false),
            #[cfg(unix)]
            vise_overlay: AtomicBool::new(false),
            #[cfg(unix)]
            palmshift_search: AtomicBool::new(false),
            #[cfg(unix)]
            trap_route: crate::vise::TrapRoute::default(),
            notices: notice::Notices::default(),
            notice_support: AtomicBool::new(cfg!(unix)),
            calls: Actions::default(),
            #[cfg(unix)]
            offers: crate::vise::Actions::default(),
            #[cfg(unix)]
            managed_app: AtomicU32::new(0),
            #[cfg(unix)]
            handset: Mutex::default(),
            #[cfg(unix)]
            surface: Mutex::default(),
            cell_cam_active: AtomicBool::new(false),
            camera_active: AtomicBool::new(false),
            camera: crate::camera::Controller::new(),
            first_person_active: AtomicBool::new(false),
            stay_third_person: AtomicBool::new(true),
            third_person_hooked: AtomicBool::new(false),
            phone_weapon_enabled: AtomicBool::new(false),
            phone_weapon_hooked: AtomicBool::new(false),
            #[cfg(unix)]
            weapon: Arc::new(crate::phone_weapon::WeaponState::new()),
            #[cfg(unix)]
            weapon_hits,
            stow_active: AtomicBool::new(false),
            suppress_latch: AtomicBool::new(false),
            viewer_last_ms: AtomicU64::new(0),
            suppress_until_ms: AtomicU64::new(0),
            phone_interaction_hash: AtomicU32::new(0),
            stream_fps: AtomicU32::new(60),
            jpeg_quality: AtomicU8::new(62),
            stopping: AtomicBool::new(false),
            frames: AtomicU64::new(0),
            back_presses: AtomicU64::new(0),
        }
    }

    pub fn camera_mouse_allowed(&self) -> Result<(), &'static str> {
        if !self.ready.load(Ordering::Relaxed) {
            return Err("loading");
        }
        #[cfg(unix)]
        let host_focused = crate::host_handle()
            .is_none_or(|h| h.input().window_focused() && !h.input_ext().focus_held());
        #[cfg(windows)]
        let host_focused = crate::ifruit::focused();
        if !self.window_focused.load(Ordering::Relaxed) || !host_focused {
            return Err("unfocused");
        }
        if !self.camera_active.load(Ordering::Acquire)
            || !self.visible.load(Ordering::Acquire)
            || self.app_screen.load(Ordering::Acquire)
            || self.stow_active.load(Ordering::Acquire)
        {
            return Err("camera_inactive");
        }
        #[cfg(unix)]
        if self.vise_overlay.load(Ordering::Acquire) {
            return Err("camera_inactive");
        }
        Ok(())
    }

    // Keep the same lock as set_camera_mode until the request enters its
    // own queue. Checking camera_active alone misses a close and reopen.
    fn camera_request(
        &self,
        route_id: Option<u32>,
    ) -> Result<std::sync::MutexGuard<'_, PendingControls>, CommandError> {
        let pending = self.commands.lock().unwrap_or_else(|e| e.into_inner());
        if route_id.is_some_and(|id| id != pending.route()) {
            return Err(CommandError(StatusCode::CONFLICT, "stale_route"));
        }
        self.camera_mouse_allowed().map_err(camera_error)?;
        if self.frame_routes
            && route_id.is_some()
            && (!self.has_viewer() || self.picture_current(pending.route()) != Some(true))
        {
            return Err(CommandError(StatusCode::CONFLICT, "stale_route"));
        }
        Ok(pending)
    }

    pub(crate) fn capture_route(&self) -> Arc<AtomicU32> {
        Arc::clone(
            &self
                .commands
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .route_id,
        )
    }

    pub fn viewer_count(&self) -> usize {
        self.latest.receiver_count() + self.latest_ifv1.receiver_count()
    }

    pub fn has_viewer(&self) -> bool {
        self.viewer_count() > 0
    }

    #[cfg(not(feature = "standalone"))]
    pub(crate) fn has_avc_viewer(&self) -> bool {
        self.avc_viewers.load(Ordering::Acquire) > 0 || self.latest_ifv1.receiver_count() > 0
    }

    pub(crate) fn request_idr(&self) {
        self.idr_requested.store(true, Ordering::Release);
    }

    pub(crate) fn clear_frames(&self) {
        self.latest.send_replace(None);
        self.latest_ifv1.send_replace(None);
    }

    pub(crate) fn replay_frames(&self) {
        self.latest.send_if_modified(|frame| frame.is_some());
        self.latest_ifv1.send_if_modified(|frame| frame.is_some());
    }

    #[cfg(windows)]
    #[cfg(not(feature = "standalone"))]
    pub(crate) fn pointer_down(&self) -> bool {
        self.pointer.try_lock().is_ok_and(|p| p.owner.is_some())
    }

    pub fn status_snapshot(&self) -> StatusSnapshot {
        #[cfg(not(feature = "standalone"))]
        let phone_alert = self.alert_available(Instant::now());
        // A change or expiry warrants a push. The countdown alone does not.
        let notice_id = self
            .notice_support
            .load(Ordering::Acquire)
            .then(|| self.notices.id(Instant::now()));
        let call = self.calls.version(Instant::now());
        let call_version = call.filter(|_| self.call_available());
        #[cfg(unix)]
        let offer_version = self
            .offers
            .version(Instant::now())
            .filter(|_| self.offer_available(Instant::now()));
        // Read the owner and its generation together, under the same lock
        // as switch_route. Two consecutive apps can have identical flags.
        let pending = self.commands.lock().unwrap_or_else(|e| e.into_inner());
        #[cfg(unix)]
        let (
            menu_touch,
            tap_select,
            swipe_pages,
            back_only,
            key_capture,
            confirm_touch,
            catalog_search,
        ) = if !pending.call_only && self.menu_ready() {
            let menu = self.handset.lock().unwrap_or_else(|e| e.into_inner());
            let active = menu.active() && self.page_visible(&menu, pending.route());
            (
                active,
                active && menu.tap_select(),
                active && menu.swipe_pages(),
                active && menu.back_only(),
                active && menu.key_capture(),
                active && menu.confirms_touch(),
                if active { menu.catalog_box() } else { None },
            )
        } else {
            (false, false, false, false, false, false, None)
        };
        #[cfg(windows)]
        let (menu_touch, tap_select, swipe_pages, back_only, key_capture, confirm_touch) =
            (false, false, false, false, false, false);
        // The encoder can be copying a photo. Never block a title tick
        // on that copy or toggle haptics because a lock was briefly busy.
        #[cfg(unix)]
        let gallery = !pending.call_only
            && self.accepts_native_touch()
            && match self.gallery.try_lock() {
                Ok(g) => g.active(pending.route()),
                Err(_) => {
                    let last = self.status_tx.borrow();
                    last.route_id == pending.route() && last.gallery
                }
            };
        #[cfg(windows)]
        let gallery = false;
        let app = self.app_screen.load(Ordering::Acquire);
        // Only the request to stop viewing may cross an attached display.
        // call_available still requires both the viewer and app to be gone.
        #[cfg(unix)]
        let can_yield = !app
            || (pending.readable_attachment
                && self.ready.load(Ordering::Acquire)
                && !self.vise_overlay.load(Ordering::Acquire));
        #[cfg(windows)]
        let can_yield = !app;
        #[cfg(all(windows, not(feature = "standalone")))]
        let adapter = if app {
            crate::canvas_input::INPUT
                .lock()
                .unwrap()
                .available(pending.route(), crate::mono_ms())
        } else {
            None
        };
        #[cfg(all(windows, feature = "standalone"))]
        let adapter: Option<bool> = None;
        #[cfg(windows)]
        let menu_touch = menu_touch || adapter == Some(true);
        #[cfg(all(windows, not(feature = "standalone")))]
        let canvas_view_only = app
            && adapter != Some(true)
            && crate::phone_companion::canvas_requires_adapter(pending.route());
        #[cfg(all(windows, feature = "standalone"))]
        let canvas_view_only = false;
        #[cfg(unix)]
        let managed_app = app
            && self.managed_app.load(Ordering::Acquire) != 0
            && self.picture_current(pending.route()) == Some(true);
        #[cfg(windows)]
        let managed_app = false;
        let visible = self.visible.load(Ordering::Relaxed);
        let camera = self.camera_active.load(Ordering::Relaxed);
        let cell_cam = self.cell_cam_active.load(Ordering::Relaxed);
        let stowing = self.stow_active.load(Ordering::Relaxed);
        let viewer = self.has_viewer();
        #[cfg(unix)]
        // Before streaming, touch advertises the installed hooks. On a live
        // native screen Android needs the current input gate instead. A
        // missing touch flag alone would enable legacy button navigation.
        let native_waiting = pending.home_wait.is_some()
            || !pending.call_only
                && visible
                && viewer
                && !app
                && !camera
                && !cell_cam
                && !stowing
                && !self.accepts_native_touch();
        #[cfg(unix)]
        let text_input = self.editor_available(&pending);
        #[cfg(windows)]
        let native_waiting = pending.home_wait.is_some();
        #[cfg(windows)]
        let text_input = false;
        StatusSnapshot {
            handset_epoch: self.events.epoch(),
            #[cfg(not(feature = "standalone"))]
            story_audio: self.story_call.generation(),
            #[cfg(not(feature = "standalone"))]
            phone_alert,
            visible,
            camera,
            cell_cam,
            text_input,
            #[cfg(unix)]
            text_clear: text_input
                && matches!(pending.editor, Some(Route::Editor { clear: true, .. })),
            #[cfg(windows)]
            text_clear: false,
            landscape: app && visible && !camera && !cell_cam && pending.landscape,
            #[cfg(unix)]
            app_controls: if (managed_app || menu_touch) && self.app_available(&pending) {
                (pending.app_ticket & 7) as u8
            } else {
                0
            },
            #[cfg(windows)]
            app_controls: 0,
            viewer,
            ready: self.ready.load(Ordering::Relaxed),
            first_person: self.first_person_active.load(Ordering::Relaxed),
            third_person_phone: self.stay_third_person.load(Ordering::Relaxed)
                && self.third_person_hooked.load(Ordering::Relaxed),
            phone_weapon: cfg!(unix)
                && self.phone_weapon_enabled.load(Ordering::Relaxed)
                && self.phone_weapon_hooked.load(Ordering::Relaxed),
            stowing,
            menu_touch,
            confirm_touch: confirm_touch || gallery,
            #[cfg(unix)]
            catalog_search,
            gallery,
            tap_select,
            swipe_pages: swipe_pages && visible && viewer && !camera && !cell_cam && !stowing,
            back_only,
            key_capture,
            managed_app,
            route_id: pending.route(),
            notice_id,
            call_version,
            ended_call_id: if visible
                && !pending.call_only
                && !stowing
                && !cell_cam
                && self.ready.load(Ordering::Acquire)
                && self.call_available()
            {
                self.calls.ended_call(Instant::now())
            } else {
                None
            },
            // A single viewer can yield to the standby call UI. This hint
            // has no action ID. Keep the no-viewer check on every command.
            call_handoff: pending.call_only
                && call.is_some()
                && viewer
                && self.viewer_count() == 1
                && visible
                && can_yield
                && !camera
                && !cell_cam
                && !stowing
                && self.window_focused.load(Ordering::Acquire)
                && !self.stopping.load(Ordering::Acquire),
            #[cfg(unix)]
            offer_version,
            #[cfg(unix)]
            touch: !pending.call_only
                && (gallery
                    || menu_touch
                    || (!native_waiting && crate::phone_touch::available() && !app)),
            #[cfg(windows)]
            touch: !pending.call_only
                && !native_waiting
                && (menu_touch || (crate::phone_touch::available() && !app)),
            native_waiting,
            // Presentation hint only. Never advertise a native call as an
            // actionable PhoneComms session or infer direction from a mode.
            game_controls: pending.call_only
                && call.is_none()
                && visible
                && viewer
                && !stowing
                && !app
                && !camera
                && !cell_cam,
            #[cfg(unix)]
            view_only: pending.call_only || native_waiting || (app && !menu_touch && !managed_app),
            #[cfg(windows)]
            view_only: pending.call_only
                || native_waiting
                || canvas_view_only
                || adapter == Some(false),
            stream_fps: self.stream_fps.load(Ordering::Relaxed),
            jpeg_quality: self.jpeg_quality.load(Ordering::Relaxed),
            has_frames: self.frames.load(Ordering::Relaxed) > 0,
        }
    }

    // The source kit has no event bus. The ASI opts in only after the
    // host has accepted every subscription, including call teardown.
    #[cfg(any(windows, test))]
    #[cfg(not(feature = "standalone"))]
    pub(crate) fn set_phone_events(&self, enabled: bool) {
        self.notice_support.store(enabled, Ordering::Release);
        if !enabled {
            self.calls.clear();
            self.notices.clear();
        }
        self.notify_status();
    }

    #[cfg(any(windows, test))]
    #[cfg(not(feature = "standalone"))]
    pub(crate) fn phone_event(&self, topic: &[u8], payload: &[u8], now: Instant, first_wake: bool) {
        if !self.notice_support.load(Ordering::Acquire)
            || topic.len() > 64
            || payload.len() > notice::MAX_EVENT
        {
            return;
        }
        if let (Ok(topic), Ok(body)) = (std::str::from_utf8(topic), std::str::from_utf8(payload)) {
            if topic == "ifruit:call_v1" {
                self.calls.report(body, &self.notices, now);
                return;
            }
            // The next script tick publishes the sequence number. Never
            // forward the original payload, contact ID or script metadata.
            self.notices.receive_guarded(topic, body, now, || {
                // Luau can start a call after our input tick. The next
                // tick will check both the binding and the ring again.
                if first_wake {
                    self.ready.store(false, Ordering::Release);
                }
            });
        }
    }

    pub fn notify_status(&self) {
        let snap = self.status_snapshot();
        self.status_tx.send_if_modified(|current| {
            if *current == snap {
                false
            } else {
                *current = snap;
                true
            }
        });
    }

    fn authorized(&self, headers: &HeaderMap, query: &Request) -> bool {
        let cfg = self.config.read().unwrap_or_else(|e| e.into_inner());
        request_authorized(headers, query, &cfg)
    }

    pub(crate) fn raw_authorized(&self, headers: &HeaderMap, raw_query: Option<&str>) -> bool {
        let cfg = self.config.read().unwrap_or_else(|e| e.into_inner());
        raw_request_authorized(headers, raw_query, &cfg)
    }

    /// Generates and persists fresh credentials, revoking all active streams and sockets.
    pub fn rotate_credentials(&self) -> Result<(), String> {
        let next = Config::generate()?;
        if let Some(path) = &self.config_path {
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("create {}: {e}", parent.display()))?;
            }
            let json = serde_json::to_string_pretty(&next)
                .map_err(|e| format!("serialize companion config: {e}"))?;
            let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
            let _ = fs::remove_file(&tmp);
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            options.mode(0o600);
            let write_res = options.open(&tmp).and_then(|mut f| {
                f.write_all(json.as_bytes())
                    .and_then(|()| f.write_all(b"\n"))
            });
            if let Err(e) = write_res {
                let _ = fs::remove_file(&tmp);
                return Err(format!("write {}: {e}", path.display()));
            }
            fs::rename(&tmp, path).map_err(|e| {
                let _ = fs::remove_file(&tmp);
                format!("replace {}: {e}", path.display())
            })?;
            let mut paired_os = path.as_os_str().to_owned();
            paired_os.push(".paired");
            let _ = fs::remove_file(PathBuf::from(paired_os));
        }
        *self.config.write().unwrap_or_else(|e| e.into_inner()) = next;
        #[cfg(not(feature = "standalone"))]
        self.story_call.fail_open();
        let epoch = self.auth_epoch.fetch_add(1, Ordering::Release) + 1;
        let _ = self.auth_tx.send(epoch);
        self.clear_frames();
        Ok(())
    }

    pub fn status_json(&self) -> Value {
        self.status_for_socket(None)
    }

    pub(crate) fn status_for_socket(&self, _socket: Option<u64>) -> Value {
        let snap = self.status_snapshot();
        let frames = self.frames.load(Ordering::Relaxed);
        let mode = if !snap.visible {
            "hidden"
        } else if snap.camera || snap.cell_cam {
            "camera"
        } else {
            "phone"
        };
        let status = json!({
            "version": VERSION,
            "batch_input": true,
            "ws": true,
            "config": true,
            "header_auth": true,
            "unpair": true,
            "quick_messages": true,
            "touch": snap.touch,
            "view_only": snap.view_only,
            "native_waiting": snap.native_waiting,
            "menu_touch": snap.menu_touch,
            "confirm_touch": snap.confirm_touch,
            "gallery": snap.gallery,
            "tap_select": snap.tap_select,
            "swipe_pages": snap.swipe_pages,
            "back_only": snap.back_only,
            "key_capture": snap.key_capture,
            "scoped_input": self.frame_routes,
            "frame_routes": self.frame_routes,
            "managed_app": snap.managed_app,
            "landscape": snap.landscape,
            "app_controls": snap.app_controls,
            "text_input": snap.text_input,
            "text_clear": snap.text_clear,
            "route_id": snap.route_id,
            "camera": snap.camera,
            "viewer": snap.viewer,
            "unlocked": true,
            "phone_visible": snap.visible,
            "first_person": snap.first_person,
            "third_person_phone": snap.third_person_phone,
            "phone_weapon": snap.phone_weapon,
            "stowing": snap.stowing,
            "stream_fps": snap.stream_fps,
            "jpeg_quality": snap.jpeg_quality,
            "mode": mode,
            "width": if frames > 0 { WIDTH } else { 0 },
            "height": if frames > 0 { HEIGHT } else { 0 },
            "back_presses": self.back_presses.load(Ordering::Relaxed),
            "frames": frames
        });
        let mut status = status;
        #[cfg(unix)]
        if let Some(area) = snap.catalog_search {
            status["catalog_search"] = json!(area);
        }
        if snap.game_controls {
            status["game_controls"] = Value::Bool(true);
        }
        if snap.call_handoff {
            status["call_handoff"] = Value::Bool(true);
        } else if snap.call_version.is_some() {
            status["phone_call"] = self.calls.json(Instant::now());
        } else if let Some(id) = snap.ended_call_id {
            status["ended_call_id"] = json!(id);
        }
        #[cfg(unix)]
        if !snap.call_handoff
            && snap.call_version.is_none()
            && snap.ended_call_id.is_none()
            && snap.offer_version.is_some()
            && self.offer_available(Instant::now())
        {
            status["phone_offer"] = self.offers.json(Instant::now());
        }
        if snap.notice_id.is_some() {
            status["standby_notices"] = Value::Bool(true);
            status["notice"] = self.notices.json(Instant::now());
        }
        // A call may have revoked readiness between the snapshot and
        // the notice read. Never send the new caller with stale readiness.
        status["game_hooked"] = Value::Bool(snap.ready && self.ready.load(Ordering::Acquire));
        status["drive_dashboard"] = Value::Bool(true);
        #[cfg(not(feature = "standalone"))]
        {
            status["interactive_gps"] = Value::Bool(true);
            if snap.phone_alert {
                status["phone_alert"] = Value::Bool(true);
            }
        }
        self.events.write(&mut status);
        #[cfg(not(feature = "standalone"))]
        {
            let audio_ok = self.story_call.supported();
            status["story_call_audio_supported"] = Value::Bool(audio_ok);
            if let Some(obj) = status.get_mut("story_call").and_then(Value::as_object_mut) {
                let cid = obj.get("id").and_then(Value::as_u64).unwrap_or(0) as u32;
                obj.insert("audio_ready".into(), Value::Bool(audio_ok));
                let owner = self.story_call.owner(cid, Instant::now());
                obj.insert("audio_routed".into(), Value::Bool(owner.is_some()));
                obj.insert(
                    "audio_owned".into(),
                    Value::Bool(owner.is_some() && owner == _socket),
                );
            }
        }
        status["android_tile"] = json!(reverse::active());
        if reverse::active() {
            status["view_only"] = json!(true);
        }
        status
    }

    #[cfg(not(feature = "standalone"))]
    pub(crate) fn forward_story_call_audio(&self, packet: Arc<[u8]>, generation: u64) {
        let now = Instant::now();
        self.story_call
            .forward(packet, generation, self.events.call_snapshot(now), now);
    }

    pub fn should_suppress_third_person(&self, now_ms: u64) -> bool {
        if reverse::active() {
            return false;
        }
        if !self.stay_third_person.load(Ordering::Relaxed)
            || self.cell_cam_active.load(Ordering::Relaxed)
        {
            return false;
        }
        let viewer_seen = self.viewer_last_ms.load(Ordering::Relaxed);
        #[cfg(not(feature = "standalone"))]
        let story_call_owned = self.story_call.has_ready() && self.events.tracking_call();
        #[cfg(feature = "standalone")]
        let story_call_owned = false;
        self.has_viewer()
            || story_call_owned
            // A stream that is reconnecting drops its receiver for a moment; keep the
            // 3rd-person presentation across that gap instead of slipping into the title's
            // own phone close-up (state -1).
            || (viewer_seen != 0 && now_ms.saturating_sub(viewer_seen) < 4000)
            || (self.suppress_latch.load(Ordering::Relaxed) && self.visible.load(Ordering::Relaxed))
            || now_ms < self.suppress_until_ms.load(Ordering::Relaxed)
    }

    // The generation travels with the pixels, never sampled from a newer
    // screen at delivery. Check again inside the same watch lock as stow.
    #[cfg(any(windows, test))]
    pub(crate) fn publish_captured(&self, jpeg: &[u8], route: u32, active: &AtomicU32) -> bool {
        if route == 0 || active.load(Ordering::Acquire) != route || !jpeg.starts_with(&[0xff, 0xd8])
        {
            return false;
        }
        self.publish_if(jpeg, route, || active.load(Ordering::Acquire) == route)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn transition_capture(
        &self,
        call: bool,
        camera: bool,
        visibility_change: Option<bool>,
        now: Instant,
        invalidate: impl FnOnce(),
    ) -> bool {
        // A status reader must never see the call end on the old route.
        // Android resumes video only on the immediate successor of that route.
        let mut pending = self.commands.lock().unwrap_or_else(|e| e.into_inner());
        if pending.call_only == call
            && self.camera_active.load(Ordering::Relaxed) == camera
            && !(self.frame_routes && visibility_change.is_some())
        {
            return false;
        }
        pending.call_only = call;
        invalidate();
        if self.frame_routes {
            self.retire_capture(&mut pending);
            if visibility_change == Some(true) && !camera {
                pending.begin_home_wait(now);
            }
        } else {
            pending.queue.retain(|control| !control.is_button());
            pending.advance_route();
        }
        #[cfg(windows)]
        self.camera.clear();
        self.camera_active.store(camera, Ordering::Release);
        true
    }

    #[cfg(any(windows, test))]
    pub(crate) fn retire_capture(&self, pending: &mut PendingControls) {
        let retired = pending.route();
        pending.advance_route();
        pending.queue.retain(|control| !control.is_button());
        let mut pointer = self.pointer.lock().unwrap_or_else(|e| e.into_inner());
        if pointer.interrupt(Some(retired)) {
            self.cancel_touch();
        }
        self.clear_frames();
    }

    #[cfg(any(windows, test))]
    pub fn publish(&self, jpeg: &[u8]) -> bool {
        #[cfg(unix)]
        let route = self.capture_route().load(Ordering::Acquire);
        #[cfg(windows)]
        let route = 0;
        self.publish_if(jpeg, route, || true)
    }

    pub(crate) fn publish_if(
        &self,
        jpeg: &[u8],
        route: u32,
        current: impl FnOnce() -> bool,
    ) -> bool {
        // The two relays preserve JPEG payloads but may rebuild or strictly
        // parse the multipart headers. Keep jpeg-v1 framing unchanged.
        // APP15 length includes the two length bytes. ASCII hex also avoids
        // false SOI/EOI matches in old marker-scanning readers.
        let tagged = route != 0 && jpeg.starts_with(&[0xff, 0xd8]);
        // VISE stamps IFRT1 at GPU capture time, before the Windows bridge.
        // Keep that generation intact even when capture and delivery straddle an exit.
        let prestamped = !tagged
            && jpeg.len() > 20
            && jpeg.starts_with(b"\xff\xd8\xff\xef\x00\x10IFRT1:")
            && jpeg[20] == 0xff;
        let timed = prestamped || (tagged && self.camera_active.load(Ordering::Relaxed));
        let size = jpeg.len() + usize::from(tagged) * 18 + usize::from(timed) * 22;
        let header =
            format!("--frame\r\nContent-Type: image/jpeg\r\nContent-Length: {size}\r\n\r\n");
        let mut part = Vec::with_capacity(header.len() + size + 2);
        part.extend_from_slice(header.as_bytes());
        let rest = if tagged {
            part.extend_from_slice(b"\xff\xd8\xff\xef\x00\x10IFRT1:");
            part.extend_from_slice(format!("{route:08X}").as_bytes());
            &jpeg[2..]
        } else if prestamped {
            part.extend_from_slice(&jpeg[..20]);
            &jpeg[20..]
        } else {
            jpeg
        };
        if timed {
            // Monotonic publication time in microseconds, local to this process.
            // It is useful for intervals only. No wall clock or device identity.
            static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
            let us = START.get_or_init(Instant::now).elapsed().as_micros() & 0xffff_ffff_ffff;
            part.extend_from_slice(b"\xff\xef\x00\x14IFTS1:");
            part.extend_from_slice(format!("{us:012X}").as_bytes());
        }
        part.extend_from_slice(rest);
        part.extend_from_slice(b"\r\n");
        // Serialize the last visibility check with the stow-time cache clear.
        self.latest.send_if_modified(|frame| {
            if reverse::active()
                || !current()
                || !self.visible.load(Ordering::Relaxed)
                || !self.has_viewer()
            {
                return false;
            }
            *frame = Some(Bytes::from(part));
            self.published_route.store(route, Ordering::Release);
            self.frames.fetch_add(1, Ordering::Relaxed);
            true
        })
    }

    #[cfg(not(feature = "standalone"))]
    pub(crate) fn publish_ifv1_if(
        &self,
        header: crate::forward_video::Ifv1Header,
        payload: &[u8],
        current: impl FnOnce() -> bool,
    ) -> bool {
        let Ok(packet) = crate::forward_video::encode_frame_packet(header, payload) else {
            return false;
        };
        self.latest_ifv1.send_if_modified(|frame| {
            if reverse::active()
                || !current()
                || !self.visible.load(Ordering::Relaxed)
                || !self.has_avc_viewer()
            {
                return false;
            }
            *frame = Some(Bytes::from(packet));
            self.published_route
                .store(header.route_id, Ordering::Release);
            self.frames.fetch_add(1, Ordering::Relaxed);
            true
        })
    }

    fn enqueue(&self, controls: &[Control], replace: bool) -> Response {
        self.try_enqueue(controls, replace).into_response()
    }

    // The camera and the grid use different video even though both are
    // native. Preserve explicit stow retries while retiring page input.
    #[cfg(unix)]
    pub(crate) fn set_camera_mode(&self, active: bool, latest: &crate::LatestRgba) -> bool {
        if self.camera_active.load(Ordering::Acquire) == active {
            return false;
        }
        // The phone watcher is removed later in this tick. Block its
        // last callback before advancing to the camera route.
        latest.retire(active);
        let mut pending = self.commands.lock().unwrap_or_else(|e| e.into_inner());
        pending.next_route();
        pending.queue.retain(|c| !c.is_button());
        self.camera.clear_pending();
        self.camera_active.store(active, Ordering::Release);
        let mut pointer = self.pointer.lock().unwrap_or_else(|e| e.into_inner());
        if pointer.interrupt(None) {
            self.cancel_touch();
        }
        self.grid.lock().unwrap_or_else(|e| e.into_inner()).cancel();
        true
    }

    #[cfg(unix)]
    pub(crate) fn protect_call(&self, active: bool) {
        let mut pending = self.commands.lock().unwrap_or_else(|e| e.into_inner());
        if pending.call_only == active {
            return;
        }
        pending.call_only = active;
        pending.next_route();
        pending.queue.clear();
        pending.opening_until = None;
        pending.quick_messages_until = None;
        pending.quick_messages_select_at = None;
        pending.list_back = None;
        self.stow_active.store(false, Ordering::Release);
        if active {
            // Drop any edit already accepted by the previous app. A fresh
            // page handshake is required after the call, even on timeout.
            self.handset
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .reset();
            self.interactive.store(false, Ordering::Release);
            let mut pointer = self.pointer.lock().unwrap_or_else(|e| e.into_inner());
            if pointer.interrupt(None) {
                self.cancel_touch();
            }
            self.grid.lock().unwrap_or_else(|e| e.into_inner()).cancel();
        }
    }

    #[cfg(unix)]
    pub(crate) fn set_visible(&self, visible: bool) -> bool {
        // A stowed handset and a native app can have the same display.
        // Retire old gestures without disturbing explicit wake/stow retries.
        let mut pending = self.commands.lock().unwrap_or_else(|e| e.into_inner());
        let was_visible = self.visible.swap(visible, Ordering::Relaxed);
        if was_visible != visible {
            pending.next_route();
            if !visible {
                let mut pointer = self.pointer.lock().unwrap_or_else(|e| e.into_inner());
                pending.list_back = None;
                self.grid
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .interrupt_return();
                if pointer.interrupt(None) {
                    self.cancel_touch();
                }
            }
        }
        was_visible
    }

    #[cfg(unix)]
    pub(crate) fn acknowledge_page(&self, page: crate::vise::Page) {
        // Serialize page changes with both button and pointer dispatch.
        // A confirmation can replace the list on exactly the same display.
        let mut pending = self.commands.lock().unwrap_or_else(|e| e.into_inner());
        let mut pointer = self.pointer.lock().unwrap_or_else(|e| e.into_inner());
        let mut menu = self.handset.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let response = menu.page_cue(&page, now);
        if menu.acknowledge(page, now) {
            if let Some(cue) = response {
                self.phone_sound(cue);
            }
            pending.next_route();
            pointer.interrupt(None);
        }
    }

    /// Drop work from the previous owner before accepting input for the
    /// new one. A command arriving during the transition is never replayed
    /// onto the hidden home screen.
    #[cfg(unix)]
    pub(crate) fn switch_route(&self, route: Route) -> bool {
        let mut pending = self.commands.lock().unwrap_or_else(|e| e.into_inner());
        // The list can detach one tick before its overlay releases the
        // stock display. Carry only a timestamp through that protected gap.
        let left_list = route != Route::Protected
            && pending
                .list_back
                .take()
                .is_some_and(|at| at.elapsed() < Duration::from_millis(250))
            && route == Route::Native;
        pending.next_route();
        pending.landscape = route.landscape();
        pending.app_ticket = route.ticket();
        pending.readable_attachment = route.readable_attachment();
        pending.editor = matches!(route, Route::Editor { .. }).then_some(route);
        pending.queue.clear();
        pending.opening_until = None;
        pending.quick_messages_until = None;
        pending.quick_messages_select_at = None;
        pending.ready = false;
        self.stow_active.store(false, Ordering::Relaxed);
        let mut pointer = self.pointer.lock().unwrap_or_else(|e| e.into_inner());
        self.handset
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reset();
        if pointer.interrupt(None) {
            self.cancel_touch();
        }
        self.grid.lock().unwrap_or_else(|e| e.into_inner()).cancel();
        self.managed_app.store(route.managed(), Ordering::Release);
        self.app_screen
            .store(route != Route::Native, Ordering::Release);
        left_list
    }

    // Exclusive mod focus deliberately keeps the normal key gate closed.
    // The renderer checks the window, text client and exclusive owner again.
    #[cfg(unix)]
    fn editor_available(&self, p: &PendingControls) -> bool {
        p.editor.is_some()
            && self.has_viewer()
            && self.ready.load(Ordering::Acquire)
            && self.visible.load(Ordering::Acquire)
            && !self.stow_active.load(Ordering::Acquire)
            && !self.camera_active.load(Ordering::Acquire)
            && !self.cell_cam_active.load(Ordering::Acquire)
            && !self.vise_overlay.load(Ordering::Acquire)
            && !p.call_only
            && self.picture_current(p.route()) == Some(true)
    }

    #[cfg(unix)]
    pub(crate) fn dispatch_editor(&self, route: Route, dispatch: impl FnOnce(u8, &str) -> bool) {
        let req = {
            let mut p = self.commands.lock().unwrap_or_else(|e| e.into_inner());
            let Some(req) = p.insertion.take() else {
                return;
            };
            if p.editor != Some(route)
                || req.at.elapsed() >= Duration::from_millis(250)
                || !self.editor_available(&p)
            {
                return;
            }
            // Arm before dropping the lock so disconnect can cancel even
            // during dispatch. A queued press alone never plays a sound.
            p.editor_feedback = match req.action {
                2 => Some((req.owner, cues::Cue::Select, req.at)),
                3 => Some((req.owner, cues::Cue::Back, req.at)),
                _ => None,
            };
            req
        };
        if !dispatch(req.action, &req.text) {
            self.commands
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .editor_feedback = None;
        }
    }

    // Called on the game thread before switching routes. Only a prompt
    // return from the field to its own app confirms the queued press.
    #[cfg(unix)]
    pub(crate) fn editor_cue(&self, next: Route, now: Instant) -> Option<cues::Cue> {
        let mut p = self.commands.lock().unwrap_or_else(|e| e.into_inner());
        let (_, cue, at) = p.editor_feedback.take()?;
        let Route::Editor {
            app,
            screen,
            landscape,
            ..
        } = p.editor?
        else {
            return None;
        };
        if let Route::Managed {
            app: id,
            screen: target,
            landscape: sideways,
            ..
        } = next
            && (app, screen, landscape) == (id, target, sideways)
            && now.saturating_duration_since(at) < Duration::from_millis(250)
        {
            return Some(cue);
        }
        None
    }

    #[cfg(unix)]
    fn app_available(&self, pending: &PendingControls) -> bool {
        pending.app_ticket >> 3 != 0
            && self.app_screen.load(Ordering::Acquire)
            && self.visible.load(Ordering::Acquire)
            && self.window_focused.load(Ordering::Acquire)
            && self.ready.load(Ordering::Acquire)
            && !self.camera_active.load(Ordering::Acquire)
            && !self.cell_cam_active.load(Ordering::Acquire)
            && !self.vise_overlay.load(Ordering::Acquire)
            && self.has_viewer()
            && self.picture_current(pending.route()) == Some(true)
    }

    #[cfg(unix)]
    fn app_idle(&self, pending: &PendingControls) -> bool {
        self.app_available(pending)
            && pending.queue.is_empty()
            && (self.managed_app.load(Ordering::Acquire) != 0
                || self
                    .handset
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .idle_provider())
    }

    /// The game tick consumes the request at most once. The renderer then
    /// checks the owner again before invoking an app on its script thread.
    #[cfg(unix)]
    pub(crate) fn take_app_action(&self, route: Route) -> Option<u8> {
        let mut pending = self.commands.lock().unwrap_or_else(|e| e.into_inner());
        let (action, at) = pending.app_action.take()?;
        (route.ticket() == pending.app_ticket
            && at.elapsed() < Duration::from_millis(250)
            && self.app_idle(&pending))
        .then_some(action)
    }

    pub(crate) fn try_button(
        &self,
        name: &str,
        duration: Duration,
        replace: bool,
        route_id: Option<u32>,
    ) -> CommandResult {
        if let Some(key) = parse_button(name) {
            return self.try_routed(&[Control::Button(key, duration)], replace, route_id);
        }
        // These names are never valid in sequences or on the native screen.
        #[cfg(unix)]
        if name.starts_with("APP_") {
            let mut pending = self.commands.lock().unwrap_or_else(|e| e.into_inner());
            if route_id != Some(pending.route()) {
                return Err(CommandError(StatusCode::CONFLICT, "stale_route"));
            }
            let (cap, action) = match name {
                "APP_FIRST" => (1, 1),
                "APP_SECOND" => (1, 2),
                "APP_WHEEL_UP" => (2, 3),
                "APP_WHEEL_DOWN" => (2, 4),
                "APP_PORTRAIT" if pending.landscape => (4, 5),
                "APP_LANDSCAPE" if !pending.landscape => (4, 6),
                "APP_PORTRAIT" | "APP_LANDSCAPE" => {
                    return Err(CommandError(StatusCode::CONFLICT, "stale_route"));
                }
                _ => return Err(CommandError(StatusCode::BAD_REQUEST, "invalid_button")),
            };
            if pending.app_ticket & cap == 0 || !self.app_idle(&pending) {
                return Err(CommandError(StatusCode::CONFLICT, "app_unavailable"));
            }
            if pending.app_action.is_some() {
                return Err(CommandError(StatusCode::CONFLICT, "busy"));
            }
            pending.app_action = Some((action, Instant::now()));
            return Ok(Json(json!({"ok":true})));
        }
        Err(CommandError(StatusCode::BAD_REQUEST, "invalid_button"))
    }

    pub(crate) fn try_enqueue(&self, controls: &[Control], replace: bool) -> CommandResult {
        self.try_routed(controls, replace, None)
    }

    pub(crate) fn try_routed(
        &self,
        controls: &[Control],
        replace: bool,
        route_id: Option<u32>,
    ) -> CommandResult {
        self.route_controls(controls, replace, route_id, false)
    }

    pub(crate) fn try_sequence(
        &self,
        controls: &[Control],
        replace: bool,
        route_id: Option<u32>,
    ) -> CommandResult {
        self.route_controls(controls, replace, route_id, true)
    }

    fn route_controls(
        &self,
        controls: &[Control],
        replace: bool,
        route_id: Option<u32>,
        sequence: bool,
    ) -> CommandResult {
        if reverse::active() {
            return Err(CommandError(StatusCode::CONFLICT, "android_tile"));
        }
        let manual_back = !sequence && matches!(controls, [Control::Button(0x1b, _)]);
        let mut pending = self.commands.lock().unwrap_or_else(|e| e.into_inner());
        // A delayed Up from a closed app must never become a legacy wake.
        // Likewise an unscoped key cannot select an item in a newly opened app.
        if pending.call_only {
            return Err(CommandError(StatusCode::CONFLICT, "phone_call_active"));
        }
        #[cfg(unix)]
        let managed = self.managed_app.load(Ordering::Acquire) != 0;
        #[cfg(windows)]
        let managed = false;
        // Legacy native and VISE clients omit the field. A scoped request
        // must always match, even when the new target is the stock grid.
        if route_id.is_some_and(|id| id != pending.route() || !self.visible.load(Ordering::Relaxed))
            || (managed && route_id.is_none())
            || (cfg!(windows)
                && self.frame_routes
                && route_id.is_some()
                && self.picture_current(pending.route()) != Some(true))
        {
            return Err(CommandError(StatusCode::CONFLICT, "stale_route"));
        }
        if pending.home_wait.is_some() && controls.iter().any(|control| control.is_button()) {
            return Err(CommandError(StatusCode::CONFLICT, "phone_app_view_only"));
        }
        #[cfg(all(windows, not(feature = "standalone")))]
        if self.app_screen.load(Ordering::Acquire) && controls.iter().any(|c| c.is_button()) {
            let requires_adapter = crate::phone_companion::canvas_requires_adapter(pending.route());
            let mut input = crate::canvas_input::INPUT.lock().unwrap();
            let now = crate::mono_ms();
            if requires_adapter && input.available(pending.route(), now) != Some(true) {
                return Err(CommandError(StatusCode::CONFLICT, "phone_app_view_only"));
            }
            if let Some(active) = input.available(pending.route(), now) {
                if !active || route_id.is_none() || !crate::canvas_ready(self, pending.route()) {
                    return Err(CommandError(StatusCode::CONFLICT, "stale_route"));
                }
                let key = match controls {
                    [Control::Button(0x1b, _)] => "B",
                    [Control::Button(0x0d, _)] => "A",
                    [Control::Button(0x25, _)] => "left",
                    [Control::Button(0x26, _)] => "up",
                    [Control::Button(0x27, _)] => "right",
                    [Control::Button(0x28, _)] => "down",
                    [Control::Button(0x51, _)] => "LB",
                    [Control::Button(0x45, _)] => "RB",
                    _ => return Err(CommandError(StatusCode::CONFLICT, "phone_app_view_only")),
                };
                if manual_back {
                    input.cancel();
                }
                input.queue(pending.route(), key, now);
                return Ok(Json(json!({"ok":true,"menu_touch":true})));
            }
        }
        #[cfg(unix)]
        if managed && self.picture_current(pending.route()) != Some(true) {
            return Err(CommandError(StatusCode::CONFLICT, "stale_route"));
        }
        #[cfg(unix)]
        if self.menu_ready() {
            let mut pointer = self.pointer.lock().unwrap_or_else(|e| e.into_inner());
            let mut menu = self.handset.lock().unwrap_or_else(|e| e.into_inner());
            if (menu.requires_route() && route_id.is_none())
                || !self.page_visible(&menu, pending.route())
            {
                return Err(CommandError(StatusCode::CONFLICT, "stale_route"));
            }
            // Even a one-key sequence may be a remnant of a navigation
            // gesture. Startup accepts only an explicit, scoped Back.
            let replace = replace || (manual_back && !menu.back_only());
            if !(sequence && menu.back_only()) && menu.buttons(controls, replace) {
                if manual_back {
                    pending.app_action = None;
                    pointer.interrupt(Some(pending.route()));
                }
                return Ok(Json(json!({"ok":true,"menu_touch":true})));
            }
            if menu.back_only() {
                return Err(CommandError(StatusCode::CONFLICT, "phone_app_back_only"));
            }
        }
        #[cfg(unix)]
        if self.vise_overlay.load(Ordering::Acquire) {
            return Err(CommandError(StatusCode::CONFLICT, "phone_app_view_only"));
        }
        #[cfg(unix)]
        if self.app_screen.load(Ordering::Acquire)
            && (self.managed_app.load(Ordering::Acquire) == 0
                || !self.has_viewer()
                || !controls.iter().all(
                    |c| matches!(c,Control::Button(key,_) if crate::mirror::action(*key).is_some()),
                ))
        {
            return Err(CommandError(StatusCode::CONFLICT, "phone_app_view_only"));
        }
        let loaded = self.ready.load(Ordering::Relaxed);
        if !loaded || !pending.ready {
            let reason = if loaded { "unfocused" } else { "loading" };
            return Err(CommandError(StatusCode::SERVICE_UNAVAILABLE, reason));
        }
        let visible = self.visible.load(Ordering::Relaxed);
        let opening = pending.opening_until.is_some();
        #[cfg(unix)]
        if visible
            && self.has_viewer()
            && !self.app_screen.load(Ordering::Acquire)
            && !self.camera_active.load(Ordering::Acquire)
            && !self.cell_cam_active.load(Ordering::Acquire)
            && !self.interactive.load(Ordering::Acquire)
            && controls.iter().any(|c| c.is_button())
        {
            return Err(CommandError(StatusCode::CONFLICT, "phone_app_view_only"));
        }
        #[cfg(unix)]
        if !manual_back {
            self.grid
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .interrupt_return();
        }
        if controls == [Control::Stow] {
            // A fast wake/lock pair can arrive entirely between game ticks.
            pending.queue.clear();
            pending.quick_messages_until = None;
            pending.quick_messages_select_at = None;
            self.stow_active
                .store(visible || opening, Ordering::Relaxed);
            if visible || opening {
                pending.queue.push_back(Control::Stow);
            }
            return Ok(Json(
                json!({"ok": true, "stowing": true, "phone_visible": visible}),
            ));
        }
        if manual_back
            && self.camera_active.load(Ordering::Acquire)
            && let Some(result) = pending.pending_camera_exit()
        {
            return Ok(result);
        }
        // New actions cancel both a pending first Esc and subsequent retries.
        pending.queue.retain(|c| *c != Control::Stow);
        // Older clients wake with a single Up. Mark that intent at receipt:
        // Up in an existing swipe sequence must never reopen a closed phone.
        if controls == [Control::Open]
            || (!visible && matches!(controls, [Control::Button(0x26, _)]))
        {
            if !visible && !opening {
                pending.queue.clear();
                pending.queue.push_back(Control::Open);
            }
            self.stow_active.store(false, Ordering::Relaxed);
            return Ok(Json(json!({"ok": true, "queued": pending.queue.len()})));
        }
        pending.quick_messages_until = None;
        pending.quick_messages_select_at = None;
        if enqueue_controls(&mut pending.queue, controls, replace || manual_back) {
            let queued = pending.queue.len();
            if manual_back {
                #[cfg(unix)]
                {
                    pending.app_action = None;
                }
                if visible && !self.app_screen.load(Ordering::Acquire) {
                    let mut pointer = self.pointer.lock().unwrap_or_else(|e| e.into_inner());
                    pointer.interrupt(Some(pending.route()));
                    #[cfg(unix)]
                    {
                        let photo = {
                            let mut g = self.gallery.lock().unwrap_or_else(|e| e.into_inner());
                            g.cancel_touch();
                            self.accepts_native_touch() && g.back(pending.route())
                        };
                        if photo {
                            pending.queue.pop_back();
                            self.grid.lock().unwrap_or_else(|e| e.into_inner()).cancel();
                            self.phone_sound(cues::Cue::Back);
                        } else if self
                            .grid
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .manual_back(route_id.is_some())
                        {
                            // The grid owns this one press until its recheck.
                            pending.queue.pop_back();
                        }
                    }
                    crate::phone_touch::interrupt();
                }
            }
            self.stow_active.store(false, Ordering::Relaxed);
            Ok(Json(json!({"ok": true, "queued": queued})))
        } else {
            Err(CommandError(StatusCode::TOO_MANY_REQUESTS, "busy"))
        }
    }

    fn command(&self, control: Control) -> Response {
        self.enqueue(&[control], false)
    }

    #[cfg(test)]
    pub fn pop_command(&self) -> Option<Control> {
        self.commands.lock().ok()?.queue.pop_front()
    }
}

fn rejected() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({"ok": false, "error": "unauthorized"})),
    )
        .into_response()
}

#[cfg(not(feature = "standalone"))]
#[derive(Deserialize)]
struct GpsTileQuery {
    z: i32,
    x: i32,
    y: i32,
}

#[cfg(not(feature = "standalone"))]
#[derive(Deserialize)]
struct GpsIconQuery {
    sprite: String,
}

#[cfg(not(feature = "standalone"))]
async fn gps_tile_route(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    Query(q): Query<GpsTileQuery>,
) -> Response {
    if header_credentials(&headers).is_none() || !bridge.authorized(&headers, &Request::default()) {
        return rejected();
    }
    if !(-2..=5).contains(&q.z) || q.x.abs() > 256 || q.y.abs() > 256 {
        return CommandError(StatusCode::BAD_REQUEST, "invalid_tile").into_response();
    }
    let bridge_ref = bridge.clone();
    if let Ok(Some(bytes)) =
        tokio::task::spawn_blocking(move || bridge_ref.gps.render_tile(q.z, q.x, q.y)).await
        && bytes.len() <= 256 * 1024
    {
        return (
            [
                (header::CONTENT_TYPE, "image/png"),
                (header::CACHE_CONTROL, "private, max-age=60"),
            ],
            bytes,
        )
            .into_response();
    }
    CommandError(StatusCode::NOT_FOUND, "tile_unavailable").into_response()
}

#[cfg(not(feature = "standalone"))]
async fn gps_icon_route(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    Query(q): Query<GpsIconQuery>,
) -> Response {
    if header_credentials(&headers).is_none() || !bridge.authorized(&headers, &Request::default()) {
        return rejected();
    }
    if q.sprite.len() != 8
        || !q
            .sprite
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return CommandError(StatusCode::BAD_REQUEST, "invalid_sprite").into_response();
    }
    let sprite = q.sprite;
    let bridge_ref = bridge.clone();
    if let Ok(Some(bytes)) =
        tokio::task::spawn_blocking(move || bridge_ref.gps.render_icon(&sprite)).await
        && bytes.len() <= 32 * 1024
    {
        return (
            [
                (header::CONTENT_TYPE, "image/png"),
                (header::CACHE_CONTROL, "private, max-age=600"),
            ],
            bytes,
        )
            .into_response();
    }
    CommandError(StatusCode::NOT_FOUND, "icon_unavailable").into_response()
}

async fn handset_route(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    Query(req): Query<Request>,
) -> Response {
    if header_credentials(&headers).is_none() || !bridge.authorized(&headers, &req) {
        return rejected();
    }
    let key = req.key.unwrap_or_default();
    let permitted = || {
        let now = Instant::now();
        #[cfg(unix)]
        if bridge.call_available() && bridge.calls.permits(&key, now) {
            return true;
        }
        bridge.events.permits(&key, now)
    };
    if permitted() {
        let copy = key.clone();
        if let Ok(Some(bytes)) = tokio::task::spawn_blocking(move || handset::load(&copy)).await
            && permitted()
            && bytes.len() <= 1024 * 1024
        {
            let mime = if key.starts_with("ring") {
                "audio/ogg"
            } else {
                "image/png"
            };
            return (
                [
                    (header::CONTENT_TYPE, mime),
                    (header::CACHE_CONTROL, "no-store"),
                ],
                bytes,
            )
                .into_response();
        }
    }
    CommandError(StatusCode::NOT_FOUND, "media_unavailable").into_response()
}

async fn status(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    Query(req): Query<Request>,
) -> Response {
    if !bridge.authorized(&headers, &req) {
        return rejected();
    }
    Json(bridge.status_json()).into_response()
}

// A browser can open separate HTTP connections for press and release. Losing
// one such connection does not end a gesture. Losing the last live viewer does.
// Serialize the last unsubscribe with new subscribers and camera requests.
// Otherwise an immediate reconnect can hide the gap from the cleanup.
struct ViewerStream {
    frames: Option<WatchStream<Option<Bytes>>>,
    bridge: Arc<Bridge>,
    auth_epoch: u64,
}

impl ViewerStream {
    fn new(bridge: Arc<Bridge>) -> Self {
        let auth_epoch = bridge.auth_epoch.load(Ordering::Acquire);
        let frames = {
            let _pending = bridge.commands.lock().unwrap_or_else(|e| e.into_inner());
            WatchStream::new(bridge.latest.subscribe())
        };
        Self {
            frames: Some(frames),
            bridge,
            auth_epoch,
        }
    }
}

impl Bridge {
    fn cleanup_if_no_viewer(&self, pending: &mut PendingControls) {
        if self.has_viewer() {
            return;
        }
        #[cfg(windows)]
        if self.frame_routes {
            self.retire_capture(pending);
            crate::ifruit::PORTRAIT_ROUTE.store(0, Ordering::Release);
            crate::ifruit::VIEWFINDER_ROUTE.store(0, Ordering::Release);
        }
        #[cfg(unix)]
        {
            // A new viewer can connect before the next game tick.
            pending.list_back = None;
            pending.app_action = None;
            self.grid
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .interrupt_return();
        }
        if self.camera_active.load(Ordering::Acquire) {
            // The native phone watcher is absent in camera mode. Invalidate
            // the picture and any pending viewfinder input here.
            pending.queue.retain(|c| !c.is_button());
            #[cfg(unix)]
            {
                pending.next_route();
                self.camera.clear_pending();
                self.clear_frames();
            }
            #[cfg(windows)]
            self.camera.clear();
        }
        self.cancel_owned_touch(HTTP_TOUCH);
        #[cfg(unix)]
        self.handset
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reset();
    }
}

impl Drop for ViewerStream {
    fn drop(&mut self) {
        let bridge = &self.bridge;
        let mut pending = bridge.commands.lock().unwrap_or_else(|e| e.into_inner());
        drop(self.frames.take());
        bridge.cleanup_if_no_viewer(&mut pending);
    }
}

impl tokio_stream::Stream for ViewerStream {
    type Item = Option<Bytes>;

    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        if self.bridge.auth_epoch.load(Ordering::Acquire) != self.auth_epoch {
            return std::task::Poll::Ready(None);
        }
        std::pin::Pin::new(self.frames.as_mut().expect("stream is live until drop")).poll_next(cx)
    }
}

struct Ifv1ViewerStream {
    frames: Option<WatchStream<Option<Bytes>>>,
    bridge: Arc<Bridge>,
    auth_epoch: u64,
}

impl Ifv1ViewerStream {
    fn new(bridge: Arc<Bridge>) -> Self {
        let auth_epoch = bridge.auth_epoch.load(Ordering::Acquire);
        let frames = {
            let _pending = bridge.commands.lock().unwrap_or_else(|e| e.into_inner());
            bridge.avc_viewers.fetch_add(1, Ordering::AcqRel);
            bridge.request_idr();
            WatchStream::new(bridge.latest_ifv1.subscribe())
        };
        Self {
            frames: Some(frames),
            bridge,
            auth_epoch,
        }
    }
}

impl Drop for Ifv1ViewerStream {
    fn drop(&mut self) {
        let bridge = &self.bridge;
        let mut pending = bridge.commands.lock().unwrap_or_else(|e| e.into_inner());
        drop(self.frames.take());
        bridge.avc_viewers.fetch_sub(1, Ordering::AcqRel);
        bridge.cleanup_if_no_viewer(&mut pending);
    }
}

impl tokio_stream::Stream for Ifv1ViewerStream {
    type Item = Option<Bytes>;

    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        if self.bridge.auth_epoch.load(Ordering::Acquire) != self.auth_epoch {
            return std::task::Poll::Ready(None);
        }
        std::pin::Pin::new(self.frames.as_mut().expect("stream is live until drop")).poll_next(cx)
    }
}

fn wants_avc_stream(headers: &HeaderMap) -> bool {
    let accept_ok = headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.trim() == "application/octet-stream");
    let video_ok = headers
        .get("x-ifruit-video")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("avc-v1"));
    accept_ok && video_ok
}

async fn stream(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    Query(req): Query<Request>,
) -> Response {
    if !bridge.authorized(&headers, &req) {
        return rejected();
    }
    if !cfg!(feature = "standalone") && wants_avc_stream(&headers) {
        let frames =
            Ifv1ViewerStream::new(bridge).filter_map(|frame| frame.map(Ok::<_, Infallible>));
        return (
            [
                (header::CONTENT_TYPE, "application/octet-stream"),
                (header::CACHE_CONTROL, "no-store"),
                (header::HeaderName::from_static("x-ifruit-framing"), "ifv1"),
                (header::HeaderName::from_static("x-ifruit-video"), "avc-v1"),
            ],
            Body::from_stream(frames),
        )
            .into_response();
    }
    let frames = ViewerStream::new(bridge).filter_map(|frame| frame.map(Ok::<_, Infallible>));
    (
        [
            (
                header::CONTENT_TYPE,
                "multipart/x-mixed-replace; boundary=frame",
            ),
            (header::CACHE_CONTROL, "no-store"),
            (
                header::HeaderName::from_static("x-ifruit-framing"),
                "jpeg-v1",
            ),
        ],
        Body::from_stream(frames),
    )
        .into_response()
}

async fn input(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    Query(req): Query<Request>,
) -> Response {
    if !bridge.authorized(&headers, &req) {
        return rejected();
    }
    let ms = req
        .ms
        .unwrap_or(DEFAULT_BUTTON_MS)
        .clamp(MIN_BUTTON_MS, MAX_BUTTON_MS);
    bridge
        .try_button(
            req.btn.as_deref().unwrap_or_default(),
            Duration::from_millis(ms),
            req.replace.unwrap_or(0) != 0,
            req.route_id,
        )
        .into_response()
}

async fn input_seq(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    Query(req): Query<Request>,
) -> Response {
    if !bridge.authorized(&headers, &req) {
        return rejected();
    }
    let ms = req.ms.unwrap_or(DEFAULT_BUTTON_MS);
    let raw = req.keys.as_deref().unwrap_or_default();
    let controls = match parse_key_seq(raw, ms) {
        Ok(list) => list,
        Err(err) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"ok": false, "error": err})),
            )
                .into_response();
        }
    };
    bridge
        .try_sequence(&controls, req.replace.unwrap_or(0) != 0, req.route_id)
        .into_response()
}

async fn unlock(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    Query(req): Query<Request>,
) -> Response {
    if !bridge.authorized(&headers, &req) {
        return rejected();
    }
    let resp = bridge.command(Control::Open);
    bridge.notify_status();
    resp
}

async fn lock(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    Query(req): Query<Request>,
) -> Response {
    if !bridge.authorized(&headers, &req) {
        return rejected();
    }
    let resp = bridge.command(Control::Stow);
    bridge.notify_status();
    resp
}

async fn resync(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    Query(req): Query<Request>,
) -> Response {
    if !bridge.authorized(&headers, &req) {
        return rejected();
    }
    if req.idr.unwrap_or(0) != 0 {
        bridge.request_idr();
    }
    // Replay the current part even when no new screen read is due. Dropping it
    // here can leave a viewer of a completely static screen waiting forever.
    bridge.replay_frames();
    Json::<Value>(json!({"ok": true})).into_response()
}

pub(crate) fn apply_quick_messages(bridge: &Bridge) -> CommandResult {
    let mut pending = bridge.commands.lock().unwrap_or_else(|e| e.into_inner());
    if pending.call_only {
        return Err(CommandError(StatusCode::CONFLICT, "phone_call_active"));
    }
    #[cfg(unix)]
    if bridge.vise_overlay.load(Ordering::Acquire) {
        return Err(CommandError(StatusCode::CONFLICT, "phone_app_view_only"));
    }
    let loaded = bridge.ready.load(Ordering::Relaxed);
    if !loaded || !pending.ready {
        let reason = if loaded { "unfocused" } else { "loading" };
        return Err(CommandError(StatusCode::SERVICE_UNAVAILABLE, reason));
    }
    if bridge.camera_active.load(Ordering::Acquire) {
        return Err(CommandError(StatusCode::CONFLICT, "camera_active"));
    }
    if bridge.visible.load(Ordering::Relaxed) && !bridge.app_screen.load(Ordering::Acquire) {
        return Ok(Json(json!({"ok": true, "already_open": true})));
    }
    if pending.opening_until.is_none() {
        pending.queue.clear();
        pending.queue.push_back(Control::Open);
    }
    pending.quick_messages_until = Some(Instant::now() + Duration::from_millis(2500));
    pending.quick_messages_select_at = None;
    bridge.stow_active.store(false, Ordering::Relaxed);
    Ok(Json(json!({"ok": true, "opening": "messages"})))
}

async fn quick_messages_route(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    Query(req): Query<Request>,
) -> Response {
    if !bridge.authorized(&headers, &req) {
        return rejected();
    }
    let resp = apply_quick_messages(&bridge).into_response();
    bridge.notify_status();
    resp
}

async fn unpair_route(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    Query(req): Query<Request>,
) -> Response {
    if !bridge.authorized(&headers, &req) {
        return rejected();
    }
    match bridge.rotate_credentials() {
        Ok(()) => {
            reverse::clear();
            Json(json!({"ok": true, "unpaired": true})).into_response()
        }
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"ok": false, "error": err})),
        )
            .into_response(),
    }
}

#[cfg(not(feature = "standalone"))]
#[path = "mod_cards.rs"]
mod mod_cards;

#[cfg(not(feature = "standalone"))]
async fn mod_cards_route(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    Query(req): Query<Request>,
) -> Response {
    if !bridge.authorized(&headers, &req) {
        return rejected();
    }
    #[cfg(unix)]
    let root = bridge
        .config_path
        .as_deref()
        .and_then(std::path::Path::parent)
        .and_then(std::path::Path::parent)
        .map(std::path::Path::to_owned);
    #[cfg(not(unix))]
    let root = bridge
        .config_path
        .as_deref()
        .and_then(std::path::Path::parent)
        .map(std::path::Path::to_owned);
    let Some(dir) = root else {
        return Json(json!({})).into_response();
    };
    let summary = tokio::task::spawn_blocking(move || mod_cards::snapshot(&dir))
        .await
        .unwrap_or_else(|_| json!({}));
    Json(summary).into_response()
}

#[cfg(any(unix, feature = "gallery"))]
async fn gallery_list_route(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    Query(req): Query<Request>,
) -> Response {
    if !bridge.authorized(&headers, &req) {
        return rejected();
    }
    Json(json!({"photos": crate::gallery::api_list()})).into_response()
}

#[cfg(any(unix, feature = "gallery"))]
async fn gallery_photo_route(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    Query(req): Query<Request>,
) -> Response {
    if !bridge.authorized(&headers, &req) {
        return rejected();
    }
    let Some(name) = req
        .name
        .as_deref()
        .filter(|n| crate::gallery::is_valid_photo_name(n))
    else {
        return CommandError(StatusCode::BAD_REQUEST, "invalid_photo").into_response();
    };
    let Some(jpeg) = crate::gallery::api_read_jpeg(name) else {
        return CommandError(StatusCode::NOT_FOUND, "photo_not_found").into_response();
    };
    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/jpeg")
        .header(header::CACHE_CONTROL, "no-store");
    if req.download == Some(1) {
        let disposition = format!("attachment; filename=\"iFruit_{name}.jpg\"");
        builder = builder.header(header::CONTENT_DISPOSITION, disposition);
    }
    builder
        .body(Body::from(jpeg))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

pub(crate) fn apply_config(bridge: &Bridge, fps: Option<u32>, quality: Option<u8>) -> Value {
    if let Some(fps) = fps {
        let clamped = fps.clamp(10, 60);
        bridge.stream_fps.store(clamped, Ordering::Relaxed);
        #[cfg(windows)]
        larp_gpu::phone_companion::set_fps_limit(clamped);
    }
    if let Some(quality) = quality {
        let clamped = quality.clamp(35, 90);
        bridge.jpeg_quality.store(clamped, Ordering::Relaxed);
        #[cfg(windows)]
        larp_gpu::phone_companion::set_jpeg_quality(clamped);
    }
    bridge.notify_status();
    json!({
        "ok": true,
        "stream_fps": bridge.stream_fps.load(Ordering::Relaxed),
        "jpeg_quality": bridge.jpeg_quality.load(Ordering::Relaxed),
    })
}

async fn config_route(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    Query(req): Query<Request>,
) -> Response {
    if !bridge.authorized(&headers, &req) {
        return rejected();
    }
    Json(apply_config(&bridge, req.fps, req.quality)).into_response()
}

fn camera_error(reason: &'static str) -> CommandError {
    let status = match reason {
        "camera_inactive" => StatusCode::CONFLICT,
        _ => StatusCode::SERVICE_UNAVAILABLE,
    };
    CommandError(status, reason)
}

fn parse_camera_key_action(action: &str, vk: Option<u32>) -> Option<u8> {
    match action {
        // PengVIn maps F13 to the in-game left click. Queue it just like
        // the other keys so ending the camera route discards stale presses.
        #[cfg(unix)]
        "take" => Some(0x7c),
        #[cfg(unix)]
        "zoom_in" => Some(0x26),
        #[cfg(unix)]
        "zoom_out" => Some(0x28),
        "selfie" => Some(0x43u8),
        "light" => Some(0x51),
        "exit" | "back" => Some(0x1B),
        #[cfg(debug_assertions)]
        "key" => vk.and_then(|v| (v > 0 && v < 256).then_some(v as u8)),
        #[cfg(not(debug_assertions))]
        "key" => {
            let _ = vk;
            None
        }
        _ => None,
    }
}

/// Gyro aiming: sends camera motion to the title in `dx`,`dy` counts.
async fn look(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    Query(req): Query<Request>,
) -> Response {
    if !bridge.authorized(&headers, &req) {
        return rejected();
    }
    let (Some(dx), Some(dy)) = (req.dx, req.dy) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"ok": false, "error": "missing_delta"})),
        )
            .into_response();
    };
    if !dx.is_finite() || !dy.is_finite() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"ok": false, "error": "invalid_delta"})),
        )
            .into_response();
    }
    if let Err(error) = apply_look(&bridge, dx, dy, req.route_id) {
        return error.into_response();
    }
    Json(json!({"ok": true})).into_response()
}

pub(crate) fn apply_look(
    bridge: &Arc<Bridge>,
    dx: f32,
    dy: f32,
    route_id: Option<u32>,
) -> Result<(), CommandError> {
    let _pending = bridge.camera_request(route_id)?;
    bridge
        .camera
        .look(bridge, dx.clamp(-4000.0, 4000.0), dy.clamp(-4000.0, 4000.0))
        .map_err(camera_error)
}

#[cfg(unix)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_phone_motion(
    bridge: &Bridge,
    yaw: f32,
    pitch: f32,
    roll: f32,
    swing: bool,
    sx: f32,
    sy: f32,
    strength: f32,
    route_id: Option<u32>,
) -> bool {
    if !bridge.ready.load(Ordering::Relaxed)
        || !bridge.window_focused.load(Ordering::Relaxed)
        || !bridge.visible.load(Ordering::Acquire)
        || !bridge.phone_weapon_enabled.load(Ordering::Relaxed)
        || !bridge.phone_weapon_hooked.load(Ordering::Relaxed)
        || bridge.camera_active.load(Ordering::Acquire)
        || bridge.cell_cam_active.load(Ordering::Acquire)
        || bridge.stow_active.load(Ordering::Acquire)
        || bridge.vise_overlay.load(Ordering::Acquire)
    {
        return false;
    }
    if let Some(sent) = route_id {
        let pending = bridge.commands.lock().unwrap_or_else(|e| e.into_inner());
        if sent != pending.route() {
            return false;
        }
    }
    bridge
        .weapon
        .update_motion(crate::mono_ms(), yaw, pitch, roll, swing, sx, sy, strength)
}

pub(crate) fn apply_camera_action(
    bridge: &Arc<Bridge>,
    action: &str,
    vk: Option<u32>,
    route_id: Option<u32>,
) -> CommandResult {
    #[cfg(windows)]
    if matches!(action, "take" | "zoom_in" | "zoom_out") {
        let mut pending = bridge.camera_request(route_id)?;
        let target = &mut *pending;
        match action {
            "take" => bridge.camera.click(target),
            "zoom_in" => bridge.camera.wheel(target, 1),
            _ => bridge.camera.wheel(target, -1),
        }
        .map_err(camera_error)?;
        return Ok(Json(json!({"ok": true, "action": action})));
    }
    let vk = parse_camera_key_action(action, vk)
        .ok_or(CommandError(StatusCode::BAD_REQUEST, "invalid_action"))?;
    let mut pending = bridge.camera_request(route_id)?;
    if !pending.ready {
        return Err(camera_error("unfocused"));
    }
    if vk == 0x1b
        && let Some(result) = pending.pending_camera_exit()
    {
        return Ok(result);
    }
    // PengVIn can miss a short pulse on first opening the viewfinder.
    // Hold a single press across more input polls. A camera change releases
    // it early in the game tick. Keep explicit controller durations intact.
    let hold_ms = if cfg!(unix) && vk == 0x1b { 130 } else { 55 };
    // Never send an old camera Exit through the general menu Back handler.
    if !enqueue_controls(
        &mut pending.queue,
        &[Control::Button(vk, Duration::from_millis(hold_ms))],
        false,
    ) {
        return Err(CommandError(StatusCode::TOO_MANY_REQUESTS, "busy"));
    }
    Ok(Json(json!({"ok":true, "queued":pending.queue.len()})))
}

/// The phone camera's on-screen buttons: `take` (shutter), `selfie`, `light`,
/// `zoom_in`, `zoom_out`, and `exit` (`key` with `vk` is debug-only for tests).
async fn camera_action(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    Query(req): Query<Request>,
) -> Response {
    if !bridge.authorized(&headers, &req) {
        return rejected();
    }
    let action = req.action.as_deref().unwrap_or_default();
    apply_camera_action(&bridge, action, req.vk, req.route_id).into_response()
}

const HTTP_TOUCH: u64 = 0;

impl Bridge {
    #[cfg(unix)]
    pub(crate) fn menu_ready(&self) -> bool {
        self.app_screen.load(Ordering::Acquire)
            && self.managed_app.load(Ordering::Acquire) == 0
            && self.ready.load(Ordering::Acquire)
            && self.visible.load(Ordering::Acquire)
            && self.window_focused.load(Ordering::Acquire)
            && !self.camera_active.load(Ordering::Acquire)
            && self.has_viewer()
    }

    pub(crate) fn picture_current(&self, route: u32) -> Option<bool> {
        // An IFV1-only viewer can receive a frame without a JPEG ever being
        // encoded. Both publishers stamp the route and retire together.
        let has_jpeg = self.latest.borrow().is_some();
        (has_jpeg || self.latest_ifv1.borrow().is_some())
            .then(|| self.published_route.load(Ordering::Acquire) == route)
    }

    // The caller already holds commands. A page can share the previous
    // display allocation, but it cannot borrow that page's published image.
    #[cfg(unix)]
    fn page_visible(&self, menu: &crate::vise::Session, route: u32) -> bool {
        (!menu.attached_page() && !menu.requires_route())
            || self.picture_current(route) == Some(true)
    }

    #[cfg(unix)]
    fn handset_event(
        &self,
        display: Option<crate::phone_display::Display>,
        now: Instant,
    ) -> Option<Value> {
        // Serialize the picture check and dequeue with acknowledge_page.
        let mut pending = self.commands.lock().unwrap_or_else(|e| e.into_inner());
        let display = display.filter(|_| !pending.call_only && self.menu_ready());
        let current = display.and_then(|_| self.picture_current(pending.route()));
        let mut menu = self.handset.lock().unwrap_or_else(|e| e.into_inner());
        let event = menu.viewer_tick(display, now, current)?;
        if event["kind"] != "probe" {
            pending.list_back = (event["kind"] == "back" && menu.settle_home_back()).then_some(now);
        }
        Some(event)
    }

    #[cfg(unix)]
    pub(crate) fn pump_handset(
        &self,
        host: pengvin_mod::Host,
        display: Option<crate::phone_display::Display>,
    ) {
        // Never call another mod under the gesture or command lock.
        if let Some(payload) = self.handset_event(display, Instant::now()) {
            let message = json!({"name":"ifruit:handset_v1","payload":payload});
            host.events().emit(
                "vise:emit_event",
                &message.to_string(),
                pengvin_mod::events::EVENT_EXCLUDE_SELF,
            );
        }
    }

    #[cfg(unix)]
    pub(crate) fn set_interactive(&self, active: bool) -> bool {
        let previous = self.interactive.swap(active, Ordering::AcqRel);
        if previous
            && !active
            && self.visible.load(Ordering::Acquire)
            && !self.app_screen.load(Ordering::Acquire)
        {
            let pending = self.commands.lock().unwrap_or_else(|e| e.into_inner());
            let mut pointer = self.pointer.lock().unwrap_or_else(|e| e.into_inner());
            if pointer.interrupt(Some(pending.route())) {
                self.cancel_touch();
                self.grid.lock().unwrap_or_else(|e| e.into_inner()).cancel();
            }
        }
        previous
    }

    #[cfg(unix)]
    pub(crate) fn accepts_native_touch(&self) -> bool {
        self.ready.load(Ordering::Acquire)
            && self.visible.load(Ordering::Acquire)
            && self.interactive.load(Ordering::Acquire)
            && self.window_focused.load(Ordering::Acquire)
            && !self.app_screen.load(Ordering::Acquire)
            && !self.vise_overlay.load(Ordering::Acquire)
            && !self.camera_active.load(Ordering::Acquire)
            && !self.stow_active.load(Ordering::Acquire)
            && self.has_viewer()
    }

    #[cfg(unix)]
    pub(crate) fn can_browse(
        &self,
        pending: &PendingControls,
        step: &crate::preview::Step,
        now: Instant,
    ) -> bool {
        self.accepts_native_touch()
            && !self.cell_cam_active.load(Ordering::Acquire)
            && !self.stopping.load(Ordering::Acquire)
            && !pending.call_only
            && pending.queue.is_empty()
            && pending.photo.is_none()
            && pending.editor.is_none()
            && pending.list_back.is_none()
            && self.picture_current(pending.route()) == Some(true)
            && self.pointer.try_lock().is_ok_and(|p| p.owner.is_none())
            && self
                .gallery
                .try_lock()
                .is_ok_and(|g| !g.active(pending.route()))
            && self.preview.accepts(pending.route(), step, now)
    }

    fn cancel_touch(&self) {
        #[cfg(all(windows, not(feature = "standalone")))]
        crate::canvas_input::INPUT.lock().unwrap().cancel();
        crate::phone_touch::cancel_pointer();
        #[cfg(unix)]
        self.gallery
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cancel_touch();
    }

    fn cancel_owned_touch(&self, id: u64) {
        let mut pointer = self.pointer.lock().unwrap_or_else(|e| e.into_inner());
        if pointer.interrupted(id) {
            pointer.interrupted = None;
        }
        if pointer.owner == Some(id) {
            pointer.owner = None;
            #[cfg(unix)]
            self.grid.lock().unwrap_or_else(|e| e.into_inner()).cancel();
            #[cfg(unix)]
            self.handset
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .cancel();
            self.cancel_touch();
        }
    }
}

/// Session guard also runs when the server cancels an upgraded connection.
pub(crate) struct TouchSession<'a> {
    bridge: &'a Bridge,
    pub(crate) id: u64,
    #[cfg(not(feature = "standalone"))]
    pub(crate) alert_epoch: Option<u64>,
    // The socket reader processes one frame at a time. A rejected contact
    // belongs to this connection, even when another client owns the pointer.
    rejected_route: std::cell::Cell<Option<u32>>,
}

impl<'a> TouchSession<'a> {
    pub(crate) fn new(bridge: &'a Bridge) -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        Self {
            bridge,
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            #[cfg(not(feature = "standalone"))]
            alert_epoch: None,
            rejected_route: Default::default(),
        }
    }

    pub(crate) fn sound_message(&self, event: cues::Sound) -> Option<String> {
        event.message_for(Instant::now(), Some(self.id))
    }

    #[cfg(unix)]
    pub(crate) fn browse(&self, route: u32, ticket: u32, direction: &str) -> bool {
        let Some(step) = crate::preview::Step::new(self.id, ticket, direction) else {
            return false;
        };
        let b = self.bridge;
        let Ok(mut pending) = b.commands.lock() else {
            return false;
        };
        if pending.route() != route
            || pending.browse.is_some()
            || !b.can_browse(&pending, &step, Instant::now())
        {
            return false;
        }
        pending.browse = Some(step);
        true
    }

    pub(crate) fn send(&self, event: TouchEvent) -> CommandResult {
        apply_touch(self.bridge, Some(self), event)
    }

    #[cfg(unix)]
    pub(crate) fn catalog_search(&self, route: Option<u32>, text: Option<String>) -> CommandResult {
        let Some(query) = text.filter(|q| {
            q.len() <= 20
                && q.bytes().all(|b| {
                    b.is_ascii_uppercase() || b.is_ascii_digit() || matches!(b, b' ' | b'-')
                })
        }) else {
            return Err(CommandError(StatusCode::BAD_REQUEST, "invalid_search"));
        };
        let p = self
            .bridge
            .commands
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if route != Some(p.route())
            || p.call_only
            || !self.bridge.menu_ready()
            || self.bridge.stow_active.load(Ordering::Acquire)
            || self.bridge.picture_current(p.route()) != Some(true)
            || !self
                .bridge
                .handset
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .search(self.id, query)
        {
            return Err(CommandError(StatusCode::CONFLICT, "field_unavailable"));
        }
        Ok(Json(json!({"ok":true})))
    }

    #[cfg(unix)]
    pub(crate) fn phone_text(
        &self,
        route: Option<u32>,
        action: &str,
        text: Option<String>,
    ) -> CommandResult {
        let (action, text) = match (action, text) {
            ("insert", Some(s))
                if !s.is_empty()
                    && s.len() <= 256
                    && s.chars().count() <= 64
                    && !s.contains(char::is_control)
                    && !s.contains(['\u{2028}', '\u{2029}']) =>
            {
                (1, s)
            }
            ("accept", None) => (2, String::new()),
            ("back", None) => (3, String::new()),
            ("clear", None) => (4, String::new()),
            _ => return Err(CommandError(StatusCode::BAD_REQUEST, "invalid_edit")),
        };
        let mut p = self
            .bridge
            .commands
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if route != Some(p.route())
            || !self.bridge.editor_available(&p)
            || (action == 4 && !matches!(p.editor, Some(Route::Editor { clear: true, .. })))
        {
            return Err(CommandError(StatusCode::CONFLICT, "field_unavailable"));
        }
        if p.insertion.is_some() {
            return Err(CommandError(StatusCode::CONFLICT, "busy"));
        }
        p.editor_feedback = None;
        p.insertion = Some(EditorRequest {
            owner: self.id,
            action,
            text,
            at: Instant::now(),
        });
        Ok(Json(json!({"ok":true})))
    }

    #[cfg(unix)]
    pub(crate) fn phone_offer(&self, id: u32, revision: u32, action: &str) -> CommandResult {
        let now = Instant::now();
        if self.bridge.offer_available(now)
            && self.bridge.offers.queue(self.id, id, revision, action, now)
        {
            Ok(Json(json!({"ok":true})))
        } else {
            Err(CommandError(StatusCode::CONFLICT, "offer_unavailable"))
        }
    }

    pub(crate) fn phone_call(&self, id: u32, revision: u32, action: &str) -> CommandResult {
        if self.bridge.call_available()
            && self
                .bridge
                .calls
                .queue(self.id, id, revision, action, Instant::now())
        {
            Ok(Json(json!({"ok":true})))
        } else {
            Err(CommandError(StatusCode::CONFLICT, "call_unavailable"))
        }
    }

    #[cfg(test)]
    fn apply(
        &self,
        x: Option<f32>,
        y: Option<f32>,
        down: Option<u8>,
        wheel: Option<i32>,
        cancel: Option<u8>,
        held_ms: Option<u32>,
    ) -> CommandResult {
        self.send(TouchEvent {
            x,
            y,
            down,
            wheel,
            cancel,
            held_ms,
            route_id: None,
        })
    }
}

impl Drop for TouchSession<'_> {
    fn drop(&mut self) {
        self.bridge.calls.disconnect(self.id);
        #[cfg(not(feature = "standalone"))]
        self.bridge.story_call.disconnect(self.id);
        #[cfg(not(feature = "standalone"))]
        self.bridge.gps.disconnect(self.id);
        #[cfg(not(feature = "standalone"))]
        self.bridge.alerts.disconnect(self.id);
        #[cfg(unix)]
        self.bridge.offers.disconnect(self.id);
        #[cfg(unix)]
        {
            let mut p = self
                .bridge
                .commands
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            self.bridge
                .handset
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .disconnect_search(self.id);
            if p.browse.as_ref().is_some_and(|step| step.socket == self.id) {
                p.browse = None;
            }
            if p.photo
                .as_ref()
                .is_some_and(|press| press.socket == Some(self.id))
            {
                p.photo = None;
            }
            if p.insertion.as_ref().is_some_and(|req| req.owner == self.id) {
                p.insertion = None;
            }
            if p.editor_feedback
                .is_some_and(|(owner, ..)| owner == self.id)
            {
                p.editor_feedback = None;
            }
        }
        self.bridge.cancel_owned_touch(self.id);
    }
}

// HTTP requests may span multiple connections. Only an active WebSocket has
// a nonzero owner ID and a meaningful disconnect event for the whole gesture.
#[derive(Default)]
pub(crate) struct TouchEvent {
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub down: Option<u8>,
    pub wheel: Option<i32>,
    pub cancel: Option<u8>,
    pub held_ms: Option<u32>,
    pub route_id: Option<u32>,
}

fn apply_touch(
    bridge: &Bridge,
    socket: Option<&TouchSession<'_>>,
    event: TouchEvent,
) -> CommandResult {
    let id = socket.map_or(HTTP_TOUCH, |s| s.id);
    let TouchEvent {
        x,
        y,
        down,
        wheel,
        cancel,
        held_ms,
        route_id,
    } = event;
    // Hold the route lock through dispatch, including cancellation. Lock
    // order is the same as switch_route (commands, pointer, handset).
    let mut pending = bridge.commands.lock().unwrap_or_else(|e| e.into_inner());
    if route_id.is_some_and(|sent| {
        sent != pending.route()
            || (cfg!(windows) && bridge.frame_routes && bridge.picture_current(sent) != Some(true))
    }) {
        // The switch already cancelled this contact. Acknowledge its
        // cleanup without touching the new owner's pointer.
        if cancel == Some(1) && down == Some(0) {
            return Ok(Json(json!({"ok":true,"touch":false})));
        }
        return Err(CommandError(StatusCode::CONFLICT, "stale_route"));
    }
    #[cfg(windows)]
    let _ = held_ms;
    if cancel == Some(1) {
        if down != Some(0) {
            return Err(CommandError(StatusCode::BAD_REQUEST, "invalid_cancel"));
        }
        if let Some(socket) = socket {
            socket.rejected_route.set(None);
        }
        bridge.cancel_owned_touch(id);
        return Ok(Json(json!({"ok": true})));
    }
    if bridge.camera_active.load(Ordering::Relaxed) {
        return Ok(Json(json!({"ok": true, "camera": true})));
    }
    let point = match (x, y) {
        (Some(x), Some(y)) if !x.is_finite() || !y.is_finite() => {
            return Err(CommandError(StatusCode::BAD_REQUEST, "invalid_point"));
        }
        (Some(x), Some(y)) => Some((x, y, down.unwrap_or(0) != 0)),
        _ if down.is_some() => return Err(CommandError(StatusCode::BAD_REQUEST, "missing_point")),
        _ => None,
    };
    // Serialize the entire event (including wheel-only input) with route
    // changes. A request may have waited here while the phone lost focus.
    let mut pointer = bridge.pointer.lock().unwrap_or_else(|e| e.into_inner());
    if pointer.interrupted(id)
        && route_id.is_some()
        && pointer.interrupted != Some((id, route_id))
        && matches!(point, Some((_, _, true)))
    {
        // The old lift can no longer reach us. This client pins the whole
        // contact to one route and has explicitly started on the new one.
        pointer.interrupted = None;
    }
    if pointer.interrupted(id) && !(route_id.is_some() && point.is_none() && wheel.is_some()) {
        // A scoped wheel is independent. Keep ignoring legacy moves until
        // their lift, even when the new page has already scrolled.
        if matches!(point, Some((_, _, false))) {
            pointer.interrupted = None;
        }
        return Ok(Json(json!({"ok":true,"touch":false})));
    }
    // WS drops successful replies, including touch:false. A native screen
    // or renewed menu lease can retain the rejected DOWN's route. Ignore
    // MOVE until lift so a swipe cannot turn into a tap at its endpoint.
    if let (Some(socket), Some(route), Some((_, _, pressed))) = (socket, route_id, point) {
        let rejected = socket.rejected_route.get() == Some(route);
        if !pressed || !rejected {
            socket.rejected_route.set(None);
        }
        if rejected {
            return Ok(Json(json!({"ok":true,"touch":false})));
        }
    }
    if pending.home_wait.is_some() {
        // Never turn a movement after the wait into a new tap. A later
        // release or cancellation clears this contact without activation.
        if matches!(point, Some((_, _, true))) {
            if let (Some(socket), Some(route)) = (socket, route_id) {
                socket.rejected_route.set(Some(route));
            } else {
                pointer.interrupted = Some((id, route_id));
            }
        }
        return Ok(Json(json!({"ok":true,"touch":false})));
    }
    let owner = &mut pointer.owner;
    #[cfg(all(windows, not(feature = "standalone")))]
    if bridge.app_screen.load(Ordering::Acquire) {
        let mut input = crate::canvas_input::INPUT.lock().unwrap();
        let now = crate::mono_ms();
        if let Some(active) = input.available(pending.route(), now) {
            if !active
                || route_id.is_none()
                || pending.call_only
                || !crate::canvas_ready(bridge, pending.route())
                || owner.is_some_and(|old| old != id)
            {
                return Err(CommandError(StatusCode::CONFLICT, "stale_route"));
            }
            if let Some(contact) = point {
                *owner = contact.2.then_some(id);
                if held_ms.unwrap_or(0) != 0 {
                    input.cancel();
                } else {
                    input.contact(pending.route(), contact, now);
                }
            }
            return Ok(Json(json!({"ok":true,"touch":true,"menu_touch":true})));
        }
    }
    #[cfg(unix)]
    if bridge.app_screen.load(Ordering::Acquire) {
        let mut menu = bridge.handset.lock().unwrap_or_else(|e| e.into_inner());
        if menu.requires_route() && route_id.is_none() {
            return Err(CommandError(StatusCode::CONFLICT, "stale_route"));
        }
        if pending.call_only
            || !bridge.menu_ready()
            || !menu.active()
            || (*owner == Some(id) && !menu.touching())
        {
            if *owner != Some(id)
                && let (Some(socket), Some(route), Some((_, _, true))) = (socket, route_id, point)
            {
                socket.rejected_route.set(Some(route));
            }
            // A page change discarded the original press. Further moves or
            // the lift may not start or activate an item on the new page.
            if *owner == Some(id) && matches!(point, Some((_, _, false))) {
                *owner = None;
                menu.cancel();
            }
            return Ok(Json(json!({"ok":true,"touch":false})));
        }
        if !bridge.page_visible(&menu, pending.route()) {
            return Err(CommandError(StatusCode::CONFLICT, "stale_route"));
        }
        if menu.back_only() {
            return Err(CommandError(StatusCode::CONFLICT, "phone_app_back_only"));
        }
        if let Some(old) = *owner
            && old != id
        {
            if id != HTTP_TOUCH && old != HTTP_TOUCH && id < old {
                return Err(CommandError(StatusCode::CONFLICT, "stale_touch"));
            }
            if !matches!(point, Some((_, _, true))) {
                return Err(CommandError(StatusCode::CONFLICT, "stale_touch"));
            }
            menu.cancel();
        }
        if let Some((_, _, down)) = point {
            *owner = down.then_some(id)
        }
        menu.contact_from(point, wheel, held_ms, socket.map(|s| s.id));
        return Ok(Json(json!({"ok":true,"touch":true,"menu_touch":true})));
    }
    #[cfg(unix)]
    if !bridge.accepts_native_touch() {
        if let (Some(socket), Some(route), Some((_, _, true))) = (socket, route_id, point) {
            socket.rejected_route.set(Some(route));
        }
        return Ok(Json(json!({"ok": true, "touch": false})));
    }
    #[cfg(unix)]
    if wheel.is_some() && id != HTTP_TOUCH && owner.is_some_and(|previous| previous > id) {
        return Err(CommandError(StatusCode::CONFLICT, "stale_touch"));
    }
    #[cfg(unix)]
    if point.is_some() || wheel.is_some() {
        bridge
            .grid
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .interrupt_return();
    }
    if let Some((x, y, down)) = point {
        if down {
            pending.quick_messages_until = None;
            pending.quick_messages_select_at = None;
        }
        #[cfg(windows)]
        if bridge.app_screen.load(Ordering::Acquire) {
            return Ok(Json(json!({"ok":true,"touch":false})));
        }
        if let Some(previous) = *owner
            && id != HTTP_TOUCH
            && previous != HTTP_TOUCH
            && id != previous
        {
            if !down || previous > id {
                return Err(CommandError(StatusCode::CONFLICT, "stale_touch"));
            }
            // A new socket has started its own gesture. Do not drag from the old one.
            #[cfg(unix)]
            bridge
                .grid
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .cancel();
            bridge.cancel_touch();
        }
        #[cfg(unix)]
        let start = down && *owner != Some(id);
        *owner = down.then_some(id);
        let (x, y) = (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
        #[cfg(unix)]
        {
            use crate::gallery::Touch;
            let result = bridge
                .gallery
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .touch(pending.route(), x, y, down, start);
            if result != Touch::Outside {
                crate::phone_touch::cancel_pointer();
                bridge
                    .grid
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .cancel();
                let socket = socket.map(|s| s.id);
                match result {
                    Touch::Changed(cue) => bridge.phone_sound_to(cue, socket),
                    Touch::Native(action, revision)
                        if pending.photo.is_none() && pending.queue.is_empty() =>
                    {
                        pending.photo = Some(crate::gallery::Press {
                            action,
                            revision,
                            socket,
                            at: Instant::now(),
                        });
                    }
                    _ => {}
                }
                return Ok(Json(json!({"ok": true, "gallery": true})));
            }
        }
        #[cfg(unix)]
        if bridge
            .grid
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .point(x, y, down)
        {
            crate::phone_touch::cancel_pointer();
            return Ok(Json(json!({"ok":true, "touch":true})));
        }
        crate::phone_touch::set_pointer(x, y, down);
    }
    if let Some(wheel) = wheel {
        crate::phone_touch::add_wheel(wheel.clamp(-10, 10));
    }
    Ok(Json(
        json!({"ok": true, "touch": crate::phone_touch::available()}),
    ))
}

/// Positional touch for the phone UI. `x`,`y` are normalized (0..1) across the streamed
/// 512x1024 phone screen; `down` is 1 while the finger is held; `wheel` adds scroll notches.
/// A lift with `cancel=1` discards the press without synthesizing a tap.
async fn touch(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    Query(req): Query<Request>,
) -> Response {
    if !bridge.authorized(&headers, &req) {
        return rejected();
    }
    apply_touch(
        &bridge,
        None,
        TouchEvent {
            x: req.x,
            y: req.y,
            down: req.down,
            wheel: req.wheel,
            cancel: req.cancel,
            held_ms: req.held_ms,
            route_id: req.route_id,
        },
    )
    .into_response()
}

pub struct RunningServer {
    stop: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<()>>,
    socket: Option<PathBuf>,
}

impl RunningServer {
    #[cfg(unix)]
    pub fn start(bridge: Arc<Bridge>) -> Result<Self, String> {
        let socket =
            PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").ok_or("no runtime directory")?)
                .join("ifruit-companion/pengvin.sock");
        if let Some(parent) = socket.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create iFruit socket dir: {e}"))?;
            fs::set_permissions(parent, fs::Permissions::from_mode(0o700))
                .map_err(|e| format!("chmod iFruit socket dir: {e}"))?;
        }
        if fs::symlink_metadata(&socket).is_ok_and(|entry| entry.file_type().is_socket())
            && UnixStream::connect(&socket)
                .is_err_and(|e| e.kind() == std::io::ErrorKind::ConnectionRefused)
        {
            fs::remove_file(&socket).map_err(|e| format!("remove stale iFruit socket: {e}"))?;
        }
        let listener = Listener::bind(&socket).map_err(|e| format!("listen for iFruit: {e}"))?;
        fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
        Self::spawn(bridge, listener, Some(socket))
    }

    #[cfg(windows)]
    pub fn start(bridge: Arc<Bridge>, port: u16) -> Result<Self, String> {
        let listener = Listener::bind((Ipv4Addr::LOCALHOST, port))
            .map_err(|e| format!("bind companion loopback port {port}: {e}"))?;
        Self::spawn(bridge, listener, None)
    }

    fn spawn(
        bridge: Arc<Bridge>,
        listener: Listener,
        socket: Option<PathBuf>,
    ) -> Result<Self, String> {
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .build()
            .map_err(|e| e.to_string())?;
        let app = Router::new()
            .route("/api/status", get(status))
            .route("/api/handset", get(handset_route))
            .route("/api/input", post(input))
            .route("/api/input/seq", post(input_seq))
            .route("/api/touch", post(touch))
            .route("/api/look", post(look))
            .route("/api/camera", post(camera_action))
            .route("/api/unlock", post(unlock))
            .route("/api/lock", post(lock))
            .route("/api/resync", post(resync))
            .route("/api/quick/messages", post(quick_messages_route))
            .route_layer(axum::middleware::from_fn(reverse::block_input))
            .route("/internal/android", get(reverse::pending))
            .route("/internal/android/:action", post(reverse::receive))
            .route("/api/config", post(config_route))
            .route("/api/unpair", post(unpair_route))
            .route("/api/ws", get(crate::ws::upgrade))
            .route("/stream", get(stream));
        #[cfg(not(feature = "standalone"))]
        let app = app
            .route("/api/gps/tile", get(gps_tile_route))
            .route("/api/gps/icon", get(gps_icon_route));
        #[cfg(any(unix, feature = "gallery"))]
        let app = app
            .route("/api/gallery", get(gallery_list_route))
            .route("/api/gallery/photo", get(gallery_photo_route));
        #[cfg(not(feature = "standalone"))]
        let app = app.route("/api/mods", get(mod_cards_route));
        let app = app.with_state(bridge);
        let (stop, done) = oneshot::channel();
        let task = thread::Builder::new()
            .name("ifruit-http".into())
            .spawn(move || {
                runtime.block_on(async move {
                    let Ok(listener) = AsyncListener::from_std(listener) else {
                        return;
                    };
                    tokio::pin!(done);
                    loop {
                        tokio::select! {
                            result = listener.accept() => {
                                let Ok((stream, _)) = result else { break };
                                #[cfg(windows)]
                                let _ = stream.set_nodelay(true);
                                let service = TowerToHyperService::new(app.clone());
                                tokio::spawn(async move {
                                    let _ = http1::Builder::new()
                                        .keep_alive(true)
                                        .serve_connection(TokioIo::new(stream), service)
                                        .with_upgrades()
                                        .await;
                                });
                            }
                            _ = &mut done => break,
                        }
                    }
                });
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            stop: Some(stop),
            task: Some(task),
            socket,
        })
    }
}

impl Drop for RunningServer {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(task) = self.task.take() {
            let _ = task.join();
        }
        if let Some(socket) = &self.socket {
            let _ = fs::remove_file(socket);
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::InputQueue;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    fn managed(app: u32, landscape: bool) -> Route {
        Route::Managed {
            app,
            screen: 9,
            ticket: 0,
            landscape,
        }
    }

    fn paired() -> (Arc<Bridge>, Query<Request>) {
        let config = Config::generate().unwrap();
        let query = Query(
            serde_json::from_value(json!({
                "t": config.token,
                "pin": config.pin,
            }))
            .unwrap(),
        );
        let bridge = Arc::new(Bridge::new(config));
        bridge.ready.store(true, Ordering::Relaxed);
        bridge.commands.lock().unwrap().ready = true;
        (bridge, query)
    }

    #[test]
    fn only_an_accepted_manual_back_interrupts_queued_input() {
        let (bridge, _) = paired();
        bridge.set_visible(true);
        let id = bridge.status_snapshot().route_id;
        let select = Control::Button(0x0d, Duration::from_millis(55));
        let back = Control::Button(0x1b, Duration::from_millis(55));
        let press = |control| bridge.try_routed(&[control], false, Some(id)).is_ok();
        assert!(press(select));
        assert!(bridge.try_routed(&[back], false, Some(id + 1)).is_err());
        assert!(bridge.try_sequence(&[back], false, Some(id)).is_ok());
        assert_eq!(bridge.pop_command(), Some(select));
        assert_eq!(bridge.pop_command(), Some(back));
        assert!(press(select));
        bridge.pointer.lock().unwrap().owner = Some(91);
        bridge.commands.lock().unwrap().ready = false;
        assert!(!press(back));
        assert_eq!(bridge.pointer.lock().unwrap().owner, Some(91));
        bridge.commands.lock().unwrap().ready = true;
        assert!(press(back));
        assert_eq!(bridge.pop_command(), Some(back));
        assert_eq!(bridge.pop_command(), None);
        assert_eq!(bridge.pointer.lock().unwrap().owner, None);
    }

    #[test]
    fn incoming_call_revokes_first_wake_before_the_next_game_tick() {
        let now = Instant::now();
        let topic = b"vise.phone.call_started";
        let incoming = br#"{"id":"shop","name":"Shop","direction":"in"}"#;
        let outgoing = br#"{"id":"shop","name":"Shop","direction":"out"}"#;
        for first in [true, false] {
            let (bridge, _) = paired();
            let _viewer = bridge.latest.subscribe();
            bridge.set_phone_events(true);
            for ignored in [outgoing.as_slice(), b"{}", b"not json"] {
                bridge.phone_event(topic, ignored, now, first);
                assert_eq!(bridge.status_json()["game_hooked"], true);
            }
            bridge.phone_event(topic, incoming, now, first);
            // No input tick between the callback, status read and unlock.
            let status = bridge.status_json();
            assert_eq!(status["notice"]["kind"], "call");
            assert_eq!(status["game_hooked"], !first);
            if first {
                assert_eq!(
                    bridge.command(Control::Open).status(),
                    StatusCode::SERVICE_UNAVAILABLE
                );
                assert_eq!(bridge.pop_command(), None);
                bridge.phone_event(b"vise.phone.call_ended", incoming, now, first);
                // Only a new control-table sample may restore readiness.
                assert_eq!(bridge.status_json()["game_hooked"], false);
            } else {
                assert_eq!(bridge.command(Control::Open).status(), StatusCode::OK);
            }
        }
    }

    #[test]
    fn optional_phone_events_do_not_grant_call_controls_or_replay_alerts() {
        let (bridge, _) = paired();
        let now = Instant::now();
        let body = br#"{"id":"shop","name":"Shop","body":"Open"}"#;
        let notify = b"vise.phone.notify";
        bridge.set_phone_events(false);
        bridge.phone_event(notify, body, now, false);
        let off = bridge.status_json();
        assert!(off.get("standby_notices").is_none() && off.get("notice").is_none());
        bridge.set_phone_events(true);
        for (topic, data) in [
            (notify.as_slice(), b"\xff".as_slice()),
            (b"vise.phone.sms_received", body),
            (b"vise.phone.notify\0", body),
            (b"ifruit:call_v1", body),
        ] {
            bridge.phone_event(topic, data, now, false);
        }
        assert!(bridge.status_json()["notice"].is_null());
        bridge.phone_event(notify, body, now, false);
        let status = bridge.status_json();
        assert_eq!(status["notice"]["body"], "Open");
        assert!(status["notice"].get("native_id").is_none());
        let call = br#"{"id":"shop","name":"Shop","direction":"in"}"#;
        bridge.phone_event(b"vise.phone.call_started", call, now, false);
        let status = bridge.status_json();
        assert_eq!(status["notice"]["kind"], "call");
        assert!(status.get("phone_call").is_none());
        bridge.phone_event(b"vise.phone.call_ended", call, now, false);
        assert!(bridge.status_json()["notice"].is_null());
        bridge.phone_event(notify, body, now, false);
        bridge.set_phone_events(false);
        bridge.set_phone_events(true);
        assert!(bridge.status_json()["notice"].is_null());
    }

    #[test]
    fn standby_notice_pushes_changes_without_a_viewer_or_route_switch() {
        let (bridge, _) = paired();
        let mut rx = bridge.status_tx.subscribe();
        bridge.notify_status();
        let initial = *rx.borrow_and_update();
        let status = bridge.status_json();
        assert_eq!(status["standby_notices"], true);
        assert_eq!(status["drive_dashboard"], true);
        assert!(status["notice"].is_null());
        assert!(!initial.visible && !initial.viewer);

        let message = r#"{"id":"contact1","name":"Shop","body":"Ready"}"#;
        let now = Instant::now();
        bridge.notices.receive("vise.phone.notify", message, now);
        bridge.notify_status();
        assert!(rx.has_changed().unwrap());
        let alert = *rx.borrow_and_update();
        assert!(alert.notice_id.is_some_and(|id| id != 0));
        assert_eq!(
            alert,
            StatusSnapshot {
                notice_id: Some(bridge.notices.id(now)),
                ..initial
            }
        );
        assert_eq!(
            bridge.status_json()["notice"]["id"],
            alert.notice_id.unwrap()
        );
        bridge.notify_status();
        assert!(!rx.has_changed().unwrap());

        // Advance the expiry check without sleeping in the test.
        assert_eq!(bridge.notices.id(now + Duration::from_secs(4)), 0);
        bridge.notify_status();
        assert!(rx.has_changed().unwrap());
        assert_eq!(*rx.borrow_and_update(), initial);
        assert!(bridge.status_json()["notice"].is_null());
        assert!(bridge.commands.lock().unwrap().queue.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn changing_app_cancels_queued_input_and_never_injects_unknown_keys() {
        let (bridge, _) = paired();
        let _viewer = bridge.latest.subscribe();
        let back = Control::Button(0x1b, Duration::from_millis(55));
        assert!(bridge.try_enqueue(&[back], false).is_ok());
        bridge.switch_route(Route::Protected);
        assert_eq!(bridge.status_json()["view_only"], true);
        bridge.commands.lock().unwrap().ready = true;
        assert!(bridge.try_enqueue(&[back], false).is_err());
        assert!(bridge.pop_command().is_none());
        assert!(!bridge.status_snapshot().managed_app);
        bridge.switch_route(managed(123, false));
        bridge.visible.store(true, Ordering::Release);
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        let status = bridge.status_json();
        assert_eq!(status["view_only"], false);
        assert_eq!(status["managed_app"], true);
        assert_eq!(status["menu_touch"], false);
        assert_eq!(status["swipe_pages"], false);
        assert_eq!(status["touch"], false);
        bridge.commands.lock().unwrap().ready = true;
        assert!(bridge.try_enqueue(&[Control::Stow], false).is_err());
        assert!(
            bridge
                .try_enqueue(&[Control::Button(b'Q', Duration::ZERO)], false)
                .is_err()
        );
        assert!(bridge.try_enqueue(&[back], false).is_err());
        let id = Some(bridge.status_snapshot().route_id);
        assert!(bridge.try_routed(&[back], false, id).is_ok());
        assert!(
            bridge
                .try_routed(&[Control::Button(b'Q', Duration::ZERO)], false, id)
                .is_err()
        );
        bridge.switch_route(Route::Native);
        assert!(!bridge.status_snapshot().managed_app);
        assert!(bridge.pop_command().is_none());
    }

    #[tokio::test]
    async fn late_app_input_cannot_select_another_app_or_wake_the_title() {
        let (bridge, mut req) = paired();
        let _viewer = bridge.latest.subscribe();
        bridge.visible.store(true, Ordering::Release);
        bridge.switch_route(managed(123, false));
        let first = bridge.status_snapshot().route_id;
        req.btn = Some("UP".into());
        req.route_id = Some(first);
        bridge.switch_route(managed(456, false));
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        bridge.commands.lock().unwrap().ready = true;
        let second = bridge.status_snapshot().route_id;
        assert_ne!(first, second);
        assert_eq!(
            input(State(bridge.clone()), HeaderMap::new(), req)
                .await
                .status(),
            StatusCode::CONFLICT
        );
        let back = [Control::Button(0x1b, Duration::ZERO)];
        assert!(bridge.try_routed(&back, false, Some(second)).is_ok());
        assert!(bridge.try_routed(&back, true, Some(first)).is_err());
        assert_eq!(bridge.pop_command(), Some(back[0]));
        bridge.switch_route(Route::Native);
        bridge.visible.store(false, Ordering::Release);
        bridge.commands.lock().unwrap().ready = true;
        assert!(matches!(
            bridge.try_routed(
                &[Control::Button(0x26, Duration::ZERO)],
                false,
                Some(second)
            ),
            Err(CommandError(StatusCode::CONFLICT, "stale_route"))
        ));
        assert!(bridge.pop_command().is_none());
    }

    #[tokio::test]
    async fn registered_actions_need_the_live_frame_and_never_use_the_key_queue() {
        let (bridge, mut req) = paired();
        let _viewer = bridge.latest.subscribe();
        bridge.visible.store(true, Ordering::Release);
        bridge.window_focused.store(true, Ordering::Release);
        let app = |ticket| Route::Managed {
            app: 123,
            screen: 99,
            landscape: false,
            ticket,
        };
        let page = app(8 | 7);
        bridge.switch_route(page);
        let id = bridge.status_snapshot().route_id;
        let send = |name: &str| bridge.try_button(name, Duration::ZERO, false, Some(id));
        assert_eq!(bridge.status_json()["app_controls"], 0);
        assert!(send("APP_FIRST").is_err());
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        assert_eq!(bridge.status_json()["app_controls"], 7);
        assert!(
            bridge
                .try_button("APP_FIRST", Duration::ZERO, false, None)
                .is_err()
        );
        req.btn = Some("APP_FIRST".into());
        req.route_id = Some(id);
        assert_eq!(
            input(State(bridge.clone()), HeaderMap::new(), req)
                .await
                .status(),
            StatusCode::OK
        );
        assert!(send("APP_SECOND").is_err());
        assert_eq!(bridge.take_app_action(page), Some(1));
        for (name, code) in [
            ("APP_SECOND", 2),
            ("APP_WHEEL_UP", 3),
            ("APP_WHEEL_DOWN", 4),
            ("APP_LANDSCAPE", 6),
        ] {
            assert!(parse_key_seq(name, 55).is_err());
            assert!(send(name).is_ok());
            assert_eq!(bridge.take_app_action(page), Some(code));
            assert_eq!(bridge.take_app_action(page), None);
        }
        assert!(send("APP_PORTRAIT").is_err()); // already upright
        assert!(send("APP_FIRST").is_ok());
        bridge.window_focused.store(false, Ordering::Release);
        assert_eq!(bridge.take_app_action(page), None);
        assert!(send("APP_SECOND").is_err());
        bridge.window_focused.store(true, Ordering::Release);
        assert!(send("APP_SECOND").is_ok());
        bridge.switch_route(app(16 | 1));
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        assert_eq!(bridge.take_app_action(app(16 | 1)), None);
        assert!(send("APP_FIRST").is_err());
        let fresh = Some(bridge.status_snapshot().route_id);
        assert!(
            bridge
                .try_button("APP_WHEEL_UP", Duration::ZERO, false, fresh)
                .is_err()
        );
        assert!(
            bridge
                .try_button("APP_LANDSCAPE", Duration::ZERO, false, fresh)
                .is_err()
        );
        bridge.switch_route(Route::Native);
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        assert!(
            bridge
                .try_button(
                    "APP_FIRST",
                    Duration::ZERO,
                    false,
                    Some(bridge.status_snapshot().route_id)
                )
                .is_err()
        );
        assert_eq!(bridge.status_json()["app_controls"], 0);
        assert_eq!(bridge.pop_command(), None);
    }

    fn native_phone() -> Arc<Bridge> {
        let (bridge, _) = paired();
        bridge.visible.store(true, Ordering::Release);
        bridge.interactive.store(true, Ordering::Release);
        bridge.window_focused.store(true, Ordering::Release);
        bridge
    }

    #[cfg(unix)]
    #[test]
    fn preview_never_owns_input_and_drops_ambiguous_hidden_or_expired_cards() {
        let b = native_phone();
        let _viewer = b.latest.subscribe();
        let mut frames = b.preview_tx.subscribe();
        let pixels = [255, 0, 0, 255].repeat(720 * 432);
        let at = Instant::now();
        let submit = |id, rev, t| b.preview_card(id, rev, &pixels, t);
        submit(7, 1, at);
        assert!(b.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        let original = b.latest.borrow().clone();
        let route = b.status_snapshot().route_id;
        b.encode_preview(at);
        assert!(!frames.has_changed().unwrap(), "no picture at submission");
        b.preview_card(7, 1, &pixels[4..], at);
        b.encode_preview(at);
        assert!(!frames.has_changed().unwrap());
        submit(7, 1, at);
        b.encode_preview(at);
        let frame = frames.borrow_and_update().clone();
        assert_eq!(&frame[..5], b"IFPV1");
        assert_eq!(&frame[5..9], &route.to_be_bytes());
        assert!(frame.len() <= 65535);
        let rgb = image::load_from_memory(&frame[9..]).unwrap().into_rgb8();
        assert_eq!(rgb.dimensions(), (360, 216));
        assert!(rgb.get_pixel(20, 20)[0] > 245);
        assert_eq!(b.latest.borrow().as_ref(), original.as_ref());
        assert_eq!(b.status_snapshot().route_id, route);
        assert_eq!(b.pop_command(), None);
        submit(7, 1, at);
        submit(8, 0, at);
        b.encode_preview(at);
        assert!(
            !frames.has_changed().unwrap(),
            "repeated revision or foreign close"
        );
        submit(8, 1, at);
        b.encode_preview(at);
        assert_eq!(&frames.borrow_and_update()[..], b"IFPV1");
        submit(7, 2, at);
        b.encode_preview(at);
        assert!(!frames.has_changed().unwrap(), "conflict cooldown");
        let later = at + Duration::from_secs(1);
        submit(7, 2, later);
        b.encode_preview(later);
        assert!(frames.borrow_and_update().len() > 9);
        b.encode_preview(later + Duration::from_millis(401));
        assert_eq!(&frames.borrow_and_update()[..], b"IFPV1");
        submit(7, 3, later);
        b.encode_preview(later);
        assert!(frames.borrow_and_update().len() > 9);
        submit(7, 0, later);
        b.encode_preview(later);
        assert_eq!(&frames.borrow_and_update()[..], b"IFPV1");
        submit(7, 4, later);
        b.set_visible(false);
        b.set_visible(true);
        assert!(b.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        b.encode_preview(later);
        assert!(!frames.has_changed().unwrap(), "stale phone");
        b.app_screen.store(true, Ordering::Release);
        submit(7, 5, later);
        b.encode_preview(later);
        assert!(!frames.has_changed().unwrap(), "another app");
    }

    #[cfg(unix)]
    #[test]
    fn preview_steps_are_one_shot_scoped_to_an_opted_in_visible_row() {
        let b = native_phone();
        let _viewer = b.latest.subscribe();
        let frames = b.preview_tx.subscribe();
        let socket = TouchSession::new(&b);
        let mut sounds = b.sounds.subscribe();
        let mut input = crate::input_queue::InputQueue::new(Instant::now());
        assert!(b.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        let route = b.status_snapshot().route_id;
        let pixels = [0, 240, 0, 255].repeat(720 * 432);
        let show = |rev, directions| {
            b.preview_list(3, rev, &pixels, Instant::now(), directions);
            b.encode_preview(Instant::now());
            let frame = frames.borrow();
            assert_eq!(&frame[11..20], b"\xff\xef\x00\x0cIFBR1");
            assert_eq!(frame[24], directions);
            assert!(image::load_from_memory(&frame[9..]).is_ok());
            // A real draw loop keeps the card alive while encoding.
            b.preview_list(3, rev, &pixels, Instant::now(), directions);
            u32::from_be_bytes(frame[20..24].try_into().unwrap())
        };
        let ticket = show(1, 2);
        assert!(!socket.browse(route, ticket, "previous"));
        assert!(!socket.browse(route, ticket, "select"));
        assert!(!socket.browse(route + 1, ticket, "next"));
        assert!(socket.browse(route, ticket, "next"));
        assert!(!socket.browse(route, ticket, "next"));
        let other = show(2, 3);
        let none = |_, _| panic!("stale step must not reach the game");
        input.tick(Instant::now(), none, &b, true, true, true);
        assert!(!socket.browse(route, ticket, "next"));
        assert!(socket.browse(route, other, "previous"));
        b.app_screen.store(true, Ordering::Release);
        input.tick(Instant::now(), none, &b, true, true, true);
        b.app_screen.store(false, Ordering::Release);
        assert!(socket.browse(route, other, "previous"));
        input.tick(
            Instant::now() + Duration::from_millis(151),
            none,
            &b,
            true,
            true,
            true,
        );
        let gone = TouchSession::new(&b);
        assert!(gone.browse(route, other, "previous"));
        drop(gone);
        input.tick(Instant::now(), none, &b, true, true, true);
        assert!(socket.browse(route, other, "previous"));
        b.preview_card(3, 0, &[], Instant::now());
        input.tick(Instant::now(), none, &b, true, true, true);
        let ticket = show(3, 1);
        assert!(socket.browse(route, ticket, "previous"));
        input.tick(Instant::now(), |_, _| false, &b, true, true, true);
        input.tick(Instant::now(), none, &b, true, true, true);
        assert!(sounds.try_recv().is_err());
        assert!(socket.browse(route, ticket, "previous"));
        let mut keys = Vec::new();
        let now = Instant::now();
        for ms in [0, 80, 160] {
            input.tick(
                now + Duration::from_millis(ms),
                |k, d| {
                    keys.push((k, d));
                    true
                },
                &b,
                true,
                true,
                true,
            );
        }
        assert_eq!(keys, [(0x26, true), (0x26, false)]);
        assert!(!socket.browse(route, ticket, "previous"));
        let message = socket.sound_message(sounds.try_recv().unwrap()).unwrap();
        let msg: Value = serde_json::from_str(&message).unwrap();
        assert_eq!(msg["cue"], "move");
        assert_eq!(msg["confirmed_touch"], true);
        assert!(sounds.try_recv().is_err());
        let last = show(4, 3);
        assert!(socket.browse(route, last, "previous"));
        b.set_visible(false);
        input.tick(
            Instant::now() + Duration::from_millis(200),
            none,
            &b,
            false,
            false,
            true,
        );
        assert!(b.pop_command().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn gallery_native_input_expires_and_only_an_injected_key_confirms_touch() {
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        let client = TouchSession::new(&bridge);
        let mut sounds = bridge.sounds.subscribe();
        let mut input = crate::input_queue::InputQueue::new(Instant::now());
        let swipe = || {
            for (x, down) in [(0.7, 1), (0.2, 0)] {
                assert_eq!(
                    client
                        .apply(Some(x), Some(0.5), Some(down), None, None, None)
                        .unwrap()
                        .0["gallery"],
                    true
                );
            }
        };
        crate::gallery::native_photo(&bridge, 1);
        swipe();
        crate::gallery::native_photo(&bridge, 2);
        input.tick(
            Instant::now(),
            |_, _| panic!("different photo"),
            &bridge,
            true,
            true,
            true,
        );
        swipe();
        input.tick(
            Instant::now() + Duration::from_millis(200),
            |_, _| panic!("expired"),
            &bridge,
            true,
            true,
            true,
        );
        swipe();
        input.tick(Instant::now(), |_, _| false, &bridge, true, true, true);
        input.tick(
            Instant::now(),
            |_, _| panic!("retried"),
            &bridge,
            true,
            true,
            true,
        );
        assert!(sounds.try_recv().is_err());
        swipe();
        let mut buttons = vec![];
        let now = Instant::now();
        for delta in [0, 100, 200] {
            input.tick(
                now + Duration::from_millis(delta),
                |key, down| {
                    buttons.push((key, down));
                    true
                },
                &bridge,
                true,
                true,
                true,
            );
        }
        assert_eq!(buttons, [(0x27, true), (0x27, false)]);
        let msg = client.sound_message(sounds.try_recv().unwrap()).unwrap();
        let event: Value = serde_json::from_str(&msg).unwrap();
        assert_eq!(event["cue"], "move");
        assert_eq!(event["confirmed_touch"], true);
        assert!(sounds.try_recv().is_err());
    }

    #[cfg(unix)]
    #[test]
    fn gallery_back_closes_the_picture_before_leaving_the_app() {
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        let mut sounds = bridge.sounds.subscribe();
        let first = TouchSession::new(&bridge);
        let other = TouchSession::new(&bridge);
        assert!(!bridge.status_snapshot().gallery);
        crate::gallery::seed(&bridge);
        let page = bridge.status_json();
        assert_eq!(page["gallery"], true);
        assert_eq!(page["confirm_touch"], true);
        assert_eq!(page["touch"], true);
        assert_eq!(page["menu_touch"], false);
        let point = |down, cancel| {
            first
                .apply(Some(0.4), Some(0.3), Some(down), None, cancel, None)
                .unwrap()
                .0
        };
        assert_eq!(point(1, None)["gallery"], true);
        point(0, Some(1));
        point(0, None);
        assert!(sounds.try_recv().is_err());
        point(1, None);
        point(0, None);
        let selected = sounds.try_recv().unwrap();
        let message = |client: &TouchSession, sound| {
            serde_json::from_str::<Value>(&client.sound_message(sound).unwrap()).unwrap()
        };
        assert_eq!(message(&first, selected)["cue"], "select");
        assert_eq!(message(&first, selected)["confirmed_touch"], true);
        assert!(message(&other, selected).get("confirmed_touch").is_none());
        let back = |route| bridge.try_button("B", Duration::from_millis(80), false, Some(route));
        assert!(back(2).is_err());
        point(1, None);
        assert!(back(1).is_ok());
        assert_eq!(bridge.pop_command(), None);
        assert_eq!(point(0, None)["touch"], false);
        let closed = message(&first, sounds.try_recv().unwrap());
        assert_eq!(closed["cue"], "back");
        assert!(closed.get("confirmed_touch").is_none());
        assert!(back(1).is_ok());
        assert!(matches!(
            bridge.pop_command(),
            Some(Control::Button(0x1b, _))
        ));
        assert!(sounds.try_recv().is_err());
    }

    #[test]
    fn manual_back_ignores_moves_until_lift_even_on_same_native_route() {
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        let socket = TouchSession::new(&bridge);
        let id = Some(bridge.status_snapshot().route_id);
        let contact = |down| {
            socket
                .send(TouchEvent {
                    route_id: id,
                    down: Some(down),
                    x: Some(0.2),
                    y: Some(0.6),
                    ..Default::default()
                })
                .is_ok()
        };
        assert!(contact(1));
        assert!(
            bridge
                .try_button("B", Duration::from_millis(55), false, id)
                .is_ok()
        );
        assert!(contact(1));
        assert_eq!(bridge.pointer.lock().unwrap().owner, None);
        assert!(contact(0));
        assert!(contact(1));
        assert_eq!(bridge.pointer.lock().unwrap().owner, Some(socket.id));
    }

    #[test]
    fn deferred_home_back_is_one_press_with_early_key_up_on_exit() {
        use pengvin_mod::phone::PhoneState;
        for exit in [true, false] {
            let bridge = native_phone();
            let _viewer = bridge.latest.subscribe();
            let t = Instant::now();
            let state = PhoneState {
                flags: PhoneState::HOME | PhoneState::FREE,
                slot: 3,
                selected: 11,
                ..Default::default()
            };
            let mut grid = bridge.grid.lock().unwrap();
            grid.update(state, Vec::new);
            grid.after_list(state, t);
            drop(grid);
            let id = Some(bridge.status_snapshot().route_id);
            let mut input = InputQueue::new(t);
            let mut edges = Vec::new();
            assert!(
                bridge
                    .try_button("B", Duration::from_millis(55), false, id)
                    .is_ok()
            );
            for ms in [900, 1199, 1200, 1265, 1300, 1330, 1600] {
                input.tick(
                    t + Duration::from_millis(ms),
                    |k, down| {
                        edges.push((ms, k, down));
                        true
                    },
                    &bridge,
                    true,
                    !exit || ms < 1265,
                    true,
                );
            }
            assert_eq!(
                edges,
                [
                    (1200, 0x1b, true),
                    (if exit { 1265 } else { 1330 }, 0x1b, false)
                ]
            );
            assert_eq!(bridge.back_presses.load(Ordering::Relaxed), 1);
        }
    }

    #[test]
    fn reconnect_before_next_tick_cannot_inherit_a_delayed_back() {
        use pengvin_mod::phone::PhoneState;
        let bridge = native_phone();
        let first = ViewerStream::new(Arc::clone(&bridge));
        let t = Instant::now();
        let state = PhoneState {
            flags: PhoneState::HOME | PhoneState::FREE,
            selected: 4,
            slot: 1,
            ..Default::default()
        };
        {
            let mut grid = bridge.grid.lock().unwrap();
            grid.update(state, Vec::new);
            grid.after_list(state, t);
        }
        let id = Some(bridge.status_snapshot().route_id);
        assert!(
            bridge
                .try_button("B", Duration::from_millis(55), false, id)
                .is_ok()
        );
        assert!(bridge.pop_command().is_none());
        drop(first);
        let _second = ViewerStream::new(Arc::clone(&bridge));
        assert!(
            !bridge
                .grid
                .lock()
                .unwrap()
                .take_back(t + Duration::from_millis(1200))
        );
    }

    #[cfg(unix)]
    #[test]
    fn managed_rotation_needs_its_own_frame_and_retires_the_previous_command() {
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        let mut updates = bridge.status_tx.subscribe();
        let press = [Control::Button(0x0d, Duration::ZERO)];
        let mut old = None;
        for landscape in [false, true, false] {
            bridge.switch_route(managed(123, landscape));
            bridge.commands.lock().unwrap().ready = true;
            bridge.notify_status();
            assert!(updates.has_changed().unwrap());
            let snap = *updates.borrow_and_update();
            assert_eq!(snap.landscape, landscape);
            assert_eq!(bridge.status_json()["landscape"], landscape);
            assert_ne!(old, Some(snap.route_id));
            assert!(snap.view_only && !snap.managed_app);
            assert!(bridge.pop_command().is_none());
            assert!(
                bridge
                    .try_routed(&press, false, Some(snap.route_id))
                    .is_err()
            );
            assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
            bridge.notify_status();
            assert!(updates.borrow_and_update().managed_app);
            assert!(bridge.try_routed(&press, false, old).is_err());
            assert!(
                bridge
                    .try_routed(&press, false, Some(snap.route_id))
                    .is_ok()
            );
            old = Some(snap.route_id);
        }
        bridge.switch_route(Route::Native);
        assert!(!bridge.status_snapshot().landscape);
    }

    #[test]
    fn direct_rotation_cancels_the_old_finger_and_blocks_touch_until_the_new_picture() {
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        let socket = TouchSession::new(&bridge);
        let rotate = |landscape| {
            bridge.switch_route(Route::Direct {
                app: 4,
                screen: 7,
                stamp: 91,
                ticket: 0,
                landscape,
            });
            bridge.handset.lock().unwrap().refresh_provider(
                Some((crate::mirror::DIRECT | 91, landscape)),
                Instant::now(),
            );
            bridge.status_snapshot().route_id
        };
        let touch = |id, down| {
            socket.send(TouchEvent {
                x: Some(0.25),
                y: Some(0.6),
                route_id: Some(id),
                down: Some(down),
                ..Default::default()
            })
        };
        let first = rotate(false);
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        assert_eq!(touch(first, 1).unwrap().0["touch"], true);
        let second = rotate(true);
        assert_ne!(first, second);
        assert!(bridge.status_snapshot().landscape);
        assert!(!bridge.status_snapshot().menu_touch);
        assert!(!bridge.handset.lock().unwrap().touching());
        assert!(touch(second, 1).is_err());
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        assert!(bridge.status_snapshot().menu_touch);
        assert!(!bridge.status_snapshot().swipe_pages);
        assert!(touch(first, 0).is_err());
        assert_eq!(touch(second, 1).unwrap().0["touch"], true);
        assert!(bridge.handset.lock().unwrap().touching());
        for camera in [&bridge.camera_active, &bridge.cell_cam_active] {
            camera.store(true, Ordering::Release);
            assert!(!bridge.status_snapshot().landscape);
            camera.store(false, Ordering::Release);
        }
        bridge.set_visible(false);
        assert!(!bridge.status_snapshot().landscape);
        bridge.switch_route(Route::Protected);
        bridge.set_visible(true);
        assert!(!bridge.status_snapshot().landscape);
    }

    #[test]
    fn vise_wake_fast_path_requires_recent_paints_of_the_same_item() {
        let start = Instant::now();
        let init = || HomeWait {
            started: start,
            selection: None,
            confirmed: false,
        };
        let at = |ms| start + Duration::from_millis(ms);
        let paint = |id, us| {
            Some(WakeSelection {
                identity: [1, 2, 3, id],
                centre: [100, 150],
                painted_us: us,
            })
        };
        let mut wait = init();
        for ms in [280, 340, 400, 449, 450] {
            assert!(!wait.ready(at(ms), true, paint(4, ms * 1000)));
        }
        assert!(wait.ready(at(470), true, paint(4, 470_000)));

        for (live, changed) in [
            (false, paint(4, 460_000)),
            (true, None),
            (true, paint(5, 460_000)),
            (
                true,
                Some(WakeSelection {
                    centre: [100, 151],
                    ..paint(4, 460_000).unwrap()
                }),
            ),
            (true, paint(4, 200_000)),
            (true, paint(4, 531_000)),
        ] {
            let mut wait = init();
            for ms in [330, 390, 450] {
                assert!(!wait.ready(at(ms), true, paint(4, ms * 1000)));
            }
            assert!(!wait.ready(at(532), live, changed));
            assert!(!wait.ready(at(550), true, paint(4, 550_000)));
        }
        let mut frozen = init();
        for ms in [300, 465, 510, 670, 899, 900] {
            assert!(!frozen.ready(at(ms), true, paint(4, 300_000)));
        }
        assert!(frozen.ready(at(920), true, None));
    }

    #[test]
    fn vise_home_wait_needs_a_live_tick_and_discards_early_contacts() {
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        let route_id = Some(bridge.status_snapshot().route_id);
        let start = Instant::now();
        let mut queue = crate::input_queue::InputQueue::new(start);
        bridge.commands.lock().unwrap().begin_home_wait(start);
        let socket = TouchSession::new(&bridge);
        let touch = |session: Option<&TouchSession<'_>>, down| {
            apply_touch(
                &bridge,
                session,
                TouchEvent {
                    route_id,
                    x: Some(0.19),
                    y: Some(0.477),
                    down: Some(down),
                    ..Default::default()
                },
            )
            .unwrap()
            .0["touch"]
                .clone()
        };
        let mut tick = |ms, focused, interactive| {
            queue.tick(
                start + Duration::from_millis(ms),
                |_, _| panic!("unexpected input"),
                &bridge,
                true,
                interactive,
                focused,
            )
        };
        tick(899, true, true);
        let waiting = bridge.status_snapshot();
        assert!(waiting.native_waiting && waiting.view_only && !waiting.touch);
        let select = [Control::Button(13, Duration::from_millis(55))];
        assert_eq!(
            bridge.try_routed(&select, false, route_id).unwrap_err().1,
            "phone_app_view_only"
        );
        assert!(bridge.try_sequence(&select, true, route_id).is_err());
        assert_eq!(touch(None, 1), false);
        assert_eq!(touch(Some(&socket), 1), false);
        tick(900, true, true);
        assert!(bridge.status_snapshot().native_waiting);
        tick(940, false, true);
        tick(955, true, true);
        assert!(bridge.status_snapshot().native_waiting);
        tick(970, true, false);
        tick(1000, true, true);
        assert!(bridge.status_snapshot().native_waiting);
        tick(1020, true, true);
        assert!(!bridge.status_snapshot().view_only);
        for session in [None, Some(&socket)] {
            assert_eq!(touch(session, 1), false);
            assert_eq!(touch(session, 0), false);
            assert!(bridge.pointer.lock().unwrap().owner.is_none());
            touch(session, 1);
            assert!(bridge.pointer.lock().unwrap().owner.is_some());
            touch(session, 0);
        }
        assert!(bridge.try_routed(&select, false, route_id).is_ok());
    }

    #[test]
    fn dialing_retires_contact_actions_until_a_fresh_screen_is_ready() {
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        let select = [Control::Button(13, Duration::from_millis(55))];
        let contacts = bridge.status_snapshot().route_id;
        assert!(bridge.try_routed(&select, false, Some(contacts)).is_ok());
        let now = Instant::now();
        let move_to = |state| {
            bridge.transition_capture(
                crate::phone_touch::observer::game_call_state(state),
                false,
                None,
                now,
                || {},
            )
        };
        assert!(move_to(0));
        let dialing = bridge.status_snapshot();
        assert_ne!(dialing.route_id, contacts);
        assert!(dialing.game_controls && dialing.view_only && !dialing.touch);
        assert!(!dialing.call_handoff);
        assert!(bridge.commands.lock().unwrap().queue.is_empty());
        assert!(
            bridge
                .try_routed(&select, false, Some(dialing.route_id))
                .is_err()
        );
        assert!(!move_to(7));
        assert!(move_to(9));
        let resumed = bridge.status_snapshot();
        assert!(!resumed.game_controls && !resumed.view_only);
        assert!(bridge.try_routed(&select, false, Some(contacts)).is_err());
        assert!(
            bridge
                .try_routed(&select, false, Some(dialing.route_id))
                .is_err()
        );
        assert!(
            bridge
                .try_routed(&select, false, Some(resumed.route_id))
                .is_ok()
        );
    }

    #[test]
    fn vise_call_and_capture_generation_change_under_one_lock() {
        let bridge = native_phone();
        let now = Instant::now();
        let route = bridge.capture_route();
        for (call, camera, visibility) in [
            (true, false, None),
            (false, false, None),
            (true, true, Some(false)),
            (false, false, Some(true)),
        ] {
            let before = route.load(Ordering::Acquire);
            let mut invalidated = false;
            assert!(
                bridge.transition_capture(call, camera, visibility, now, || {
                    // A socket reading here must wait for the new generation.
                    assert!(matches!(
                        bridge.commands.try_lock(),
                        Err(std::sync::TryLockError::WouldBlock)
                    ));
                    assert_eq!(route.load(Ordering::Acquire), before);
                    invalidated = true;
                })
            );
            assert!(invalidated);
            let snapshot = bridge.status_snapshot();
            assert_eq!(snapshot.route_id, before + 1);
            assert_eq!(snapshot.camera, camera);
            assert_eq!(snapshot.native_waiting, visibility == Some(true));
            assert_eq!(snapshot.view_only, call || snapshot.native_waiting);
            assert!(!bridge.transition_capture(call, camera, None, now, || panic!()));
            assert_eq!(route.load(Ordering::Acquire), before + 1);
        }
    }

    #[test]
    fn standalone_visibility_alone_keeps_input_but_camera_retires_buttons() {
        let mut bridge = Bridge::new(Config::generate().unwrap());
        bridge.frame_routes = false;
        let now = Instant::now();
        let button = Control::Button(0x0d, Duration::from_millis(60));
        let route = {
            let mut pending = bridge.commands.lock().unwrap();
            pending.queue.extend([button, Control::Stow]);
            pending.route()
        };
        assert!(!bridge.transition_capture(false, false, Some(true), now, || panic!()));
        {
            let pending = bridge.commands.lock().unwrap();
            assert_eq!(pending.route(), route);
            assert_eq!(pending.queue.front(), Some(&button));
            assert!(pending.home_wait.is_none());
        }
        assert!(bridge.transition_capture(false, true, None, now, || {}));
        let pending = bridge.commands.lock().unwrap();
        assert_eq!(pending.route(), route + 1);
        assert_eq!(pending.queue, [Control::Stow]);
    }

    #[test]
    fn vise_home_wait_preserves_stow_and_ends_on_new_route() {
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        let route_id = Some(bridge.status_snapshot().route_id);
        {
            let mut pending = bridge.commands.lock().unwrap();
            pending.ready = true;
            pending.begin_home_wait(Instant::now());
        }
        assert!(bridge.try_routed(&[Control::Stow], false, route_id).is_ok());
        let mut pending = bridge.commands.lock().unwrap();
        bridge.retire_capture(&mut pending);
        assert!(pending.home_wait.is_none());
        assert_eq!(pending.queue.front(), Some(&Control::Stow));
    }

    #[cfg(unix)]
    #[test]
    fn native_wait_discards_back_and_a_swipe_until_a_fresh_press() {
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        bridge.commands.lock().unwrap().ready = true;
        let socket = TouchSession::new(&bridge);
        let route_id = Some(bridge.status_snapshot().route_id);
        let touch = |down| {
            socket
                .send(TouchEvent {
                    route_id,
                    x: Some(0.45),
                    y: Some(0.52),
                    down: Some(down),
                    ..Default::default()
                })
                .unwrap()
                .0["touch"]
                .clone()
        };
        bridge.interactive.store(false, Ordering::Release);
        let waiting = bridge.status_snapshot();
        assert!(waiting.visible && waiting.view_only && !waiting.touch);
        assert_eq!(bridge.status_json()["native_waiting"], true);
        let back = [Control::Button(0x1b, Duration::from_millis(55))];
        assert!(bridge.try_routed(&back, false, route_id).is_err());
        assert!(bridge.pop_command().is_none());
        let owner = || bridge.pointer.lock().unwrap().owner;
        assert_eq!(touch(1), false);
        bridge.interactive.store(true, Ordering::Release);
        assert!(!bridge.status_snapshot().view_only);
        assert_eq!(touch(1), false);
        assert_eq!(owner(), None);
        assert_eq!(touch(0), false);
        // The test process has no installed title hooks. Inspect the
        // accepted contact directly rather than its capability bit.
        touch(1);
        assert_eq!(owner(), Some(socket.id));
        bridge.set_interactive(false);
        assert_eq!(owner(), None);
        bridge.set_interactive(true);
        touch(1);
        assert_eq!(owner(), None);
        touch(0);
        touch(1);
        assert_eq!(owner(), Some(socket.id));
        touch(0);
        bridge.interactive.store(false, Ordering::Release);
        bridge.camera_active.store(true, Ordering::Release);
        assert!(!bridge.status_snapshot().view_only);
        bridge.camera_active.store(false, Ordering::Release);
        assert!(bridge.try_routed(&[Control::Stow], false, route_id).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn native_overlay_blocks_the_grid_before_the_next_display_sample() {
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        bridge.commands.lock().unwrap().ready = true;
        assert!(bridge.accepts_native_touch());
        let id = Some(bridge.status_snapshot().route_id);
        let select = [Control::Button(0x0d, Duration::from_millis(55))];
        bridge.vise_overlay.store(true, Ordering::Release);
        assert!(!bridge.accepts_native_touch());
        assert!(bridge.try_routed(&select, false, id).is_err());
        assert!(bridge.try_enqueue(&[Control::Stow], false).is_err());
        assert!(bridge.pop_command().is_none());
        bridge.switch_route(Route::Protected);
        assert!(bridge.status_snapshot().view_only);
        bridge.vise_overlay.store(false, Ordering::Release);
        assert!(!bridge.accepts_native_touch());
        bridge.switch_route(Route::Native);
        assert!(bridge.accepts_native_touch());
        assert!(bridge.try_routed(&select, false, id).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn delayed_scoped_up_cannot_reopen_a_stowed_native_phone() {
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        bridge.commands.lock().unwrap().ready = true;
        let route = || bridge.status_snapshot().route_id;
        let up = [Control::Button(0x26, Duration::from_millis(55))];
        let shown = route();
        bridge.set_visible(false);
        let hidden = route();
        assert_ne!(shown, hidden);
        assert!(bridge.try_routed(&up, false, Some(shown)).is_err());
        assert!(bridge.try_routed(&up, false, Some(hidden)).is_err());
        assert!(bridge.pop_command().is_none());
        assert!(bridge.try_enqueue(&up, false).is_ok());
        assert_eq!(bridge.pop_command(), Some(Control::Open));
        bridge.set_visible(true);
        assert!(bridge.try_routed(&up, false, Some(shown)).is_err());
        assert!(bridge.try_routed(&up, false, Some(route())).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn home_back_grace_is_opt_in_and_only_follows_a_delivered_menu_back() {
        for (app, opt_in, pressed, expected) in [
            ("unlisted", true, true, true),
            ("vicenet", true, false, false),
            ("contractor", false, true, false),
            ("vicenet", true, true, true),
        ] {
            let bridge = native_phone();
            let _viewer = bridge.latest.subscribe();
            let screen = crate::phone_display::Display {
                id: 11,
                generation: 2,
                width: 690,
                height: 1206,
                readable: true,
            };
            bridge.switch_route(Route::Attached(screen));
            let publish = || assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
            let tick = || bridge.handset_event(Some(screen), Instant::now());
            publish();
            let challenge = tick().unwrap()["challenge"].clone();
            bridge.acknowledge_page(
                serde_json::from_value(json!({
                    "app":app, "target":screen.id, "challenge":challenge,
                    "revision":1, "open":true, "settle_home_back":opt_in
                }))
                .unwrap(),
            );
            publish();
            if pressed {
                let route = bridge.status_snapshot().route_id;
                assert!(
                    bridge
                        .try_routed(&[Control::Button(0x1b, Duration::ZERO)], false, Some(route))
                        .is_ok()
                );
                assert_eq!(tick().unwrap()["kind"], "back");
            }
            assert!(!bridge.switch_route(Route::Protected));
            assert_eq!(bridge.switch_route(Route::Native), expected, "{app}");
            assert!(!bridge.switch_route(Route::Native));
        }
    }

    #[cfg(unix)]
    #[test]
    fn delayed_select_cannot_answer_a_new_dialog_on_the_same_display() {
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        let socket = TouchSession::new(&bridge);
        let screen = crate::phone_display::Display {
            id: 11,
            generation: 2,
            width: 690,
            height: 1206,
            readable: true,
        };
        bridge.switch_route(Route::Attached(screen));
        let now = Instant::now();
        let tick = || bridge.handset_event(Some(screen), now);
        let publish = || assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        publish();
        let probe = tick().unwrap();
        let page = |revision| {
            bridge.acknowledge_page(
                serde_json::from_value(json!({
                    "app":"shop","target":screen.id,"challenge":probe["challenge"],
                    "revision":revision,"open":true
                }))
                .unwrap(),
            );
        };
        let route = || bridge.status_snapshot().route_id;
        let down = |id| TouchEvent {
            route_id: Some(id),
            x: Some(0.2),
            y: Some(0.4),
            down: Some(1),
            ..Default::default()
        };
        let select = [Control::Button(0x0d, Duration::from_millis(55))];
        page(1);
        let list = route();
        publish();
        assert!(bridge.try_routed(&select, false, Some(list)).is_ok());
        assert!(socket.send(down(list)).is_ok());
        page(1);
        assert_eq!(list, route());
        assert!(bridge.handset.lock().unwrap().touching());
        page(2);
        let dialog = route();
        assert_ne!(list, dialog);
        page(1);
        assert_eq!(dialog, route());
        assert!(socket.send(down(list)).is_err());
        assert!(bridge.try_routed(&select, false, Some(list)).is_err());
        // The client can already know the dialog route from status, but
        // the last published frame still shows the list.
        assert!(!bridge.status_snapshot().menu_touch);
        assert!(bridge.try_routed(&select, false, Some(dialog)).is_err());
        assert!(
            bridge
                .try_routed(&select.repeat(2), true, Some(dialog))
                .is_err()
        );
        assert!(bridge.try_routed(&select, true, None).is_err());
        assert!(socket.send(down(dialog)).is_err());
        assert!(
            socket
                .apply(Some(0.2), Some(0.4), Some(1), None, None, None)
                .is_err()
        );
        assert!(
            socket
                .send(TouchEvent {
                    wheel: Some(1),
                    route_id: Some(dialog),
                    ..Default::default()
                })
                .is_err()
        );
        assert!(!bridge.handset.lock().unwrap().touching());
        assert_eq!(tick().unwrap()["repaint"], true);
        page(2);
        assert!(tick().is_none());
        publish();
        assert!(bridge.status_snapshot().menu_touch);
        assert!(tick().is_none(), "stale sequence replayed on the dialog");
        assert!(bridge.try_routed(&select, false, Some(dialog)).is_ok());
        assert_eq!(tick().unwrap()["kind"], "accept");
        assert!(socket.send(down(dialog)).is_ok());
        assert!(bridge.handset.lock().unwrap().touching());
        assert!(
            bridge
                .try_button("B", Duration::from_millis(55), false, Some(dialog))
                .is_ok()
        );
        assert!(
            socket
                .send(TouchEvent {
                    down: Some(0),
                    ..down(dialog)
                })
                .is_ok()
        );
        let later = now + Duration::from_millis(60);
        assert_eq!(
            bridge.handset_event(Some(screen), later).unwrap()["kind"],
            "back"
        );
    }

    #[cfg(unix)]
    #[test]
    fn direct_back_can_wait_for_multiple_frames_without_retaining_input() {
        use crate::{cues::Cue, mirror::DIRECT};
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        let now = Instant::now();
        let direct = |stamp| Route::Direct {
            app: 4,
            screen: 7,
            stamp,
            landscape: false,
            ticket: 0,
        };
        let managed = Route::Managed {
            app: 4,
            screen: 7,
            landscape: false,
            ticket: 0,
        };
        let id = DIRECT | 21;
        bridge.switch_route(direct(21));
        let lock = || bridge.handset.lock().unwrap();
        lock().refresh_provider(Some((id, false)), now);
        assert!(lock().buttons(&[Control::Button(0x1b, Duration::from_millis(42))], false));
        assert_eq!(lock().poll_provider(id, false, now), 6);
        let gap = now + Duration::from_millis(35);
        let pending = || bridge.wait_for_paint(direct(21), managed, gap).unwrap();
        assert!(
            bridge
                .wait_for_paint(direct(21), Route::Overlay, gap)
                .is_none()
        );
        assert!(bridge.wait_for_paint(direct(22), managed, gap).is_none());
        for other in [
            direct(21),
            direct(23),
            Route::Protected,
            Route::Native,
            Route::Direct {
                app: 5,
                screen: 7,
                stamp: 22,
                landscape: false,
                ticket: 0,
            },
            Route::Direct {
                app: 4,
                screen: 8,
                stamp: 22,
                landscape: false,
                ticket: 0,
            },
            Route::Direct {
                app: 4,
                screen: 7,
                stamp: 22,
                landscape: true,
                ticket: 0,
            },
        ] {
            assert_eq!(pending().finish(other, None, gap), None);
        }
        assert_eq!(
            pending().finish(direct(22), None, now + Duration::from_millis(251)),
            None
        );
        let receipt = pending();
        bridge.switch_route(Route::Protected);
        assert_eq!(lock().poll_provider(id, false, gap), 0);
        assert!(lock().provider_cue(id, gap).is_none());
        for ms in [50, 100, 200] {
            assert!(receipt.waiting_for_paint(managed, now + Duration::from_millis(ms)));
        }
        assert!(!receipt.waiting_for_paint(Route::Native, gap));
        assert!(!receipt.waiting_for_paint(Route::Overlay, gap));
        assert!(!receipt.waiting_for_paint(managed, now + Duration::from_millis(251)));
        assert_eq!(
            receipt.finish(direct(22), None, gap),
            Some((Cue::Back, None))
        );
    }

    #[cfg(unix)]
    #[test]
    fn registered_exit_only_confirms_a_recent_back_to_the_native_phone() {
        use crate::{cues::Cue, mirror::DIRECT};
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        let route = Route::Direct {
            app: 4,
            screen: 7,
            stamp: 21,
            landscape: false,
            ticket: 0,
        };
        let generation = DIRECT | 21;
        let now = Instant::now();
        let lock = || bridge.handset.lock().unwrap();
        let exit = |to, at| bridge.provider_feedback(route, to, None, at);
        for (key, action, cue) in [(0x0d, 7, None), (0x1b, 6, Some((Cue::Back, None)))] {
            bridge.switch_route(route);
            lock().refresh_provider(Some((generation, false)), now);
            assert!(lock().buttons(&[Control::Button(key, Duration::from_millis(42))], false));
            assert_eq!(exit(Route::Native, now), None);
            assert_eq!(lock().poll_registered(generation, 4, false, now), action);
            assert_eq!(exit(Route::Protected, now), None);
            assert_eq!(exit(Route::Overlay, now), None);
            assert_eq!(exit(Route::Native, now + Duration::from_millis(251)), None);
            assert_eq!(exit(Route::Native, now), cue);
            lock().reject_feedback(generation);
            assert_eq!(exit(Route::Native, now), None);
        }
    }

    #[cfg(unix)]
    #[test]
    fn provider_touch_waits_for_a_new_layout_from_the_same_owner() {
        use crate::cues::Cue;
        let direct = |app, screen, stamp, landscape| Route::Direct {
            app,
            screen,
            stamp,
            landscape,
            ticket: 0,
        };
        for registered in [false, true] {
            let bridge = native_phone();
            let _viewer = bridge.latest.subscribe();
            let mut sounds = bridge.sounds.subscribe();
            let first = TouchSession::new(&bridge);
            let other = TouchSession::new(&bridge);
            let route = |stamp| {
                if registered {
                    direct(4, 7, stamp, false)
                } else {
                    Route::Provider(stamp)
                }
            };
            let id = if registered {
                crate::mirror::DIRECT | 21
            } else {
                21
            };
            bridge.switch_route(route(21));
            let now = Instant::now();
            let lock = || bridge.handset.lock().unwrap();
            lock().refresh_provider(Some((id, false)), now);
            assert_eq!(bridge.status_json()["confirm_touch"], false);
            assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
            assert_eq!(bridge.status_json()["confirm_touch"], true);
            let route_id = Some(bridge.status_snapshot().route_id);
            for down in [1, 0] {
                let Json(accepted) = first
                    .send(TouchEvent {
                        x: Some(0.25),
                        y: Some(0.56),
                        down: Some(down),
                        route_id,
                        ..Default::default()
                    })
                    .unwrap();
                assert_eq!(accepted["menu_touch"], true);
            }
            assert!(sounds.try_recv().is_err());
            if registered {
                assert_eq!(lock().poll_registered(id, 4, false, now) & 255, 1);
                let ticket = lock().claim_registered(4, (128 << 32) | 573, now);
                assert_ne!(ticket, 0);
                assert!(!lock().resolve_registered(5, ticket, Some(Cue::Move), now));
                assert!(!lock().resolve_registered(4, ticket + 1, Some(Cue::Move), now));
                assert!(lock().resolve_registered(4, ticket, Some(Cue::Back), now));
                assert!(!lock().resolve_registered(4, ticket, Some(Cue::Move), now));
            } else {
                assert_eq!(lock().poll_provider(id, false, now) & 255, 1);
            }
            assert!(sounds.try_recv().is_err());
            let next = |to, prev| bridge.provider_feedback(route(21), to, prev, now);
            assert!(next(route(21), Some(id)).is_none());
            // A painted Back button can also exit directly to the grid.
            assert_eq!(next(Route::Native, Some(id)).is_some(), registered);
            assert!(next(Route::Protected, Some(id)).is_none());
            if registered {
                for to in [
                    direct(5, 7, 22, false),
                    direct(4, 8, 22, false),
                    direct(4, 7, 22, true),
                    Route::Provider(22),
                ] {
                    assert!(next(to, Some(id)).is_none());
                }
            } else {
                assert!(next(route(22), None).is_none());
                assert!(next(route(22), Some(id + 1)).is_none());
            }
            if !registered {
                let pending = || {
                    bridge
                        .wait_for_paint(route(21), Route::Native, now)
                        .unwrap()
                };
                assert_eq!(pending().finish(route(22), None, now), None);
                assert_eq!(pending().finish(route(22), Some(id + 1), now), None);
                assert_eq!(pending().finish(route(21), Some(id), now), None);
                assert_eq!(
                    pending().finish(route(22), Some(id), now),
                    next(route(22), Some(id))
                );
            }
            let (cue, socket) = next(route(22), Some(id)).unwrap();
            assert_eq!(cue, if registered { Cue::Back } else { Cue::Select });
            bridge.switch_route(route(22));
            assert_eq!(bridge.status_json()["confirm_touch"], false);
            bridge.phone_sound_to(cue, socket);
            let sound = sounds.try_recv().unwrap();
            let read = |s: &TouchSession<'_>| {
                serde_json::from_str::<Value>(&s.sound_message(sound).unwrap()).unwrap()
            };
            assert_eq!(read(&first)["confirmed_touch"], true);
            assert_eq!(
                read(&other)["cue"],
                if registered { "back" } else { "select" }
            );
            assert!(read(&other).get("confirmed_touch").is_none());
            assert!(sounds.try_recv().is_err());
            assert!(next(route(22), Some(id)).is_none());
        }
    }

    #[cfg(unix)]
    #[test]
    fn attached_call_yields_only_video_and_discards_a_queued_search() {
        let b = native_phone();
        let viewer = b.latest.subscribe();
        let session = TouchSession::new(&b);
        let screen = crate::phone_display::Display {
            id: 11,
            generation: 2,
            width: 690,
            height: 1206,
            readable: true,
        };
        let tick = || b.handset_event(Some(screen), Instant::now());
        let publish = || assert!(b.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        b.switch_route(Route::Attached(screen));
        publish();
        let probe = tick().unwrap();
        b.acknowledge_page(
            serde_json::from_value(json!({
                "app":"palmshift_rt","target":11,"challenge":probe["challenge"],"revision":1,
                "open":true,"action_receipts":true,
                "catalog_search":{"left":45,"top":145,"right":955,"bottom":220}
            }))
            .unwrap(),
        );
        publish();
        let old = b.status_snapshot().route_id;
        assert!(
            session
                .catalog_search(Some(old), Some("COMET".into()))
                .is_ok()
        );
        b.calls.report(
            &json!({"owner":43,"name":"Harbor","phase":"ringing","revision":1}).to_string(),
            &b.notices,
            Instant::now(),
        );
        let yield_requested = || b.status_json()["call_handoff"] == true;
        assert!(!yield_requested(), "input must retire first");
        b.protect_call(true);
        assert!(yield_requested());
        let protected = b.status_json();
        assert!(protected["phone_call"].is_null());
        assert!(protected["catalog_search"].is_null());
        assert_eq!(protected["view_only"], true);
        assert_ne!(b.status_snapshot().route_id, old);
        assert!(
            session
                .catalog_search(Some(old), Some("LATE".into()))
                .is_err()
        );
        publish();
        assert!(tick().is_none());
        let other = b.latest.subscribe();
        assert!(!yield_requested());
        drop(other);
        b.vise_overlay.store(true, Ordering::Release);
        assert!(!yield_requested());
        b.vise_overlay.store(false, Ordering::Release);
        for blocked in [
            Route::Protected,
            Route::Layer,
            Route::Attached(crate::phone_display::Display {
                readable: false,
                ..screen
            }),
        ] {
            b.switch_route(blocked);
            assert!(!yield_requested());
        }
        b.switch_route(Route::Attached(screen));
        assert!(yield_requested());
        drop(viewer);
        assert!(
            b.status_json()["phone_call"].is_null(),
            "attachment is still active"
        );
        b.switch_route(Route::Native);
        assert_eq!(b.status_json()["phone_call"]["phase"], "ringing");
        b.protect_call(false);
        assert!(tick().is_none());
        assert_eq!(b.pop_command(), None);
    }

    #[cfg(unix)]
    #[test]
    fn catalog_search_is_one_scoped_edit_and_never_a_game_button() {
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        let phone = TouchSession::new(&bridge);
        let screen = crate::phone_display::Display {
            id: 11,
            generation: 2,
            width: 690,
            height: 1206,
            readable: true,
        };
        let publish = || assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        bridge.switch_route(Route::Attached(screen));
        publish();
        let tick = || bridge.handset_event(Some(screen), Instant::now());
        let probe = tick().unwrap();
        let page = |revision: u32, right: u16| {
            bridge.acknowledge_page(
                serde_json::from_value(json!({
                    "app":"shop","target":11,"challenge":probe["challenge"],"revision":revision,
                    "open":true,"action_receipts":true,
                    "catalog_search":{"left":40,"top":120,"right":right,"bottom":235}
                }))
                .unwrap(),
            );
        };
        page(1, 10);
        publish();
        assert!(bridge.status_json().get("catalog_search").is_none());
        page(2, 950);
        let route = Some(bridge.status_snapshot().route_id);
        let send = |r, v: &str| phone.catalog_search(r, Some(v.into())).is_ok();
        assert!(!send(route, "NO PICTURE"));
        publish();
        assert_eq!(bridge.status_json()["catalog_search"]["top"], 120);
        assert!(!send(None, "ABC"));
        for invalid in ["a b", "BAD!", "A\nB", "©", "123456789012345678901"] {
            assert!(!send(route, invalid));
        }
        assert!(send(route, "COMET S2"));
        assert!(!send(route, "REPEAT"));
        let event = tick().unwrap();
        assert_eq!(event["kind"], "catalog_search");
        assert_eq!(event["query"], "COMET S2");
        assert_eq!(event["revision"], 2);
        assert_eq!(bridge.pop_command(), None);
        assert!(send(route, "BEFORE"));
        page(3, 950);
        publish();
        assert!(!send(route, "LATE"));
        assert!(tick().is_none_or(|v| v["kind"] == "probe"));
        let current = Some(bridge.status_snapshot().route_id);
        assert!(send(current, ""));
        drop(phone);
        assert!(tick().is_none_or(|v| v["kind"] == "probe"));
        assert!(
            TouchSession::new(&bridge)
                .catalog_search(current, Some("RECONNECTED".into()))
                .is_ok()
        );
        assert_eq!(bridge.pop_command(), None);
    }

    #[cfg(unix)]
    #[test]
    fn confirmed_touch_follows_the_visible_page_and_originating_socket() {
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        let mut sounds = bridge.sounds.subscribe();
        let first = TouchSession::new(&bridge);
        let other = TouchSession::new(&bridge);
        let screen = crate::phone_display::Display {
            id: 11,
            generation: 2,
            width: 690,
            height: 1206,
            readable: true,
        };
        let publish = || assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        bridge.switch_route(Route::Attached(screen));
        publish();
        let tick = || bridge.handset_event(Some(screen), Instant::now()).unwrap();
        let probe = tick();
        let page = |receipts| {
            bridge.acknowledge_page(
                serde_json::from_value(json!({
                    "app":"shop","target":11,"challenge":probe["challenge"],
                    "revision":1,"open":true,"action_receipts":receipts
                }))
                .unwrap(),
            )
        };
        page(false);
        publish();
        assert_eq!(bridge.status_json()["confirm_touch"], false);
        page(true);
        assert_eq!(bridge.status_json()["confirm_touch"], false);
        publish();
        assert_eq!(bridge.status_json()["confirm_touch"], true);
        let route_id = Some(bridge.status_snapshot().route_id);
        for down in [1, 0] {
            let _ = first
                .send(TouchEvent {
                    x: Some(0.5),
                    y: Some(0.5),
                    down: Some(down),
                    wheel: None,
                    cancel: None,
                    held_ms: None,
                    route_id,
                })
                .unwrap();
        }
        // Another viewer can take the pointer while the first tap is queued.
        let _ = other
            .send(TouchEvent {
                x: Some(0.3),
                y: Some(0.6),
                down: Some(1),
                wheel: None,
                cancel: None,
                held_ms: None,
                route_id,
            })
            .unwrap();
        let tap = tick();
        assert_eq!(tap["kind"], "tap");
        assert!(sounds.try_recv().is_err());
        let confirm = |seq| {
            bridge.confirm_menu(|menu| {
                menu.confirm_dispatch(
                    11,
                    probe["challenge"].as_u64().unwrap() as u32,
                    1,
                    seq,
                    Instant::now(),
                )
            })
        };
        let seq = tap["seq"].as_u64().unwrap() as u32;
        assert!(!confirm(seq + 1));
        assert!(confirm(seq));
        assert!(!confirm(seq));
        let sound = sounds.try_recv().unwrap();
        let message = |s: &TouchSession<'_>| {
            serde_json::from_str::<Value>(&s.sound_message(sound).unwrap()).unwrap()
        };
        assert_eq!(message(&first)["confirmed_touch"], true);
        assert_eq!(message(&other)["cue"], "select");
        assert!(message(&other).get("confirmed_touch").is_none());
        assert!(sounds.try_recv().is_err());

        // A button already has local feedback. It cannot inherit the tap.
        let mut menu = bridge.handset.lock().unwrap();
        assert!(menu.buttons(&[Control::Button(0x1b, Duration::ZERO)], true));
        let back = menu
            .tick(Some(screen), Instant::now() + Duration::from_millis(47))
            .unwrap();
        drop(menu);
        assert_eq!(back["kind"], "back");
        assert!(confirm(back["seq"].as_u64().unwrap() as u32));
        let sound = sounds.try_recv().unwrap();
        assert!(
            !first
                .sound_message(sound)
                .unwrap()
                .contains("confirmed_touch")
        );
        assert!(
            !other
                .sound_message(sound)
                .unwrap()
                .contains("confirmed_touch")
        );
    }

    #[cfg(unix)]
    #[test]
    fn swipe_pages_status_follows_the_visible_vise_page() {
        let bridge = native_phone();
        let viewer = bridge.latest.subscribe();
        let mut updates = bridge.status_tx.subscribe();
        let screen = crate::phone_display::Display {
            id: 11,
            generation: 2,
            width: 690,
            height: 1206,
            readable: true,
        };
        let publish = || assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        let paging = || bridge.status_json()["swipe_pages"].as_bool().unwrap();
        assert!(!paging());
        bridge.switch_route(Route::Attached(screen));
        publish();
        let probe = || bridge.handset_event(Some(screen), Instant::now()).unwrap();
        let page = |probe: &Value, app, pages| {
            serde_json::from_value(json!({
                "app":app,"target":screen.id,"challenge":probe["challenge"],
                "revision":1,"open":true,"swipe_pages":pages
            }))
            .unwrap()
        };
        let first = probe();
        bridge.acknowledge_page(page(&first, "shop", true));
        assert!(!paging(), "still showing the previous route");
        publish();
        bridge.notify_status();
        assert!(updates.borrow_and_update().swipe_pages && paging());
        assert!(!bridge.status_snapshot().tap_select);
        let route = bridge.status_snapshot().route_id;
        for flag in [
            &bridge.camera_active,
            &bridge.cell_cam_active,
            &bridge.stow_active,
        ] {
            flag.store(true, Ordering::Release);
            assert!(!paging());
            flag.store(false, Ordering::Release);
        }
        bridge.window_focused.store(false, Ordering::Release);
        assert!(!paging());
        bridge.window_focused.store(true, Ordering::Release);
        drop(viewer);
        assert!(!paging());
        let _viewer = bridge.latest.subscribe();
        assert!(paging());

        // A change in swipe semantics alone retires the displayed route.
        bridge.acknowledge_page(page(&first, "shop", false));
        assert_ne!(bridge.status_snapshot().route_id, route);
        publish();
        assert!(!paging() && bridge.status_snapshot().menu_touch);
        bridge.acknowledge_page(page(&first, "shop", true));
        publish();
        bridge.notify_status();
        assert!(updates.borrow_and_update().swipe_pages);
        // Age the same acknowledgement without changing its frame or route.
        let past = Instant::now() - Duration::from_secs(1);
        let mut menu = bridge.handset.lock().unwrap();
        assert!(!menu.acknowledge(page(&first, "shop", true), past));
        drop(menu);
        bridge.notify_status();
        assert!(!updates.borrow_and_update().swipe_pages && !paging());

        let next = probe();
        bridge.acknowledge_page(page(&next, "shop", true));
        publish();
        assert!(paging());
        bridge.acknowledge_page(page(&next, "other", true));
        publish();
        assert!(!paging(), "two apps claimed the same display");
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn back_only_requires_a_current_frame_and_explicit_scoped_back() {
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        let socket = TouchSession::new(&bridge);
        let screen = crate::phone_display::Display {
            id: 11,
            generation: 2,
            width: 690,
            height: 1206,
            readable: true,
        };
        let now = Instant::now();
        let tick = || bridge.handset_event(Some(screen), now);
        let publish = || assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        bridge.switch_route(Route::Attached(screen));
        publish();
        let probe = tick().unwrap();
        let page = |startup| {
            bridge.acknowledge_page(
                serde_json::from_value(json!({
                    "app":"shop","target":screen.id,"challenge":probe["challenge"],
                    "revision":1,"open":true,"tap_select":true,"swipe_pages":true,"back_only":startup
                }))
                .unwrap(),
            );
            bridge.status_snapshot().route_id
        };
        let back = [Control::Button(0x1b, Duration::ZERO)];
        let menu = page(false);
        publish();
        assert!(bridge.status_snapshot().tap_select);
        let _ = socket
            .apply(Some(0.2), Some(0.4), Some(1), Some(1), None, None)
            .unwrap();
        let startup = page(true);
        assert_ne!(startup, menu);
        assert!(!bridge.status_snapshot().back_only);
        assert!(bridge.try_routed(&back, false, Some(startup)).is_err());
        assert_eq!(tick().unwrap()["repaint"], true);
        publish();
        let status = bridge.status_json();
        assert_eq!(status["back_only"], true);
        assert_eq!(status["menu_touch"], true);
        assert_eq!(status["touch"], true);
        assert_eq!(status["tap_select"], false);
        assert_eq!(status["swipe_pages"], false);
        assert_eq!(status["view_only"], false);
        assert!(bridge.try_routed(&back, false, Some(menu)).is_err());
        assert!(bridge.try_routed(&back, false, None).is_err());
        // The previous contact may finish, but it cannot activate startup.
        assert_eq!(
            socket
                .apply(Some(0.2), Some(0.4), Some(0), None, None, None)
                .unwrap()
                .0["touch"],
            false
        );
        assert!(bridge.pointer.lock().unwrap().interrupted.is_none());
        for event in [
            TouchEvent {
                x: Some(0.2),
                y: Some(0.4),
                down: Some(1),
                ..Default::default()
            },
            TouchEvent {
                x: Some(0.2),
                y: Some(0.4),
                down: Some(0),
                ..Default::default()
            },
            TouchEvent {
                wheel: Some(-1),
                ..Default::default()
            },
        ] {
            assert!(matches!(
                socket.send(TouchEvent {
                    route_id: Some(startup),
                    ..event
                }),
                Err(CommandError(_, "phone_app_back_only"))
            ));
        }
        assert!(bridge.pointer.lock().unwrap().owner.is_none());
        assert!(
            socket
                .send(TouchEvent {
                    route_id: Some(startup),
                    down: Some(0),
                    cancel: Some(1),
                    ..Default::default()
                })
                .is_ok()
        );
        let request = |key| {
            Query(
                serde_json::from_value(json!({
                    "t":bridge.config.read().unwrap().token,"pin":bridge.config.read().unwrap().pin,"route_id":startup,
                    "btn":key,"keys":key,"replace":1
                }))
                .unwrap(),
            )
        };
        assert_eq!(
            input_seq(State(bridge.clone()), HeaderMap::new(), request("B"))
                .await
                .status(),
            StatusCode::CONFLICT
        );
        assert_eq!(
            input(State(bridge.clone()), HeaderMap::new(), request("A"))
                .await
                .status(),
            StatusCode::CONFLICT
        );
        assert!(tick().is_none());
        assert_eq!(
            input(State(bridge.clone()), HeaderMap::new(), request("B"))
                .await
                .status(),
            StatusCode::OK
        );
        assert_eq!(page(true), startup);
        assert_eq!(tick().unwrap()["kind"], "back");
        assert!(bridge.pop_command().is_none());
        let active = page(false);
        assert_ne!(active, startup);
        publish();
        assert!(!bridge.status_snapshot().back_only);
        assert!(bridge.status_snapshot().tap_select);
        assert!(bridge.status_snapshot().swipe_pages);
        assert!(bridge.try_routed(&back, false, Some(startup)).is_err());
        assert!(bridge.try_sequence(&back, false, Some(active)).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn fresh_vise_owner_prompts_one_repaint_and_waits_for_its_captured_route() {
        use crate::{LatestRgba, RGBA_BYTES};
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        let screen = crate::phone_display::Display {
            id: 11,
            generation: 7,
            width: 690,
            height: 1206,
            readable: true,
        };
        bridge.switch_route(Route::Attached(screen));
        let mailbox = LatestRgba::with_route(bridge.capture_route());
        let pixels = vec![7; screen.width as usize * screen.height as usize * 4];
        let mut frame = vec![0; RGBA_BYTES];
        let now = Instant::now();
        let tick = || bridge.handset_event(Some(screen), now);
        let first = bridge.status_snapshot().route_id;
        let publish = |stamp: crate::FrameStamp| {
            bridge.publish_if(&[0xff, 0xd8, 0xff, 0xd9], stamp.route, || {
                mailbox.current(stamp)
            })
        };
        assert_eq!(tick().unwrap()["kind"], "repaint");
        mailbox.publish_on_route(&pixels, screen.generation, 690, 1206, first, false);
        mailbox.update_display(Some(screen.generation), 60, now - Duration::from_secs(1));
        let (_, opening) = mailbox.take_into(&mut frame, Duration::ZERO).unwrap();
        assert!(publish(opening));
        let probe = tick().unwrap();
        assert_eq!(probe["kind"], "probe");
        let report = || {
            bridge.acknowledge_page(
                serde_json::from_value(json!({
                    "app":"shop","target":screen.id,"challenge":probe["challenge"],
                    "revision":1,"open":true
                }))
                .unwrap(),
            );
        };
        report();
        let active = bridge.status_snapshot().route_id;
        assert_ne!(first, active);
        assert!(!publish(opening));
        assert_eq!(tick().unwrap()["repaint"], true);
        report();
        let press = [Control::Button(0x0d, Duration::ZERO)];
        // Exercise the dequeue guard independently of HTTP/WS admission.
        assert!(bridge.handset.lock().unwrap().buttons(&press, true));
        assert!(tick().is_none());
        mailbox.publish_on_route(&pixels, screen.generation, 690, 1206, first, true);
        assert!(mailbox.take_into(&mut frame, Duration::ZERO).is_none());
        assert!(!bridge.status_snapshot().menu_touch);
        // No intervening game tick. Only a new capture on the bound GPU
        // image may release the page, and only after the JPEG is published.
        mailbox.publish_on_route(&pixels, screen.generation, 690, 1206, active, true);
        assert!(!bridge.status_snapshot().menu_touch);
        assert!(bridge.try_routed(&press, true, Some(active)).is_err());
        let (_, fresh) = mailbox.take_into(&mut frame, Duration::ZERO).unwrap();
        assert!(publish(fresh));
        assert!(bridge.status_snapshot().menu_touch);
        assert!(tick().is_none());
        assert!(bridge.try_routed(&press, true, Some(active)).is_ok());
        let event = tick().unwrap();
        assert_eq!(event["kind"], "accept");
        assert_eq!(event["seq"], 1);
    }

    #[cfg(unix)]
    #[test]
    fn ignored_socket_press_is_local_to_one_contact_and_route() {
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        let socket = TouchSession::new(&bridge);
        let open = |page| {
            bridge.switch_route(Route::Provider(page));
            assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
            Some(bridge.status_snapshot().route_id)
        };
        let renew = |page| {
            bridge
                .handset
                .lock()
                .unwrap()
                .refresh_provider(Some((page, false)), Instant::now())
        };
        let down = |route_id| TouchEvent {
            route_id,
            x: Some(0.2),
            y: Some(0.3),
            down: Some(1),
            ..Default::default()
        };
        let cancel = |route_id| TouchEvent {
            route_id,
            down: Some(0),
            cancel: Some(1),
            ..Default::default()
        };
        let owner = || bridge.pointer.lock().unwrap().owner;
        let first = open(1);
        assert_eq!(socket.send(down(first)).unwrap().0["touch"], false);
        // HTTP clients see touch:false and already retire the failed press.
        assert_eq!(
            apply_touch(&bridge, None, down(first)).unwrap().0["touch"],
            false
        );
        renew(1);
        assert_eq!(
            apply_touch(&bridge, None, down(first)).unwrap().0["touch"],
            true
        );
        assert_eq!(socket.send(down(first)).unwrap().0["touch"], false);
        assert!(socket.send(cancel(first)).is_ok());
        assert_eq!(owner(), Some(HTTP_TOUCH));
        assert!(apply_touch(&bridge, None, cancel(first)).is_ok());
        assert_eq!(socket.send(down(first)).unwrap().0["touch"], true);
        assert_eq!(owner(), Some(socket.id));
        assert!(socket.send(cancel(first)).is_ok());

        let old = open(2);
        assert_eq!(socket.send(down(old)).unwrap().0["touch"], false);
        let current = open(3);
        renew(3);
        assert!(matches!(
            socket.send(down(old)),
            Err(CommandError(_, "stale_route"))
        ));
        assert_eq!(socket.send(down(current)).unwrap().0["touch"], true);
        assert!(socket.send(cancel(old)).is_ok());
        assert_eq!(owner(), Some(socket.id));
        assert!(bridge.handset.lock().unwrap().touching());
        assert!(socket.send(cancel(current)).is_ok());
        assert_eq!(owner(), None);
    }

    #[cfg(unix)]
    #[test]
    fn private_surface_never_accepts_unscoped_or_previous_page_input() {
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        let socket = TouchSession::new(&bridge);
        let select = [Control::Button(0x0d, Duration::ZERO)];
        let touch = |route_id| TouchEvent {
            route_id,
            x: Some(0.3),
            y: Some(0.75),
            down: Some(1),
            ..Default::default()
        };
        let mut old = None;
        for page in 1..=2 {
            bridge.switch_route(Route::Provider(page));
            assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
            bridge
                .handset
                .lock()
                .unwrap()
                .refresh_provider(Some((page, false)), Instant::now());
            assert!(!bridge.status_snapshot().swipe_pages);
            assert!(bridge.try_routed(&select, false, old).is_err());
            assert!(socket.send(touch(old)).is_err());
            let id = Some(bridge.status_snapshot().route_id);
            assert!(socket.send(touch(id)).is_ok());
            assert!(bridge.try_routed(&select, false, id).is_ok());
            old = id;
        }
        bridge.switch_route(Route::Native);
        assert!(bridge.pop_command().is_none());
    }

    #[tokio::test]
    async fn delayed_vise_requests_cannot_act_on_a_different_app_or_cancel_a_new_touch() {
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        let socket = TouchSession::new(&bridge);
        let active = || bridge.status_snapshot().route_id;
        let event = |id, down| TouchEvent {
            route_id: Some(id),
            x: Some(0.2),
            y: Some(0.3),
            down: Some(down),
            ..Default::default()
        };
        let select = [Control::Button(0x0d, Duration::from_millis(55))];
        let screen = crate::phone_display::Display {
            id: 11,
            generation: 2,
            width: 690,
            height: 1206,
            readable: true,
        };
        let native = active();
        assert!(native > 0);
        assert_eq!(bridge.status_json()["scoped_input"], true);
        bridge.switch_route(Route::Attached(screen));
        bridge.handset.lock().unwrap().test_page(screen, 1);
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        let old = active();
        assert!(socket.send(event(native, 1)).is_err());
        assert!(bridge.try_routed(&select, false, Some(native)).is_err());
        assert!(socket.send(event(old, 1)).is_ok());
        bridge.switch_route(Route::Attached(screen));
        bridge.handset.lock().unwrap().test_page(screen, 2);
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        for d in [1, 0] {
            assert!(matches!(
                socket.send(event(old, d)),
                Err(CommandError(StatusCode::CONFLICT, "stale_route"))
            ));
        }
        assert!(bridge.try_routed(&select, true, Some(old)).is_err());
        let cancel_old = || TouchEvent {
            cancel: Some(1),
            ..event(old, 0)
        };
        assert!(socket.send(cancel_old()).is_ok());
        let wheel = TouchEvent {
            wheel: Some(1),
            route_id: Some(active()),
            ..Default::default()
        };
        assert_eq!(socket.send(wheel).unwrap().0["menu_touch"], true);
        assert!(socket.send(event(active(), 1)).is_ok());
        assert!(socket.send(cancel_old()).is_ok());
        assert!(bridge.handset.lock().unwrap().touching());
        let current = active();
        bridge.switch_route(Route::Native);
        bridge.commands.lock().unwrap().ready = true;
        assert!(bridge.try_routed(&select, false, Some(current)).is_err());
        assert!(bridge.pop_command().is_none());
        assert!(socket.send(event(active(), 1)).is_ok());
        let request: Request = serde_json::from_value(json!({
            "t":bridge.config.read().unwrap().token,"pin":bridge.config.read().unwrap().pin,
            "route_id":current,"wheel":1
        }))
        .unwrap();
        assert_eq!(
            touch(State(bridge.clone()), HeaderMap::new(), Query(request))
                .await
                .status(),
            StatusCode::CONFLICT
        );
        assert_eq!(bridge.pointer.lock().unwrap().owner, Some(socket.id));
        assert!(bridge.try_routed(&select, false, Some(active())).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn a_held_contact_cannot_activate_the_next_page_or_the_native_grid() {
        let bridge = native_phone();
        let viewer = bridge.latest.subscribe();
        let socket = TouchSession::new(&bridge);
        let point = |down| {
            socket
                .apply(Some(0.25), Some(0.33), Some(down), None, None, None)
                .unwrap()
                .0
        };
        let screen = crate::phone_display::Display {
            id: 9,
            generation: 3,
            width: 690,
            height: 1206,
            readable: true,
        };
        let page = |revision| bridge.handset.lock().unwrap().test_page(screen, revision);
        bridge.switch_route(Route::Attached(screen));
        page(1);
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        assert!(bridge.status_snapshot().menu_touch);
        assert!(bridge.command(Control::Stow).status() == StatusCode::CONFLICT);
        assert_eq!(point(1)["menu_touch"], true);
        page(2);
        assert_eq!(point(1)["touch"], false);
        assert_eq!(point(0)["touch"], false);
        assert_eq!(point(1)["menu_touch"], true);
        bridge.switch_route(Route::Native);
        assert_eq!(point(1)["touch"], false);
        assert_eq!(point(0)["touch"], false);
        assert_eq!(bridge.pointer.lock().unwrap().owner, None);
        point(1);
        assert_eq!(bridge.pointer.lock().unwrap().owner, Some(socket.id));
        let _ = socket
            .apply(None, None, Some(0), None, Some(1), None)
            .unwrap();
        bridge.switch_route(Route::Attached(screen));
        page(3);
        drop(viewer);
        assert!(!bridge.status_snapshot().menu_touch);
        assert_eq!(point(1)["touch"], false);
        assert!(bridge.pop_command().is_none());
    }

    #[test]
    fn pointer_and_wheel_require_a_focused_native_phone_with_a_viewer() {
        let bridge = native_phone();
        let old = TouchSession::new(&bridge);
        let current = TouchSession::new(&bridge);
        let press = || current.apply(Some(0.2), Some(0.5), Some(1), Some(2), None, None);
        let wheel = || old.apply(None, None, None, Some(1), None, None);
        assert!(press().is_ok());
        assert_eq!(bridge.pointer.lock().unwrap().owner, None);
        let viewer = bridge.latest.subscribe();
        assert!(press().is_ok());
        assert_eq!(bridge.pointer.lock().unwrap().owner, Some(current.id));
        // A stale socket is rejected only if the wheel would otherwise be
        // routed. Inactive events must be ignored before touching ownership.
        assert!(matches!(wheel(), Err(CommandError(_, "stale_touch"))));
        for (flag, blocked) in [
            (&bridge.ready, false),
            (&*bridge.visible, false),
            (&bridge.interactive, false),
            (&bridge.window_focused, false),
            (&bridge.app_screen, true),
            (&bridge.camera_active, true),
            (&bridge.stow_active, true),
        ] {
            flag.store(blocked, Ordering::Release);
            assert!(wheel().is_ok());
            assert!(
                current
                    .apply(None, None, Some(0), None, Some(1), None)
                    .is_ok()
            );
            assert!(press().is_ok());
            assert_eq!(bridge.pointer.lock().unwrap().owner, None);
            flag.store(!blocked, Ordering::Release);
            assert!(press().is_ok());
            assert_eq!(bridge.pointer.lock().unwrap().owner, Some(current.id));
        }
        drop(viewer);
        assert!(wheel().is_ok());
    }

    #[test]
    fn app_page_does_not_send_raw_taps_to_the_hidden_grid() {
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        let socket = TouchSession::new(&bridge);
        bridge.app_screen.store(true, Ordering::Relaxed);
        assert!(!bridge.status_snapshot().touch);
        assert!(
            socket
                .apply(Some(0.5), Some(0.5), Some(1), None, None, None)
                .is_ok()
        );
        assert!(bridge.pointer.lock().unwrap().owner.is_none());
        bridge.app_screen.store(false, Ordering::Relaxed);
        assert!(
            socket
                .apply(Some(0.5), Some(0.5), Some(1), None, None, None)
                .is_ok()
        );
        assert_eq!(bridge.pointer.lock().unwrap().owner, Some(socket.id));
    }

    #[test]
    fn websocket_disconnect_only_cancels_its_own_unfinished_touch() {
        let bridge = native_phone();
        let _viewer = bridge.latest.subscribe();
        let old = TouchSession::new(&bridge);
        let current = TouchSession::new(&bridge);
        let owner = || bridge.pointer.lock().unwrap().owner;
        let press = |session: &TouchSession<'_>| {
            session.apply(Some(0.2), Some(0.5), Some(1), None, None, None)
        };
        assert!(press(&old).is_ok());
        assert_eq!(owner(), Some(old.id));
        assert!(press(&current).is_ok());
        assert!(
            old.apply(Some(0.2), Some(0.5), Some(0), None, None, None)
                .is_err()
        );
        assert!(press(&old).is_err());
        assert!(
            old.apply(Some(0.2), Some(0.5), Some(0), None, Some(1), None)
                .is_ok()
        );
        assert_eq!(owner(), Some(current.id));
        drop(old);
        assert_eq!(owner(), Some(current.id));
        drop(current);
        assert_eq!(owner(), None);

        let next = TouchSession::new(&bridge);
        assert!(press(&next).is_ok());
        assert!(
            apply_touch(
                &bridge,
                None,
                TouchEvent {
                    x: Some(0.2),
                    y: Some(0.6),
                    down: Some(1),
                    ..Default::default()
                }
            )
            .is_ok()
        );
        drop(next);
        assert_eq!(owner(), Some(0));
        assert!(
            apply_touch(
                &bridge,
                None,
                TouchEvent {
                    x: Some(0.2),
                    y: Some(0.6),
                    down: Some(0),
                    ..Default::default()
                }
            )
            .is_ok()
        );
        assert_eq!(owner(), None);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn http_touch_ends_on_cancel_or_last_viewer_and_leaves_ws_alone() {
        let bridge = native_phone();
        let request = || {
            Query(
                serde_json::from_value(json!({
                    "t": bridge.config.read().unwrap().token,
                    "pin": bridge.config.read().unwrap().pin,
                    "x": 0.2, "y": 0.3, "down": 1
                }))
                .unwrap(),
            )
        };
        let viewer = || stream(State(Arc::clone(&bridge)), HeaderMap::new(), request());
        let press = || touch(State(Arc::clone(&bridge)), HeaderMap::new(), request());
        let owner = || bridge.pointer.lock().unwrap().owner;
        let old = viewer().await;
        let current = viewer().await;
        assert_eq!(press().await.status(), StatusCode::OK);
        drop(old);
        assert_eq!(owner(), Some(HTTP_TOUCH));
        let mut cancel = request();
        cancel.0.cancel = Some(1);
        cancel.0.down = Some(0);
        assert_eq!(
            touch(State(Arc::clone(&bridge)), HeaderMap::new(), cancel)
                .await
                .status(),
            StatusCode::OK
        );
        assert_eq!(owner(), None);
        assert_eq!(press().await.status(), StatusCode::OK);
        drop(current);
        assert_eq!(owner(), None);
        let viewer = viewer().await;
        let ws = TouchSession::new(&bridge);
        assert!(
            ws.apply(Some(0.2), Some(0.3), Some(1), None, None, None)
                .is_ok()
        );
        drop(viewer);
        assert_eq!(owner(), Some(ws.id));
        assert!(
            ws.apply(Some(0.2), Some(0.3), Some(0), None, Some(1), None)
                .is_ok()
        );
        assert_eq!(owner(), None);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn lock_cancels_a_pending_wake_even_if_hidden() {
        let (bridge, query) = paired();
        assert_eq!(bridge.command(Control::Open).status(), StatusCode::OK);
        assert_eq!(
            lock(State(Arc::clone(&bridge)), HeaderMap::new(), query)
                .await
                .status(),
            StatusCode::OK
        );
        assert_eq!(bridge.pop_command(), None);
        assert!(!bridge.stow_active.load(Ordering::Relaxed));
    }

    #[test]
    fn lock_during_wake_waits_for_interactive_state_before_esc() {
        let (bridge, _) = paired();
        let start = Instant::now();
        let mut inputs = InputQueue::new(start);
        let mut edges = Vec::new();
        assert_eq!(bridge.command(Control::Open).status(), StatusCode::OK);
        for (ms, visible, interactive) in [
            (0, false, false),
            (100, false, false),
            (200, true, false),
            (300, true, true),
            (400, true, false),
            (500, false, false),
        ] {
            bridge.visible.store(visible, Ordering::Relaxed);
            inputs.tick(
                start + Duration::from_millis(ms),
                |vk, down| {
                    edges.push((ms, vk, down));
                    true
                },
                &bridge,
                visible,
                interactive,
                true,
            );
            if ms == 0 {
                assert_eq!(bridge.command(Control::Stow).status(), StatusCode::OK);
            }
        }
        assert_eq!(
            edges,
            [
                (0, 0x26, true),
                (100, 0x26, false),
                (300, 0x1b, true),
                (400, 0x1b, false)
            ]
        );
        assert!(!bridge.stow_active.load(Ordering::Relaxed));
    }

    #[test]
    fn camera_transitions_invalidate_the_previous_picture_and_grid_input() {
        let bridge = native_phone();
        let latest = crate::LatestRgba::with_route(bridge.capture_route());
        let route = || bridge.status_snapshot().route_id;
        let home = route();
        let select = [Control::Button(0x0d, Duration::ZERO)];
        assert!(bridge.try_routed(&select, false, Some(home)).is_ok());
        assert!(bridge.set_camera_mode(true, &latest));
        // A native watcher finishing before unwatch must not publish
        // phone pixels with the new viewfinder's route.
        let mut frame = vec![0; crate::RGBA_BYTES];
        latest.publish_phone(&frame);
        assert!(latest.take_into(&mut frame, Duration::ZERO).is_none());
        let camera = route();
        assert_ne!(home, camera);
        assert!(bridge.pop_command().is_none());
        assert!(!bridge.set_camera_mode(true, &latest));
        assert_eq!(route(), camera);
        assert!(bridge.set_camera_mode(false, &latest));
        assert_ne!(camera, route());
        assert!(bridge.try_routed(&select, false, Some(camera)).is_err());
        assert!(bridge.try_routed(&select, false, Some(home)).is_err());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn camera_requests_belong_to_the_visible_viewfinder() {
        let bridge = native_phone();
        let latest = crate::LatestRgba::with_route(bridge.capture_route());
        let _viewer = bridge.latest.subscribe();
        let request = |action: &str, route: Option<u32>| {
            let bridge = Arc::clone(&bridge);
            let query = Query(
                serde_json::from_value(json!({
                    "t": bridge.config.read().unwrap().token, "pin": bridge.config.read().unwrap().pin,
                    "action": action, "dx": 1.0, "dy": 2.0, "route_id": route
                }))
                .unwrap(),
            );
            let aiming = action == "look";
            async move {
                if aiming {
                    look(State(bridge), HeaderMap::new(), query).await.status()
                } else {
                    camera_action(State(bridge), HeaderMap::new(), query)
                        .await
                        .status()
                }
            }
        };
        for key in ["selfie", "light", "exit", "back"] {
            assert_eq!(request(key, None).await, StatusCode::CONFLICT, "{key}");
        }
        assert!(bridge.pop_command().is_none());
        assert!(bridge.set_camera_mode(true, &latest));
        let first = bridge.status_snapshot().route_id;
        assert_eq!(request("exit", Some(first)).await, StatusCode::CONFLICT);
        bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]);
        for (action, key, ms) in [
            ("selfie", 0x43, 55),
            ("light", 0x51, 55),
            ("exit", 0x1b, 130),
            ("back", 0x1b, 130),
        ] {
            assert_eq!(request(action, Some(first)).await, StatusCode::OK);
            assert_eq!(
                bridge.pop_command(),
                Some(Control::Button(key, Duration::from_millis(ms)))
            );
        }
        // An unstamped legacy client still works while the camera is active.
        assert_eq!(request("exit", None).await, StatusCode::OK);
        assert!(bridge.set_camera_mode(false, &latest));
        assert_eq!(request("exit", Some(first)).await, StatusCode::CONFLICT);
        assert!(bridge.pop_command().is_none());
        assert!(bridge.set_camera_mode(true, &latest));
        bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]);
        let second = bridge.status_snapshot().route_id;
        assert_ne!(first, second);
        for action in [
            "look", "take", "zoom_in", "zoom_out", "selfie", "light", "exit",
        ] {
            assert_eq!(
                request(action, Some(first)).await,
                StatusCode::CONFLICT,
                "{action}"
            );
        }
        bridge.camera.bind(1);
        assert_eq!(request("look", Some(second)).await, StatusCode::OK);
        for (action, key) in [("take", 0x7c), ("zoom_in", 0x26), ("zoom_out", 0x28)] {
            assert_eq!(request(action, Some(second)).await, StatusCode::OK);
            assert_eq!(
                bridge.pop_command(),
                Some(Control::Button(key, Duration::from_millis(55)))
            );
        }
        assert!(bridge.pop_command().is_none());
        bridge.switch_route(Route::Protected);
        assert_eq!(request("exit", None).await, StatusCode::CONFLICT);
        assert_eq!(request("take", None).await, StatusCode::CONFLICT);
        assert!(bridge.pop_command().is_none());
    }

    #[test]
    fn camera_exit_shares_manual_back_without_suppressing_other_controls() {
        let bridge = native_phone();
        let latest = crate::LatestRgba::with_route(bridge.capture_route());
        let _viewer = bridge.latest.subscribe();
        bridge.set_camera_mode(true, &latest);
        let id = bridge.status_snapshot().route_id;
        bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]);
        let back = Control::Button(0x1b, Duration::from_millis(70));
        assert!(bridge.try_routed(&[back], false, Some(id)).is_ok());
        let reply = apply_camera_action(&bridge, "exit", None, Some(id)).unwrap();
        assert_eq!(reply.0["coalesced"], true);
        assert!(apply_camera_action(&bridge, "light", None, Some(id)).is_ok());
        assert!(apply_camera_action(&bridge, "exit", None, Some(id + 1)).is_err());
        assert_eq!(bridge.pop_command(), Some(back));
        assert_eq!(
            bridge.pop_command(),
            Some(Control::Button(b'Q', Duration::from_millis(55)))
        );
        assert_eq!(bridge.pop_command(), None);
        bridge.set_camera_mode(false, &latest);
        assert!(bridge.try_sequence(&[back, back], false, None).is_ok());
        assert_eq!(bridge.pop_command(), Some(back));
        assert_eq!(bridge.pop_command(), Some(back));
    }

    #[test]
    fn camera_exit_burst_dispatches_one_back_until_retry_or_route_change() {
        let bridge = native_phone();
        let latest = crate::LatestRgba::with_route(bridge.capture_route());
        let _viewer = bridge.latest.subscribe();
        bridge.set_camera_mode(true, &latest);
        let id = bridge.status_snapshot().route_id;
        bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]);
        let exit = |name| {
            apply_camera_action(&bridge, name, None, Some(id))
                .unwrap()
                .0
        };
        let start = Instant::now();
        let mut input = crate::input_queue::InputQueue::new(start);
        let mut tick = |ms, inject| {
            input.tick(
                start + Duration::from_millis(ms),
                |_, _| inject,
                &bridge,
                true,
                true,
                true,
            );
        };
        assert_eq!(exit("exit")["queued"], 1);
        tick(0, false);
        assert_eq!(exit("back")["queued"], 1);
        tick(10, true);
        assert_eq!(bridge.back_presses.load(Ordering::Relaxed), 1);
        tick(80, true);
        assert_eq!(exit("exit")["queued"], 0);
        let manual = bridge
            .try_button("B", Duration::from_millis(60), false, Some(id))
            .unwrap();
        assert_eq!(manual.0["queued"], 0);
        tick(140, true);
        assert_eq!(bridge.back_presses.load(Ordering::Relaxed), 1);
        // A fresh request can retry if the game stayed in Camera.
        tick(400, true);
        assert_eq!(bridge.back_presses.load(Ordering::Relaxed), 1);
        assert_eq!(exit("exit")["queued"], 1);
        tick(420, true);
        assert_eq!(bridge.back_presses.load(Ordering::Relaxed), 2);
        bridge.set_camera_mode(false, &latest);
        assert!(apply_camera_action(&bridge, "exit", None, Some(id)).is_err());
        bridge.set_camera_mode(true, &latest);
        let next = bridge.status_snapshot().route_id;
        bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]);
        let fresh = apply_camera_action(&bridge, "exit", None, Some(next)).unwrap();
        assert_eq!(fresh.0["queued"], 1);
    }

    #[cfg(not(feature = "standalone"))]
    #[test]
    fn avc_only_frames_authorize_scoped_input_until_retired() {
        use crate::forward_video::{FLAG_ANNEX_B, FLAG_KEYFRAME, ForwardCodec, Ifv1Header};

        let bridge = native_phone();
        let latest = crate::LatestRgba::with_route(bridge.capture_route());
        bridge.set_camera_mode(true, &latest);
        let route = bridge.status_snapshot().route_id;
        let _viewer = bridge.latest_ifv1.subscribe();
        let payload = [0, 0, 0, 1, 0x65, 0x80];
        let header = Ifv1Header {
            flags: FLAG_ANNEX_B | FLAG_KEYFRAME,
            codec: ForwardCodec::H264,
            route_id: route,
            pts_us: 42,
            payload_len: payload.len() as u32,
        };
        assert!(bridge.camera_request(Some(route)).is_err());
        assert!(bridge.publish_ifv1_if(header, &payload, || true));
        assert!(bridge.latest.borrow().is_none());
        assert!(bridge.camera_request(Some(route)).is_ok());
        assert!(bridge.camera_request(Some(route + 1)).is_err());
        bridge.clear_frames();
        assert!(bridge.camera_request(Some(route)).is_err());
    }

    #[test]
    fn camera_scoped_requests_require_a_live_viewer_even_with_a_cached_picture() {
        let bridge = native_phone();
        let latest = crate::LatestRgba::with_route(bridge.capture_route());
        bridge.set_camera_mode(true, &latest);
        let route = bridge.status_snapshot().route_id;
        let receiver = bridge.latest.subscribe();
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        drop(receiver); // Exercise admission independently of stream cleanup.
        assert_eq!(bridge.picture_current(route), Some(true));
        assert_eq!(
            apply_look(&bridge, 1., 2., Some(route)).unwrap_err().0,
            StatusCode::CONFLICT
        );
        for action in ["take", "zoom_in", "zoom_out", "exit"] {
            assert_eq!(
                apply_camera_action(&bridge, action, None, Some(route))
                    .unwrap_err()
                    .0,
                StatusCode::CONFLICT
            );
        }
        // Legacy controllers can use the camera independently of MJPEG.
        assert_eq!(
            apply_look(&bridge, 1., 2., None).unwrap_err().0,
            StatusCode::SERVICE_UNAVAILABLE
        );
        assert!(apply_camera_action(&bridge, "exit", None, None).is_ok());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn camera_final_viewer_drop_invalidates_keys_picture_and_pending_look() {
        let bridge = native_phone();
        let latest = crate::LatestRgba::with_route(bridge.capture_route());
        let connect = || {
            let query = Query(
                serde_json::from_value(json!({
                    "t": bridge.config.read().unwrap().token, "pin": bridge.config.read().unwrap().pin
                }))
                .unwrap(),
            );
            stream(State(bridge.clone()), HeaderMap::new(), query)
        };
        bridge.set_camera_mode(true, &latest);
        let first = connect().await;
        let last = connect().await;
        let route = bridge.status_snapshot().route_id;
        bridge.camera.bind(1);
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        drop(first);
        assert!(apply_camera_action(&bridge, "exit", None, Some(route)).is_ok());
        apply_look(&bridge, 12., 0., Some(route)).unwrap();
        assert!(bridge.camera.has_motion());
        drop(last);
        let _new = connect().await;
        assert!(!bridge.camera.has_motion());
        assert!(bridge.pop_command().is_none());
        assert_eq!(bridge.picture_current(route), None);
        let fresh = bridge.status_snapshot().route_id;
        assert_ne!(fresh, route);
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        assert!(apply_camera_action(&bridge, "exit", None, Some(route)).is_err());
        assert!(apply_camera_action(&bridge, "exit", None, Some(fresh)).is_ok());
    }

    #[test]
    fn stow_resumes_after_returning_from_camera_to_the_phone() {
        let (bridge, _) = paired();
        let start = Instant::now();
        let mut input = InputQueue::new(start);
        let mut presses = Vec::new();
        bridge.visible.store(true, Ordering::Relaxed);
        bridge.command(Control::Stow);
        for (ms, visible, interactive) in [
            (0, true, true),
            (75, true, false),
            (400, true, false),
            (650, true, true),
            (750, false, false),
            (1200, false, false),
        ] {
            bridge.visible.store(visible, Ordering::Relaxed);
            input.tick(
                start + Duration::from_millis(ms),
                |key, down| {
                    if down {
                        presses.push((ms, key));
                    }
                    true
                },
                &bridge,
                visible,
                interactive,
                true,
            );
        }
        assert_eq!(presses, [(0, 0x1b), (650, 0x1b)]);
        assert!(!bridge.stow_active.load(Ordering::Relaxed));
    }

    #[test]
    fn loading_rejects_wake_without_leaving_input_for_the_next_scene() {
        let (bridge, _) = paired();
        // Simulate the status edge just before the input queue's next tick.
        bridge.ready.store(false, Ordering::Relaxed);
        assert_eq!(bridge.status_json()["game_hooked"], false);
        for control in [
            Control::Open,
            Control::Button(0x26, Duration::from_millis(55)),
        ] {
            assert!(matches!(
                bridge.try_enqueue(&[control], false),
                Err(CommandError(StatusCode::SERVICE_UNAVAILABLE, "loading"))
            ));
        }
        bridge.ready.store(true, Ordering::Relaxed);
        let now = Instant::now();
        let mut input = InputQueue::new(now);
        input.tick(
            now,
            |_, _| panic!("stale wake"),
            &bridge,
            false,
            false,
            true,
        );
        assert_eq!(bridge.command(Control::Open).status(), StatusCode::OK);
        let mut edges = Vec::new();
        input.tick(
            now,
            |key, down| {
                edges.push((key, down));
                true
            },
            &bridge,
            false,
            false,
            true,
        );
        assert_eq!(edges, [(0x26, true)]);
    }

    #[test]
    fn cutscene_cancels_queued_and_held_wakes_without_replaying_up() {
        for injected in [false, true] {
            let (bridge, _) = paired();
            let _viewer = bridge.latest.subscribe();
            let start = Instant::now();
            let mut input = InputQueue::new(start);
            let mut edges = Vec::new();
            assert_eq!(bridge.command(Control::Open).status(), StatusCode::OK);
            for (ms, ready) in [
                (0, injected),
                (10, false),
                (12_001, false),
                (600_000, false),
                (600_001, true),
            ] {
                bridge.ready.store(ready, Ordering::Relaxed);
                input.tick(
                    start + Duration::from_millis(ms),
                    |key, down| {
                        edges.push((ms, key, down));
                        true
                    },
                    &bridge,
                    false,
                    false,
                    ready,
                );
                if !ready {
                    assert_eq!(
                        bridge.command(Control::Open).status(),
                        StatusCode::SERVICE_UNAVAILABLE
                    );
                }
            }
            if injected {
                assert_eq!(edges, [(0, 0x26, true), (10, 0x26, false)]);
            } else {
                assert!(edges.is_empty());
            }
        }
    }

    #[test]
    fn unlock_when_already_visible_does_not_reopen_after_stow() {
        let (bridge, _) = paired();
        bridge.visible.store(true, Ordering::Relaxed);
        assert_eq!(bridge.command(Control::Open).status(), StatusCode::OK);
        bridge.visible.store(false, Ordering::Relaxed);
        let now = Instant::now();
        InputQueue::new(now).tick(
            now,
            |_, _| panic!("stale wake"),
            &bridge,
            false,
            false,
            true,
        );
    }

    #[test]
    fn immediate_reopen_waits_for_stow_animation_without_replaying_up() {
        let (bridge, _) = paired();
        let start = Instant::now();
        let mut input = InputQueue::new(start);
        let mut keys = vec![];
        for (ms, visible) in [
            (0, true),
            (100, false),
            (200, false),
            (700, false),
            (1200, false),
            (1300, false),
            (1500, true),
        ] {
            bridge.visible.store(visible, Ordering::Relaxed);
            if ms == 200 || ms == 700 {
                assert_eq!(bridge.command(Control::Open).status(), StatusCode::OK);
            }
            input.tick(
                start + Duration::from_millis(ms),
                |vk, down| {
                    if down {
                        keys.push((ms, vk));
                    }
                    true
                },
                &bridge,
                visible,
                visible,
                true,
            );
        }
        assert_eq!(keys, [(1200, 0x26)]);
    }

    #[test]
    fn ignored_wake_retries_once_only_while_still_requested() {
        for cancel in ["none", "lock", "disconnect", "visible", "unfocused"] {
            let (bridge, _) = paired();
            let start = Instant::now();
            let mut input = InputQueue::new(start);
            let mut viewer = Some(bridge.latest.subscribe());
            let mut presses = 0;
            bridge.command(Control::Open);
            for ms in [0, 100, 400, 1200, 1300, 2500, 2600, 3800] {
                if ms == 400 {
                    match cancel {
                        "lock" => {
                            bridge.command(Control::Stow);
                        }
                        "disconnect" => viewer = None,
                        _ => {}
                    }
                }
                let visible = cancel == "visible" && ms == 400;
                bridge.visible.store(visible, Ordering::Relaxed);
                input.tick(
                    start + Duration::from_millis(ms),
                    |vk, down| {
                        assert_eq!(vk, 0x26);
                        if down {
                            presses += 1;
                        }
                        true
                    },
                    &bridge,
                    visible,
                    visible,
                    cancel != "unfocused" || ms != 400,
                );
            }
            drop(viewer);
            assert_eq!(presses, if cancel == "none" { 2 } else { 1 }, "{cancel}");
        }
    }

    #[test]
    fn failed_wake_cannot_stow_a_future_phone_session() {
        let (bridge, _) = paired();
        let start = Instant::now();
        let mut inputs = InputQueue::new(start);
        assert_eq!(bridge.command(Control::Open).status(), StatusCode::OK);
        inputs.tick(start, |_, _| true, &bridge, false, false, true);
        assert_eq!(bridge.command(Control::Stow).status(), StatusCode::OK);
        inputs.tick(
            start + Duration::from_millis(100),
            |_, _| true,
            &bridge,
            false,
            false,
            true,
        );
        bridge.visible.store(true, Ordering::Relaxed);
        inputs.tick(
            start + Duration::from_secs(5),
            |_, _| panic!("stale stow"),
            &bridge,
            true,
            true,
            true,
        );
        assert!(!bridge.stow_active.load(Ordering::Relaxed));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn new_gesture_cancels_a_stow_that_has_not_run() {
        let (bridge, query) = paired();
        bridge.visible.store(true, Ordering::Relaxed);
        assert_eq!(
            lock(State(Arc::clone(&bridge)), HeaderMap::new(), query)
                .await
                .status(),
            StatusCode::OK
        );
        let tap = Control::Button(0x0d, Duration::from_millis(55));
        assert_eq!(bridge.enqueue(&[tap], true).status(), StatusCode::OK);
        assert_eq!(bridge.pop_command(), Some(tap));
        assert!(!bridge.stow_active.load(Ordering::Relaxed));
    }

    #[test]
    fn losing_focus_releases_held_key_and_discards_remaining_taps() {
        let (bridge, _) = paired();
        bridge.visible.store(true, Ordering::Relaxed);
        let seq = parse_key_seq("RIGHT,A", 55).unwrap();
        assert_eq!(bridge.enqueue(&seq, false).status(), StatusCode::OK);
        let start = Instant::now();
        let mut inputs = InputQueue::new(start);
        let mut edges = Vec::new();
        for (ms, focused) in [(0, true), (10, false), (200, true)] {
            inputs.tick(
                start + Duration::from_millis(ms),
                |vk, down| {
                    edges.push((vk, down));
                    true
                },
                &bridge,
                true,
                true,
                focused,
            );
            if !focused {
                assert_eq!(
                    bridge.command(Control::Open).status(),
                    StatusCode::SERVICE_UNAVAILABLE
                );
            }
        }
        assert_eq!(edges, [(0x27, true), (0x27, false)]);
    }

    #[test]
    fn closing_animation_cancels_gameplay_keys_and_stale_up() {
        let (bridge, _) = paired();
        bridge.visible.store(true, Ordering::Relaxed);
        let seq = parse_key_seq("X,UP,A", 55).unwrap();
        assert_eq!(bridge.enqueue(&seq, false).status(), StatusCode::OK);
        let start = Instant::now();
        let mut inputs = InputQueue::new(start);
        for (ms, visible) in [(0, true), (300, false)] {
            bridge.visible.store(visible, Ordering::Relaxed);
            inputs.tick(
                start + Duration::from_millis(ms),
                |_, _| panic!("stale key injected during stow"),
                &bridge,
                visible,
                false,
                true,
            );
        }
        assert_eq!(bridge.pop_command(), None);
        // Older clients send one explicit Up to wake a hidden phone.
        let wake = parse_key_seq("UP", 65).unwrap();
        assert_eq!(bridge.enqueue(&wake, false).status(), StatusCode::OK);
        let mut edges = Vec::new();
        inputs.tick(
            start + Duration::from_millis(400),
            |_, _| panic!("legacy wake raced stow animation"),
            &bridge,
            false,
            false,
            true,
        );
        inputs.tick(
            start + Duration::from_millis(1400),
            |vk, down| {
                edges.push((vk, down));
                true
            },
            &bridge,
            false,
            false,
            true,
        );
        assert_eq!(edges, [(0x26, true)]);
    }

    #[test]
    fn call_interrupts_stow_and_a_late_lock_cannot_press_cancel() {
        let (bridge, _) = paired();
        let viewer = bridge.latest.subscribe();
        bridge.set_visible(true);
        let before = bridge.status_snapshot().route_id;
        assert_eq!(bridge.command(Control::Stow).status(), StatusCode::OK);
        let now = Instant::now();
        let mut input = InputQueue::new(now);
        let mut edges = Vec::new();
        let mut tick = |ms| {
            input.tick(
                now + Duration::from_millis(ms),
                |k, down| {
                    edges.push((k, down));
                    true
                },
                &bridge,
                true,
                true,
                true,
            )
        };
        tick(0);
        bridge.protect_call(true);
        tick(1);
        let during = bridge.status_snapshot();
        assert!(during.view_only && !during.touch && !during.stowing && !during.native_waiting);
        assert_ne!(during.route_id, before);
        assert_eq!(bridge.command(Control::Stow).status(), StatusCode::CONFLICT);
        assert_eq!(bridge.command(Control::Open).status(), StatusCode::CONFLICT);
        tick(500);
        bridge.protect_call(false);
        assert!(bridge.status_snapshot().view_only);
        bridge.window_focused.store(true, Ordering::Release);
        bridge.interactive.store(true, Ordering::Release);
        tick(800);
        assert_ne!(bridge.status_snapshot().route_id, during.route_id);
        assert!(!bridge.status_snapshot().view_only);
        assert_eq!(edges, [(0x1b, true), (0x1b, false)]);
        drop(viewer);
    }

    #[test]
    fn stow_recovers_from_full_host_queue_and_times_out() {
        let (bridge, _) = paired();
        bridge.visible.store(true, Ordering::Relaxed);
        assert_eq!(bridge.command(Control::Stow).status(), StatusCode::OK);
        let start = Instant::now();
        let mut inputs = InputQueue::new(start);
        inputs.tick(start, |_, _| false, &bridge, true, true, true);
        let mut edges = Vec::new();
        for tick in 1..=50 {
            inputs.tick(
                start + Duration::from_millis(tick * 100),
                |vk, down| {
                    edges.push((vk, down));
                    true
                },
                &bridge,
                true,
                true,
                true,
            );
        }
        assert_eq!(edges, [(0x1b, true), (0x1b, false)].repeat(8));
        assert!(!bridge.stow_active.load(Ordering::Relaxed));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn resync_immediately_replays_static_frame() {
        let (bridge, query) = paired();
        bridge.visible.store(true, Ordering::Relaxed);
        let mut viewer = bridge.latest.subscribe();
        bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]);
        let shown = viewer.borrow_and_update().clone().unwrap();
        assert_eq!(
            resync(State(Arc::clone(&bridge)), HeaderMap::new(), query)
                .await
                .status(),
            StatusCode::OK
        );
        assert!(viewer.has_changed().unwrap());
        assert_eq!(*viewer.borrow(), Some(shown));
    }

    #[cfg(not(feature = "standalone"))]
    #[tokio::test(flavor = "current_thread")]
    async fn stream_negotiates_ifv1_only_on_explicit_opt_in() {
        let (bridge, query) = paired();
        bridge.visible.store(true, Ordering::Relaxed);

        let default_resp = stream(
            State(Arc::clone(&bridge)),
            HeaderMap::new(),
            Query(Request {
                t: query.t.clone(),
                pin: query.pin.clone(),
                ..Default::default()
            }),
        )
        .await;
        assert_eq!(default_resp.status(), StatusCode::OK);
        assert_eq!(
            default_resp.headers().get("x-ifruit-framing").unwrap(),
            "jpeg-v1"
        );
        assert!(default_resp.headers().get("x-ifruit-video").is_none());
        assert!(!bridge.has_avc_viewer());

        let mut opt_in = HeaderMap::new();
        opt_in.insert(
            header::ACCEPT,
            header::HeaderValue::from_static("application/octet-stream"),
        );
        opt_in.insert("x-ifruit-video", header::HeaderValue::from_static("avc-v1"));
        let avc_resp = stream(
            State(Arc::clone(&bridge)),
            opt_in,
            Query(Request {
                t: query.t.clone(),
                pin: query.pin.clone(),
                ..Default::default()
            }),
        )
        .await;
        assert_eq!(avc_resp.status(), StatusCode::OK);
        assert_eq!(
            avc_resp.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/octet-stream"
        );
        assert_eq!(avc_resp.headers().get("x-ifruit-framing").unwrap(), "ifv1");
        assert_eq!(avc_resp.headers().get("x-ifruit-video").unwrap(), "avc-v1");
        assert!(bridge.has_avc_viewer());
        assert!(bridge.idr_requested.load(Ordering::Acquire));

        let resync_resp = resync(
            State(Arc::clone(&bridge)),
            HeaderMap::new(),
            Query(Request {
                t: query.t.clone(),
                pin: query.pin.clone(),
                idr: Some(1),
                ..Default::default()
            }),
        )
        .await;
        assert_eq!(resync_resp.status(), StatusCode::OK);
        assert!(bridge.idr_requested.load(Ordering::Acquire));

        let mut missing_accept = HeaderMap::new();
        missing_accept.insert("x-ifruit-video", header::HeaderValue::from_static("avc-v1"));
        let fallback_resp = stream(
            State(Arc::clone(&bridge)),
            missing_accept,
            Query(Request {
                t: query.t.clone(),
                pin: query.pin.clone(),
                ..Default::default()
            }),
        )
        .await;
        assert_eq!(
            fallback_resp.headers().get("x-ifruit-framing").unwrap(),
            "jpeg-v1"
        );
        drop(avc_resp);
        assert!(!bridge.has_avc_viewer());
    }

    #[test]
    fn capture_generation_follows_pixels_and_retires_input() {
        let (bridge, _) = paired();
        let viewer = bridge.latest.subscribe();
        bridge.visible.store(true, Ordering::Release);
        let active = bridge.capture_route();
        let original = active.load(Ordering::Acquire);
        let image = &[0xff, 0xd8, 0xff, 0xd9];
        assert!(!bridge.publish_captured(image, 0, &active));
        assert!(!bridge.publish_captured(b"truncated", original, &active));
        assert!(bridge.publish_captured(image, original, &active));
        let part = viewer.borrow().clone().unwrap();
        assert!(part.windows(6).any(|b| b == b"IFRT1:"));
        assert!(!part.windows(6).any(|b| b == b"IFTS1:"));
        {
            let mut pending = bridge.commands.lock().unwrap();
            pending
                .queue
                .push_back(Control::Button(0x0d, Duration::from_millis(65)));
            pending.queue.push_back(Control::Stow);
            bridge.pointer.lock().unwrap().owner = Some(HTTP_TOUCH);
            bridge.retire_capture(&mut pending);
            assert_eq!(pending.queue.len(), 1);
            assert_eq!(pending.queue.front(), Some(&Control::Stow));
            assert!(bridge.pointer.lock().unwrap().owner.is_none());
        }
        let next = active.load(Ordering::Acquire);
        assert_ne!(original, next);
        assert!(viewer.borrow().is_none());
        assert!(!bridge.publish_captured(image, original, &active));
        assert!(
            bridge
                .try_routed(&[Control::Open], false, Some(original))
                .is_err()
        );
        bridge.camera_active.store(true, Ordering::Release);
        assert!(bridge.publish_captured(image, next, &active));
        assert_eq!(bridge.picture_current(next), Some(true));
        let part = viewer.borrow().clone().unwrap();
        assert!(part.windows(6).any(|b| b == b"IFTS1:"));
        assert_eq!(part.windows(6).filter(|b| *b == b"IFRT1:").count(), 1);
        assert!(!bridge.publish_captured(image, original, &active));
        assert_eq!(*viewer.borrow(), Some(part));
    }

    #[test]
    fn camera_timing_preserves_both_hosts_routes_and_multipart_lengths() {
        let (bridge, _) = paired();
        let viewer = bridge.latest.subscribe();
        bridge.visible.store(true, Ordering::Relaxed);
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
            .encode(&[18, 22, 36], 1, 1, image::ExtendedColorType::Rgb8)
            .unwrap();
        let mut vise = b"\xff\xd8\xff\xef\x00\x10IFRT1:ABCDEF12".to_vec();
        vise.extend_from_slice(&jpeg[2..]);
        for (input, route, camera, timed) in [
            (&jpeg, 0, true, false),
            (&jpeg, 0xabcdef12, false, false),
            (&jpeg, 0xabcdef12, true, true),
            (&vise, 0, false, true),
        ] {
            bridge.camera_active.store(camera, Ordering::Relaxed);
            assert!(bridge.publish_if(input, route, || true));
            let part = viewer.borrow().clone().unwrap();
            let start = part.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
            let jpg = &part[start..part.len() - 2];
            assert!(
                std::str::from_utf8(&part[..start])
                    .unwrap()
                    .contains(&format!("Content-Length: {}\r\n", jpg.len()))
            );
            if timed {
                assert_eq!(&jpg[..20], &vise[..20]);
                assert_eq!(&jpg[20..30], b"\xff\xef\x00\x14IFTS1:");
                assert!(jpg[30..42].iter().all(u8::is_ascii_hexdigit));
                assert_eq!(&jpg[42..], &jpeg[2..]);
            } else {
                assert_eq!(jpg, if route == 0 { &jpeg } else { &vise });
            }
            image::load_from_memory(jpg).unwrap();
        }
    }

    #[test]
    fn identical_pictures_on_distinct_pages_publish_distinct_decodable_routes() {
        use crate::{FrameEncoder, RGBA_BYTES};
        let (bridge, _) = paired();
        let viewer = bridge.latest.subscribe();
        bridge.visible.store(true, Ordering::Relaxed);
        let mut encoder = FrameEncoder::new();
        let mut pixels = vec![0; RGBA_BYTES];
        assert_eq!(bridge.status_json()["frame_routes"], true);
        for route in [1, 2] {
            assert_eq!(bridge.status_snapshot().route_id, route);
            assert!(encoder.encode(&bridge, &mut pixels));
            assert!(!encoder.encode(&bridge, &mut pixels));
            let part = viewer.borrow().clone().unwrap();
            let offset = part.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
            let jpg = &part[offset..part.len() - 2];
            let header = std::str::from_utf8(&part[..offset]).unwrap();
            assert!(header.contains(&format!("Content-Length: {}\r\n", jpg.len())));
            assert_eq!(&jpg[..12], b"\xff\xd8\xff\xef\x00\x10IFRT1:");
            assert_eq!(&jpg[12..20], format!("{route:08X}").as_bytes());
            let decoded = image::load_from_memory(jpg).unwrap();
            assert_eq!((decoded.width(), decoded.height()), (512, 1024));
            bridge.switch_route(Route::Protected);
        }
        assert_eq!(bridge.frames.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn a_buffered_or_in_flight_app_image_keeps_its_capture_route() {
        use crate::{LatestRgba, RGBA_BYTES};
        let (bridge, _) = paired();
        let viewer = bridge.latest.subscribe();
        bridge.visible.store(true, Ordering::Relaxed);
        let mailbox = LatestRgba::with_route(bridge.capture_route());
        let mut pixels = vec![1; RGBA_BYTES];
        let now = Instant::now();
        mailbox.update_display(Some(8), 60, now);
        mailbox.publish_app(&pixels, 8, 512, 1024);
        // Arm this image before the switch. Unscheduled old pages are
        // discarded at update_display, before they can reach take_into.
        mailbox.update_display(Some(8), 60, now);
        bridge.switch_route(Route::Protected);
        let (_, stale) = mailbox.take_into(&mut pixels, Duration::ZERO).unwrap();
        assert_eq!(stale.route, 1);
        assert!(!mailbox.current(stale));
        mailbox.publish_app(&pixels, 8, 512, 1024);
        mailbox.update_display(Some(8), 60, now + Duration::from_millis(40));
        let (_, fresh) = mailbox.take_into(&mut pixels, Duration::ZERO).unwrap();
        assert_eq!(fresh.route, 2);
        assert!(mailbox.current(fresh));
        bridge.switch_route(Route::Protected);
        assert!(
            !bridge.publish_if(&[0xff, 0xd8, 0xff, 0xd9], fresh.route, || mailbox
                .current(fresh))
        );
        assert!(viewer.borrow().is_none());
    }

    #[test]
    fn static_reopen_and_narrow_caret_move_publish_new_frames() {
        use crate::{FrameEncoder, RGBA_BYTES};
        let (bridge, _) = paired();
        bridge.visible.store(true, Ordering::Relaxed);
        let viewer = bridge.latest.subscribe();
        let mut rgba = vec![0u8; RGBA_BYTES];
        let mut encoder = FrameEncoder::new();
        assert!(encoder.encode(&bridge, &mut rgba));
        let blank = viewer.borrow().clone().unwrap();
        assert!(!encoder.encode(&bridge, &mut rgba));
        // A stow clears the cached JPEG. The reopened home screen can be identical.
        bridge.latest.send_replace(None);
        assert!(encoder.encode(&bridge, &mut rgba));
        assert_eq!(viewer.borrow().as_ref(), Some(&blank));
        for y in 42..62 {
            let start = (y * 512 + 12) * 4;
            rgba[start..start + 8].fill(255);
        }
        assert!(encoder.encode(&bridge, &mut rgba));
        assert_ne!(viewer.borrow().as_ref(), Some(&blank));
        assert_eq!(bridge.frames.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn changing_apps_during_encoding_cannot_restore_the_previous_picture() {
        use crate::{LatestRgba, RGBA_BYTES};
        let (bridge, _) = paired();
        let viewer = bridge.latest.subscribe();
        bridge.visible.store(true, Ordering::Relaxed);
        let mailbox = LatestRgba::new();
        let mut out = vec![0; RGBA_BYTES];
        mailbox.publish_phone(&out);
        let (_, stamp) = mailbox.take_into(&mut out, Duration::ZERO).unwrap();
        mailbox.invalidate();
        assert!(!bridge.publish_if(&[1], stamp.route, || mailbox.current(stamp)));
        assert!(viewer.borrow().is_none());
        assert_eq!(bridge.frames.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn late_encoder_publish_cannot_restore_a_stowed_frame() {
        let (bridge, _) = paired();
        let viewer = bridge.latest.subscribe();
        bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]);
        assert!(viewer.borrow().is_none());
        assert_eq!(bridge.frames.load(Ordering::Relaxed), 0);
    }

    fn temp_config_path(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir()
            .join(format!(
                "ifruit-test-{label}-{}-{nanos}",
                std::process::id()
            ))
            .join("companion.json")
    }

    #[test]
    fn load_or_create_generates_private_config_and_reloads() {
        let path = temp_config_path("cfg");
        let (created_cfg, created) = Config::load_or_create(&path).unwrap();
        assert!(created);
        assert_eq!(created_cfg.token.len(), 16);
        assert_eq!(created_cfg.pin.len(), 4);
        assert!(created_cfg.token.bytes().all(|b| b.is_ascii_hexdigit()));
        assert!(created_cfg.pin.bytes().all(|b| b.is_ascii_digit()));

        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        let (reloaded_cfg, created_again) = Config::load_or_create(&path).unwrap();
        assert!(!created_again);
        assert_eq!(reloaded_cfg.token, created_cfg.token);
        assert_eq!(reloaded_cfg.pin, created_cfg.pin);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn control_key_respects_phone_visibility() {
        assert_eq!(Control::Open.key(false).map(|(k, _)| k), Some(0x26));
        assert_eq!(Control::Open.key(true), None);
        assert_eq!(Control::Stow.key(true).map(|(k, _)| k), Some(0x1B));
        assert_eq!(Control::Stow.key(false), None);
        assert_eq!(
            Control::Button(0x26, Duration::from_millis(DEFAULT_BUTTON_MS))
                .key(false)
                .map(|(k, _)| k),
            Some(0x26)
        );
        assert_eq!(
            Control::Button(0x0D, Duration::from_millis(DEFAULT_BUTTON_MS)).key(false),
            None
        );
        assert_eq!(
            Control::Button(0x0D, Duration::from_millis(DEFAULT_BUTTON_MS))
                .key(true)
                .map(|(k, _)| k),
            Some(0x0D)
        );
    }

    #[test]
    fn parse_key_seq_validates_and_clamps() {
        let seq = parse_key_seq("RIGHT, DOWN, A", 10).unwrap();
        assert_eq!(seq.len(), 3);
        assert_eq!(
            seq[0],
            Control::Button(0x27, Duration::from_millis(MIN_BUTTON_MS))
        );
        assert_eq!(
            seq[1],
            Control::Button(0x28, Duration::from_millis(MIN_BUTTON_MS))
        );
        assert_eq!(
            seq[2],
            Control::Button(0x0D, Duration::from_millis(MIN_BUTTON_MS))
        );

        let clamped_hi = parse_key_seq("B", 500).unwrap();
        assert_eq!(
            clamped_hi[0],
            Control::Button(0x1B, Duration::from_millis(MAX_BUTTON_MS))
        );

        assert_eq!(parse_button("X"), Some(b'F'));
        assert_eq!(parse_button("Y"), Some(0x20));
        assert_eq!(parse_button("LB"), Some(b'Q'));
        assert_eq!(parse_button("RB"), Some(b'E'));

        assert_eq!(parse_key_seq("", DEFAULT_BUTTON_MS), Err("empty_keys"));
        assert_eq!(
            parse_key_seq("RIGHT,L3", DEFAULT_BUTTON_MS),
            Err("invalid_button")
        );
        let too_many = vec!["RIGHT"; MAX_SEQ_KEYS + 1].join(",");
        assert_eq!(
            parse_key_seq(&too_many, DEFAULT_BUTTON_MS),
            Err("too_many_keys")
        );
    }

    #[test]
    fn third_person_suppression_latch_holds_through_stow() {
        let bridge = Bridge::new(Config {
            token: "0123456789abcdef".into(),
            pin: "1234".into(),
        });
        assert!(!bridge.should_suppress_third_person(100));

        // Viewer connected -> suppress even before latch.
        let rx = bridge.latest.subscribe();
        assert!(bridge.should_suppress_third_person(100));

        // Latch while visible + viewer connected, then drop viewer.
        bridge.visible.store(true, Ordering::Relaxed);
        bridge.suppress_latch.store(true, Ordering::Relaxed);
        bridge.suppress_until_ms.store(2600, Ordering::Relaxed);
        drop(rx);
        assert!(bridge.should_suppress_third_person(100));
        assert!(bridge.should_suppress_third_person(9999)); // still visible + latched

        // Phone finished stowing: cooldown holds until suppress_until_ms (450 ms tail).
        bridge.visible.store(false, Ordering::Relaxed);
        bridge.suppress_latch.store(false, Ordering::Relaxed);
        bridge.suppress_until_ms.store(1450, Ordering::Relaxed);
        assert!(bridge.should_suppress_third_person(1200));
        assert!(!bridge.should_suppress_third_person(1500));

        // Cell cam (viewfinder) always disables suppression.
        bridge.suppress_until_ms.store(9999, Ordering::Relaxed);
        bridge.cell_cam_active.store(true, Ordering::Relaxed);
        assert!(!bridge.should_suppress_third_person(100));
    }

    #[test]
    fn enqueue_controls_replace_clears_only_buttons() {
        let mut q = VecDeque::new();
        assert!(enqueue_controls(
            &mut q,
            &[
                Control::Open,
                Control::Button(0x27, Duration::from_millis(DEFAULT_BUTTON_MS)),
                Control::Button(0x28, Duration::from_millis(DEFAULT_BUTTON_MS)),
            ],
            false
        ));
        assert_eq!(q.len(), 3);
        assert!(enqueue_controls(
            &mut q,
            &[Control::Button(
                0x0D,
                Duration::from_millis(DEFAULT_BUTTON_MS)
            )],
            true
        ));
        assert_eq!(
            q.into_iter().collect::<Vec<_>>(),
            vec![
                Control::Open,
                Control::Button(0x0D, Duration::from_millis(DEFAULT_BUTTON_MS)),
            ]
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn camera_mouse_endpoints_require_ready_focus_and_camera_mode() {
        let (bridge, _) = paired();
        let look_q = |b: &Bridge| {
            Query(
                serde_json::from_value(json!({
                    "t": b.config.read().unwrap().token,
                    "pin": b.config.read().unwrap().pin,
                    "dx": 10.0,
                    "dy": -5.0,
                }))
                .unwrap(),
            )
        };
        let action_q = |b: &Bridge, action: &str| {
            Query(
                serde_json::from_value(json!({
                    "t": b.config.read().unwrap().token,
                    "pin": b.config.read().unwrap().pin,
                    "action": action,
                }))
                .unwrap(),
            )
        };

        // Not ready -> 503
        bridge.ready.store(false, Ordering::Relaxed);
        assert_eq!(
            look(
                State(Arc::clone(&bridge)),
                HeaderMap::new(),
                look_q(&bridge)
            )
            .await
            .status(),
            StatusCode::SERVICE_UNAVAILABLE
        );

        // Ready but unfocused -> 503
        bridge.ready.store(true, Ordering::Relaxed);
        bridge.visible.store(true, Ordering::Relaxed);
        bridge.window_focused.store(false, Ordering::Relaxed);
        bridge.camera_active.store(true, Ordering::Relaxed);
        assert_eq!(
            look(
                State(Arc::clone(&bridge)),
                HeaderMap::new(),
                look_q(&bridge)
            )
            .await
            .status(),
            StatusCode::SERVICE_UNAVAILABLE
        );
        for action in ["take", "zoom_in", "zoom_out"] {
            assert_eq!(
                camera_action(
                    State(Arc::clone(&bridge)),
                    HeaderMap::new(),
                    action_q(&bridge, action),
                )
                .await
                .status(),
                StatusCode::SERVICE_UNAVAILABLE,
                "{action}"
            );
        }

        // Focused but camera inactive -> 409 Conflict
        bridge.window_focused.store(true, Ordering::Relaxed);
        bridge.camera_active.store(false, Ordering::Relaxed);
        assert_eq!(
            look(
                State(Arc::clone(&bridge)),
                HeaderMap::new(),
                look_q(&bridge)
            )
            .await
            .status(),
            StatusCode::CONFLICT
        );
        for action in ["take", "zoom_in", "zoom_out"] {
            assert_eq!(
                camera_action(
                    State(Arc::clone(&bridge)),
                    HeaderMap::new(),
                    action_q(&bridge, action),
                )
                .await
                .status(),
                StatusCode::CONFLICT,
                "{action}"
            );
        }

        // Missing aiming native leaves the other camera actions usable.
        bridge.camera_active.store(true, Ordering::Relaxed);
        assert_eq!(bridge.camera_mouse_allowed(), Ok(()));
        assert_eq!(
            look(
                State(Arc::clone(&bridge)),
                HeaderMap::new(),
                look_q(&bridge)
            )
            .await
            .status(),
            StatusCode::SERVICE_UNAVAILABLE
        );
        for action in ["take", "zoom_in", "zoom_out"] {
            assert_eq!(
                camera_action(
                    State(Arc::clone(&bridge)),
                    HeaderMap::new(),
                    action_q(&bridge, action),
                )
                .await
                .status(),
                StatusCode::OK,
                "{action}"
            );
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn camera_key_action_is_debug_only() {
        assert_eq!(parse_camera_key_action("selfie", None), Some(0x43));
        assert_eq!(parse_camera_key_action("light", None), Some(0x51));
        assert_eq!(parse_camera_key_action("exit", None), Some(0x1B));
        assert_eq!(parse_camera_key_action("back", None), Some(0x1B));

        #[cfg(debug_assertions)]
        assert_eq!(parse_camera_key_action("key", Some(0x41)), Some(0x41));
        #[cfg(not(debug_assertions))]
        assert_eq!(parse_camera_key_action("key", Some(0x41)), None);

        let bridge = native_phone();
        bridge.camera_active.store(true, Ordering::Relaxed);
        let query = Query(
            serde_json::from_value(json!({
                "t": bridge.config.read().unwrap().token,
                "pin": bridge.config.read().unwrap().pin,
                "action": "key",
                "vk": 0x41,
            }))
            .unwrap(),
        );
        let status = camera_action(State(Arc::clone(&bridge)), HeaderMap::new(), query)
            .await
            .status();
        #[cfg(debug_assertions)]
        assert_eq!(status, StatusCode::OK);
        #[cfg(not(debug_assertions))]
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn header_auth_and_config_endpoint_work_without_query_credentials() {
        let (bridge, _) = paired();
        let empty_q = Query(serde_json::from_value(json!({})).unwrap());

        let mut bearer = HeaderMap::new();
        bearer.insert(
            header::AUTHORIZATION,
            format!(
                "Bearer {}:{}",
                bridge.config.read().unwrap().token,
                bridge.config.read().unwrap().pin
            )
            .parse()
            .unwrap(),
        );
        assert_eq!(
            status(State(Arc::clone(&bridge)), bearer, empty_q)
                .await
                .status(),
            StatusCode::OK
        );

        let mut bad = HeaderMap::new();
        bad.insert(header::AUTHORIZATION, "Bearer wrong:0000".parse().unwrap());
        let empty_q = Query(serde_json::from_value(json!({})).unwrap());
        assert_eq!(
            status(State(Arc::clone(&bridge)), bad, empty_q)
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );

        let mut custom = HeaderMap::new();
        custom.insert(
            "x-ifruit-token",
            bridge.config.read().unwrap().token.parse().unwrap(),
        );
        custom.insert(
            "x-ifruit-pin",
            bridge.config.read().unwrap().pin.parse().unwrap(),
        );
        let rx = bridge.status_tx.subscribe();
        let cfg_q = Query(serde_json::from_value(json!({"fps": 120, "quality": 10})).unwrap());
        assert_eq!(
            config_route(State(Arc::clone(&bridge)), custom, cfg_q)
                .await
                .status(),
            StatusCode::OK
        );
        assert_eq!(bridge.stream_fps.load(Ordering::Relaxed), 60);
        assert_eq!(bridge.jpeg_quality.load(Ordering::Relaxed), 35);
        assert!(rx.has_changed().unwrap());
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn mod_cards_route_preserves_builtin_data_and_ignores_invalid_manifests() {
        use std::os::unix::fs::symlink;

        let config = temp_config_path("cards").with_file_name("ifruit-companion/companion.json");
        let root = config.parent().unwrap().parent().unwrap();
        let dir = root.join("ifruit-cards");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(root.join("vicedrive")).unwrap();
        fs::write(root.join("vicedrive/stations.json"), r#"[{"name":"City"}]"#).unwrap();
        let valid = json!({
            "schema": "ifruit-card.v1", "mod_id": "couriers", "title": "Vice Couriers",
            "items": [{"kind":"row","title":"Dock","pin":{"x":120.5,"y":-340.0}}],
            "actions": [{"kind":"preview_pin","label":"Preview","pin":{"x":120.5,"y":-340.0}}]
        });
        let write_card =
            |id: &str, content: &[u8]| fs::write(dir.join(format!("{id}.json")), content).unwrap();
        write_card("couriers", valid.to_string().as_bytes());
        write_card("broken", b"{");
        write_card("huge", &vec![b' '; 1024 * 1024]);
        write_card("mismatch", valid.to_string().as_bytes());
        for (id, title, x, unknown) in [
            ("control", "Bad\nTitle", 0, false),
            ("outside", "Outside", 999_999, false),
            ("unknown", "Unknown", 0, true),
        ] {
            let mut card = valid.clone();
            card["mod_id"] = json!(id);
            card["title"] = json!(title);
            card["items"][0]["pin"]["x"] = json!(x);
            if unknown {
                card["items"][0]["script"] = json!("ignored as an invalid field");
            }
            write_card(id, card.to_string().as_bytes());
        }
        let mut linked = valid;
        linked["mod_id"] = json!("linked");
        let outside = root.join("elsewhere.json");
        fs::write(&outside, linked.to_string()).unwrap();
        symlink(outside, dir.join("linked.json")).unwrap();

        let cfg = Config::generate().unwrap();
        let mut headers = HeaderMap::new();
        headers.insert(
            header::AUTHORIZATION,
            format!("Bearer {}:{}", cfg.token, cfg.pin).parse().unwrap(),
        );
        let bridge = Arc::new(Bridge::with_config_path(cfg, config));
        let request = || Query(serde_json::from_value(json!({})).unwrap());
        assert_eq!(
            mod_cards_route(State(bridge.clone()), HeaderMap::new(), request())
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );

        let snapshot = || async {
            let response = mod_cards_route(State(bridge.clone()), headers.clone(), request()).await;
            assert_eq!(response.status(), StatusCode::OK);
            let bytes = axum::body::to_bytes(response.into_body(), 2 * 1024 * 1024)
                .await
                .unwrap();
            serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()
        };
        let full = snapshot().await;
        assert_eq!(full["cards"].as_array().unwrap().len(), 1);
        assert_eq!(full["cards"][0]["mod_id"], "couriers");
        assert_eq!(full["cards"][0]["actions"][0]["pin"]["x"], 120.5);
        let baseline = json!({"jobs":null,"lots":null,"radio":[{"name":"City","genre":""}]});

        let moved = dir.with_file_name("unpublished");
        fs::rename(&dir, &moved).unwrap();
        symlink(moved, &dir).unwrap();
        assert_eq!(snapshot().await, baseline);
        fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }

    #[tokio::test(flavor = "current_thread")]
    async fn unpair_rotates_credentials_and_terminates_active_streams() {
        let dir = std::env::temp_dir().join(format!(
            "ifruit-unpair-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let cfg_path = dir.join("companion.json");
        let (cfg, _) = Config::load_or_create(&cfg_path).unwrap();
        let old_token = cfg.token.clone();
        let old_pin = cfg.pin.clone();
        let paired_marker = dir.join("companion.json.paired");
        fs::write(&paired_marker, b"marker").unwrap();

        let bridge = Arc::new(Bridge::with_config_path(cfg, cfg_path.clone()));
        let auth_rx = bridge.auth_tx.subscribe();
        let mut viewer = ViewerStream::new(Arc::clone(&bridge));

        let mut old_headers = HeaderMap::new();
        old_headers.insert(
            header::AUTHORIZATION,
            format!("Bearer {old_token}:{old_pin}").parse().unwrap(),
        );
        let empty = Query(serde_json::from_value(json!({})).unwrap());
        assert_eq!(
            unpair_route(State(Arc::clone(&bridge)), old_headers.clone(), empty)
                .await
                .status(),
            StatusCode::OK
        );
        assert!(!paired_marker.exists());
        assert!(auth_rx.has_changed().unwrap());
        let saved: Config = serde_json::from_slice(&fs::read(&cfg_path).unwrap()).unwrap();
        assert_ne!(saved.token, old_token);

        let empty = Query(serde_json::from_value(json!({})).unwrap());
        assert_eq!(
            status(State(Arc::clone(&bridge)), old_headers, empty)
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );

        let mut new_headers = HeaderMap::new();
        new_headers.insert(
            header::AUTHORIZATION,
            format!("Bearer {}:{}", saved.token, saved.pin)
                .parse()
                .unwrap(),
        );
        let empty = Query(serde_json::from_value(json!({})).unwrap());
        assert_eq!(
            status(State(Arc::clone(&bridge)), new_headers, empty)
                .await
                .status(),
            StatusCode::OK
        );

        assert!(viewer.next().await.is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn handset_requires_bearer_and_live_key() {
        let (bridge, q) = paired();
        let mut h = HeaderMap::new();
        h.insert(header::AUTHORIZATION, "invalid".parse().unwrap());
        assert_eq!(
            handset_route(State(bridge.clone()), h.clone(), q)
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );
        let auth = {
            let cfg = bridge.config.read().unwrap();
            format!("Bearer {}:{}", cfg.token, cfg.pin)
        };
        h.insert(header::AUTHORIZATION, auth.parse().unwrap());
        for key in ["../audio.rpf", "ring1", "0000000000000000"] {
            let q = Query(serde_json::from_value(json!({"key":key})).unwrap());
            assert_eq!(
                handset_route(State(bridge.clone()), h.clone(), q)
                    .await
                    .status(),
                StatusCode::NOT_FOUND
            );
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn gallery_routes_enforce_auth_and_reject_traversal() {
        let (bridge, query) = paired();
        assert_eq!(
            gallery_list_route(
                State(Arc::clone(&bridge)),
                HeaderMap::new(),
                Query(serde_json::from_value(json!({})).unwrap())
            )
            .await
            .status(),
            StatusCode::UNAUTHORIZED
        );
        let response =
            gallery_list_route(State(Arc::clone(&bridge)), HeaderMap::new(), query).await;
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), 128 * 1024)
            .await
            .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let photos = body["photos"]
            .as_array()
            .expect("Android and web Gallery envelope");
        assert!(photos.len() <= 200);
        for photo in photos {
            assert!(crate::gallery::is_valid_photo_name(
                photo["name"].as_str().unwrap()
            ));
            assert!(photo["size"].is_u64() && photo["mtime"].is_u64());
        }
        let (tok, pin) = {
            let cfg = bridge.config.read().unwrap();
            (cfg.token.clone(), cfg.pin.clone())
        };
        let bad_q = Query(
            serde_json::from_value(json!({"t": tok, "pin": pin, "name": "../secret"})).unwrap(),
        );
        assert_eq!(
            gallery_photo_route(State(Arc::clone(&bridge)), HeaderMap::new(), bad_q)
                .await
                .status(),
            StatusCode::BAD_REQUEST
        );
    }

    #[test]
    fn quick_messages_arms_wake_and_delayed_select_and_cancels_on_stow() {
        let (bridge, _) = paired();
        assert!(apply_quick_messages(&bridge).is_ok());
        assert_eq!(bridge.pop_command(), Some(Control::Open));
        assert!(
            bridge
                .commands
                .lock()
                .unwrap()
                .quick_messages_until
                .is_some()
        );

        let mut q = InputQueue::new(Instant::now());
        let t0 = Instant::now();
        let mut keys = Vec::new();
        q.tick(
            t0,
            |k, d| {
                keys.push((k, d));
                true
            },
            &bridge,
            true,
            true,
            true,
        );
        assert!(
            bridge
                .commands
                .lock()
                .unwrap()
                .quick_messages_select_at
                .is_some()
        );
        q.tick(
            t0 + Duration::from_millis(200),
            |k, d| {
                keys.push((k, d));
                true
            },
            &bridge,
            true,
            true,
            true,
        );
        assert_eq!(keys, vec![(0x0D, true)]);

        assert!(apply_quick_messages(&bridge).is_ok());
        bridge.commands.lock().unwrap().queue.clear();
        bridge.set_visible(false);
        assert!(apply_quick_messages(&bridge).is_ok());
        assert!(bridge.try_enqueue(&[Control::Stow], false).is_ok());
        assert!(
            bridge
                .commands
                .lock()
                .unwrap()
                .quick_messages_until
                .is_none()
        );
    }

    #[cfg(not(feature = "standalone"))]
    #[test]
    fn story_answer_waits_for_native_screen_and_releases_with_focus_loss() {
        let sc = StoryCallState::default();
        let now = Instant::now();
        let (tx, _rx) = tokio::sync::mpsc::channel(4);
        let ringing = Some((7, 2, false));
        let updated = Some((7, 3, false));
        let answer = |rev| {
            sc.queue_action(
                1,
                7,
                rev,
                StoryCallAction::Answer,
                Some(tx.clone()),
                ringing,
                now,
            )
        };
        assert!(!answer(2), "no handset ready");
        sc.set_ready(1, true);
        assert!(!answer(2), "no audio hook");
        sc.test_audio.store(true, Ordering::Relaxed);
        assert!(!answer(0));
        assert!(!answer(3));
        assert!(!sc.queue_action(1, 7, 2, StoryCallAction::Hangup, None, ringing, now));
        assert!(!sc.queue_action(1, 7, 2, StoryCallAction::Answer, None, ringing, now));
        assert!(answer(1));
        assert!(!answer(1), "do not inject a second press");
        let t = now + Duration::from_secs(6);
        sc.refresh_gates(true, false, 7, t);
        assert_eq!(sc.poll_key_edge(ringing, -1, t), None);
        assert_eq!(sc.owner(7, t), None, "not routed while ringing");
        assert_eq!(sc.poll_key_edge(updated, 15, t), Some((0x26, true)));
        assert_eq!(sc.poll_key_edge(updated, 15, t), None);
        assert_eq!(sc.poll_key_edge(None, -1, t), Some((0x26, false)));
        sc.key_failed(0x26, false);
        assert_eq!(sc.poll_key_edge(None, -1, t), Some((0x26, false)));
        assert_eq!(sc.poll_key_edge(None, -1, t), None);
        sc.refresh_gates(false, true, 7, t);
        assert_eq!(sc.owner(7, t + Duration::from_secs(1)), Some(1));
        let connected = Some((7, 4, true));
        assert!(sc.queue_action(1, 7, 4, StoryCallAction::Hangup, None, connected, t));
        assert!(sc.poll_key_edge(connected, 4, t).is_some());
        // A script can keep playing after the user tries to hang up.
        let later = t + Duration::from_millis(250);
        assert_eq!(sc.poll_key_edge(connected, 4, later), None);
        assert_eq!(sc.poll_key_edge(None, -1, later), Some((0x1b, false)));
        sc.refresh_gates(false, true, 7, later);
        assert_eq!(sc.owner(7, later), Some(1));
        assert_eq!(sc.owner(7, t + StoryCallState::LEASE_TTL), None);

        // Rejected key-down cannot leave a live reservation or a spurious up.
        sc.refresh_gates(false, false, 0, t);
        assert!(answer(2));
        assert_eq!(sc.poll_key_edge(ringing, 15, now), Some((0x26, true)));
        sc.key_failed(0x26, true);
        assert!(sc.inner().lease.is_none());
        assert_eq!(sc.poll_key_edge(ringing, 15, now), None);
    }

    #[cfg(not(feature = "standalone"))]
    #[test]
    fn story_call_never_replays_stale_or_disconnected_actions() {
        let sc = StoryCallState::default();
        sc.test_audio.store(true, Ordering::Relaxed);
        let now = Instant::now();
        let (tx, _rx) = tokio::sync::mpsc::channel(4);
        let ringing = Some((7, 2, false));
        let answer = || {
            sc.queue_action(
                1,
                7,
                2,
                StoryCallAction::Answer,
                Some(tx.clone()),
                ringing,
                now,
            )
        };
        sc.set_ready(1, true);
        for (live, mobile, elapsed) in [
            (Some((8, 2, false)), 15, Duration::ZERO),
            (Some((7, 1, false)), 15, Duration::ZERO),
            (ringing, 4, Duration::ZERO),
            (ringing, 15, StoryCallState::RING_ACTION_TTL),
        ] {
            assert!(answer());
            assert_eq!(sc.poll_key_level(live, mobile, now + elapsed), None);
            assert_eq!(sc.poll_key_level(ringing, 15, now + elapsed), None);
            assert!(sc.inner().lease.is_none());
        }
        assert!(answer());
        sc.refresh_gates(false, true, 7, now);
        assert!(sc.inner().lease.is_none(), "PC answered first");
        assert!(answer());
        assert!(sc.release_audio(1, 7));
        assert_eq!(sc.poll_key_level(ringing, 15, now), None);
        assert!(answer());
        sc.set_ready(1, false);
        assert_eq!(sc.poll_key_level(ringing, 15, now), None);
        assert!(sc.inner().lease.is_none());

        sc.set_ready(1, true);
        assert!(answer());
        assert_eq!(sc.poll_key_level(ringing, -1, now), None);
        assert_eq!(sc.poll_key_level(ringing, 15, now), Some(0x26));
        assert_eq!(
            sc.poll_key_level(ringing, 15, now + Duration::from_millis(40)),
            Some(0x26)
        );
        let connected = Some((7, 3, true));
        assert_eq!(
            sc.poll_key_level(connected, 4, now + Duration::from_millis(50)),
            None
        );
        assert!(sc.queue_action(1, 7, 3, StoryCallAction::Hangup, None, connected, now));
        assert_eq!(sc.poll_key_level(connected, 4, now), Some(0x1b));
        assert_eq!(
            sc.poll_key_level(connected, 4, now + Duration::from_millis(40)),
            Some(0x1b)
        );
        assert_eq!(
            sc.poll_key_level(connected, 4, now + Duration::from_millis(800)),
            Some(0x1b)
        );
        assert_eq!(
            sc.poll_key_level(connected, 4, now + Duration::from_millis(1200)),
            None
        );
        assert!(sc.queue_action(1, 7, 2, StoryCallAction::Decline, None, ringing, now));
        assert_eq!(sc.poll_key_level(ringing, -1, now), None);
        sc.refresh_gates(false, true, 7, now);
        assert_eq!(
            sc.poll_key_level(connected, 4, now),
            None,
            "never turn Decline into Hangup"
        );
        assert!(sc.queue_action(1, 7, 2, StoryCallAction::Decline, None, ringing, now));
        assert_eq!(sc.poll_key_level(ringing, -1, now), None);
        let shown = now + Duration::from_secs(6);
        assert_eq!(sc.poll_key_level(ringing, 15, shown), Some(0x1b));
        sc.disconnect(1);
        assert_eq!(sc.poll_key_level(ringing, 15, shown), None);
    }

    #[cfg(not(feature = "standalone"))]
    #[test]
    fn story_audio_drops_queued_pcm_after_transfer_expiry_or_backpressure() {
        let sc = StoryCallState::default();
        sc.test_audio.store(true, Ordering::Relaxed);
        let now = Instant::now();
        let (tx, mut rx) = tokio::sync::mpsc::channel(1);
        let connected = Some((7, 3, true));
        let claim = || sc.claim_audio(1, 7, tx.clone(), connected, now);
        let packet = |id: u32| {
            let mut p = [0u8; crate::story_call_audio::PACKET_LEN];
            p[..4].copy_from_slice(b"IFCA");
            p[4..8].copy_from_slice(&id.to_le_bytes());
            Arc::from(p.as_slice())
        };
        assert!(!claim());
        sc.set_ready(1, true);
        sc.set_ready(2, true);
        assert!(!sc.claim_audio(1, 7, tx.clone(), Some((7, 2, false)), now));
        assert!(claim());
        assert!(!sc.claim_audio(2, 7, tx.clone(), connected, now));
        assert!(!sc.ack_audio(2, 7, connected, now));
        assert!(!sc.release_audio(2, 7));
        assert!(!sc.release_audio(1, 8));
        let first = sc.generation().unwrap();
        sc.forward(packet(8), first, connected, now);
        sc.forward(Arc::from(&b"IFCA"[..]), first, connected, now);
        assert!(rx.try_recv().is_err());
        sc.forward(packet(7), first, connected, now);
        let frame = rx.try_recv().unwrap();
        assert!(sc.may_send(1, &frame, connected, now));
        assert!(!sc.may_send(2, &frame, connected, now));
        assert!(sc.release_audio(1, 7));
        assert!(claim());
        assert!(
            !sc.may_send(1, &frame, connected, now),
            "same socket and call, older lease"
        );
        sc.forward(packet(7), first, connected, now);
        assert!(
            rx.try_recv().is_err(),
            "the mixer's old generation is stale too"
        );
        let second = sc.generation().unwrap();
        assert_ne!(second, first);
        sc.forward(packet(7), second, connected, now);
        sc.forward(packet(7), second, connected, now);
        assert_eq!(sc.owner(7, now), None, "full queue restores PC audio");
        assert!(!sc.may_send(1, &rx.try_recv().unwrap(), connected, now));
        assert!(claim());
        let ack = now + Duration::from_millis(300);
        assert!(sc.ack_audio(1, 7, connected, ack));
        assert_eq!(sc.owner(7, now + StoryCallState::LEASE_TTL), Some(1));
        assert!(!sc.ack_audio(1, 7, connected, ack + StoryCallState::LEASE_TTL));
        assert!(sc.inner().lease.is_none());
        assert!(claim());
        sc.forward(packet(7), sc.generation().unwrap(), connected, now);
        assert!(!sc.may_send(1, &rx.try_recv().unwrap(), connected, ack));
        assert_eq!(sc.owner(7, ack), None);
        assert!(claim());
        drop(rx);
        sc.forward(packet(7), sc.generation().unwrap(), connected, now);
        assert!(sc.inner().lease.is_none());
    }
}
