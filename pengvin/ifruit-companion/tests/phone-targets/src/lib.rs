//! Independent postcard viewer. All activity is confined to this phone tile.
#[path = "../../../sdk/ifruit_app.rs"]
mod ifruit_app;
mod picture;

use pengvin_mod::phone::{
    App, Listing, PRESS_ACCEPT, PRESS_BACK, PRESS_DOWN, PRESS_LEFT, PRESS_RIGHT, PRESS_UP, PhoneApp,
};
use pengvin_mod::{Host, LogLevel, NativeMod, declare_mod};
use std::sync::{Arc, Mutex, OnceLock};

const CARDS: [&str; 4] = ["BEACH", "CITY", "HILLS", "NIGHT"];
const LOCKED: usize = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct View {
    open: bool,
    side: bool,
    detail: bool,
    selected: usize,
    revision: u64,
}

impl View {
    fn opened(&mut self) {
        self.open = true;
        self.detail = false;
        self.selected = 0;
        self.revision += 1;
    }

    fn rotate(&mut self, side: bool) {
        if self.side != side {
            self.side = side;
            self.revision += 1;
        }
    }

    fn choose(&mut self, index: usize) {
        self.selected = index;
        self.detail = true;
        self.revision += 1;
    }

    fn tap(&mut self, revision: u64, x: usize, y: usize) {
        if !self.open || self.revision != revision {
            return;
        }
        if self.detail {
            if self.back().contains(x, y) {
                self.key(PRESS_BACK);
            }
        } else if let Some(i) = (0..LOCKED).find(|&i| self.card(i).contains(x, y)) {
            self.choose(i);
        }
    }

    // A Back on the overview belongs to the host, which closes this tile.
    fn key(&mut self, key: u32) -> bool {
        if !self.open {
            return false;
        }
        if self.detail {
            if matches!(key, PRESS_BACK | PRESS_ACCEPT) {
                self.detail = false;
                self.revision += 1;
            }
            return true;
        }
        let i = self.selected;
        let step = if self.side { 2 } else { 1 };
        let next = match key {
            PRESS_BACK => return false,
            PRESS_ACCEPT => {
                self.choose(i);
                return true;
            }
            PRESS_UP => i.checked_sub(step).unwrap_or(i),
            PRESS_DOWN => i + step,
            PRESS_RIGHT if !self.side || i == 0 => i + 1,
            PRESS_LEFT if !self.side || i == 1 => i.saturating_sub(1),
            _ => i,
        };
        if next < LOCKED && next != i {
            self.selected = next;
            self.revision += 1;
        }
        true
    }
}

struct Targets {
    host: Host,
    registration: OnceLock<ifruit_app::Registration>,
    view: Mutex<View>,
}

impl Targets {
    fn update<T>(&self, event: &str, change: impl FnOnce(&mut View) -> T) -> T {
        let mut view = self.view.lock().unwrap_or_else(|e| e.into_inner());
        let previous = view.revision;
        let result = change(&mut view);
        if view.open
            && view.revision != previous
            && let Some(app) = self.registration.get()
        {
            let ok = app.paint(view.revision, &view.render());
            self.host.log(
                if ok { LogLevel::Info } else { LogLevel::Warn },
                &format!(
                    "{event} page={} selected={} landscape={} revision={} painted={ok}",
                    if view.detail { "detail" } else { "list" },
                    CARDS[view.selected],
                    view.side,
                    view.revision
                ),
            );
        }
        result
    }
}

impl App for Targets {
    fn opened(&self) {
        self.update("open", View::opened);
    }

    fn press(&self, key: u32, _again: bool) -> bool {
        self.update("press", |v| v.key(key))
    }

    fn rotated(&self, landscape: bool) {
        self.update("rotate", |v| v.rotate(landscape));
    }

    fn closed(&self, why: u32) {
        self.update("close", |v| v.open = false);
        self.host
            .log(LogLevel::Info, &format!("closed reason={why}"));
    }
}

impl ifruit_app::TouchApp for Targets {
    fn tap(&self, revision: u64, x: u32, y: u32) {
        self.update("tap", |v| v.tap(revision, x as usize, y as usize));
    }
}

struct Fixture;
declare_mod!(Fixture);

impl NativeMod for Fixture {
    fn init(host: Host) -> Result<Self, String> {
        let app = Arc::new(Targets {
            host,
            registration: OnceLock::new(),
            view: Mutex::default(),
        });
        let icon = picture::icon();
        let listing = Listing {
            key: "targets",
            name: "Targets",
            icon: Some((128, 128, &icon)),
            flags: PhoneApp::ROTATES,
            ..Listing::default()
        };
        let registration =
            ifruit_app::add(host, &listing, Arc::clone(&app)).ok_or("could not add Targets")?;
        let id = registration.id();
        let supported = registration.supports_tap();
        app.registration.set(registration).ok();
        host.log(
            LogLevel::Info,
            &format!("registered Targets id={id} direct={supported}"),
        );
        Ok(Self)
    }
}

#[cfg(test)]
mod tests;
