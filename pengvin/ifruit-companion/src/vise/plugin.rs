//! The VISE ABI 1.3 event prefix for page acknowledgements, native
//! overlay state and optional PhoneComms notifications. Native PengVIn
//! mods can also report sounds and previews without a VISE session.
use super::{notice, standby};
use crate::cues::Cue;
use crate::server::Bridge;
use pengvin_mod::events::{EVENT_EXCLUDE_SELF, Events};
use pengvin_mod::{Host, Utf8};
use std::panic::catch_unwind;
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicBool, Ordering},
};

static RECEIVER: Mutex<Weak<Bridge>> = Mutex::new(Weak::new());
pub(super) static READY: AtomicBool = AtomicBool::new(false);
const SOUND: &str = "ifruit:sound_v1";
const HELP: &str = "ifruit:help_v1";
const RING: &str = "ifruit:ring_v1";
const SEARCH: &str = "ifruit:palmshift_search_v1";

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum Report {
    Page(super::Page),
    Scroll(super::session::ScrollReceipt),
    Local(super::session::LocalNavigation),
    Action(super::session::ActionReceipt),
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
                Report::Action(receipt) => {
                    bridge.confirm_menu(|menu| {
                        menu.confirm_action(&receipt, std::time::Instant::now())
                    });
                }
                Report::Local(event) => {
                    if bridge.menu_ready() {
                        let cue = bridge
                            .handset
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .local_navigation(&event);
                        match cue {
                            Some(Cue::Move) => bridge.selection_sound(),
                            Some(cue) => bridge.phone_sound(cue),
                            None => {}
                        }
                    }
                }
                Report::Scroll(receipt) => {
                    bridge.confirm_menu(|menu| {
                        menu.confirm_scroll(&receipt, std::time::Instant::now())
                            .then_some(Cue::Move)
                    });
                }
                Report::Overlay { overlay_busy } => {
                    bridge.vise_overlay.store(overlay_busy, Ordering::Release)
                }
            }
        }
    });
}

unsafe extern "C" fn sound(_: usize, topic: Utf8, payload: Utf8) {
    let _ = catch_unwind(|| {
        // SAFETY: both event buses lend the UTF-8 views for this callback
        // only. Never retain the payload or accept arbitrary audio data.
        let Some((name, body)) = (unsafe { topic.text(SOUND.len()).zip(payload.text(96)) }) else {
            return;
        };
        let receiver = RECEIVER.lock().unwrap_or_else(|e| e.into_inner()).upgrade();
        if let Some(bridge) = receiver {
            if name == HELP {
                bridge.help_voice(body);
            } else if name == RING {
                bridge.mod_ring(body);
            } else if name == SOUND
                && body.len() <= 64
                && let Some(cue) = Cue::from_mod(body)
            {
                bridge.mod_phone_sound(cue);
            }
        }
    });
}

unsafe extern "C" fn phone_event(_: usize, topic: Utf8, payload: Utf8) {
    let _ = catch_unwind(|| {
        // SAFETY: Each bus lends both views for this callback only.
        let Some((topic, body)) = (unsafe { topic.text(64).zip(payload.text(notice::MAX_EVENT)) })
        else {
            return;
        };
        let receiver = RECEIVER.lock().unwrap_or_else(|e| e.into_inner()).upgrade();
        if let Some(bridge) = receiver {
            if topic == crate::server::phone_alert::READY {
                bridge
                    .alerts
                    .heartbeat(body.as_bytes(), std::time::Instant::now());
                return;
            }
            if topic == "ifruit:kit_host_v1" {
                crate::phone_kit::send(body.as_bytes());
                return;
            }
            if topic == super::trap_route::TOPIC {
                bridge.trap_route.report(body, std::time::Instant::now());
                return;
            }
            if topic == SEARCH {
                bridge.palmshift_search.store(
                    matches!(serde_json::from_str::<&str>(body), Ok("active")),
                    Ordering::Release,
                );
                return;
            }
            if topic == standby::OFFER {
                bridge.offers.offer(body, std::time::Instant::now());
                return;
            }
            if topic == standby::CALL {
                bridge
                    .calls
                    .report(body, &bridge.notices, std::time::Instant::now());
                return;
            }
            bridge
                .notices
                .receive(topic, body, std::time::Instant::now());
        }
    });
}

