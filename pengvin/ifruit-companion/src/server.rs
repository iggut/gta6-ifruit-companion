use std::convert::Infallible;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::{FileTypeExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::{Query, State};
use axum::http::{StatusCode, header};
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

use crate::{HEIGHT, WIDTH};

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
                let mut file = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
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

    fn generate() -> Result<Self, String> {
        let mut entropy = [0u8; 10];
        fs::File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(&mut entropy))
            .map_err(|e| format!("read /dev/urandom: {e}"))?;
        let token = entropy[..8]
            .iter()
            .fold(String::with_capacity(16), |mut out, byte| {
                use std::fmt::Write as _;
                let _ = write!(out, "{byte:02x}");
                out
            });
        let pin = format!("{:04}", u16::from_le_bytes([entropy[8], entropy[9]]) % 10_000);
        Ok(Self { token, pin })
    }
}

#[derive(Deserialize)]
struct Request {
    t: Option<String>,
    pin: Option<String>,
    btn: Option<String>,
    ms: Option<u64>,
}

impl Request {
    fn authorized(&self, config: &Config) -> bool {
        let token = self.t.as_deref().unwrap_or_default();
        let pin = self.pin.as_deref().unwrap_or_default();
        bool::from(
            token.as_bytes().ct_eq(config.token.as_bytes())
                & pin.as_bytes().ct_eq(config.pin.as_bytes()),
        )
    }
}

pub enum Control {
    Open,
    Stow,
    Button(u8, Duration),
}

impl Control {
    pub fn key(self, visible: bool) -> Option<(u8, Duration)> {
        match self {
            Self::Open if !visible => Some((0x26, Duration::from_millis(90))),
            Self::Stow if visible => Some((0x08, Duration::from_millis(90))),
            Self::Button(key, duration) if visible || key == 0x26 => Some((key, duration)),
            _ => None,
        }
    }
}

pub struct Bridge {
    config: Config,
    commands: SyncSender<Control>,
    pub ready: AtomicBool,
    pub visible: Arc<AtomicBool>,
    pub stopping: AtomicBool,
    frames: AtomicU64,
    pub latest: watch::Sender<Option<Bytes>>,
}

impl Bridge {
    pub fn new(config: Config, commands: SyncSender<Control>) -> Self {
        let (latest, _) = watch::channel(None);
        Self {
            config,
            commands,
            latest,
            ready: AtomicBool::new(false),
            visible: Arc::new(AtomicBool::new(false)),
            stopping: AtomicBool::new(false),
            frames: AtomicU64::new(0),
        }
    }

    pub fn has_viewer(&self) -> bool {
        self.latest.receiver_count() > 0
    }

    pub fn publish(&self, jpeg: Vec<u8>) {
        let mut part = format!(
            "--frame\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\n\r\n",
            jpeg.len()
        )
        .into_bytes();
        part.extend(jpeg);
        part.extend_from_slice(b"\r\n");
        self.latest.send_replace(Some(Bytes::from(part)));
        self.frames.fetch_add(1, Ordering::Relaxed);
    }

    fn command(&self, control: Control) -> Response {
        if !self.ready.load(Ordering::Relaxed) {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({"ok": false, "error": "loading"})),
            )
                .into_response();
        }
        match self.commands.try_send(control) {
            Ok(()) => Json(json!({"ok": true})).into_response(),
            Err(TrySendError::Full(_)) => (
                StatusCode::TOO_MANY_REQUESTS,
                Json(json!({"ok": false, "error": "busy"})),
            )
                .into_response(),
            Err(TrySendError::Disconnected(_)) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
        }
    }
}

fn rejected() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({"ok": false, "error": "unauthorized"})),
    )
        .into_response()
}

async fn status(State(bridge): State<Arc<Bridge>>, Query(req): Query<Request>) -> Response {
    if !req.authorized(&bridge.config) {
        return rejected();
    }
    let visible = bridge.visible.load(Ordering::Relaxed);
    let frames = bridge.frames.load(Ordering::Relaxed);
    Json(json!({
        "unlocked": true,
        "phone_visible": visible,
        "game_hooked": bridge.ready.load(Ordering::Relaxed),
        "mode": if visible { "phone" } else { "hidden" },
        "width": if frames > 0 { WIDTH } else { 0 },
        "height": if frames > 0 { HEIGHT } else { 0 },
        "frames": frames
    }))
    .into_response()
}

