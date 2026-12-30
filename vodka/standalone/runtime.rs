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
use crate::server::{self, Bridge, RunningServer};

#[path = "managed.rs"]
mod managed;

#[path = "wake.rs"]
pub(crate) mod wake;

pub(crate) static WAKE: wake::WakeGate = wake::WakeGate::new();

const KEEPALIVE_INTERVAL: Duration = Duration::from_millis(750);

pub(super) static INSTANCE: OnceLock<Arc<Bridge>> = OnceLock::new();
// Copy this generation into the GPU slot. Late completions must not acquire
// the generation of a reopened viewfinder. Zero means no recordable frame.
pub(super) static VIEWFINDER_ROUTE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
pub(super) static PORTRAIT_ROUTE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static VIEWFINDER_SEEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static VIEWFINDER_GONE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub struct Session {
    _relay: Option<managed::Managed>,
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
    start_for_verified_title(base)
}

/// Caller has matched the retail profile through the runner or VISE.
pub fn start_for_verified_title(base: usize) -> Result<Option<Session>, String> {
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
    let mut bridge = Bridge::with_config_path(config_value, config.clone());
    bridge.frame_routes = capture::FRAME_ROUTES;
    let bridge = Arc::new(bridge);
    bridge.stream_fps.store(capture::fps_limit(), Relaxed);
    bridge.jpeg_quality.store(capture::jpeg_quality(), Relaxed);
    let server = RunningServer::start(Arc::clone(&bridge), port)?;
    capture::start_encoder().map_err(|error| error.to_string())?;
    INSTANCE.set(Arc::clone(&bridge)).map_err(|_| "iFruit already running")?;
    // SAFETY: verified the original title image and the title has not started yet.
    unsafe { crate::phone_touch::install_phone(Host::new(base), Arc::clone(&bridge)) };
    crate::ifruit_view::install(base, &bridge);
    std::thread::Builder::new().name("ifruit-frame".into()).spawn({
        let bridge = Arc::clone(&bridge);
        move || frames(bridge)
    }).map_err(|error| error.to_string())?;
    tracing::info!(port, "iFruit: standalone companion listening on loopback");
    Ok(Some(Session { _relay: managed::vodka(&config, port), _server: server, bridge }))
}