unsafe extern "C" fn init(host: *const Api, info: *mut Info) -> i32 {
    // SAFETY: forward the loader's pointers only for this synchronous call.
    catch_unwind(|| unsafe { init_plugin(host, info) }).unwrap_or_else(|_| {
        READY.store(false, Ordering::Release);
        1
    })
}

unsafe fn init_plugin(host: *const Api, info: *mut Info) -> i32 {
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
            let mut listen = |topic, callback| {
                (api.subscribe)(api.ctx, Utf8::new(topic), callback, 0, &mut handle) == 0
            };
            listen(notice::NOTIFY, phone_event);
            listen(standby::CALL, phone_event);
            if listen(notice::CALL_ENDED, phone_event) {
                listen(notice::CALL_STARTED, phone_event);
            }
            listen(SOUND, sound);
            listen(RING, sound);
            listen(HELP, sound);
            listen(SEARCH, phone_event);
            listen(standby::OFFER, phone_event);
            listen(notice::PREVIEW, phone_event);
            listen(super::trap_route::TOPIC, phone_event);
            listen("ifruit:kit_host_v1", phone_event);
            listen(crate::server::phone_alert::READY, phone_event);
        }
        READY.store(status == 0, Ordering::Release);
        status
    }
}

unsafe extern "C" fn stop(_: *const Api) {
    let _ = catch_unwind(|| {
        // VISE disposes of this plugin's subscriptions with its session.
        READY.store(false, Ordering::Release);
        if let Some(bridge) = RECEIVER.lock().unwrap_or_else(|e| e.into_inner()).upgrade() {
            bridge.vise_overlay.store(false, Ordering::Release);
            bridge
                .alerts
                .heartbeat(br#"{"ready":false}"#, std::time::Instant::now());
            bridge.palmshift_search.store(false, Ordering::Release);
            bridge.trap_route.clear();
            bridge.calls.clear();
            bridge.offers.clear();
            bridge.notices.clear();
        }
    });
}

fn listen_native(events: Events, bridge: &Arc<Bridge>) {
    let next = Arc::downgrade(bridge);
    let mut receiver = RECEIVER.lock().unwrap_or_else(|e| e.into_inner());
    if receiver.ptr_eq(&next) {
        return;
    }
    *receiver = next;
    drop(receiver);
    // PengVIn owns these subscriptions until mod unload. VISE can start,
    // stop or restart independently. No borrowed mod pointer crosses the ABI.
    events.subscribe(SOUND, sound, 0);
    events.subscribe(RING, sound, 0);
    // An earlier load order may put the companion ahead of the VISE host.
    events.subscribe("vise:ready", ready, 0);
    events.subscribe(notice::PREVIEW, phone_event, 0);
}

pub(super) fn register(host: Host, bridge: &Arc<Bridge>) {
    listen_native(host.events(), bridge);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::Config;
    use pengvin_mod::events::EventsApi;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn pengvin_sounds_and_read_only_notices_are_independent_of_vise() {
        static LISTENERS: AtomicUsize = AtomicUsize::new(0);
        unsafe extern "C" fn subscribe(_: usize, name: Utf8, callback: Event, user: usize) -> u64 {
            // SAFETY: subscribe lends its name for this call.
            let body = match unsafe { name.text(64) } {
                Some(SOUND) => r#"{"cue":"message"}"#,
                Some(RING) => r#"{"app":"dispatch","id":1,"playing":true}"#,
                Some(notice::PREVIEW) => r#"{"id":"harbor","name":"Harbor","body":"Dock open"}"#,
                _ => return 0,
            };
            let id = LISTENERS.fetch_add(1, Ordering::Relaxed) + 1;
            // SAFETY: both UTF-8 views live through the callback.
            unsafe { callback(user, name, Utf8::new(body)) };
            id as u64
        }
        unsafe extern "C" fn unsubscribe(_: usize, _: u64) -> bool {
            false
        }
        unsafe extern "C" fn emit(_: usize, _: Utf8, _: Utf8, _: u32) -> bool {
            false
        }
        let events = Events::new(EventsApi {
            ctx: 0,
            subscribe,
            unsubscribe,
            emit,
        });
        let bridge = Arc::new(Bridge::new(Config::test_config()));
        // A confirmed SMS may arrive before the game allows a phone wake.
        assert!(!bridge.update_phone_focus(false, true));
        assert!(!bridge.window_focused.load(Ordering::Acquire));
        let mut received = bridge.sounds.subscribe();
        let start = std::time::Instant::now();
        listen_native(events, &bridge);
        listen_native(events, &bridge);
        assert_eq!(LISTENERS.load(Ordering::Relaxed), 3);
        // VISE forwards Luau strings as JSON, including their quotes.
        let search = |body: &str| {
            // SAFETY: both values remain live during this synchronous callback.
            unsafe { phone_event(0, Utf8::new(SEARCH), Utf8::new(body)) };
        };
        for body in ["active", "true", r#""closed""#, r#"{"query":"active"}"#] {
            search(body);
            assert!(!bridge.palmshift_search.load(Ordering::Acquire));
        }
        // SAFETY: these string views live for the entire synchronous callback.
        unsafe {
            phone_event(
                0,
                Utf8::new(super::super::trap_route::TOPIC),
                Utf8::new(r#"{"x":11,"y":-5}"#),
            )
        };
        assert_eq!(
            bridge.trap_route.current(std::time::Instant::now()),
            Some((11., -5.))
        );
        search(r#""active""#);
        assert!(bridge.palmshift_search.load(Ordering::Acquire));
        assert_eq!(bridge.notices.json(start)["body"], "Dock open");
        assert!(bridge.offers.version(start).is_none());
        assert!(bridge.calls.version(start).is_none());
        let msg = received.try_recv().unwrap().message(start).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&msg).unwrap()["cue"],
            "message"
        );
        let padded = format!(r#"{{"cue":"end"}}{}"#, " ".repeat(64));
        for (name, body) in [
            ("unrelated", r#"{"cue":"ring"}"#),
            (SOUND, r#"{"cue":"move"}"#),
            (SOUND, r#"{"cue":"ring","file":"custom"}"#),
            (SOUND, padded.as_str()),
            (SOUND, r#"{"cue":"pickup"}"#),
        ] {
            // SAFETY: both strings are live throughout the synchronous call.
            unsafe { sound(0, Utf8::new(name), Utf8::new(body)) };
        }
        assert!(received.try_recv().is_err());
        assert!(bridge.update_phone_focus(true, true));
        let notify = |body| {
            // SAFETY: the callback borrows both strings only for this call.
            unsafe { sound(0, Utf8::new(RING), Utf8::new(body)) };
        };
        notify(r#"{"app":"dispatch","id":1,"playing":true}"#);
        let ring = received.try_recv().unwrap().message(start).unwrap();
        let ring: serde_json::Value = serde_json::from_str(&ring).unwrap();
        assert_eq!(ring["cue"], "ring");
        notify(r#"{"app":"dispatch","id":1,"playing":false}"#);
        let release = received.try_recv().unwrap().message(start).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&release).unwrap(),
            serde_json::json!({"t":"phone_ring_stop","id":ring["id"]})
        );
        bridge.visible.store(true, Ordering::Release);
        let _viewer = bridge.latest.subscribe();
        for name in ["ringback", "pickup", "hangup"] {
            let body = format!(r#"{{"cue":"{name}"}}"#);
            // SAFETY: the callback borrows both UTF-8 strings only for this call.
            unsafe { sound(0, Utf8::new(SOUND), Utf8::new(&body)) };
            let msg = received.try_recv().unwrap().message(start).unwrap();
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&msg).unwrap()["cue"],
                name
            );
        }
        assert_eq!(bridge.notices.json(start)["body"], "Dock open");
        assert!(bridge.calls.version(start).is_none());
        assert!(bridge.offers.version(start).is_none());
        assert!(bridge.pop_command().is_none());
        // An invalid loader cannot initialize the plugin. Shutdown may
        // still be delivered, including more than once after a failure.
        bridge.vise_overlay.store(true, Ordering::Release);
        // SAFETY: init rejects null pointers before dereference and stop
        // takes no data from the host.
        unsafe {
            assert_ne!(init(std::ptr::null(), std::ptr::null_mut()), 0);
            stop(std::ptr::null());
            stop(std::ptr::null());
        }
        assert!(!READY.load(Ordering::Acquire));
        assert!(!bridge.vise_overlay.load(Ordering::Acquire));
        assert!(!bridge.palmshift_search.load(Ordering::Acquire));
        assert!(
            bridge
                .trap_route
                .current(std::time::Instant::now())
                .is_none()
        );
        assert!(bridge.notices.json(start).is_null());
        let owner = Arc::downgrade(&bridge);
        drop(bridge);
        assert!(
            owner.upgrade().is_none(),
            "a listener must not retain the bridge"
        );
    }
}