async fn stream(State(bridge): State<Arc<Bridge>>, Query(req): Query<Request>) -> Response {
    if !req.authorized(&bridge.config) {
        return rejected();
    }
    let frames = WatchStream::new(bridge.latest.subscribe())
        .filter_map(|frame| frame.map(Ok::<_, Infallible>));
    (
        [
            (
                header::CONTENT_TYPE,
                "multipart/x-mixed-replace; boundary=frame",
            ),
            (header::CACHE_CONTROL, "no-store"),
        ],
        Body::from_stream(frames),
    )
        .into_response()
}

async fn input(State(bridge): State<Arc<Bridge>>, Query(req): Query<Request>) -> Response {
    if !req.authorized(&bridge.config) {
        return rejected();
    }
    let key = match req.btn.as_deref() {
        Some("UP") => 0x26,
        Some("DOWN") => 0x28,
        Some("LEFT") => 0x25,
        Some("RIGHT") => 0x27,
        Some("A") => 0x0D,
        Some("B") => 0x08,
        Some("X") => b'X',
        Some("Y") => b'Y',
        Some("LB") => 0x22,
        Some("RB") => 0x21,
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"ok": false, "error": "invalid_button"})),
            )
                .into_response();
        }
    };
    bridge.command(Control::Button(
        key,
        Duration::from_millis(req.ms.unwrap_or(70).clamp(60, 180)),
    ))
}

async fn unlock(State(bridge): State<Arc<Bridge>>, Query(req): Query<Request>) -> Response {
    if !req.authorized(&bridge.config) {
        return rejected();
    }
    bridge.command(Control::Open)
}

async fn lock(State(bridge): State<Arc<Bridge>>, Query(req): Query<Request>) -> Response {
    if !req.authorized(&bridge.config) {
        return rejected();
    }
    bridge.command(Control::Stow)
}

async fn resync(State(bridge): State<Arc<Bridge>>, Query(req): Query<Request>) -> Response {
    if !req.authorized(&bridge.config) {
        return rejected();
    }
    bridge.latest.send_replace(None);
    Json::<Value>(json!({"ok": true})).into_response()
}

pub struct RunningServer {
    stop: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<()>>,
    socket: PathBuf,
}

impl RunningServer {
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
        let listener =
            UnixListener::bind(&socket).map_err(|e| format!("listen for iFruit: {e}"))?;
        fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .build()
            .map_err(|e| e.to_string())?;
        let app = Router::new()
            .route("/api/status", get(status))
            .route("/api/input", post(input))
            .route("/api/unlock", post(unlock))
            .route("/api/lock", post(lock))
            .route("/api/resync", post(resync))
            .route("/stream", get(stream))
            .with_state(bridge);
        let (stop, done) = oneshot::channel();
        let task = thread::Builder::new()
            .name("ifruit-http".into())
            .spawn(move || {
                runtime.block_on(async move {
                    let Ok(listener) = tokio::net::UnixListener::from_std(listener) else {
                        return;
                    };
                    tokio::pin!(done);
                    loop {
                        tokio::select! {
                            result = listener.accept() => {
                                let Ok((stream, _)) = result else { break };
                                let service = TowerToHyperService::new(app.clone());
                                tokio::spawn(async move {
                                    let _ = http1::Builder::new()
                                        .serve_connection(TokioIo::new(stream), service).await;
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
        let _ = fs::remove_file(&self.socket);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_config_path(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir()
            .join(format!("ifruit-test-{label}-{}-{nanos}", std::process::id()))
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
        assert_eq!(Control::Stow.key(true).map(|(k, _)| k), Some(0x08));
        assert_eq!(Control::Stow.key(false), None);
        assert_eq!(
            Control::Button(0x26, Duration::from_millis(70))
                .key(false)
                .map(|(k, _)| k),
            Some(0x26)
        );
        assert_eq!(Control::Button(0x0D, Duration::from_millis(70)).key(false), None);
        assert_eq!(
            Control::Button(0x0D, Duration::from_millis(70))
                .key(true)
                .map(|(k, _)| k),
            Some(0x0D)
        );
    }
}
