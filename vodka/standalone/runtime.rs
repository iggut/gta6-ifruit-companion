// SPDX-License-Identifier: GPL-3.0-or-later
//! Vodka's adapter for the shared companion protocol, widget hooks, and input queue.
use std::sync::{Arc, Mutex, OnceLock};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

use larp_gpu::phone_companion as capture;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use crate::ifruit_host::Host;
use crate::input_queue::InputQueue;
use crate::server::{self, Bridge, Control, RunningServer};

static INSTANCE: OnceLock<Arc<Bridge>> = OnceLock::new();
static VIEWFINDER_SEEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static VIEWFINDER_GONE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub struct Session {
    _server: RunningServer,
    bridge: Arc<Bridge>,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.bridge.stopping.store(true, Relaxed);
        crate::phone_touch::disarm();
    }
}

pub fn focused() -> bool {
    let mut process = 0;
    // SAFETY: both calls are read-only Win32 queries.
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), &mut process);
        process != 0 && process == GetCurrentProcessId()
    }
}

pub fn start(hash: &str, base: usize) -> Result<Option<Session>, String> {
    if std::env::var_os("LARP_IFRUIT").is_none_or(|value| value != "1") {
        return Ok(None);
    }
    // Shares the title's layout with the PengVIn phone widget hooks.
    if hash != "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93" {
        return Err("iFruit needs retail Series X 1.0.2.1".into());
    }
    let config = std::path::PathBuf::from(
        std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA unavailable")?
    ).join("larp").join("ifruit_companion.json");
    let port = match std::env::var("LARP_PHONE_PORT") {
        Ok(port) => port.parse().ok().filter(|port| *port > 0).ok_or("invalid LARP_PHONE_PORT")?,
        Err(_) => 8769,
    };
    let (config_value, created) = server::Config::load_or_create(&config)?;
    if created {
        tracing::info!(path = %config.display(), "iFruit: pairing config created");
    }
    let bridge = Arc::new(Bridge::new(config_value));
    bridge.stream_fps.store(capture::fps_limit(), Relaxed);
    let server = RunningServer::start(Arc::clone(&bridge), port)?;
    capture::start_encoder().map_err(|error| error.to_string())?;
    INSTANCE.set(Arc::clone(&bridge)).map_err(|_| "iFruit already running")?;
    // SAFETY: verified the original title image and the title has not started yet.
    unsafe { crate::phone_touch::install_phone(Host::new(base)) };
    crate::ifruit_view::install(base, &bridge);
    std::thread::Builder::new().name("ifruit-frame".into()).spawn({
        let bridge = Arc::clone(&bridge);
        move || frames(bridge)
    }).map_err(|error| error.to_string())?;
    tracing::info!(port, "iFruit: standalone companion listening on loopback");
    Ok(Some(Session { _server: server, bridge }))
}

fn frames(bridge: Arc<Bridge>) {
    let mut subscribed = false;
    let mut seq = 0;
    while !bridge.stopping.load(Relaxed) {
        let has_viewer = bridge.has_viewer();
        if has_viewer != subscribed {
            if has_viewer {
                capture::client_connected();
                if !capture::is_unlocked() {
                    capture::set_unlocked(true);
                }
                // The frame bus may still contain the previous viewer's last image.
                if let Some((current, _)) = capture::wait_frame(0, 0) {
                    seq = current;
                }
            } else {
                capture::client_disconnected();
            }
            subscribed = has_viewer;
        }
        if let Some((current, jpeg)) = capture::wait_frame(seq, 16) {
            seq = current;
            bridge.publish(&jpeg);
        }
    }
    if subscribed {
        capture::client_disconnected();
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Input {
    pub key: u8,
    pub aim: [f32; 2],
}

struct Controls {
    queue: InputQueue,
    key: u8,
}

static CONTROLS: OnceLock<Mutex<Controls>> = OnceLock::new();

pub(crate) fn poll(input_focused: bool, gameplay: bool) -> Input {
    let Some(bridge) = INSTANCE.get() else { return Input::default(); };
    // The title's camera viewfinder keeps the phone canvas drawn, so the
    // renderer's missing-target check cannot see it. Its HUD component is shown
    // only while the viewfinder is up; debounce the edge before switching the
    // capture over to the presented frame.
    let hud_viewfinder = crate::mouselook::hud_component_visible(0x85f4_84de);
    if hud_viewfinder {
        VIEWFINDER_GONE.store(0, Relaxed);
        let seen = VIEWFINDER_SEEN.fetch_add(1, Relaxed) + 1;
        if seen >= 2 && capture::is_phone_visible() && !capture::is_viewfinder_mode() {
            capture::set_viewfinder_mode(true);
        }
    } else {
        VIEWFINDER_SEEN.store(0, Relaxed);
        if capture::is_viewfinder_mode()
            && VIEWFINDER_GONE.fetch_add(1, Relaxed) + 1 >= 10
        {
            capture::set_viewfinder_mode(false);
        }
    }
    let now = Instant::now();
    let now_ms = crate::mono_ms();
    if bridge.has_viewer() {
        bridge.viewer_last_ms.store(now_ms, Relaxed);
    }
    let visible = capture::is_phone_visible();
    let camera = visible && capture::is_viewfinder_mode();
    let previously_visible = bridge.visible.swap(visible, Relaxed);
    if previously_visible && !visible {
        bridge.latest.send_replace(None);
        bridge.suppress_latch.store(false, Relaxed);
        bridge.suppress_until_ms.store(now_ms + 450, Relaxed);
    } else if visible && bridge.has_viewer() {
        bridge.suppress_latch.store(true, Relaxed);
    }
    let ready = gameplay || visible;
    let focused = input_focused && ready && !bridge.stopping.load(Relaxed);
    bridge.ready.store(ready, Relaxed);
    bridge.window_focused.store(focused, Relaxed);
    bridge.camera_active.store(camera, Relaxed);
    bridge.cell_cam_active.store(camera, Relaxed);

    let mut controls = CONTROLS.get_or_init(|| Mutex::new(Controls {
        queue: InputQueue::new(now),
        key: 0,
    })).lock().unwrap_or_else(|error| error.into_inner());
    let Controls { queue, key } = &mut *controls;
    queue.tick(now, |code, down| {
        *key = if down { code } else { 0 };
        if down {
            match code {
                0x26 if !visible => capture::set_unlocked(true),
                0x0d => capture::notify_select_pressed(),
                0x1b => capture::notify_back_pressed(),
                _ => {}
            }
        }
        true
    }, bridge, visible, visible && capture::interactive(), focused);
    Input { key: *key, aim: if focused && camera { bridge.camera.sample(now) } else {
        bridge.camera.clear();
        [0.0; 2]
    }}
}

/// Run widget lookups on the title's UI update thread.
pub(crate) fn pump_touch() {
    let Some(bridge) = INSTANCE.get() else { return; };
    let active = bridge.visible.load(Relaxed) && bridge.window_focused.load(Relaxed)
        && !bridge.camera_active.load(Relaxed);
    let keys = crate::phone_touch::pump(active);
    if keys.is_empty() {
        return;
    }
    let mut controls = bridge.commands.lock().unwrap_or_else(|error| error.into_inner());
    if controls.ready && !bridge.stow_active.load(Relaxed) {
        for key in keys {
            if controls.queue.len() == server::MAX_QUEUE_LEN { break; }
            controls.queue.push_back(Control::Button(key, Duration::from_millis(55)));
        }
    }
}

pub(crate) fn suppress_third_person() -> bool {
    INSTANCE.get().is_some_and(|bridge| bridge.should_suppress_third_person(crate::mono_ms()))
}
