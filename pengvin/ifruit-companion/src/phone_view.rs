//! Cooperate with PengVIn's optional first-person phone switch. It can
//! trigger on the first frame of pickup, before the handset is visible.
use crate::Bridge;
use pengvin_mod::Host;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

const TOPIC: &str = "ifruit:phone.keep_view.v1";
// Stock PengVIn rejects unknown flag bits before dispatch to subscribers.
// The optional patch recognizes only this exact flag and topic together.
const KEEP_VIEW: u32 = 0x4946_5000;

fn wanted(bridge: &Bridge) -> bool {
    bridge.has_viewer()
        && bridge.stay_third_person.load(Relaxed)
        && bridge.third_person_hooked.load(Relaxed)
        && bridge.ready.load(Relaxed)
        && bridge.window_focused.load(Relaxed)
        && !bridge.camera_active.load(Relaxed)
        && !bridge.cell_cam_active.load(Relaxed)
        && !bridge.first_person_active.load(Relaxed)
        && !bridge.stopping.load(Relaxed)
}

// Only the script thread sends these changes. The host binds the request
// to this mod and releases it even if it closes the event bus before shutdown.
#[derive(Default)]
pub(super) struct PhoneView(AtomicU8);

impl PhoneView {
    pub fn update(&self, host: Host, bridge: &Bridge) {
        self.sync(wanted(bridge), |name, payload, flags| {
            host.events().emit(name, payload, flags)
        });
    }

    fn sync(&self, wanted: bool, emit: impl FnOnce(&str, &str, u32) -> bool) {
        const UNSUPPORTED: u8 = 2;
        let target = u8::from(wanted);
        let current = self.0.load(Relaxed);
        if current == target || current == UNSUPPORTED {
            return;
        }
        if emit(TOPIC, if wanted { "true" } else { "false" }, KEEP_VIEW) {
            self.0.store(target, Relaxed);
        } else if wanted {
            self.0.store(UNSUPPORTED, Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering::Relaxed;

    fn ready() -> Bridge {
        let bridge = Bridge::new(serde_json::from_str(r#"{"token":"test","pin":"1234"}"#).unwrap());
        bridge.third_person_hooked.store(true, Relaxed);
        bridge.ready.store(true, Relaxed);
        bridge.window_focused.store(true, Relaxed);
        bridge
    }

    #[test]
    fn request_precedes_wake_and_ends_with_the_last_viewer_even_if_the_phone_is_latched() {
        let bridge = ready();
        let view = PhoneView::default();
        let mut calls = Vec::new();
        let mut tick = || {
            view.sync(wanted(&bridge), |topic, body, flags| {
                assert_eq!(topic, "ifruit:phone.keep_view.v1");
                assert_eq!(flags, 0x4946_5000);
                calls.push(body.to_owned());
                true
            })
        };
        tick();
        let first = bridge.latest.subscribe();
        tick();
        let last = bridge.latest.subscribe();
        bridge.visible.store(true, Relaxed);
        bridge.suppress_latch.store(true, Relaxed);
        tick();
        drop(first);
        tick();
        drop(last);
        assert!(bridge.should_suppress_third_person(0));
        assert!(!wanted(&bridge));
        tick();
        tick();
        assert_eq!(calls, ["true", "false"]);
    }

    #[test]
    fn disabled_loading_background_camera_and_first_person_preserve_the_desktop_choice() {
        let bridge = ready();
        let _viewer = bridge.latest.subscribe();
        for flag in [
            &bridge.third_person_hooked,
            &bridge.stay_third_person,
            &bridge.ready,
            &bridge.window_focused,
        ] {
            flag.store(false, Relaxed);
            assert!(!wanted(&bridge));
            flag.store(true, Relaxed);
            assert!(wanted(&bridge));
        }
        for flag in [
            &bridge.first_person_active,
            &bridge.camera_active,
            &bridge.cell_cam_active,
            &bridge.stopping,
        ] {
            flag.store(true, Relaxed);
            assert!(!wanted(&bridge));
            flag.store(false, Relaxed);
            assert!(wanted(&bridge));
        }
    }

    #[test]
    fn unsupported_host_is_probed_only_once() {
        let view = PhoneView::default();
        let mut calls = 0;
        for wanted in [false, true, true, false, true, false] {
            view.sync(wanted, |_, body, flags| {
                calls += 1;
                assert_eq!(body, "true");
                assert_ne!(flags & !3, 0);
                false
            });
        }
        assert_eq!(calls, 1);
    }
}
