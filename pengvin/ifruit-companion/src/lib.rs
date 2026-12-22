mod server;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use image::ExtendedColorType;
use image::codecs::jpeg::JpegEncoder;
use pengvin_mod::screens::ScreenWatcher;
use pengvin_mod::{Host, LogLevel, NativeMod, declare_mod};
use server::{Bridge, Control, RunningServer};

const WIDTH: u32 = 512;
const HEIGHT: u32 = 1024;
const RGBA_BYTES: usize = (WIDTH * HEIGHT * 4) as usize;
const WAIT_AFTER_PRESS: Duration = Duration::from_millis(35);

struct Capture {
    frames: SyncSender<Vec<u8>>,
    visible: Arc<AtomicBool>,
}

unsafe extern "C" fn read_screen(user: usize, _: u64, data: *const u8, size: usize) {
    if data.is_null() || size != RGBA_BYTES {
        return;
    }
    // The watcher is removed before Capture is dropped. The host lends the pixels for this call.
    let capture = unsafe { &*(user as *const Capture) };
    if capture.visible.load(Ordering::Relaxed) {
        let bytes = unsafe { std::slice::from_raw_parts(data, size) };
        let _ = capture.frames.try_send(bytes.to_vec());
    }
}

struct InputQueue {
    pending: Receiver<Control>,
    held: Option<(u8, Instant)>,
    next_key: Instant,
}

impl InputQueue {
    fn tick(&mut self, host: Host, visible: bool, ready: bool) {
        let now = Instant::now();
        if let Some((key, release)) = self.held {
            if (now >= release || !ready) && host.input_ext().inject_key(key, false) {
                self.held = None;
                self.next_key = now + WAIT_AFTER_PRESS;
            }
            return;
        }
        if now < self.next_key {
            return;
        }
        let Ok(control) = self.pending.try_recv() else {
            return;
        };
        if ready
            && let Some((key, duration)) = control.key(visible)
            && host.input_ext().inject_key(key, true)
        {
            self.held = Some((key, now + duration));
        }
    }
}

struct Companion {
    host: Host,
    bridge: Arc<Bridge>,
    capture: Capture,
    watch: Mutex<Option<u64>>,
    input: Mutex<InputQueue>,
    phone_active: u64,
    phone_state: u64,
    phone_mode: u64,
    last_phone_sample: Mutex<Option<(bool, i32, i32)>>,
    player_ped: u64,
    server: Mutex<Option<RunningServer>>,
    encoder: Mutex<Option<JoinHandle<()>>>,
}

impl NativeMod for Companion {
    fn init(host: Host) -> Result<Self, String> {
        let config_path = Path::new(host.data_dir()).join("companion.json");
        let (config, created) = server::Config::load_or_create(&config_path)?;
        if created {
            host.log(
                LogLevel::Info,
                &format!(
                    "iFruit Companion: created pairing credentials at {} (match Vodka's ifruit_companion.json to share one pairing)",
                    config_path.display()
                ),
            );
        }
        let natives = host.natives();
        let player_ped = natives
            .resolve("PLAYER::PLAYER_PED_ID")
            .ok_or("player native unavailable")?;
        let phone_active = natives
            .resolve("MOBILE::_IS_PED_MOBILE_PHONE_ACTIVE")
            .ok_or("phone native unavailable")?;
        let phone_state = natives
            .resolve("MOBILE::_GET_MOBILE_PHONE_STATE_FOR_PED")
            .ok_or("phone state unavailable")?;
        let phone_mode = natives
            .resolve("MOBILE::_GET_PLAYER_MOBILE_PHONE_MODE")
            .ok_or("phone mode unavailable")?;
        let (commands, pending) = mpsc::sync_channel(8);
        let bridge = Arc::new(Bridge::new(config, commands));
        let server = RunningServer::start(Arc::clone(&bridge))?;
        let (frames, pixels) = mpsc::sync_channel::<Vec<u8>>(1);
        let encoder = thread::Builder::new()
            .name("ifruit-jpeg".into())
            .spawn({
                let bridge = Arc::clone(&bridge);
                move || encode_frames(&bridge, pixels)
            })
            .map_err(|error| error.to_string())?;

        Ok(Self {
            host,
            capture: Capture {
                frames,
                visible: Arc::clone(&bridge.visible),
            },
            bridge,
            watch: Mutex::new(None),
            input: Mutex::new(InputQueue {
                pending,
                held: None,
                next_key: Instant::now(),
            }),
            phone_active,
            phone_state,
            phone_mode,
            last_phone_sample: Mutex::new(None),
            player_ped,
            server: Mutex::new(Some(server)),
            encoder: Mutex::new(Some(encoder)),
        })
    }

