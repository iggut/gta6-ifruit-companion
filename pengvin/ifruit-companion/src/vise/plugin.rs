//! The VISE ABI 1.3 event prefix for page acknowledgements, native
//! overlay state and optional PhoneComms notifications.
use super::notice;
use crate::server::Bridge;
use pengvin_mod::{Host, Utf8, events::EVENT_EXCLUDE_SELF};
use std::panic::catch_unwind;
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicBool, Ordering},
};

static RECEIVER: Mutex<Weak<Bridge>> = Mutex::new(Weak::new());
pub(super) static READY: AtomicBool = AtomicBool::new(false);

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum Report {
    Page(super::Page),
    Overlay { overlay_busy: bool },
}

#[repr(C)]
struct Header {
    size: u32,
    major: u16,
    minor: u16,
}
#[repr(C)]
struct Info {
    header: Header,
    name: Utf8,
    version: Utf8,
    author: Utf8,
}
#[repr(C)]
struct Handle {
    id: u32,
    generation: u32,
}
type Event = unsafe extern "C" fn(usize, Utf8, Utf8);
#[repr(C)]
struct Api {
    header: Header,
    ctx: usize,
    // log through target_image. No function in this prefix is called.
    prior: [usize; 11],
    subscribe: unsafe extern "C" fn(usize, Utf8, Event, usize, *mut Handle) -> i32,
}
const _: () = assert!(std::mem::offset_of!(Api, subscribe) == 104 && size_of::<Info>() == 56);

unsafe extern "C" fn page(_: usize, _: Utf8, payload: Utf8) {
    let _ = catch_unwind(|| {
        // SAFETY: VISE lends the event text for the duration of this callback.
        let Some(body) = (unsafe { payload.text(512) }) else {
            return;
        };
        let Ok(report) = serde_json::from_str::<Report>(body) else {
            return;
        };
        if let Some(bridge) = RECEIVER.lock().unwrap_or_else(|e| e.into_inner()).upgrade() {
            match report {
                Report::Page(page) => bridge.acknowledge_page(page),
                Report::Overlay { overlay_busy } => {
                    bridge.vise_overlay.store(overlay_busy, Ordering::Release)
                }
            }
        }
    });
}

unsafe extern "C" fn phone_event(_: usize, topic: Utf8, payload: Utf8) {
    let _ = catch_unwind(|| {
        // SAFETY: VISE lends both views for this callback only.
        let Some((topic, body)) = (unsafe { topic.text(64).zip(payload.text(notice::MAX_EVENT)) })
        else {
            return;
        };
        let receiver = RECEIVER.lock().unwrap_or_else(|e| e.into_inner()).upgrade();
        if let Some(bridge) = receiver {
            if topic == "ifruit:sound_v1" {
                if let Some(cue) = crate::cues::Cue::alert(body) {
                    bridge.phone_sound(cue);
                }
                return;
            }
            bridge
                .notices
                .receive(topic, body, std::time::Instant::now());
        }
    });
}

unsafe extern "C" fn init(host: *const Api, info: *mut Info) -> i32 {
    if host.is_null() || info.is_null() {
        return 1;
    }
    // SAFETY: the loader supplies the size-tagged header and plugin info.
    let h = unsafe { &*host.cast::<Header>() };
    if h.major != 1 || h.minor < 3 || (h.size as usize) < size_of::<Api>() {
        return 1;
    }
    let api = unsafe { &*host };
    let mut handle = Handle {
        id: 0,
        generation: 0,
    };
    unsafe {
        info.write(Info {
            header: Header {
                size: size_of::<Info>() as u32,
                major: 1,
                minor: 3,
            },
            name: Utf8::new("iFruit phone input"),
            version: Utf8::new(env!("CARGO_PKG_VERSION")),
            author: Utf8::new("iggut"),
        });
        let status = (api.subscribe)(api.ctx, Utf8::new("ifruit:page_v1"), page, 0, &mut handle);
        if status == 0 {
            // PhoneComms also emits sms_received for silent messages. Only
            // subscribe to its visible notifications and paired call events.
            let mut listen = |topic| {
                (api.subscribe)(api.ctx, Utf8::new(topic), phone_event, 0, &mut handle) == 0
            };
            listen(notice::NOTIFY);
            if listen(notice::CALL_ENDED) {
                listen(notice::CALL_STARTED);
            }
            listen("ifruit:sound_v1");
        }
        READY.store(status == 0, Ordering::Release);
        status
    }
}

unsafe extern "C" fn stop(_: *const Api) {
    // VISE disposes of this plugin's subscriptions with its session.
    READY.store(false, Ordering::Release);
    if let Some(bridge) = RECEIVER.lock().unwrap_or_else(|e| e.into_inner()).upgrade() {
        bridge.vise_overlay.store(false, Ordering::Release);
        bridge.notices.clear();
    }
}
pub(super) fn register(host: Host, bridge: &Arc<Bridge>) {
    *RECEIVER.lock().unwrap_or_else(|e| e.into_inner()) = Arc::downgrade(bridge);
    // An earlier load order may put the companion ahead of the VISE host.
    host.events().subscribe("vise:ready", ready, 0);
    announce(host);
}

unsafe extern "C" fn ready(_: usize, _: Utf8, _: Utf8) {
    let _ = catch_unwind(|| {
        if let Some(host) = crate::host_handle()
            && !READY.load(Ordering::Acquire)
        {
            announce(host);
            host.events()
                .emit(super::STAGE, "0", pengvin_mod::events::EVENT_DEFERRED);
        }
    });
}

fn announce(host: Host) {
    let message = serde_json::json!({"name":"ifruit-companion","dir":host.mod_dir(),
        "init":format!("{:#x}", init as *const () as usize),
        "shutdown":format!("{:#x}",stop as *const () as usize)});
    host.events().emit(
        "vise:register_plugin",
        &message.to_string(),
        EVENT_EXCLUDE_SELF,
    );
}