fn frames(bridge: Arc<Bridge>) {
    let active = bridge.capture_route();
    let mut subscribed = false;
    let mut seq = 0;
    let mut last_push = Instant::now();
    while !bridge.stopping.load(Relaxed) {
        let has_viewer = bridge.has_viewer();
        if has_viewer != subscribed {
            if has_viewer {
                capture::client_connected();
                if !capture::is_unlocked() {
                    capture::set_unlocked(true);
                }
                // The frame bus may still contain the previous viewer's last image.
                if let Some((current, _, _)) = capture::wait_frame_routed(0, 0) {
                    seq = current;
                }
            } else {
                capture::client_disconnected();
            }
            subscribed = has_viewer;
            bridge.notify_status();
        }
        if let Some((current, route, jpeg)) = capture::wait_frame_routed(seq, 200) {
            seq = current;
            let published = if capture::FRAME_ROUTES {
                bridge.publish_captured(&jpeg, route, &active)
            } else {
                bridge.publish(&jpeg)
            };
            if published {
                last_push = Instant::now();
            }
        } else if has_viewer
            && bridge.visible.load(Relaxed)
            && last_push.elapsed() >= KEEPALIVE_INTERVAL
        {
            bridge.latest.send_if_modified(|frame| frame.is_some());
            last_push = Instant::now();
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
            && (capture::back_exit_confirmed() || VIEWFINDER_GONE.fetch_add(1, Relaxed) + 1 >= 3)
        {
            capture::set_viewfinder_mode(false);
        }
    }
    let now = Instant::now();
    let now_ms = crate::mono_ms();
    if bridge.has_viewer() {
        bridge.viewer_last_ms.store(now_ms, Relaxed);
    }
    let viewfinder = capture::is_viewfinder_mode();
    let (visible, camera_held) = capture::poll_visibility(
        viewfinder && bridge.camera_active.load(Relaxed),
        hud_viewfinder,
        input_focused && bridge.has_viewer() && !bridge.stow_active.load(Relaxed)
            && !bridge.stopping.load(Relaxed),
    );
    let camera = visible && viewfinder;
    let previously_visible = bridge.visible.swap(visible, Relaxed);
    if previously_visible && !visible {
        bridge.latest.send_replace(None);
        bridge.suppress_latch.store(false, Relaxed);
        bridge.suppress_until_ms.store(now_ms + 450, Relaxed);
    } else if visible && bridge.has_viewer() {
        bridge.suppress_latch.store(true, Relaxed);
    }
    let call = bridge.calls.protected(now);
    let held = larp_gpu::pipeline::holding_input();
    let world = larp_gpu::world_drawn_for().is_some();
    let ready = WAKE.ready(visible, gameplay, held, world, || call || bridge.notices.ringing(now));
    // Preserve the recording route across a short render gap, but stop
    // publishing and release held input until the target is drawn again.
    let focused = input_focused && ready && !camera_held && !bridge.stopping.load(Relaxed);
    let interactive = visible && capture::interactive();
    let touch_active = interactive && !camera && !call;
    bridge.ready.store(ready, Relaxed);
    let scope = wake::input_ready(ready, call, gameplay, held, world);
    bridge.window_focused.store(input_focused && scope && !camera_held && !bridge.stopping.load(Relaxed), Relaxed);
    bridge.interactive.store(touch_active, Relaxed);
    bridge.cell_cam_active.store(camera, Relaxed);
    if !visible || camera || !bridge.has_viewer() {
        bridge.app_screen.store(false, Relaxed);
    }
    crate::phone_touch::set_active(touch_active && focused && !bridge.app_screen.load(Relaxed));

    let mut controls = CONTROLS.get_or_init(|| Mutex::new(Controls {
        queue: InputQueue::new(now),
        key: 0,
    })).lock().unwrap_or_else(|error| error.into_inner());
    let Controls { queue, key } = &mut *controls;
    let camera_changed = bridge.camera_active.load(Relaxed) != camera;
    let call_changed = {
        let mut pending = bridge.commands.lock().unwrap_or_else(|e| e.into_inner());
        let changed = pending.call_only != call;
        pending.call_only = call;
        changed
    };
    if call_changed || camera_changed || (capture::FRAME_ROUTES && previously_visible != visible) {
        // Invalidate both capture paths while changing owners. Old GPU slots
        // retain their original generation even across a rapid hide/reopen.
        PORTRAIT_ROUTE.store(0, std::sync::atomic::Ordering::Release);
        VIEWFINDER_ROUTE.store(0, std::sync::atomic::Ordering::Release);
        let mut pending = bridge.commands.lock().unwrap_or_else(|e| e.into_inner());
        if capture::FRAME_ROUTES {
            bridge.retire_capture(&mut pending);
            if visible && !previously_visible && !camera {
                pending.begin_home_wait(now);
            }
        } else {
            pending.queue.retain(|control| !control.is_button());
            pending.advance_route();
        }
        bridge.camera.clear();
        bridge.camera_active.store(camera, std::sync::atomic::Ordering::Release);
        if let Some((_, release, _)) = &mut queue.held {
            *release = now;
        }
    }
    if camera && focused && hud_viewfinder {
        if VIEWFINDER_ROUTE.load(Relaxed) == 0 {
            let pending = bridge.commands.lock().unwrap_or_else(|e| e.into_inner());
            VIEWFINDER_ROUTE.store(pending.route(), std::sync::atomic::Ordering::Release);
        }
    } else {
        VIEWFINDER_ROUTE.store(0, std::sync::atomic::Ordering::Release);
    }
    if capture::FRAME_ROUTES && visible && !camera && PORTRAIT_ROUTE.load(Relaxed) == 0 {
        let pending = bridge.commands.lock().unwrap_or_else(|e| e.into_inner());
        PORTRAIT_ROUTE.store(pending.route(), std::sync::atomic::Ordering::Release);
    }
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
    }, bridge, visible, interactive, focused);
    bridge.notify_status();
    Input { key: *key, aim: if focused && camera { bridge.camera.sample(now) } else {
        bridge.camera.clear();
        [0.0; 2]
    }}
}

pub(crate) fn suppress_third_person() -> bool {
    INSTANCE.get().is_some_and(|bridge| bridge.should_suppress_third_person(crate::mono_ms()))
}