    fn tick(&self, _: u32, _: f64, player_ready: bool) {
        self.bridge.ready.store(player_ready, Ordering::Relaxed);
        let sample = if player_ready {
            let natives = self.host.natives();
            // The host calls tick on the script thread. PengVIn ped handles occupy two cells.
            unsafe {
                natives.call::<2>(self.player_ped, &[]).and_then(|ped| {
                    let active = natives.call::<1>(self.phone_active, &ped)?[0] as u8 != 0;
                    let state = natives.call::<1>(self.phone_state, &ped)?[0] as u32 as i32;
                    let mode = natives.call::<1>(self.phone_mode, &ped)?[0] as u32 as i32;
                    Some((active, state, mode))
                })
            }
        } else {
            None
        };
        let mut last = self.last_phone_sample.lock().unwrap();
        if sample != *last {
            *last = sample;
            if let Some((active, state, mode)) = sample {
                self.host.log(
                    LogLevel::Info,
                    &format!("iFruit phone state active={active}, state={state}, mode={mode}"),
                );
            }
        }
        drop(last);
        let visible = sample.is_some_and(|(active, state, mode)| active || state > 0 || mode > 0);

        let was_visible = self.bridge.visible.swap(visible, Ordering::Relaxed);
        if visible != was_visible {
            if !visible {
                self.bridge.latest.send_replace(None);
            }
            self.host.log(
                LogLevel::Info,
                if visible {
                    "iFruit Companion: phone opened"
                } else {
                    "iFruit Companion: phone stowed"
                },
            );
        }

        let mut watch = self.watch.lock().unwrap();
        let watching = visible && self.bridge.has_viewer();
        if watching && watch.is_none() {
            let watcher = ScreenWatcher {
                size: ScreenWatcher::SIZE_V1_4,
                width: WIDTH,
                height: HEIGHT,
                read_x: 0,
                read_y: 0,
                read_width: WIDTH,
                read_height: HEIGHT,
                read_every_ms: 120,
                on_read: Some(read_screen),
            };
            *watch = self
                .host
                .screens()
                .watch(&watcher, &self.capture as *const Capture as usize);
        } else if !watching && let Some(handle) = watch.take() {
            self.host.screens().unwatch(handle);
        }
        drop(watch);

        if let Ok(mut input) = self.input.try_lock() {
            input.tick(
                self.host,
                visible,
                player_ready && self.host.input().window_focused(),
            );
        }
    }

    fn shutdown(&self) {
        if let Some(handle) = self.watch.lock().unwrap().take() {
            self.host.screens().unwatch(handle);
        }
        self.bridge.stopping.store(true, Ordering::Relaxed);
        if let Some(server) = self.server.lock().unwrap().take() {
            drop(server);
        }
        if let Some(encoder) = self.encoder.lock().unwrap().take() {
            let _ = encoder.join();
        }
        if let Ok(input) = self.input.lock()
            && let Some((key, _)) = input.held
        {
            self.host.input_ext().inject_key(key, false);
        }
    }
}

fn encode_frames(bridge: &Bridge, pixels: Receiver<Vec<u8>>) {
    let mut rgb = Vec::with_capacity((WIDTH * HEIGHT * 3) as usize);
    while !bridge.stopping.load(Ordering::Relaxed) {
        let Ok(rgba) = pixels.recv_timeout(Duration::from_millis(250)) else {
            if bridge.visible.load(Ordering::Relaxed) && bridge.has_viewer() {
                // The title may leave a static screen untouched until its next UI redraw.
                bridge.latest.send_modify(|_| {});
            }
            continue;
        };
        rgb.clear();
        rgb.extend(
            rgba.as_chunks::<4>()
                .0
                .iter()
                .flat_map(|pixel| [pixel[0], pixel[1], pixel[2]]),
        );
        let mut jpeg = Vec::new();
        if JpegEncoder::new_with_quality(&mut jpeg, 68)
            .encode(&rgb, WIDTH, HEIGHT, ExtendedColorType::Rgb8)
            .is_ok()
            && bridge.visible.load(Ordering::Relaxed)
        {
            bridge.publish(jpeg);
        }
    }
}

declare_mod!(Companion);
