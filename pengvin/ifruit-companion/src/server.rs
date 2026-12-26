#[path = "cues.rs"]
pub(crate) mod cues;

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
use std::sync::{Arc, Mutex};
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
    None => "0.6.0",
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

#[derive(Deserialize)]
struct Request {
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

pub struct PendingControls {
    #[cfg(unix)]
    editor: Option<Route>,
    #[cfg(unix)]
    insertion: Option<EditorRequest>,
    #[cfg(unix)]
    editor_feedback: Option<(u64, cues::Cue, Instant)>,
    route_id: Arc<AtomicU32>,
    #[cfg(unix)]
    pub(crate) call_only: bool,
    landscape: bool,
    #[cfg(unix)]
    app_ticket: u64,
    // Separate from Control so no app-only command can become a game key.
    #[cfg(unix)]
    app_action: Option<(u8, Instant)>,
    #[cfg(unix)]
    list_back: Option<Instant>,
    pub queue: VecDeque<Control>,
    pub ready: bool,
    pub opening_until: Option<Instant>,
}

impl PendingControls {
    fn route(&self) -> u32 {
        self.route_id.load(Ordering::Acquire)
    }
    #[cfg(unix)]
    fn next_route(&mut self) {
        self.app_action = None;
        self.insertion = None;
        self.editor_feedback = None;
        // Writers hold commands. The capture callbacks only need the ID.
        self.route_id
            .store(self.route().wrapping_add(1).max(1), Ordering::Release);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatusSnapshot {
    pub visible: bool,
    pub camera: bool,
    pub cell_cam: bool,
    pub viewer: bool,
    pub ready: bool,
    pub first_person: bool,
    pub third_person_phone: bool,
    pub stowing: bool,
    pub touch: bool,
    pub view_only: bool,
    pub menu_touch: bool,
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
    #[cfg(unix)]
    notice_id: u32,
    #[cfg(unix)]
    call_version: Option<(u32, u32)>,
    #[cfg(unix)]
    call_handoff: bool,
    #[cfg(unix)]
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

pub struct Bridge {
    pub(crate) sounds: cues::Sounds,
    pub(crate) config: Config,
    pub commands: Mutex<PendingControls>,
    // The HTTP fallback can take over a gesture before the old socket closes.
    pointer: Mutex<Pointer>,
    #[cfg(unix)]
    pub(crate) grid: Mutex<crate::grid::Grid>,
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
    pub(crate) notices: crate::vise::Notices,
    #[cfg(unix)]
    pub(crate) calls: crate::vise::Actions,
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
    #[cfg(unix)]
    published_route: AtomicU32,
    pub status_tx: watch::Sender<StatusSnapshot>,
}

impl Bridge {
    pub fn new(config: Config) -> Self {
        let (latest, _) = watch::channel(None);
        let initial_status = StatusSnapshot {
            visible: false,
            camera: false,
            cell_cam: false,
            viewer: false,
            ready: false,
            first_person: false,
            third_person_phone: false,
            stowing: false,
            touch: false,
            view_only: false,
            menu_touch: false,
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
            #[cfg(unix)]
            notice_id: 0,
            #[cfg(unix)]
            call_version: None,
            #[cfg(unix)]
            call_handoff: false,
            #[cfg(unix)]
            ended_call_id: None,
            #[cfg(unix)]
            offer_version: None,
            stream_fps: 60,
            jpeg_quality: 62,
            has_frames: false,
        };
        let (status_tx, _) = watch::channel(initial_status);
        Self {
            config,
            pointer: Mutex::default(),
            #[cfg(unix)]
            grid: Mutex::default(),
            commands: Mutex::new(PendingControls {
                route_id: Arc::new(AtomicU32::new(1)),
                #[cfg(unix)]
                call_only: false,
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
                ready: false,
                opening_until: None,
            }),
            latest,
            #[cfg(unix)]
            published_route: AtomicU32::new(0),
            status_tx,
            sounds: cues::Sounds::default(),
            ready: AtomicBool::new(false),
            window_focused: AtomicBool::new(false),
            visible: Arc::new(AtomicBool::new(false)),
            interactive: AtomicBool::new(false),
            app_screen: AtomicBool::new(false),
            #[cfg(unix)]
            vise_overlay: AtomicBool::new(false),
            #[cfg(unix)]
            notices: crate::vise::Notices::default(),
            #[cfg(unix)]
            calls: crate::vise::Actions::default(),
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
        #[cfg(unix)]
        if route_id.is_some()
            && (!self.has_viewer() || self.picture_current(pending.route()) != Some(true))
        {
            return Err(CommandError(StatusCode::CONFLICT, "stale_route"));
        }
        Ok(pending)
    }

    #[cfg(unix)]
    pub(crate) fn capture_route(&self) -> Arc<AtomicU32> {
        Arc::clone(
            &self
                .commands
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .route_id,
        )
    }

    pub fn has_viewer(&self) -> bool {
        self.latest.receiver_count() > 0
    }

    pub fn status_snapshot(&self) -> StatusSnapshot {
        // A change or expiry warrants a push. The countdown alone does not.
        #[cfg(unix)]
        let notice_id = self.notices.id(Instant::now());
        #[cfg(unix)]
        let call = self.calls.version(Instant::now());
        #[cfg(unix)]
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
        let (menu_touch, tap_select, swipe_pages, back_only, key_capture) = if self.menu_ready() {
            let menu = self.handset.lock().unwrap_or_else(|e| e.into_inner());
            let active = menu.active() && self.page_visible(&menu, pending.route());
            (
                active,
                active && menu.tap_select(),
                active && !pending.call_only && menu.swipe_pages(),
                active && menu.back_only(),
                active && menu.key_capture(),
            )
        } else {
            (false, false, false, false, false)
        };
        #[cfg(windows)]
        let (menu_touch, tap_select, swipe_pages, back_only, key_capture) =
            (false, false, false, false, false);
        let app = self.app_screen.load(Ordering::Acquire);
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
        let text_input = self.editor_available(&pending);
        #[cfg(windows)]
        let text_input = false;
        StatusSnapshot {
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
            stowing,
            menu_touch,
            tap_select,
            swipe_pages: swipe_pages && visible && viewer && !camera && !cell_cam && !stowing,
            back_only,
            key_capture,
            managed_app,
            route_id: pending.route(),
            #[cfg(unix)]
            notice_id,
            #[cfg(unix)]
            call_version,
            #[cfg(unix)]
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
            #[cfg(unix)]
            call_handoff: pending.call_only
                && call.is_some()
                && viewer
                && self.latest.receiver_count() == 1
                && visible
                && !app
                && !camera
                && !cell_cam
                && !stowing
                && self.window_focused.load(Ordering::Acquire)
                && !self.stopping.load(Ordering::Acquire),
            #[cfg(unix)]
            offer_version,
            #[cfg(unix)]
            touch: !pending.call_only && (menu_touch || (crate::phone_touch::available() && !app)),
            #[cfg(windows)]
            touch: menu_touch || (crate::phone_touch::available() && !app),
            #[cfg(unix)]
            view_only: pending.call_only || (app && !menu_touch && !managed_app),
            #[cfg(windows)]
            view_only: false,
            stream_fps: self.stream_fps.load(Ordering::Relaxed),
            jpeg_quality: self.jpeg_quality.load(Ordering::Relaxed),
            has_frames: self.frames.load(Ordering::Relaxed) > 0,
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

    pub fn status_json(&self) -> Value {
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
            "touch": snap.touch,
            "view_only": snap.view_only,
            "menu_touch": snap.menu_touch,
            "tap_select": snap.tap_select,
            "swipe_pages": snap.swipe_pages,
            "back_only": snap.back_only,
            "key_capture": snap.key_capture,
            "scoped_input": cfg!(unix),
            "frame_routes": cfg!(unix),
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
            "game_hooked": snap.ready,
            "first_person": snap.first_person,
            "third_person_phone": snap.third_person_phone,
            "stowing": snap.stowing,
            "stream_fps": snap.stream_fps,
            "jpeg_quality": snap.jpeg_quality,
            "mode": mode,
            "width": if frames > 0 { WIDTH } else { 0 },
            "height": if frames > 0 { HEIGHT } else { 0 },
            "back_presses": self.back_presses.load(Ordering::Relaxed),
            "frames": frames
        });
        #[cfg(unix)]
        let status = {
            let mut status = status;
            status["standby_notices"] = Value::Bool(true);
            status["notice"] = self.notices.json(Instant::now());
            if snap.call_handoff {
                status["call_handoff"] = Value::Bool(true);
            } else if snap.call_version.is_some() {
                status["phone_call"] = self.calls.json(Instant::now());
            } else if let Some(id) = snap.ended_call_id {
                status["ended_call_id"] = json!(id);
            } else if snap.offer_version.is_some() && self.offer_available(Instant::now()) {
                status["phone_offer"] = self.offers.json(Instant::now());
            }
            status
        };
        status
    }

    pub fn should_suppress_third_person(&self, now_ms: u64) -> bool {
        if !self.stay_third_person.load(Ordering::Relaxed)
            || self.cell_cam_active.load(Ordering::Relaxed)
        {
            return false;
        }
        let viewer_seen = self.viewer_last_ms.load(Ordering::Relaxed);
        self.has_viewer()
            // A stream that is reconnecting drops its receiver for a moment; keep the
            // 3rd-person presentation across that gap instead of slipping into the title's
            // own phone close-up (state -1).
            || (viewer_seen != 0 && now_ms.saturating_sub(viewer_seen) < 4000)
            || (self.suppress_latch.load(Ordering::Relaxed) && self.visible.load(Ordering::Relaxed))
            || now_ms < self.suppress_until_ms.load(Ordering::Relaxed)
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
        let size = jpeg.len() + if tagged { 18 } else { 0 };
        let header =
            format!("--frame\r\nContent-Type: image/jpeg\r\nContent-Length: {size}\r\n\r\n");
        let mut part = Vec::with_capacity(header.len() + size + 2);
        part.extend_from_slice(header.as_bytes());
        if tagged {
            part.extend_from_slice(b"\xff\xd8\xff\xef\x00\x10IFRT1:");
            part.extend_from_slice(format!("{route:08X}").as_bytes());
            part.extend_from_slice(&jpeg[2..]);
        } else {
            part.extend_from_slice(jpeg);
        }
        part.extend_from_slice(b"\r\n");
        // Serialize the last visibility check with the stow-time cache clear.
        self.latest.send_if_modified(|frame| {
            if !current() || !self.visible.load(Ordering::Relaxed) || !self.has_viewer() {
                return false;
            }
            *frame = Some(Bytes::from(part));
            #[cfg(unix)]
            self.published_route.store(route, Ordering::Release);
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
            cancel_touch();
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
        pending.list_back = None;
        self.stow_active.store(false, Ordering::Release);
        if active {
            self.interactive.store(false, Ordering::Release);
            let mut pointer = self.pointer.lock().unwrap_or_else(|e| e.into_inner());
            if pointer.interrupt(None) {
                cancel_touch();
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
                    cancel_touch();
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
        pending.editor = matches!(route, Route::Editor { .. }).then_some(route);
        pending.queue.clear();
        pending.opening_until = None;
        pending.ready = false;
        self.stow_active.store(false, Ordering::Relaxed);
        let mut pointer = self.pointer.lock().unwrap_or_else(|e| e.into_inner());
        self.handset
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reset();
        if pointer.interrupt(None) {
            cancel_touch();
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
        let manual_back = !sequence && matches!(controls, [Control::Button(0x1b, _)]);
        let mut pending = self.commands.lock().unwrap_or_else(|e| e.into_inner());
        // A delayed Up from a closed app must never become a legacy wake.
        // Likewise an unscoped key cannot select an item in a newly opened app.
        #[cfg(unix)]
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
        {
            return Err(CommandError(StatusCode::CONFLICT, "stale_route"));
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
        if !manual_back {
            self.grid
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .interrupt_return();
        }
        let queue = &mut pending.queue;
        if controls == [Control::Stow] {
            // A fast wake/lock pair can arrive entirely between game ticks.
            queue.clear();
            self.stow_active
                .store(visible || opening, Ordering::Relaxed);
            if visible || opening {
                queue.push_back(Control::Stow);
            }
            return Ok(Json(
                json!({"ok": true, "stowing": true, "phone_visible": visible}),
            ));
        }
        // New actions cancel both a pending first Esc and subsequent retries.
        queue.retain(|c| *c != Control::Stow);
        // Older clients wake with a single Up. Mark that intent at receipt:
        // Up in an existing swipe sequence must never reopen a closed phone.
        if controls == [Control::Open]
            || (!visible && matches!(controls, [Control::Button(0x26, _)]))
        {
            if !visible && !opening {
                queue.clear();
                queue.push_back(Control::Open);
            }
            self.stow_active.store(false, Ordering::Relaxed);
            return Ok(Json(json!({"ok": true, "queued": queue.len()})));
        }
        if enqueue_controls(queue, controls, replace || manual_back) {
            let queued = queue.len();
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
                        if self
                            .grid
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .manual_back(route_id.is_some())
                        {
                            // The grid owns this one press until its recheck.
                            pending.queue.pop_back();
                        }
                        crate::gallery::cancel_touch();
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

async fn status(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    Query(req): Query<Request>,
) -> Response {
    if !request_authorized(&headers, &req, &bridge.config) {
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
}

impl ViewerStream {
    fn new(bridge: Arc<Bridge>) -> Self {
        let frames = {
            let _pending = bridge.commands.lock().unwrap_or_else(|e| e.into_inner());
            WatchStream::new(bridge.latest.subscribe())
        };
        Self {
            frames: Some(frames),
            bridge,
        }
    }
}

impl Drop for ViewerStream {
    fn drop(&mut self) {
        let bridge = &self.bridge;
        let mut pending = bridge.commands.lock().unwrap_or_else(|e| e.into_inner());
        drop(self.frames.take());
        if !bridge.has_viewer() {
            #[cfg(unix)]
            {
                // A new viewer can connect before the next game tick.
                pending.list_back = None;
                pending.app_action = None;
                bridge
                    .grid
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .interrupt_return();
            }
            if bridge.camera_active.load(Ordering::Acquire) {
                // The native phone watcher is absent in camera mode. Invalidate
                // the picture and any shutter still waiting for uinput here.
                pending.queue.retain(|c| !c.is_button());
                #[cfg(unix)]
                {
                    pending.next_route();
                    bridge.camera.clear_pending();
                    bridge.latest.send_replace(None);
                }
                #[cfg(windows)]
                bridge.camera.clear();
            }
            bridge.cancel_owned_touch(HTTP_TOUCH);
            #[cfg(unix)]
            bridge
                .handset
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .reset();
        }
    }
}

impl tokio_stream::Stream for ViewerStream {
    type Item = Option<Bytes>;

    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        std::pin::Pin::new(self.frames.as_mut().expect("stream is live until drop")).poll_next(cx)
    }
}

async fn stream(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    Query(req): Query<Request>,
) -> Response {
    if !request_authorized(&headers, &req, &bridge.config) {
        return rejected();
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
    if !request_authorized(&headers, &req, &bridge.config) {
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
    if !request_authorized(&headers, &req, &bridge.config) {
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
    if !request_authorized(&headers, &req, &bridge.config) {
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
    if !request_authorized(&headers, &req, &bridge.config) {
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
    if !request_authorized(&headers, &req, &bridge.config) {
        return rejected();
    }
    // Replay the current part even when no new screen read is due. Dropping it
    // here can leave a viewer of a completely static screen waiting forever.
    bridge.latest.send_if_modified(|frame| frame.is_some());
    Json::<Value>(json!({"ok": true})).into_response()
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
    if !request_authorized(&headers, &req, &bridge.config) {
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

/// Gyro aiming: moves the host's camera-look mouse by `dx`,`dy` counts.
async fn look(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    Query(req): Query<Request>,
) -> Response {
    if !request_authorized(&headers, &req, &bridge.config) {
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

pub(crate) fn apply_camera_action(
    bridge: &Arc<Bridge>,
    action: &str,
    vk: Option<u32>,
    route_id: Option<u32>,
) -> CommandResult {
    if matches!(action, "take" | "zoom_in" | "zoom_out") {
        // Vodka uses the input queue for the shutter and zoom, so pass the
        // already-locked queue rather than acquiring the same mutex twice.
        #[cfg(windows)]
        let mut pending = bridge.camera_request(route_id)?;
        #[cfg(windows)]
        let target = &mut *pending;
        #[cfg(unix)]
        let _pending = bridge.camera_request(route_id)?;
        #[cfg(unix)]
        let target = bridge;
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
    // Never send an old camera Exit through the general menu Back handler.
    if !enqueue_controls(
        &mut pending.queue,
        &[Control::Button(vk, Duration::from_millis(55))],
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
    if !request_authorized(&headers, &req, &bridge.config) {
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

    #[cfg(unix)]
    pub(crate) fn picture_current(&self, route: u32) -> Option<bool> {
        self.latest
            .borrow()
            .as_ref()
            .map(|_| self.published_route.load(Ordering::Acquire) == route)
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
        let display = display.filter(|_| self.menu_ready());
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
            cancel_touch();
        }
    }
}

/// Session guard also runs when the server cancels an upgraded connection.
pub(crate) struct TouchSession<'a> {
    bridge: &'a Bridge,
    id: u64,
    // The socket reader processes one frame at a time. A rejected contact
    // belongs to this connection, even when another client owns the pointer.
    #[cfg(unix)]
    rejected_route: std::cell::Cell<Option<u32>>,
}

impl<'a> TouchSession<'a> {
    pub(crate) fn new(bridge: &'a Bridge) -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        Self {
            bridge,
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            #[cfg(unix)]
            rejected_route: Default::default(),
        }
    }

    pub(crate) fn send(&self, event: TouchEvent) -> CommandResult {
        apply_touch(self.bridge, Some(self), event)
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

    #[cfg(unix)]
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

fn cancel_touch() {
    crate::phone_touch::cancel_pointer();
    #[cfg(unix)]
    crate::gallery::cancel_touch();
}

impl Drop for TouchSession<'_> {
    fn drop(&mut self) {
        #[cfg(unix)]
        self.bridge.calls.disconnect(self.id);
        #[cfg(unix)]
        self.bridge.offers.disconnect(self.id);
        #[cfg(unix)]
        {
            let mut p = self
                .bridge
                .commands
                .lock()
                .unwrap_or_else(|e| e.into_inner());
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
    let pending = bridge.commands.lock().unwrap_or_else(|e| e.into_inner());
    if route_id.is_some_and(|sent| sent != pending.route()) {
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
        #[cfg(unix)]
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
    #[cfg(unix)]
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
    let owner = &mut pointer.owner;
    #[cfg(unix)]
    if bridge.app_screen.load(Ordering::Acquire) {
        let mut menu = bridge.handset.lock().unwrap_or_else(|e| e.into_inner());
        if menu.requires_route() && route_id.is_none() {
            return Err(CommandError(StatusCode::CONFLICT, "stale_route"));
        }
        // WS drops successful replies, including touch:false. A renewed
        // lease can have exactly the same route as the rejected DOWN. Do
        // not let a MOVE start that finger at the end of a swipe.
        if let (Some(socket), Some(route), Some((_, _, pressed))) = (socket, route_id, point) {
            let rejected = socket.rejected_route.get() == Some(route);
            if !pressed || !rejected {
                socket.rejected_route.set(None);
            }
            if rejected {
                return Ok(Json(json!({"ok":true,"touch":false})));
            }
        }
        if !bridge.menu_ready() || !menu.active() || (*owner == Some(id) && !menu.touching()) {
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
        menu.contact(point, wheel, held_ms);
        return Ok(Json(json!({"ok":true,"touch":true,"menu_touch":true})));
    }
    #[cfg(unix)]
    if !bridge.accepts_native_touch() {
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
            cancel_touch();
        }
        *owner = down.then_some(id);
        let (x, y) = (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
        #[cfg(unix)]
        if crate::gallery::touch(x, y, down) {
            return Ok(Json(json!({"ok": true, "gallery": true})));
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
    if !request_authorized(&headers, &req, &bridge.config) {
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
            .route("/api/input", post(input))
            .route("/api/input/seq", post(input_seq))
            .route("/api/touch", post(touch))
            .route("/api/look", post(look))
            .route("/api/camera", post(camera_action))
            .route("/api/unlock", post(unlock))
            .route("/api/lock", post(lock))
            .route("/api/resync", post(resync))
            .route("/api/config", post(config_route))
            .route("/api/ws", get(crate::ws::upgrade))
            .route("/stream", get(stream))
            .with_state(bridge);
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
    fn standby_notice_pushes_changes_without_a_viewer_or_route_switch() {
        let (bridge, _) = paired();
        let mut rx = bridge.status_tx.subscribe();
        bridge.notify_status();
        let initial = *rx.borrow_and_update();
        let status = bridge.status_json();
        assert_eq!(status["standby_notices"], true);
        assert!(status["notice"].is_null());
        assert!(!initial.visible && !initial.viewer);

        let message = r#"{"id":"contact1","name":"Shop","body":"Ready"}"#;
        let now = Instant::now();
        bridge.notices.receive("vise.phone.notify", message, now);
        bridge.notify_status();
        assert!(rx.has_changed().unwrap());
        let alert = *rx.borrow_and_update();
        assert_eq!(
            alert,
            StatusSnapshot {
                notice_id: 1,
                ..initial
            }
        );
        assert_eq!(bridge.status_json()["notice"]["id"], alert.notice_id);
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
                    "t":bridge.config.token,"pin":bridge.config.pin,"route_id":startup,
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
        let capture = |route, ms| {
            mailbox.publish_on_route(&pixels, screen.generation, 690, 1206, route);
            mailbox.update_display(Some(screen.generation), 60, now + Duration::from_millis(ms));
        };
        let publish = |stamp: crate::FrameStamp| {
            bridge.publish_if(&[0xff, 0xd8, 0xff, 0xd9], stamp.route, || {
                mailbox.current(stamp)
            })
        };
        assert_eq!(tick().unwrap()["kind"], "repaint");
        capture(first, 0);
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
        capture(first, 30);
        assert!(mailbox.take_into(&mut frame, Duration::ZERO).is_none());
        assert!(!bridge.status_snapshot().menu_touch);
        capture(active, 40);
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
            "t":bridge.config.token,"pin":bridge.config.pin,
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
                    "t": bridge.config.token,
                    "pin": bridge.config.pin,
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
        bridge.camera.set_unavailable_for_test();
        let request = |action: &str, route: Option<u32>| {
            let bridge = Arc::clone(&bridge);
            let query = Query(
                serde_json::from_value(json!({
                    "t": bridge.config.token, "pin": bridge.config.pin,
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
        for (action, key) in [("selfie", 0x43), ("light", 0x51), ("exit", 0x1b)] {
            assert_eq!(request(action, Some(first)).await, StatusCode::OK);
            assert_eq!(
                bridge.pop_command(),
                Some(Control::Button(key, Duration::from_millis(55)))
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
        // Current camera requests reached the mock unavailable mouse, stale ones did not.
        assert_eq!(
            request("look", Some(second)).await,
            StatusCode::SERVICE_UNAVAILABLE
        );
        assert_eq!(
            request("take", Some(second)).await,
            StatusCode::SERVICE_UNAVAILABLE
        );
        assert!(bridge.pop_command().is_none());
        bridge.switch_route(Route::Protected);
        assert_eq!(request("exit", None).await, StatusCode::CONFLICT);
        assert_eq!(request("take", None).await, StatusCode::CONFLICT);
        assert!(bridge.pop_command().is_none());
    }

    #[test]
    fn camera_scoped_requests_require_a_live_viewer_even_with_a_cached_picture() {
        let bridge = native_phone();
        let latest = crate::LatestRgba::with_route(bridge.capture_route());
        bridge.camera.set_unavailable_for_test();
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
    async fn camera_final_viewer_drop_invalidates_keys_picture_and_in_flight_mouse_batch() {
        let bridge = native_phone();
        let latest = crate::LatestRgba::with_route(bridge.capture_route());
        let connect = || {
            let query = Query(
                serde_json::from_value(json!({
                    "t": bridge.config.token, "pin": bridge.config.pin
                }))
                .unwrap(),
            );
            stream(State(bridge.clone()), HeaderMap::new(), query)
        };
        bridge.set_camera_mode(true, &latest);
        let first = connect().await;
        let last = connect().await;
        let route = bridge.status_snapshot().route_id;
        let generation = bridge.camera.generation_for_test();
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        drop(first);
        assert!(apply_camera_action(&bridge, "exit", None, Some(route)).is_ok());
        assert_eq!(bridge.camera.generation_for_test(), generation);
        drop(last);
        let _new = connect().await;
        assert_ne!(bridge.camera.generation_for_test(), generation);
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
        assert!(during.view_only && !during.touch && !during.stowing);
        assert_ne!(during.route_id, before);
        assert_eq!(bridge.command(Control::Stow).status(), StatusCode::CONFLICT);
        assert_eq!(bridge.command(Control::Open).status(), StatusCode::CONFLICT);
        tick(500);
        bridge.protect_call(false);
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
        bridge.switch_route(Route::Protected);
        mailbox.update_display(Some(8), 60, now);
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
        bridge.camera.set_unavailable_for_test();
        let look_q = |b: &Bridge| {
            Query(
                serde_json::from_value(json!({
                    "t": b.config.token,
                    "pin": b.config.pin,
                    "dx": 10.0,
                    "dy": -5.0,
                }))
                .unwrap(),
            )
        };
        let action_q = |b: &Bridge, action: &str| {
            Query(
                serde_json::from_value(json!({
                    "t": b.config.token,
                    "pin": b.config.pin,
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

        // Ready + focused + camera active, but uinput unavailable -> 503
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
                StatusCode::SERVICE_UNAVAILABLE,
                "{action}"
            );
        }
        bridge.camera.shutdown();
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
                "t": bridge.config.token,
                "pin": bridge.config.pin,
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
            format!("Bearer {}:{}", bridge.config.token, bridge.config.pin)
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
        custom.insert("x-ifruit-token", bridge.config.token.parse().unwrap());
        custom.insert("x-ifruit-pin", bridge.config.pin.parse().unwrap());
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
}
