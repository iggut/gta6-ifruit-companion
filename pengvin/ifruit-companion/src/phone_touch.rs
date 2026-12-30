//! The phone's screen by touch: a real finger, wherever the phone is drawn.
//!
//! Ported to PengVIn's native mod ABI from jf-pc-native-controls
//! (`crates/larp-hle/src/mouselook/phone.rs`, GPL-3.0-or-later, jfmmm, commit d0c78797).
//! The original drove the finger from a desktop mouse; here the finger is fed by the
//! companion app over `/api/touch` in normalized phone-screen coordinates.
//!
//! The phone's apps are `fwuiWidget` trees, but not screens of the title's menu loop
//! (`0x1422bf310`): their focus controllers act on events (`0x1418601e0`). Every move of
//! their selection goes through one of two functions, hooked here, so what is selected is
//! always known. A released tap selects its target ([`point`]), in whichever of the
//! screen's lists. Only on a screen where that finds nothing to select do the arrows lead
//! ([`steer`]). What the title opens over a page (a menu at its foot) hides that page from
//! the finger ([`covered`]). A tap waits until what is under it is selected. Pressed and
//! moved it drags what scrolls there, which glides on when let go ([`roll`]).
//!
//! Differences from the original: no in-phone dot is drawn (the Android overlay shows the
//! touch), and the finger is positioned absolutely by the companion app instead of from
//! relative mouse counts.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

#[cfg(windows)]
use crate::ifruit_host as pengvin_mod;
use crate::server::{self, Bridge, Control};
use pengvin_mod::Host;
use pengvin_mod::hooks::Regs;

/// The host, installed once in [`install_phone`]; title memory and calls go through it.
static HOST: OnceLock<Host> = OnceLock::new();
/// Shared companion bridge, used to enqueue UI-thread touch actions immediately.
#[cfg(not(feature = "standalone"))]
#[path = "handset_observer.rs"]
pub(crate) mod observer;
static BRIDGE: OnceLock<Arc<Bridge>> = OnceLock::new();
/// The title image's base address (`host.title_base()`).
static TITLE_BASE: AtomicUsize = AtomicUsize::new(0);
// Only collect the extra UI sample while the VISE wake gate is armed.
#[cfg(windows)]
pub(crate) static CHECK_WAKE: AtomicBool = AtomicBool::new(false);
/// Whether the touch hooks are staged.
static INSTALLED: AtomicBool = AtomicBool::new(false);
/// Host hook gate: remains 0 until all 6 touch hooks succeed, and returns to 0 on shutdown.
static HOOK_GATE: AtomicU64 = AtomicU64::new(0);

/// Whether the phone touch layer is available on this run.
pub fn available() -> bool {
    INSTALLED.load(Ordering::Relaxed)
}

/// Disarms all touch hooks and clears active state on shutdown.
pub fn disarm() {
    HOOK_GATE.store(0, Ordering::Release);
    INSTALLED.store(false, Ordering::Release);
    set_touch(false);
    set_out(false);
}

fn host() -> Option<Host> {
    HOST.get().copied()
}

fn now_us() -> u64 {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_micros() as u64
        + 1
}

fn ptr_ok(at: u64) -> bool {
    at >= 0x1_0000 && (at >> 47) == 0 && (at & 3) == 0
}

/// Calls a title function by image offset through the host's Win64 call bridge.
fn call_rva(rva: usize, args: &[u64]) -> u64 {
    let (Some(host), base) = (host(), TITLE_BASE.load(Ordering::Acquire)) else {
        return 0;
    };
    if base == 0 {
        return 0;
    }
    let mut slot = [0u64; 8];
    let n = args.len().min(8);
    slot[..n].copy_from_slice(&args[..n]);
    // SAFETY: verified before any hook was placed; arguments are passed by pointer for
    // struct/float arguments and as ints otherwise, matching the title's Win64 ABI.
    unsafe {
        host.memory()
            .call_win64(base + rva, &slot[..n])
            .unwrap_or(0)
    }
}

/// The title image's base as stored in [`TITLE_BASE`].
fn base_addr() -> usize {
    TITLE_BASE.load(Ordering::Acquire)
}

/// A step's press and the gap after it take this long.
const STEP_GAP_US: u64 = 100_000;
/// With no move of the selection after this long, there is nothing that way.
const STEP_WAIT_US: u64 = 280_000;

/// The phone's focus controllers' class.
const CONTROLLER: u64 = 0x061b_9f10;
/// Selects a widget: `rcx` the controller's focus (its `+0x78`), `r8` the widget, `r9d` its slot.
const FOCUS_WIDGET: usize = 0x0230_b6e0;
const FOCUS_WIDGET_PROLOGUE: [u8; 6] = [0x41, 0x56, 0x56, 0x57, 0x55, 0x53];

/// The phone's screen is this scaled: what is in it has its own units.
const SCALER: u64 = 0x0631_2440;
/// The topmost layer over all apps: its class and its name's hash.
const LAYER: (u64, u32) = (0x0631_a9a0, 0x2fd0_8c8f);
/// `(widget, parts)`: marks what of a widget is to be painted again.
const INVALIDATE: usize = 0x0076_c100;
const INVALIDATE_PROLOGUE: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20];
/// `(widget, &rect)`: a widget's place on the phone's screen, in the phone's units.
const FWUI_GET_BOUNDS: usize = 0x0108_abf0;
const FWUI_GET_BOUNDS_PROLOGUE: [u8; 8] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x40, 0x48];
/// The focus controller's target setter (its entry; the hook sits behind its first pushes).
const FWUI_CTRL_SET_TARGET: usize = 0x0232_f300;
const FWUI_CTRL_SET_TARGET_PROLOGUE: [u8; 8] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54];
/// All parts, as a widget just shown has them.
const ALL: u32 = 0xffff_ff7f;
/// All but what has the title lay the page out again.
const LOOKS: u32 = ALL & !6;
/// When an item just selected is painted again, after it was.
const AGAIN_US: [u64; 4] = [0, 60_000, 200_000, 450_000];
/// In a widget's flags (`+0x148`): it has nothing of its own to draw. The title sets it for empty layers, gives
/// them nothing to draw on and drops what [`INVALIDATE`] asks; it clears it like this for those that do draw.
const DRAWS_NOTHING: u32 = 1;
/// `(screens)`, each frame: paints the widgets marked. Their count is at `+0x12e4` and the widgets at `+0x12e8`,
/// each at its own index (`+0x130`).
const PAINT_PASS: usize = 0x0530_d5e0;
/// `(controller, &point)`: selects the item of its list whose centre is nearest to the point (in the phone's
/// units), and makes the list its screen's. The title's own, for the arrows out of one list into another.
const SELECT_NEAREST: usize = 0x0232_ed00;
const SELECT_NEAREST_PROLOGUE: [u8; 12] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53,
];
/// A list in a list: what holds the items of one part of a page.
const SECTION: u64 = 0x0631_ad00;
/// `(list widget, item, &slot, &line, &column, &row)`: where an item is in the widget its parent is.
const ITEM_PLACE: usize = 0x02a2_94d0;
const ITEM_PLACE_PROLOGUE: [u8; 10] = [0x48, 0x8b, 0x01, 0x48, 0x8b, 0x80, 0xd0, 0x02, 0x00, 0x00];
/// `(widget)`: itself if it is one that has items, or 0.
const LIST_WIDGET: usize = 0x0232_8ed0;
const LIST_WIDGET_PROLOGUE: [u8; 9] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x48, 0x85, 0xc9];
/// `(a controller's +0x30)`: what [`FOCUS_WIDGET`] takes second.
const CONTEXT: usize = 0x0160_1b90;
const CONTEXT_PROLOGUE: [u8; 4] = [0x48, 0x83, 0xec, 0x28];
/// `(controller, column)`, and the row's: where the arrows go on from.
const SET_COLUMN: usize = 0x0232_e8f0;
const SET_COLUMN_PROLOGUE: [u8; 9] = [0x39, 0x91, 0x9c, 0x01, 0x00, 0x00, 0x75, 0x01, 0xc3];
const SET_ROW: usize = 0x0232_e910;
const SET_ROW_PROLOGUE: [u8; 9] = [0x39, 0x91, 0xa0, 0x01, 0x00, 0x00, 0x75, 0x01, 0xc3];
/// `(controller, 1)`: its list is its screen's.
const SET_ACTIVE: usize = 0x0232_e930;
const SET_ACTIVE_PROLOGUE: [u8; 15] = [
    0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8d, 0x81, 0xb1, 0x01, 0x00, 0x00, 0x88, 0x91, 0xb1,
];
/// `(controller + 0x160)`: no arrow is held in it any more.
const NO_REPEAT: usize = 0x0230_b090;
const NO_REPEAT_PROLOGUE: [u8; 14] = [
    0xc5, 0xf9, 0x76, 0xc0, 0x48, 0xc7, 0x01, 0x00, 0x00, 0x00, 0x00, 0xc7, 0x41, 0x08,
];
/// `(controller's parent, controller)`: of the lists there, this is the one now.
const TAKE_OVER: usize = 0x0232_e720;
const TAKE_OVER_PROLOGUE: [u8; 16] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x48,
];
/// `(widget, whether another is selected next)`: shows an item as not selected; nothing if it does not show it.
/// [`SELECT_NEAREST`] forgets what was selected without this, for the title did it before.
const UNSELECT: usize = 0x0230_b540;
const UNSELECT_PROLOGUE: [u8; 15] = [
    0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x40, 0x48, 0x8d, 0x7c, 0x24, 0x28, 0x48, 0x89, 0xce,
];
/// `(controller)`: its list is left for another: its item is unselected, it is no longer its screen's (`+0x1b1`).
const LEAVE_LIST: usize = 0x0232_e8a0;
const LEAVE_LIST_PROLOGUE: [u8; 14] = [
    0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xc8, 0x66, 0x83, 0x78, 0x68, 0x00, 0x74,
];
/// A screen with nothing to select for this long is one for the arrows; sooner it may still be opening.
const EMPTY_US: u64 = 600_000;
/// `(widget)`: an item that can be selected.
const SELECTABLE: usize = 0x00c8_0b90;
const SELECTABLE_PROLOGUE: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30];
/// How far beside an item (the phone's units) the finger still is on it: more than half of the gap between the
/// icons, across the corners too.
const NEAR: f32 = 20.0;
/// What scrolls (`0x146311fe0` and its kind): this function is at `+0x398` of their vtable. What they are
/// scrolled to is at `+0x3b0`, in the phone's units.
const SCROLL_BY: usize = 0x02a2_a4e0;
const SCROLL_BY_SLOT: u64 = 0x398;
/// `(scroller, &range)`: how far it scrolls each way; 0 if it does not.
const SCROLL_RANGE: usize = 0x058c_8c50;
const SCROLL_RANGE_PROLOGUE: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x40];
/// `(scroller, &place, &range)`: scrolls it there, no further than the range; 0 if that is where it is.
const SCROLL_TO: usize = 0x02a2_8cd0;
const SCROLL_TO_PROLOGUE: [u8; 12] = [
    0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xec, 0x98, 0x00, 0x00, 0x00,
];
/// `(scroller, 0)`: after [`SCROLL_TO`], what is in it is placed and painted again.
const SCROLLED: usize = 0x02a2_a680;
const SCROLLED_PROLOGUE: [u8; 11] = [
    0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x60,
];
/// What scrolls keeps the item the title last asked it to show until it had to move for it: its path at `+0x1d0`
/// (`+0x1c0` points there, the length at `+0x290` and `+0x1c8`) and whether to glide there (`+0x4ca`). The first
/// item of a list just opened is in view, so it is kept, and the next layout goes back to it (`0x145872080`).
const TO_SHOW: [u64; 5] = [0x1c0, 0x1d0, 0x290, 0x1c8, 0x4ca];
/// `(scroller, &path, glide)`: scrolls it to the item of that path; an empty path is no item, then nothing moves.
const SHOW_ITEM: usize = 0x02a3_f3b0;
const SHOW_ITEM_PROLOGUE: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57];
/// `(scroller, &part, glide)`: scrolls it to that part (x, y, 0 to 1) of its range.
const SHOW_PART: usize = 0x02a3_f070;
const SHOW_PART_PROLOGUE: [u8; 5] = [0x41, 0x56, 0x56, 0x57, 0x53];
/// A long list: room for all its items (`+0x1e0`), and widgets (its children, in their items' order) for those
/// about the one selected only. The title moves them along with the selection, by [`SHIFT_ROWS`].
const LONG_LIST: u64 = 0x0631_b060;
/// `(a widget's +0xf8)`: which item of its list it shows; -1 for none.
const ITEM_INDEX: usize = 0x02a2_d4f0;
const ITEM_INDEX_PROLOGUE: [u8; 4] = [0x48, 0x83, 0xec, 0x28];
/// The event's vtable. After it the list's name (its `+0x1d0`), how many items its widgets move on by, and
/// whether round its ends (`0x142a3ac90` sends it like this).
const SHIFT_ROWS: usize = 0x0631_71c0;
/// `(the events' queue, &event)`: sends it, from any thread; it is copied. The queue is what [`EVENTS`] holds.
const SEND: usize = 0x01b1_9f00;
const SEND_PROLOGUE: [u8; 14] = [
    0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x60, 0x80, 0xb9, 0x10, 0x2b, 0x08, 0x00, 0x01,
];
/// `()`: the events' queue.
const EVENTS: usize = 0x0078_7a40;
const EVENTS_PROLOGUE: [u8; 3] = [0x48, 0x8b, 0x05];
/// Widgets asked to move on have, after this, or they are asked again.
const SHIFT_WAIT_US: u64 = 250_000;
/// A notch of the wheel scrolls this far (the phone's units), a row of the lists, most of it in this time.
const NOTCH: f32 = 128.0;
const GLIDE_US: f32 = 70_000.0;
/// Pressed and moved further than this (the app's units), the finger drags and does not tap; where nothing
/// scrolls it still taps up to the second.
const DRAG: f32 = 20.0;
const SLIP: f32 = 96.0;
/// The finger's speed is taken over about this long: held still before it is let go, nothing glides.
const SPEED_US: f32 = 40_000.0;
/// What was dragged slows down like this after, as iOS's lists do (0.998 each ms).
const FLING_US: f32 = 500_000.0;
/// The phone's units in a us: no slower does it glide, no faster.
const FLING: [f32; 2] = [20e-6, 6000e-6];
/// Gliding faster than this it is stopped by the finger, which then does not tap. Slower, and after the wheel, it taps.
const STOPS: f32 = 400e-6;
/// The most widgets looked through for what scrolls.
const MOST_WIDGETS: usize = 4000;
/// `(screens, time, what, ..)`, each frame: their widgets are updated, laid out and painted (bit 0 of `what`).
/// Here nothing is under way in their tree yet.
const SCREENS_UPDATE: usize = 0x0530_d380;
const SCREENS_UPDATE_PROLOGUE: [u8; 8] = [0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x38];
const PAINT_PASS_PROLOGUE: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20];
/// How far below what scrolls a drag can still begin: the strip at the foot of the screen (the phone's units).
const FOOT: f32 = 100.0;
/// The selection's place is looked at again this often.
const VIEW_US: u64 = 8_000;
/// Steps with no move of the mouse before the finger gives up.
const MOST_STEPS: u32 = 12;
/// And this long after it moved the arrows rest: they are the player's own again.
const STEPS_LAST_US: u64 = 600_000;
/// A view older than this is of a screen no longer there.
const VIEW_LASTS_US: u64 = 500_000;
/// A tap that found nothing to select is forgotten after this.
const TAP_LASTS_US: u64 = 700_000;
/// What was asked to be selected is, after this, or it is asked again; this often at most.
const ASK_WAIT_US: u64 = 150_000;
const MOST_ASKS: u32 = 3;

/// Controllers remembered.
const MOST_CONTROLLERS: usize = 128;
/// How often it is looked at which lists are hidden, how long ago one was that just opened, and how long one behind
/// it was not.
const HIDDEN_US: u64 = 50_000;
const OPENED_US: u64 = 1_000_000;
const BEHIND_US: u64 = 500_000;
/// What was opened is over the others from the start, though it may still be sliding in; and for a moment once it is
/// gone from the lists: it is without the input for a frame after each selection.
const OPENING_US: u64 = 500_000;
const GONE_US: u64 = 200_000;
/// What the title selects this soon after the finger did follows from that.
const FOLLOWS_US: u64 = 400_000;

/// A finger this far sideways swipes; on an item at least this much of the screen's width.
const SWIPE: f32 = 60.0;
const WIDE: f32 = 0.95;

static OUT: AtomicBool = AtomicBool::new(false);
static TOUCH: AtomicBool = AtomicBool::new(true);
/// What the player scrolled, or selected something in with the finger, until the title selects something itself: it
/// stays where it is, and that is where it was left.
static THEIRS: Mutex<Vec<(u64, [f32; 2])>> = Mutex::new(Vec::new());
/// What the player scrolled last, and when: looked after ([`fill`]) this long after.
static SCROLLED_LAST: Mutex<(u64, u64)> = Mutex::new((0, 0));
/// The last scroller with somewhere to go, and how far. While the widgets of its list move on, the title says it
/// has no range, or that it is not shown: what moves it waits then ([`moving_on`]).
static RANGE: Mutex<(u64, [f32; 2], u64)> = Mutex::new((0, [0.0; 2], 0));
/// A page with a selection that changed is laid out again, and has no range either for a frame or so.
const RANGE_LASTS_US: u64 = 150_000;
const FILL_US: u64 = 1_000_000;
/// The long list whose widgets were asked to move on, the first one's item then, and when.
static SHIFTED: Mutex<Option<(u64, i32, u64)>> = Mutex::new(None);
/// [`point`] is selecting: not the title.
static SELECTING: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy)]
struct Finger {
    /// In the app's units, as it is on the screen.
    at: [f32; 2],
    held: bool,
    /// The selection's count of moves last seen.
    moves: u64,
    /// The last step: when, the selection's count of moves then, which way.
    step: Option<(u64, u64, [i32; 2])>,
    /// Nothing is that way from this selection.
    blocked: Option<(u64, [i32; 2])>,
    /// Steps since the mouse last moved, and when that was.
    steps: u32,
    moved_at: u64,
}

/// Where what is selected is, as the title's own thread last saw it.
#[derive(Clone, Copy)]
struct View {
    widget: u64,
    #[cfg(unix)]
    audio_widget: u64,
    #[cfg(windows)]
    active_selection: bool,
    /// The widget all of the phone's are in.
    root: u64,
    list: u64,
    at: u64,
    /// What the list's scrolling moves its rows by.
    scrolled: [f32; 2],
    centre: [f32; 2],
    /// The app's and the phone's sizes.
    canvas: [f32; 2],
    screen: [f32; 2],
    layer: u64,
}

impl View {
    /// A widget's place is in the phone's units, its size in the app's: the place in the app's too.
    fn in_app(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        [
            x * self.canvas[0] / self.screen[0],
            y * self.canvas[1] / self.screen[1],
        ]
    }

    /// Where the finger starts.
    fn middle(&self) -> [f32; 2] {
        self.canvas.map(|v| v / 2.0)
    }

    fn on_screen(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        [
            x * self.screen[0] / self.canvas[0],
            y * self.screen[1] / self.canvas[1],
        ]
    }
}

/// The finger put down, until it is let go.
#[derive(Clone, Copy)]
struct Press {
    at: u64,
    /// Where, and how far from there it went at most (the app's units).
    from: [f32; 2],
    far: f32,
    /// It stopped what was gliding: no tap.
    stopped: bool,
    drag: Drag,
}

impl Press {
    /// Only the first successful scroll of a held contact has feedback.
    fn update_drag(&mut self, next: Drag) -> bool {
        let moved = |drag| matches!(drag, Drag::On(s) if s.moved);
        let first = moved(next) && !moved(self.drag);
        self.drag = next;
        first
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Drag {
    /// Not moved far enough yet to know.
    Unknown,
    /// Nothing scrolls there.
    Nothing,
    /// Nothing scrolls sideways, but the finger goes that way on this wide item: for the title's arrows once it is
    /// far enough ([`SWIPE`]). Then it has swiped.
    Swipe(u64),
    Swiped,
    On(Scroll),
}

/// What follows the finger, or glides on after it: which, which way it scrolls, its speed (the phone's units in a
/// us), where the finger was for it (the phone's units) and when.
#[derive(Clone, Copy, PartialEq)]
struct Scroll {
    widget: u64,
    way: [f32; 2],
    speed: [f32; 2],
    finger: [f32; 2],
    at: u64,
    started: bool,
    moved: bool,
}

struct State {
    /// What each controller has selected, the last one moved last: (controller, widget).
    focus: Vec<(u64, u64)>,
    /// Counts the selection's moves.
    moves: u64,
    finger: Option<Finger>,
    /// The mouse was used since the phone came out: the dot shows.
    used: bool,
    view: Option<View>,
    looked: u64,
    /// Explicit focus request from a wheel, sideways page swipe or list retry.
    hover: bool,
    /// Notches of the wheel not yet scrolled, up positive; and those of a screen with nothing that scrolls.
    wheel: i32,
    arrows: i32,
    /// What is being scrolled, how far it still goes (x, y), and when it last went.
    roll: Option<(u64, [f32; 2], u64)>,
    press: Option<Press>,
    fling: Option<Scroll>,
    /// A tap under way: since when, and whether what is under it is selected.
    tap: Option<(u64, bool)>,
    /// When [`point`] last looked.
    pointed: u64,
    /// The item it asked to have selected, when, how often.
    asked: Option<(u64, u64, u32)>,
    /// Since when nothing to select is found on the screen.
    empty: Option<u64>,
    /// It is so for [`EMPTY_US`]: the arrows lead.
    lead: bool,
    /// Items that did not take the selection.
    refused: Vec<u64>,
    /// What the finger selected last, if the title went nowhere on its own since: controller, widget, when; and
    /// the widget it was selected again for, as the title had moved off it.
    picked: Option<(u64, u64, u64)>,
    again: u64,
    /// Once for each swipe: the arrow to press, right positive.
    swipe: i32,
    /// Controllers seen with nothing on the screen, and when last; when that was looked at.
    hidden: Vec<(u64, u64)>,
    hidden_at: u64,
    /// What was opened over what: a menu over a page.
    over: Vec<Over>,
    /// The finger is on a Snapmatic post's heart icon: a tap opens its Post options (Like).
    heart: bool,
    /// A like under way: stage (0 = F sent, waiting to Accept; 1 = Accept sent, waiting to go Back)
    /// and when that stage began.
    like: Option<(u8, u64)>,
}

static STATE: Mutex<State> = Mutex::new(EMPTY_STATE);
const EMPTY_STATE: State = State {
    focus: Vec::new(),
    moves: 0,
    finger: None,
    used: false,
    view: None,
    looked: 0,
    hover: false,
    wheel: 0,
    arrows: 0,
    roll: None,
    press: None,
    fling: None,
    tap: None,
    pointed: 0,
    asked: None,
    lead: false,
    empty: None,
    refused: Vec::new(),
    picked: None,
    again: 0,
    swipe: 0,
    hidden: Vec::new(),
    hidden_at: 0,
    over: Vec::new(),
    heart: false,
    like: None,
};

impl State {
    // A page change inside the native phone does not necessarily replace
    // its surface. Retire every delayed effect of the old contact, including
    // both stages of a Snapmatic Like. Keep the live view and game focus.
    fn interrupt(&mut self) {
        self.finger = None;
        self.hover = false;
        self.heart = false;
        self.like = None;
        self.tap = None;
        self.press = None;
        self.roll = None;
        self.fling = None;
        self.asked = None;
        self.picked = None;
        self.swipe = 0;
        self.wheel = 0;
        self.arrows = 0;
    }

    fn selected_target(&mut self, navigation_only: bool) {
        (self.hover, self.asked) = (false, None);
        if navigation_only {
            // Focus already moved the matching list. An extra Enter here
            // would open the first person's Call sheet.
            (self.tap, self.picked) = (None, None);
        } else if let Some(tap) = &mut self.tap {
            tap.1 = true;
        }
    }

    // Moving focus on finger-down can rebuild a virtual list before its
    // scroller is resolved. Only an explicit sideways swipe needs focus
    // while held. A vertical drag owns the gesture through its fling.
    fn wants_selection(&self) -> bool {
        match self.press {
            Some(p) => matches!(p.drag, Drag::Swipe(_)) && self.hover,
            None => self.tap.is_some() || (self.hover && self.fling.is_none()),
        }
    }
}

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The avatar's finger is on the phone from now on, or its arrows only.
pub fn set_touch(on: bool) {
    if TOUCH.swap(on, Ordering::Relaxed) == on {
        return;
    }
    // It starts in the middle of the screen.
    let mut st = state();
    st.used = false;
    (st.finger, st.tap, st.hover) = (None, None, false);
    (st.press, st.fling) = (None, None);
}

/// The finger is put down: let go where it is, it taps; moved, it drags ([`steer_norm`]).
/// Returns whether the press was armed (false when there is no finger / view yet).
pub fn press() -> bool {
    let mut st = state();
    let Some(finger) = st.finger else {
        return false;
    };
    if !std::mem::replace(&mut st.used, true) {
        return false;
    }
    let at = now_us();
    let stopped = st.fling.take().is_some_and(|f| stops(f.speed));
    (st.wheel, st.roll) = (0, None);
    st.hover = false;
    st.asked = None;
    st.tap = None;
    st.press = Some(Press {
        at,
        from: finger.at,
        far: 0.0,
        stopped,
        drag: Drag::Unknown,
    });
    true
}

/// What glides this fast the finger only stops.
fn stops([x, y]: [f32; 2]) -> bool {
    x.hypot(y) > STOPS
}

/// The finger is let go.
fn let_go(st: &mut State, now: u64) {
    let Some(press) = st.press.take() else { return };
    st.hover = false;
    match press.drag {
        Drag::On(scroll) => {
            let [x, y] = scroll.speed.map(|v| v.clamp(-FLING[1], FLING[1]));
            if x.abs().max(y.abs()) > FLING[0] {
                st.fling = Some(Scroll {
                    speed: [x, y],
                    ..scroll
                });
            }
        }
        Drag::Swiped => {}
        _ if !press.stopped && press.far < SLIP => tap(st, now),
        _ => {}
    }
}

/// The finger taps: [`tapped`] once what is under it is selected.
fn tap(st: &mut State, now: u64) {
    st.tap = Some((now, false));
    if let Some(f) = &mut st.finger {
        // The arrows may have to lead there.
        (f.moved_at, f.steps) = (now, 0);
    }
}

/// The wheel turned by `notches` (up positive) with the finger on the screen.
pub fn wheel(notches: i32) {
    let mut st = state();
    st.used = true;
    st.wheel = (st.wheel + notches).clamp(-10, 10);
}

/// The notches for the arrows up and down: nothing scrolls where the finger is.
pub fn arrows() -> i32 {
    std::mem::take(&mut state().arrows)
}

/// Once for each tap: press select now.
pub fn tapped() -> bool {
    let mut st = state();
    let Some((since, ready)) = st.tap else {
        return false;
    };
    if ready {
        // Whatever comes of it is not the finger's selection any more.
        (st.tap, st.picked) = (None, None);
    } else if now_us().saturating_sub(since) > TAP_LASTS_US {
        st.tap = None;
    }
    ready
}

pub fn touch() -> bool {
    TOUCH.load(Ordering::Relaxed)
}

/// A copy of title memory, or `None` (freed, not there): the probe looks at
/// screens it knows nothing about, from another thread than theirs.
fn copy<const N: usize>(at: u64) -> Option<[u8; N]> {
    if at < 0x1_0000 || at >> 47 != 0 {
        return None;
    }
    let host = host()?;
    let mut out = [0u8; N];
    host.memory().read(at as usize, &mut out).then_some(out)
}
fn u64_at(at: u64) -> u64 {
    copy(at).map_or(0, u64::from_le_bytes)
}

/// A widget's own place on the phone's screen (x, y, w, h), from the title's bounds call.
unsafe fn widget_bounds(_base: usize, w: u64) -> Option<[f32; 4]> {
    let mut rect = [0.0f32; 4];
    let _ = call_rva(FWUI_GET_BOUNDS, &[w, rect.as_mut_ptr() as u64]);
    (rect.iter().all(|v| v.is_finite()) && rect[2] > 1e-4 && rect[3] > 1e-4).then_some(rect)
}
fn u32_at(at: u64) -> u32 {
    copy(at).map_or(0, u32::from_le_bytes)
}
fn u16_at(at: u64) -> u16 {
    copy(at).map_or(0, u16::from_le_bytes)
}
fn u8_at(at: u64) -> u8 {
    copy(at).map_or(0, |[b]: [u8; 1]| b)
}
fn f32_at(at: u64) -> f32 {
    copy(at).map_or(f32::NAN, f32::from_le_bytes)
}

/// The vtable's place in the title, for an object of its.
fn class(base: usize, at: u64) -> Option<u64> {
    let table = if ptr_ok(at) { u64_at(at) } else { 0 };
    table
        .checked_sub(base as u64)
        .filter(|rva| (0x1000..0x0b00_0000).contains(rva))
}

/// A widget's own place (x, y, width, height), before its scrolling parents move it.
fn rect(w: u64) -> [f32; 4] {
    [
        f32_at(w + 0x120),
        f32_at(w + 0x124),
        f32_at(w + 0x118),
        f32_at(w + 0x11c),
    ]
}

fn visible(w: u64) -> bool {
    u32_at(w + 0x148) & 0x400 == 0 && u8_at(w + 0x153) == 1 && u8_at(w + 0x155) == 1
}

fn top(base: usize, mut w: u64) -> u64 {
    for _ in 0..32 {
        let parent = u64_at(w + 0x70);
        if parent == w || class(base, parent).is_none() {
            break;
        }
        w = parent;
    }
    w
}

fn holder_widget(node: u64) -> u64 {
    let holder = u64_at(node + 0x30);
    if ptr_ok(holder) {
        u64_at(holder + 0x10)
    } else {
        0
    }
}

/// Shown, and all it is in too.
fn shown(base: usize, mut w: u64) -> bool {
    for _ in 0..32 {
        if class(base, w).is_none() || !visible(w) {
            return false;
        }
        let parent = u64_at(w + 0x70);
        if parent == w || class(base, parent).is_none() {
            return true;
        }
        w = parent;
    }
    false
}

fn inside(mut w: u64, of: u64) -> bool {
    for _ in 0..32 {
        let parent = u64_at(w + 0x70);
        if !ptr_ok(parent) || parent == w {
            return false;
        }
        if parent == of {
            return true;
        }
        w = parent;
    }
    false
}

/// Not yet freed, and its memory used for something else.
fn alive(base: usize, controller: u64) -> bool {
    class(base, controller) == Some(CONTROLLER)
}

/// What is selected: the last moved to that is still shown, or what is selected in it.
/// Not one in a part that is folded away: the title leaves those shown, with no size.
fn selected(base: usize, focus: &[(u64, u64)]) -> Option<u64> {
    let live: Vec<u64> = focus
        .iter()
        .rev()
        .filter(|f| alive(base, f.0) && usable(rect(f.1)) && shown(base, f.1))
        .map(|f| f.1)
        .collect();
    let mut at = *live.first()?;
    for _ in 0..4 {
        match live.iter().find(|&&w| inside(w, at)) {
            Some(&w) => at = w,
            None => break,
        }
    }
    Some(at)
}

/// The list `w` is in and the places of all there is to select there, `w`'s own first (maybe alone).
fn neighbours(base: usize, mut w: u64) -> Option<(u64, Vec<[f32; 4]>)> {
    let own = (u64_at(w + 0x70), vec![rect(w)]);
    for _ in 0..4 {
        let list = u64_at(w + 0x70);
        let (Some(kind), Some(_)) = (class(base, w), class(base, list)) else {
            break;
        };
        let place = rect(w);
        let (count, children) = (u32_at(list + 0x16c), u64_at(list + 0x170));
        if usable(place) && (2..=512).contains(&count) && ptr_ok(children) {
            let mut all = vec![place];
            all.extend(
                (0..u64::from(count))
                    .map(|i| u64_at(children + i * 8))
                    .filter(|&c| {
                        c != w
                            && class(base, c) == Some(kind)
                            && u64_at(c + 0x70) == list
                            && visible(c)
                    })
                    .map(rect)
                    .filter(|&r| usable(r)),
            );
            if all.len() > 1 {
                return Some((own.0, all));
            }
        }
        w = list;
    }
    usable(own.1[0]).then_some(own)
}

fn usable(r: [f32; 4]) -> bool {
    r.iter().all(|v| v.is_finite()) && r[2] > 4.0 && r[3] > 4.0
}

fn centre([x, y, w, h]: [f32; 4]) -> [f32; 2] {
    [x + w / 2.0, y + h / 2.0]
}

/// How far past the last row the finger asks for what is beyond it.
const BEYOND: f32 = 40.0;

/// The arrow (x, y) that brings the selection, the first of `places`, nearer to the finger; `beyond`: past the
/// first and the last too.
fn way(at: [f32; 2], places: &[[f32; 4]], beyond: bool) -> [i32; 2] {
    let own = centre(places[0]);
    let far = |c: [f32; 2]| (c[0] - at[0]).hypot(c[1] - at[1]);
    let near = places
        .iter()
        .map(|&p| centre(p))
        .fold(own, |best, c| if far(c) < far(best) { c } else { best });
    let [dx, dy] = [near[0] - own[0], near[1] - own[1]];
    if dx.abs().max(dy.abs()) >= 1.0 {
        // Up and down first: sideways from a row's last would go around to the next row.
        return if dy.abs() >= 1.0 {
            [0, if dy < 0.0 { -1 } else { 1 }]
        } else {
            [if dx < 0.0 { -1 } else { 1 }, 0]
        };
    }
    // Above the first or below the last: more of the list, or what is next to it. Only the phone knows. Not
    // sideways: that goes around.
    let top = places.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
    let bottom = places
        .iter()
        .map(|p| p[1] + p[3])
        .fold(f32::NEG_INFINITY, f32::max);
    if !beyond {
        [0, 0]
    } else if at[1] < top - BEYOND {
        [0, -1]
    } else if at[1] > bottom + BEYOND {
        [0, 1]
    } else {
        [0, 0]
    }
}

/// Places the finger at a normalized position on the phone's screen (0..1 across the
/// 512x1024 stream; `None` leaves it where it is), as the companion app's touch reports it.
/// The position is converted to the app's own units (the view's canvas).
pub fn steer_norm(norm: Option<[f32; 2]>, pressed: bool) -> Option<[i32; 2]> {
    let base = base_addr();
    let now = now_us();
    let mut st = state();
    if !pressed {
        let_go(&mut st, now);
    }
    let moves = st.moves;
    let view = st
        .view
        .filter(|v| now.saturating_sub(v.at) < VIEW_LASTS_US)?;
    let mut finger = st.finger.unwrap_or(Finger {
        at: view.middle(),
        held: true,
        moves,
        step: None,
        blocked: None,
        steps: 0,
        moved_at: 0,
    });
    let mut moved = false;
    if let Some(at) = norm {
        let next = [
            at[0].clamp(0.0, 1.0) * view.canvas[0],
            at[1].clamp(0.0, 1.0) * view.canvas[1],
        ];
        moved = (next[0] - finger.at[0]).abs() > 0.01 || (next[1] - finger.at[1]).abs() > 0.01;
        finger.at = next;
        st.used = true;
    }
    (finger.held, finger.moves) = (pressed, moves);
    if moved {
        (finger.steps, finger.moved_at) = (0, now);
    }
    if let Some(press) = &mut st.press {
        press.far = press
            .far
            .max((finger.at[0] - press.from[0]).hypot(finger.at[1] - press.from[1]));
    }
    let mut press = [0, 0];
    let waits = match finger.step {
        Some((since, before, way)) => {
            let age = now.saturating_sub(since);
            let waits = age < STEP_GAP_US || (moves == before && age < STEP_WAIT_US);
            if !waits {
                finger.step = None;
                if moves == before {
                    finger.blocked = Some((moves, way));
                }
            }
            waits
        }
        None => false,
    };
    if st.lead
        && st.tap.is_some()
        && st.press.is_none()
        && !waits
        && finger.steps < MOST_STEPS
        && now.saturating_sub(finger.moved_at) < STEPS_LAST_US
        && selected(base, &st.focus) == Some(view.widget)
        && let Some((list, mut places)) = neighbours(base, view.widget)
        && list == view.list
    {
        for p in &mut places {
            [p[0], p[1]] = view.in_app([p[0] + view.scrolled[0], p[1] + view.scrolled[1]]);
        }
        let fixed = !in_scroller(base, view.widget);
        let on = fixed || places.iter().any(|&p| beside(finger.at, p) == 0.0);
        let way = if on {
            way(finger.at, &places, fixed)
        } else {
            [0, 0]
        };
        if way != [0, 0] && finger.blocked != Some((moves, way)) {
            press = way;
            finger.step = Some((now, moves, way));
            finger.steps += 1;
        }
    }
    st.finger = Some(finger);
    if st.swipe != 0 {
        press = [std::mem::take(&mut st.swipe), 0];
    }
    Some(press)
}

/// The phone is let go: the dot stays until something else is selected.
pub fn lift() {
    let mut st = state();
    st.press = None;
    if let Some(finger) = &mut st.finger {
        (finger.held, finger.step, finger.steps) = (false, None, 0);
    }
}

/// The screens `rcx` are about to be painted, each frame.
unsafe extern "C" fn before_paint_pass(_: usize, regs: *mut Regs) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if !INSTALLED.load(Ordering::Relaxed) || !OUT.load(Ordering::Relaxed) || regs.is_null() {
            return;
        }
        // SAFETY: the hook's saved Win64 registers.
        look(base_addr(), unsafe { (*regs).rcx });
    }));
}

/// The screens `rcx` are about to be updated (`r8`: what of it), each frame.
unsafe extern "C" fn before_update(_: usize, regs: *mut Regs) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if !INSTALLED.load(Ordering::Relaxed) || regs.is_null() {
            return;
        }
        // SAFETY: the hook's saved Win64 registers.
        let regs = unsafe { &*regs };
        if regs.r8 & 1 == 0 {
            return;
        }
        let Some(bridge) = BRIDGE.get() else {
            return;
        };
        // Only the PengVIn game tick may arm the native grid. The title keeps
        // updating its widgets behind managed pages and after a disconnect.
        #[cfg(unix)]
        if !OUT.load(Ordering::Acquire) || !bridge.accepts_native_touch() {
            return;
        }
        #[cfg(windows)]
        {
            let active = bridge.interactive.load(Ordering::Relaxed)
                && bridge.window_focused.load(Ordering::Relaxed);
            if !active {
                set_active(false);
                return;
            }
            set_out(true);
        }
        let is_phone_screen = {
            let now = now_us();
            state().view.is_some_and(|v| {
                now.saturating_sub(v.at) < VIEW_LASTS_US && on_screens(regs.rcx, v.widget)
            })
        };
        let mut keys = Vec::new();
        let epoch = is_phone_screen.then(|| step_input(&mut keys));
        let base = base_addr();
        steady(base, regs.rcx);
        point(base, regs.rcx);
        let moved = roll(base, regs.rcx);
        refill(base, regs.rcx);
        if let Some(epoch) = epoch {
            drain_actions(&mut keys);
            if !keys.is_empty() {
                enqueue_keys(bridge, &keys, epoch);
            } else if moved && OUT.load(Ordering::Acquire) {
                #[cfg(unix)]
                report_drag(bridge, epoch, &PENDING);
            }
        }
    }));
}

/// `w` is one of the widgets of `screens`.
fn on_screens(screens: u64, w: u64) -> bool {
    let index = u32_at(w + 0x130);
    index < u32_at(screens + 0x12e4) && u64_at(u64_at(screens + 0x12e8) + u64::from(index) * 8) == w
}

/// On the thread that paints `screens`, just before it does: if they are the phone's, looks where the selection
/// is, and has the dot drawn again if it is elsewhere.
fn look(base: usize, screens: u64) {
    let now = now_us();
    let focus = {
        let st = state();
        if st.view.is_some() && now.saturating_sub(st.looked) < VIEW_US {
            return;
        }
        st.focus.clone()
    };
    opened(base, &focus, now);
    let w = selected(base, &focus).filter(|&w| on_screens(screens, w));
    if let Some(w) = w {
        again(base, screens, w, now);
    }
    let Some(view) = w
        .and_then(|w| view_from(base, w, now))
        .or_else(|| kept(base, screens, now))
    else {
        return;
    };
    // In Messages the suggested row and the thread list remember
    // separate selections. Check the same active-list flag as LEAVE_LIST
    // on the paint thread. Keep the finger's chosen widget intact.
    #[cfg(unix)]
    let view = if view.list != 0 && focus.len() > 1 {
        let audio_widget = crate::navigation::highlight(&focus, view.widget, |c, w| {
            alive(base, c)
                && u8_at(c + 0x1b1) != 0
                && (w == view.widget
                    || (present(base, (c, w))
                        && on_screens(screens, w)
                        && top(base, w) == view.root))
        });
        View {
            audio_widget,
            ..view
        }
    } else {
        view
    };
    // A list can remember its selection while a different list has input.
    // Confirm ownership here on the UI thread, never on the polling thread.
    #[cfg(windows)]
    let view = View {
        active_selection: CHECK_WAKE.load(Ordering::Relaxed)
            && view.list != 0
            && focus.iter().any(|&(controller, widget)| {
                widget == view.widget
                    && alive(base, controller)
                    && u8_at(controller + 0x1b1) != 0
                    && present(base, (controller, widget))
            }),
        ..view
    };
    let middle = view.middle();
    let mut st = state();
    st.looked = now;
    let moves = st.moves;
    st.view = Some(view);
    if st.finger.is_none() {
        st.finger = Some(Finger {
            at: middle,
            held: false,
            moves,
            step: None,
            blocked: None,
            steps: 0,
            moved_at: 0,
        });
    }
}

/// The phone's screen, from what is selected on it.
fn view_from(base: usize, w: u64, now: u64) -> Option<View> {
    // SAFETY: a widget still shown, on the thread of its screens; the function's first bytes were compared.
    let bounds = unsafe { widget_bounds(base, w) }?;
    let own = rect(w);
    let root = top(base, w);
    let screen = rect(root);
    if !usable(own) || !usable(screen) {
        return None;
    }
    let mut canvas = screen;
    let mut at = w;
    for _ in 0..32 {
        let parent = u64_at(at + 0x70);
        if parent == at || class(base, parent).is_none() {
            break;
        }
        if class(base, parent) == Some(SCALER) && usable(rect(at)) {
            canvas = rect(at);
        }
        at = parent;
    }
    let layer = layer(base, root);
    let mut view = View {
        widget: w,
        #[cfg(unix)]
        audio_widget: w,
        #[cfg(windows)]
        active_selection: false,
        root,
        list: u64_at(w + 0x70),
        at: now,
        scrolled: [bounds[0] - own[0], bounds[1] - own[1]],
        centre: centre(bounds),
        canvas: [canvas[2], canvas[3]],
        screen: [screen[2], screen[3]],
        layer,
    };
    view.centre = view.in_app(view.centre);
    Some(view)
}

/// The same screen as before, with nothing known to be selected on it: the finger still moves, and finds something.
fn kept(base: usize, screens: u64, now: u64) -> Option<View> {
    let last = state().view?;
    let there = last.layer != 0 && on_screens(screens, last.layer) && shown(base, last.layer);
    there.then_some(View {
        widget: last.layer,
        list: 0,
        scrolled: [0.0; 2],
        at: now,
        ..last
    })
}

/// The selection of a controller is on the screen, and it has the input.
fn present(base: usize, (controller, w): (u64, u64)) -> bool {
    let input = u64_at(controller + 0x48);
    ptr_ok(input) && u8_at(input + 0x20) != 0 && usable(rect(w)) && shown(base, w)
}

/// Controller `above` was opened over `below`.
#[derive(Clone, Copy)]
struct Over {
    above: u64,
    below: u64,
    opened: u64,
    /// Last found covering it.
    covered: u64,
}

impl Over {
    /// Whether `below` is out of reach now. `covers`: of `above`, if it is there, whether it is on it.
    fn hides(&mut self, covers: Option<bool>, now: u64) -> bool {
        match covers {
            Some(true) => {
                self.covered = now;
                true
            }
            Some(false) => now.saturating_sub(self.opened) < OPENING_US,
            None => self.covered != 0 && now.saturating_sub(self.covered) < GONE_US,
        }
    }
}

/// Finds out that the title just opened a list over others ([`State::over`]). Its selection may be from long before,
/// when the app was started: the menu to confirm has no event of its own.
fn opened(base: usize, focus: &[(u64, u64)], now: u64) {
    let there: Vec<bool> = focus.iter().map(|&f| present(base, f)).collect();
    let mut st = state();
    let was_hidden = |st: &State, c: u64, us: u64| {
        st.hidden
            .iter()
            .any(|h| h.0 == c && now.saturating_sub(h.1) < us)
    };
    let picked = st
        .picked
        .filter(|p| now.saturating_sub(p.2) < FOLLOWS_US)
        .map(|p| p.0);
    let mut news = Vec::new();
    for (&(controller, _), _) in focus.iter().zip(&there).filter(|t| *t.1) {
        if picked == Some(controller) || !was_hidden(&st, controller, OPENED_US) {
            continue;
        }
        // What was behind one menu is behind the next too, though it was without the input in between.
        let known = |c: u64| {
            st.over
                .iter()
                .any(|o| o.below == c && o.above != controller)
        };
        let behind: Vec<u64> = focus
            .iter()
            .zip(&there)
            .filter(|&(f, &there)| {
                f.0 != controller && (known(f.0) || there && !was_hidden(&st, f.0, BEHIND_US))
            })
            .map(|(f, _)| f.0)
            .collect();
        news.push((controller, behind));
    }
    for (controller, behind) in &news {
        st.hidden.retain(|h| h.0 != *controller);
        st.over.retain(|o| o.above != *controller);
        st.over.extend(behind.iter().map(|&below| Over {
            above: *controller,
            below,
            opened: now,
            covered: 0,
        }));
    }
    let extra = st.over.len().saturating_sub(32);
    st.over.drain(..extra);
    if now.saturating_sub(st.hidden_at) >= HIDDEN_US {
        st.hidden_at = now;
        st.hidden.retain(|h| focus.iter().any(|f| f.0 == h.0));
        for (&f, _) in focus.iter().zip(&there).filter(|t| !*t.1) {
            st.hidden.retain(|h| h.0 != f.0);
            st.hidden.push((f.0, now));
        }
    }
    drop(st);
}

/// Something of `above` is on an item of `below`.
fn covers(above: &[[f32; 4]], below: &[[f32; 4]]) -> bool {
    above.iter().any(|&a| {
        below
            .iter()
            .any(|&b| a[2] * a[3] < b[2] * b[3] && beside(centre(a), b) == 0.0)
    })
}

/// Of `lists`, the controllers the finger cannot reach: the title opened another over them, which is still there.
/// The arrows do not go there either, and what was opened no longer works once what is behind it was left: the house
/// to buy is the one selected there.
///
/// # Safety
/// As [`items`], for all of `lists`.
unsafe fn covered(base: usize, lists: &[(u64, u64)]) -> Vec<u64> {
    let now = now_us();
    let mut over = state().over.clone();
    let mut found = Vec::new();
    for o in &mut over {
        let list = |c: u64| lists.iter().find(|l| l.0 == c).map(|l| l.1);
        let Some(b) = list(o.below) else { continue };
        // SAFETY: the caller's.
        let places = |w: u64, not: u64| -> Vec<[f32; 4]> {
            let items = unsafe { items(base, w) }
                .into_iter()
                .filter(|&i| !inside(i, not));
            items
                .filter_map(|i| unsafe { widget_bounds(base, i) })
                .collect()
        };
        let covers = list(o.above).map(|a| covers(&places(a, b), &places(b, 0)));
        if o.hides(covers, now) && !found.contains(&o.below) {
            found.push(o.below);
        }
    }
    for o in &mut state().over {
        if let Some(seen) = over
            .iter()
            .find(|s| (s.above, s.below) == (o.above, o.below))
        {
            o.covered = o.covered.max(seen.covered);
        }
    }
    found
}

/// The item `w` just selected is painted again, a few times: the title shows the highlight in a comment's row each
/// time it is selected, but it is seen only the first time.
fn again(base: usize, screens: u64, w: u64, now: u64) {
    static LAST: Mutex<(u64, u64, usize)> = Mutex::new((0, 0, 0));
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    if last.0 != w {
        *last = (w, now, 0);
    }
    if AGAIN_US
        .get(last.2)
        .is_none_or(|&us| now.saturating_sub(last.1) < us)
    {
        return;
    }
    last.2 += 1;
    drop(last);
    let (mut parts, mut at) = (vec![w], 0);
    while at < parts.len() && parts.len() < 64 {
        parts.extend(
            children(base, parts[at])
                .into_iter()
                .filter(|&c| visible(c)),
        );
        at += 1;
    }
    parts.retain(|&c| on_screens(screens, c) && u32_at(c + 0x148) & DRAWS_NOTHING == 0);
    for c in parts {
        let _ = call_rva(INVALIDATE, &[c, u64::from(LOOKS)]);
    }
}

/// How far `at` is from `place`, 0 in it.
fn beside([x, y]: [f32; 2], [px, py, w, h]: [f32; 4]) -> f32 {
    (px - x)
        .max(x - px - w)
        .max(0.0)
        .hypot((py - y).max(y - py - h).max(0.0))
}

/// The children of `w`: only what names `w` as its parent. Many widgets hold other things there.
fn children(base: usize, w: u64) -> Vec<u64> {
    let (count, at) = (u64::from(u32_at(w + 0x16c)), u64_at(w + 0x170));
    if count > 512 || !ptr_ok(at) {
        return Vec::new();
    }
    (0..count)
        .map(|i| u64_at(at + i * 8))
        .filter(|&c| class(base, c).is_some() && u64_at(c + 0x70) == w)
        .collect()
}

/// The lists that have the input on the screen of `root`: the controllers known, and all that are with them
/// under the same parents (`+0x70`, their children at `+0x60`).
fn lists(base: usize, root: u64, focus: &[(u64, u64)]) -> Vec<(u64, u64)> {
    let active = |n: u64| {
        let input = u64_at(n + 0x48);
        class(base, n).is_some() && ptr_ok(input) && u8_at(input + 0x20) != 0
    };
    let list = |n: u64| {
        let w = holder_widget(n);
        let ours = class(base, n) == Some(CONTROLLER)
            && u32_at(n + 0x1a8) != 0
            && shown(base, w)
            && top(base, w) == root;
        ours.then_some((n, w))
    };
    let (mut nodes, mut found) = (Vec::new(), Vec::new());
    for &(controller, _) in focus {
        if !active(controller) || list(controller).is_none() {
            continue;
        }
        let mut at = controller;
        for _ in 0..8 {
            let parent = u64_at(at + 0x70);
            if parent == at || !active(parent) {
                break;
            }
            at = parent;
        }
        if !nodes.contains(&at) {
            nodes.push(at);
        }
    }
    let mut i = 0;
    while i < nodes.len() && nodes.len() < 128 {
        let node = nodes[i];
        i += 1;
        let (count, at) = (u64::from(u16_at(node + 0x68)), u64_at(node + 0x60));
        if count == 0 {
            found.extend(list(node));
        } else if count <= 64 && ptr_ok(at) {
            for child in (0..count).map(|i| u64_at(at + i * 8)) {
                if active(child) && u64_at(child + 0x70) == node && !nodes.contains(&child) {
                    nodes.push(child);
                }
            }
        }
    }
    found
}

/// What can be selected in the list `w`: of its own children, as the title looks for it. One that scrolls itself
/// has a single child, which holds them. A page in parts (a header, then a section) has them in the lists in that.
///
/// # Safety
/// `w` is a widget shown now, on the thread of its screens, with nothing under way in their tree.
unsafe fn items(base: usize, w: u64) -> Vec<u64> {
    // SAFETY: the caller's; children of a live widget, each with what is asked about (`+0x78`). First bytes compared.
    let selectable = |c: u64| call_rva(SELECTABLE, &[c]) as u8 != 0;
    let mut all = children(base, w);
    if scrolls(base, w) {
        all = all
            .into_iter()
            .filter(|&c| visible(c))
            .flat_map(|c| children(base, c))
            .collect();
    }
    for _ in 0..3 {
        all.retain(|&c| visible(c));
        let found: Vec<u64> = all
            .iter()
            .copied()
            .filter(|&c| ptr_ok(u64_at(c + 0x78)) && selectable(c))
            .collect();
        if !found.is_empty() {
            return found;
        }
        all.retain(|&c| matches!(class(base, c), Some(SECTION | LONG_LIST)));
        all = all.into_iter().flat_map(|c| children(base, c)).collect();
    }
    Vec::new()
}

/// `item` is further down in the list `w` than [`SELECT_NEAREST`] looks.
fn nested(base: usize, w: u64, item: u64) -> bool {
    let parent = u64_at(item + 0x70);
    parent != w && !(scrolls(base, w) && u64_at(parent + 0x70) == w)
}

/// Selects the [`nested`] `item` of the list of `controller`: as [`SELECT_NEAREST`] does once it has found one,
/// but with its place in its own parent, as the title's event for a widget to select (`0x1418605d0`).
///
/// # Safety
/// As [`items`], for a controller with the input and one of its items.
///
/// Not `taking` over: only within its list, as the arrows do. False: not found there.
unsafe fn select(_base: usize, controller: u64, item: u64, taking: bool) -> bool {
    let list = call_rva(LIST_WIDGET, &[u64_at(item + 0x70)]);
    if list == 0 {
        return false;
    }
    let (mut slot, mut line, mut column, mut row) = (-1i32, -1, -1, -1);
    call_rva(
        ITEM_PLACE,
        &[
            list,
            item,
            (&raw mut slot) as u64,
            (&raw mut line) as u64,
            (&raw mut column) as u64,
            (&raw mut row) as u64,
        ],
    );
    if !taking && slot < 0 {
        return false;
    }
    let context = call_rva(CONTEXT, &[u64_at(controller + 0x30)]);
    call_rva(
        FOCUS_WIDGET,
        &[
            controller + 0x78,
            context,
            item,
            i64::from(slot) as u64,
            i64::from(line) as u64,
        ],
    );
    call_rva(SET_COLUMN, &[controller, i64::from(column) as u64]);
    call_rva(SET_ROW, &[controller, i64::from(row) as u64]);
    call_rva(NO_REPEAT, &[controller + 0x160]);
    if taking {
        call_rva(SET_ACTIVE, &[controller, 1]);
        let parent = u64_at(controller + 0x70);
        if parent != 0 {
            call_rva(TAKE_OVER, &[parent, controller]);
        }
    }
    true
}

/// All Contacts has two controllers. Its horizontal index contains
/// letter buttons at about 14.6% of the phone height, one sixteenth tall.
/// Recognize the strip from the same layout pass as the hit. The contact
/// rows can disappear for a frame while the title scrolls to a new letter.
#[derive(Default)]
struct ContactIndex {
    previous: Option<f32>,
    columns: usize,
}

impl ContactIndex {
    fn letter([_, y, w, h]: [f32; 4], [width, height]: [f32; 2]) -> bool {
        height > width
            && (0.143..=0.149).contains(&((y + h / 2.) / height))
            && (0.061..=0.064).contains(&(h / height))
            && (0.70..=1.25).contains(&(w / h))
    }

    fn observe(&mut self, place: [f32; 4], screen: [f32; 2]) {
        if Self::letter(place, screen) && self.previous.is_none_or(|x| place[0] > x + place[3]) {
            self.columns += 1;
            self.previous = Some(place[0]);
        }
    }

    fn matches(&self, place: [f32; 4], screen: [f32; 2]) -> bool {
        self.columns >= 3 && Self::letter(place, screen)
    }
}

/// On the thread of `screens`, before their update: if they are the phone's, what the finger moved onto is
/// selected. Not amid their events: the title walks the widgets then.
fn point(base: usize, screens: u64) {
    let now = now_us();
    let (view, finger, mut focus, refused) = {
        let mut st = state();
        let has_tap = st.tap.is_some();
        if !touch()
            || !st.wants_selection()
            || (!has_tap && now.saturating_sub(st.pointed) < VIEW_US)
        {
            return;
        }
        let (Some(view), Some(finger)) = (st.view, st.finger) else {
            return;
        };
        // Not which thread it is: the screens' update is a job, on another one each frame.
        if now.saturating_sub(view.at) > VIEW_LASTS_US || !on_screens(screens, view.widget) {
            return;
        }
        st.pointed = now;
        (view, finger, st.focus.clone(), st.refused.clone())
    };
    // Not only as it is painted: a menu may have opened since.
    opened(base, &focus, now);
    let at = view.on_screen(finger.at);
    let mut lists = lists(base, view.root, &focus);
    // SAFETY: lists shown now, on the thread of their screens, before their update.
    let covered = unsafe { covered(base, &lists) };
    lists.retain(|l| !covered.contains(&l.0));
    // The title may have moved there last; a tap is for what is in front.
    focus.retain(|f| !covered.contains(&f.0));
    let now_selected =
        selected(base, &focus).filter(|&w| shown(base, w) && top(base, w) == view.root);
    let (mut count, mut best) = (0, None::<(f32, f32, u64, u64, [f32; 4])>);
    // SAFETY: lists shown now, on the thread of their screens, before their update.
    let found: Vec<(u64, bool, Vec<u64>)> = lists
        .into_iter()
        .map(|(n, list)| unsafe { (n, in_view(base, list, at), items(base, list)) })
        .collect();
    let mut navigation_only = false;
    for &(controller, in_view, ref items) in &found {
        let mut index = ContactIndex::default();
        for &w in items.iter().filter(|w| !refused.contains(w)) {
            // Folded away, it has no size. SAFETY: as above, one of its items.
            let Some(place) =
                (unsafe { widget_bounds(base, w) }).filter(|p| p[2] > 1.0 && p[3] > 1.0)
            else {
                continue;
            };
            count += 1;
            if in_view {
                index.observe(place, view.screen);
            }
            let (far, area) = (beside(at, place), place[2] * place[3]);
            if in_view && far <= NEAR && best.is_none_or(|b| (far, area) < (b.0, b.1)) {
                best = Some((far, area, controller, w, place));
            }
        }
        if let Some((_, _, owner, _, place)) = best
            && owner == controller
        {
            navigation_only = index.matches(place, view.screen);
        }
    }
    let Some((.., controller, item, place)) = best else {
        // SAFETY: a widget shown now, on the thread of its screens.
        let over = now_selected
            .and_then(|w| unsafe { widget_bounds(base, w) })
            .is_some_and(|b| beside(at, b) == 0.0);
        let mut st = state();
        st.heart = false;
        if count == 0 {
            // Looked at again each frame: it may still be opening.
            let since = *st.empty.get_or_insert(now);
            st.lead = now.saturating_sub(since) >= EMPTY_US;
        } else {
            (st.hover, st.lead, st.empty) = (false, false, None);
        }
        if over && let Some(tap) = &mut st.tap {
            tap.1 = true;
        }
        return;
    };
    {
        // The like row of a Snapmatic post (the card is 512x875): its heart icon sits at
        // (19..50, 819..854) from the card's top left. A tap there opens the Post options
        // (F) instead of Accept — the game has no focused widget for the heart itself.
        let heart = {
            let (x, y) = (place[0] + 19.0, place[1] + 819.0);
            at[0] >= x && at[0] <= x + 31.0 && at[1] >= y && at[1] <= y + 35.0
        };
        let mut st = state();
        st.heart = heart;
        (st.lead, st.empty) = (false, None);
        // Or something in it: some have parts that were selected once.
        if now_selected.is_some_and(|w| w == item || inside(w, item)) {
            st.selected_target(navigation_only);
            return;
        }
        let asks = match st.asked {
            Some((i, at, _)) if i == item && now.saturating_sub(at) < ASK_WAIT_US => return,
            Some((i, _, n)) if i == item => n + 1,
            _ => 1,
        };
        if asks > MOST_ASKS {
            st.asked = None;
            st.refused.push(item);
            drop(st);
            log_msg(&format!(
                "phone_touch: {item:#x} of {controller:#x} does not take the selection"
            ));
            return;
        }
        st.asked = Some((item, now, asks));
    }
    let middle = centre(place);
    let left = now_selected
        .and_then(|w| focus.iter().rev().find(|f| f.1 == w))
        .map(|f| f.0);
    // Selected where it is: the title would scroll to it, and the finger be on another then, and so on.
    keep_around(base, item);
    for (other, _, items) in &found {
        if *other == controller {
            for &w in items.iter().filter(|&&w| w != item) {
                call_rva(UNSELECT, &[w, 1]);
            }
        } else if left == Some(*other) || u8_at(other + 0x1b1) != 0 {
            call_rva(LEAVE_LIST, &[*other]);
        }
    }
    SELECTING.store(true, Ordering::Relaxed);
    // Over a page, it has taken over already; again, and the page is left.
    let within = !covered.is_empty()
        && u8_at(controller + 0x1b1) != 0
        && unsafe { select(base, controller, item, false) };
    if within {
    } else if nested(base, holder_widget(controller), item) {
        unsafe { select(base, controller, item, true) };
    } else {
        call_rva(SELECT_NEAREST, &[controller, middle.as_ptr() as u64]);
    }
    SELECTING.store(false, Ordering::Relaxed);
    let mut st = state();
    if st.again != item {
        st.again = 0;
    }
    st.picked = Some((controller, item, now_us()));
}

fn scrolls(base: usize, w: u64) -> bool {
    class(base, w).is_some() && u64_at(u64_at(w) + SCROLL_BY_SLOT) == (base + SCROLL_BY) as u64
}

fn in_scroller(base: usize, mut w: u64) -> bool {
    for _ in 0..32 {
        let parent = u64_at(w + 0x70);
        if parent == w || class(base, parent).is_none() {
            break;
        }
        w = parent;
        if scrolls(base, w) {
            return true;
        }
    }
    false
}

/// The player has `w` where it is now ([`THEIRS`]).
fn keep(w: u64) {
    keep_at(w, scrolled_to(w));
}

fn keep_at(w: u64, at: [f32; 2]) {
    let mut theirs = THEIRS.lock().unwrap_or_else(PoisonError::into_inner);
    theirs.retain(|t| t.0 != w);
    if theirs.len() >= 8 {
        theirs.remove(0);
    }
    theirs.push((w, at));
}

/// [`keep`]s all that `w` scrolls in.
fn keep_around(base: usize, mut w: u64) {
    for _ in 0..32 {
        let parent = u64_at(w + 0x70);
        if parent == w || class(base, parent).is_none() {
            break;
        }
        w = parent;
        if scrolls(base, w) {
            keep(w);
        }
    }
}

fn scrolled_to(w: u64) -> [f32; 2] {
    [f32_at(w + 0x3b0), f32_at(w + 0x3b4)]
}

/// The title made the page anew: it is at its start, not where it was `left`.
fn anew(now: [f32; 2], left: [f32; 2]) -> bool {
    now == [0.0; 2] && left.iter().any(|v| v.abs() >= 1.0)
}

/// The finger is in all that `w` scrolls in: what is scrolled out of there is not under it.
///
/// # Safety
/// As [`items`].
unsafe fn in_view(base: usize, mut w: u64, at: [f32; 2]) -> bool {
    for _ in 0..32 {
        let parent = u64_at(w + 0x70);
        if parent == w || class(base, parent).is_none() {
            break;
        }
        w = parent;
        // SAFETY: the caller's, for what it is in too.
        if scrolls(base, w)
            && unsafe { widget_bounds(base, w) }.is_some_and(|b| beside(at, b) > 0.0)
        {
            return false;
        }
    }
    true
}

/// How many items on the widgets of a long list move, for what is in view to be amid them: the items `first` to
/// `last` have widgets, of `total`; `middle` is the item in the middle of the view. 0: they are fine.
fn shift(first: i32, last: i32, total: i32, middle: f32) -> i32 {
    let shown = last - first + 1;
    if first < 0 || shown < 2 || total <= shown || !middle.is_finite() {
        return 0;
    }
    let to = (middle - (shown - 1) as f32 / 2.0)
        .round()
        .clamp(0.0, (total - shown) as f32) as i32;
    let by = to - first;
    // Not for every item passed; but to the very ends.
    if by.abs() >= (shown / 3).max(1) || (by != 0 && (to == 0 || to == total - shown)) {
        by
    } else {
        0
    }
}

/// What is in the scroller `w` has widgets where it is scrolled to: those of a long list are moved there. The title
/// does so only as the selection moves.
///
/// # Safety
/// As [`items`], for a `w` that [`scrolls`].
unsafe fn fill(base: usize, w: u64) {
    #[repr(C)]
    struct ShiftRows {
        table: usize,
        list: u64,
        by: i32,
        round: u8,
    }
    let Some(list) = children(base, w).into_iter().find(|&c| visible(c)) else {
        return;
    };
    let total = u32_at(list + 0x1e0) as i32;
    if class(base, list) != Some(LONG_LIST) || total <= u32_at(list + 0x16c) as i32 {
        return;
    }
    let all = children(base, list);
    let (Some(&a), Some(&b)) = (all.first(), all.last()) else {
        return;
    };
    // SAFETY: the caller's; first bytes compared.
    let index = |w: u64| call_rva(ITEM_INDEX, &[w]) as i32;
    let (first, last) = (index(u64_at(a + 0xf8)), index(u64_at(b + 0xf8)));
    let places = [w, a, b].map(|w| unsafe { widget_bounds(base, w) });
    let [Some(view), Some(a), Some(b)] = places else {
        return;
    };
    if last - first + 1 != all.len() as i32 {
        return;
    }
    let [view, a, b] = [view, a, b].map(centre);
    let way = usize::from((b[1] - a[1]).abs() >= (b[0] - a[0]).abs());
    let middle = first as f32 + (view[way] - a[way]) / (b[way] - a[way]) * (last - first) as f32;
    let by = shift(first, last, total, middle);
    let now = now_us();
    let mut shifted = SHIFTED.lock().unwrap_or_else(PoisonError::into_inner);
    let waits = shifted.is_some_and(|(l, f, at)| {
        l == list && f == first && now.saturating_sub(at) < SHIFT_WAIT_US
    });
    if by == 0 || waits {
        return;
    }
    *shifted = Some((list, first, now));
    drop(shifted);
    let event = ShiftRows {
        table: base + SHIFT_ROWS,
        list: u64_at(list + 0x1d0),
        by,
        round: 0,
    };
    let events = call_rva(EVENTS, &[]);
    if ptr_ok(events) {
        call_rva(SEND, &[events, (&raw const event) as u64]);
    }
}

/// The title's own range of `w`.
///
/// # Safety
/// As [`items`].
unsafe fn title_range(_base: usize, w: u64) -> Option<[f32; 2]> {
    let mut range = [0.0f32; 2];
    let known = call_rva(SCROLL_RANGE, &[w, (&raw mut range) as u64]) as u8 != 0;
    (known && range.iter().all(|r| r.is_finite())).then_some(range)
}

type ScrollTarget = (u64, [f32; 2]);

/// What scrolls under the finger, and which way (x, y): the topmost that can, first of what `lists` are in.
/// `across`: only sideways, or only up and down. `reach`: if nothing is under it, the nearest with a list in it is
/// taken this far above the finger: the foot of the screen is in nothing that scrolls. A page with a list in it and
/// nowhere to go hides the one behind it.
///
/// # Safety
/// As [`items`], for `root` and the widgets in it.
unsafe fn scroller(
    base: usize,
    root: u64,
    at: [f32; 2],
    lists: &[(u64, u64)],
    across: Option<bool>,
    reach: f32,
) -> Option<ScrollTarget> {
    let (mut open, mut seen, mut best) = (vec![root], 0, None::<(bool, u64, [f32; 2])>);
    let mut near = None::<(f32, u64, [f32; 2])>;
    let mut covered = false;
    while let Some(w) = open.pop()
        && seen < MOST_WIDGETS
    {
        seen += 1;
        // In the order they are painted in: the last is on top.
        open.extend(children(base, w).into_iter().filter(|&c| visible(c)).rev());
        // SAFETY: the caller's.
        if scrolls(base, w)
            && let Some(place) = unsafe { widget_bounds(base, w) }
        {
            // SAFETY: the caller's.
            let range = unsafe { title_range(base, w) }.unwrap_or_default();
            let has_list = lists.iter().any(|l| inside(l.1, w));
            let far = beside(at, place);
            let Some(way) = which_way(range, across) else {
                covered |= has_list && far == 0.0;
                continue;
            };
            if far == 0.0 {
                if best.is_none_or(|b| has_list >= b.0) {
                    best = Some((has_list, w, way));
                }
            } else if has_list
                && way[1] != 0.0
                && far <= reach
                && at[1] > place[1]
                && near.is_none_or(|n| far <= n.0)
            {
                near = Some((far, w, way));
            }
        }
    }
    best.filter(|b| b.0 || !covered)
        .map(|b| (b.1, b.2))
        .or(near.map(|n| (n.1, n.2)))
}

fn which_way([x, y]: [f32; 2], across: Option<bool>) -> Option<[f32; 2]> {
    if y.abs() >= 1.0 && across != Some(true) {
        Some([0.0, 1.0])
    } else {
        (x.abs() >= 1.0 && across != Some(false)).then_some([1.0, 0.0])
    }
}

/// [`scroller`] for the finger: not what is behind something the title opened. With the lists it can reach.
///
/// # Safety
/// As [`scroller`].
unsafe fn scroller_there(
    base: usize,
    root: u64,
    at: [f32; 2],
    focus: &[(u64, u64)],
    across: Option<bool>,
    reach: f32,
) -> (Vec<(u64, u64)>, Option<ScrollTarget>) {
    let mut lists = lists(base, root, focus);
    // SAFETY: the caller's.
    let (covered, mut found) = unsafe {
        (
            covered(base, &lists),
            scroller(base, root, at, &lists, across, reach),
        )
    };
    if !covered.is_empty() {
        lists.retain(|l| !covered.contains(&l.0));
        found = found.filter(|f| lists.iter().any(|l| inside(l.1, f.0)));
    }
    (lists, found)
}

/// The range of `w`; the last known while its list's widgets move on.
///
/// # Safety
/// As [`items`].
unsafe fn range_kept(base: usize, w: u64) -> Option<[f32; 2]> {
    // SAFETY: the caller's.
    let range = unsafe { title_range(base, w) };
    let kept = *RANGE.lock().unwrap_or_else(PoisonError::into_inner);
    match range {
        Some(r) if r.iter().any(|v| v.abs() >= 1.0) => {
            *RANGE.lock().unwrap_or_else(PoisonError::into_inner) = (w, r, now_us());
            range
        }
        _ if kept.0 == w && moving_on(w) => Some(kept.1),
        _ => range,
    }
}

/// The widgets of the list in the scroller `w` were just asked to move on, or it had a range a moment ago.
fn moving_on(w: u64) -> bool {
    if w == 0
        || SCROLLED_LAST
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .0
            != w
    {
        return false;
    }
    let (last, _, at) = *RANGE.lock().unwrap_or_else(PoisonError::into_inner);
    shifting() || (last == w && now_us().saturating_sub(at) < RANGE_LASTS_US)
}

/// Scrolls `w` by `step`; `false` if it is at its end. `None`: it does not scroll now.
///
/// # Safety
/// As [`items`], for a `w` that [`scrolls`].
unsafe fn scroll(base: usize, w: u64, step: [f32; 2]) -> Option<bool> {
    // SAFETY: the caller's. As its own function for this does ([`SCROLL_BY`]), but for the one thing that asks
    // first: whether the pad's stick may.
    let range = unsafe { range_kept(base, w) }?;
    let place = [f32_at(w + 0x3b0) + step[0], f32_at(w + 0x3b4) + step[1]];
    let went = place.iter().all(|p| p.is_finite())
        && call_rva(
            SCROLL_TO,
            &[w, place.as_ptr() as u64, range.as_ptr() as u64],
        ) as u8
            != 0;
    if went {
        keep(w);
        unsafe { forget_shown(w) };
        call_rva(SCROLLED, &[w, 0]);
        *SCROLLED_LAST.lock().unwrap_or_else(PoisonError::into_inner) = (w, now_us());
        // One of its own under way would go on from where it was.
        if u32_at(w + 0x39c) != 0 {
            unsafe {
                *((w + 0x39c) as *mut u32) = 0;
                *((w + 0x3a0) as *mut u8) = 0;
            }
        }
    }
    Some(went)
}

/// What `w` still was to show ([`TO_SHOW`]) is dropped, as the title does once it moved for it: the player scrolls.
///
/// # Safety
/// As [`scroll`].
unsafe fn forget_shown(w: u64) {
    let [path, own, length, count, glides] = TO_SHOW.map(|at| w + at);
    if u64_at(path) != own || u64_at(count) == 0 {
        return;
    }
    // SAFETY: the caller's; its own fields, as `0x142a3f3b0` sets them.
    unsafe {
        *(length as *mut u32) = 0;
        *(count as *mut u64) = 0;
        *(glides as *mut u8) = 0;
    }
}

impl Scroll {
    fn start(widget: u64, way: [f32; 2], finger: [f32; 2], at: u64) -> Self {
        Self {
            widget,
            way,
            speed: [0.0; 2],
            finger,
            at,
            started: false,
            moved: false,
        }
    }

    /// Called on the UI thread for a visible scroller, including the first drag frame.
    fn apply(
        mut self,
        at: [f32; 2],
        now: u64,
        move_by: impl FnOnce(u64, [f32; 2]) -> Option<bool>,
    ) -> Drag {
        let step = self.follow(at, now);
        if step != [0.0, 0.0] {
            // SCROLL_TO returns zero when clamped at the current position.
            // The speed estimator starts even on a blocked drag.
            if move_by(self.widget, step) == Some(true) {
                self.moved = true;
            } else {
                self.speed = [0.0; 2];
            }
        }
        Drag::On(self)
    }

    /// The finger is at `to` now: how far to scroll.
    fn follow(&mut self, to: [f32; 2], now: u64) -> [f32; 2] {
        let us = now.saturating_sub(self.at).max(1) as f32;
        let step = [0, 1].map(|i| (self.finger[i] - to[i]) * self.way[i]);
        let inst = step.map(|s| s / us);
        if !self.started {
            if step[0] != 0.0 || step[1] != 0.0 {
                self.speed = inst;
                self.started = true;
            }
        } else {
            let new = 1.0 - (-us / SPEED_US).exp();
            self.speed = [0, 1].map(|i| self.speed[i] + (inst[i] - self.speed[i]) * new);
        }
        (self.finger, self.at) = (to, now);
        step
    }

    /// Let go: how far it glides now, and whether it still does after.
    fn glide(&mut self, now: u64) -> ([f32; 2], bool) {
        let slower = (-(now.saturating_sub(self.at) as f32) / FLING_US).exp();
        let step = self.speed.map(|v| v * FLING_US * (1.0 - slower));
        self.speed = self.speed.map(|v| v * slower);
        self.at = now;
        (
            step,
            self.speed[0].abs().max(self.speed[1].abs()) > FLING[0],
        )
    }
}

/// The item `at` the finger that is about as wide as the screen: a page, a picture.
///
/// # Safety
/// As [`items`], for all of `lists`.
unsafe fn wide(base: usize, view: &View, at: [f32; 2], lists: &[(u64, u64)]) -> Option<u64> {
    // SAFETY: the caller's.
    let place = |w: u64| unsafe { widget_bounds(base, w) };
    let on = |w: &u64| place(*w).is_some_and(|p| beside(at, p) == 0.0);
    // The smallest there, as [`point`] takes.
    let area = |w: u64| place(w).map_or(f32::INFINITY, |p| p[2] * p[3]);
    let items = lists
        .iter()
        .flat_map(|l| unsafe { items(base, l.1) })
        .filter(on);
    items
        .min_by(|&a, &b| area(a).total_cmp(&area(b)))
        .filter(|&w| place(w).is_some_and(|p| p[2] >= WIDE * view.screen[0]))
}

/// [`roll`]'s part for the finger: what it drags follows it, and glides on once let go.
fn drag(
    base: usize,
    view: &View,
    finger: [f32; 2],
    focus: &[(u64, u64)],
    press: Option<Press>,
    fling: Option<Scroll>,
) -> bool {
    let now = now_us();
    let there = |w: u64| scrolls(base, w) && shown(base, w) && top(base, w) == view.root;
    let at = view.on_screen(finger);
    if let Some(press) = press {
        // SAFETY: both callers below have resolved a visible scroller on this screen.
        let move_by = |widget, step| unsafe { scroll(base, widget, step) };
        let next = match press.drag {
            Drag::Unknown => {
                let from = view.on_screen(press.from);
                let across = (at[0] - from[0]).abs() > (at[1] - from[1]).abs();
                // SAFETY: the phone's widgets shown now, on the thread of their screens, before their update.
                let (lists, found) =
                    unsafe { scroller_there(base, view.root, from, focus, Some(across), FOOT) };
                match found {
                    Some((widget, way)) => {
                        Scroll::start(widget, way, from, press.at).apply(at, now, move_by)
                    }
                    // SAFETY: as above.
                    None if across => {
                        unsafe { wide(base, view, from, &lists) }.map_or(Drag::Nothing, Drag::Swipe)
                    }
                    None => Drag::Nothing,
                }
            }
            Drag::Swipe(item) if (finger[0] - press.from[0]).abs() >= SWIPE => {
                let reach = unsafe { covered(base, &lists(base, view.root, focus)) };
                let focus: Vec<(u64, u64)> = focus
                    .iter()
                    .copied()
                    .filter(|f| !reach.contains(&f.0))
                    .collect();
                let on = selected(base, &focus).filter(|&w| w == item || inside(w, item));
                let mut st = state();
                if let Some(w) = on {
                    let controller = focus.iter().rev().find(|f| f.1 == w).map_or(0, |f| f.0);
                    // As a page: pulled to the left, the next one comes.
                    st.swipe = if finger[0] < press.from[0] { 1 } else { -1 };
                    st.picked = Some((controller, w, now));
                    st.again = 0;
                    drop(st);
                    // The page itself stays where it is.
                    keep_around(base, item);
                    Drag::Swiped
                } else {
                    // The arrows go to what is selected.
                    st.hover = true;
                    Drag::Swipe(item)
                }
            }
            Drag::Swipe(item) => Drag::Swipe(item),
            Drag::On(scroll) if there(scroll.widget) => scroll.apply(at, now, move_by),
            // It follows again once it is back.
            Drag::On(scroll) if moving_on(scroll.widget) => Drag::On(scroll),
            _ => Drag::Nothing,
        };
        let mut st = state();
        if let Some(p) = &mut st.press
            && p.from == press.from
            && p.at == press.at
        {
            return p.update_drag(next);
        }
    } else if let Some(mut fling) = fling {
        if !there(fling.widget) && moving_on(fling.widget) {
            // It catches up after.
            return false;
        }
        let (step, mut on) = fling.glide(now);
        // SAFETY: as above.
        on &= there(fling.widget) && unsafe { scroll(base, fling.widget, step) } == Some(true);
        let mut st = state();
        // Put down meanwhile, the finger stopped it.
        if st.fling.is_some() {
            st.fling = on.then_some(fling);
        }
    }
    false
}

/// How far to scroll now of what is `left`, `us` after the last time.
fn glide(left: f32, us: u64) -> f32 {
    if left.abs() <= 2.0 {
        return left;
    }
    let step = left * (1.0 - (-(us as f32) / GLIDE_US).exp());
    step.abs().max(1.0).copysign(left)
}

/// A long list's widgets were just asked to move on.
fn shifting() -> bool {
    let shifted = *SHIFTED.lock().unwrap_or_else(PoisonError::into_inner);
    shifted.is_some_and(|s| now_us().saturating_sub(s.2) < SHIFT_WAIT_US)
}

/// On the thread of `screens`, before their update: [`fill`]s what the player scrolled, until it has settled.
fn refill(base: usize, screens: u64) {
    let (w, at) = *SCROLLED_LAST.lock().unwrap_or_else(PoisonError::into_inner);
    let now = now_us();
    if w == 0 || now.saturating_sub(at) > FILL_US {
        return;
    }
    let Some(view) = state().view else { return };
    if now.saturating_sub(view.at) > VIEW_LASTS_US || !on_screens(screens, view.widget) {
        return;
    }
    if scrolls(base, w) && shown(base, w) && top(base, w) == view.root {
        // SAFETY: it scrolls and is shown now, on the thread of its screens, before their update.
        unsafe { fill(base, w) };
    }
}

/// On the thread of `screens`, before their update, if they are the phone's: the wheel scrolls what is under the
/// finger and leaves the selection alone. So does the finger itself ([`drag`]).
/// Returns true only on the first direct movement, never on a wheel step or fling.
fn roll(base: usize, screens: u64) -> bool {
    let now = now_us();
    let (view, finger, focus, notches, rolling) = {
        let mut st = state();
        let press = st
            .press
            .filter(|p| p.far > DRAG && !matches!(p.drag, Drag::Nothing | Drag::Swiped));
        if st.wheel == 0 && st.roll.is_none() && press.is_none() && st.fling.is_none() {
            return false;
        }
        let (Some(view), Some(finger)) = (st.view, st.finger) else {
            return false;
        };
        if !touch() || now.saturating_sub(view.at) > VIEW_LASTS_US {
            (st.wheel, st.roll, st.fling) = (0, None, None);
            return false;
        }
        if !on_screens(screens, view.widget) {
            return false;
        }
        if st.tap.is_some() {
            // A finger put down stops it.
            (st.wheel, st.roll, st.fling, st.hover) = (0, None, None, true);
            return false;
        }
        if st.wheel != 0 && press.is_none() {
            st.fling = None;
        }
        if press.is_some() || st.fling.is_some() {
            st.wheel = 0;
            let (focus, fling) = (st.focus.clone(), st.fling);
            drop(st);
            return drag(base, &view, finger.at, &focus, press, fling);
        }
        (
            view,
            finger,
            st.focus.clone(),
            std::mem::take(&mut st.wheel),
            st.roll,
        )
    };
    let at = view.on_screen(finger.at);
    let there = |w: u64| scrolls(base, w) && shown(base, w) && top(base, w) == view.root;
    let last = SCROLLED_LAST
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .0;
    if moving_on(last) && !there(last) && rolling.is_none_or(|r| r.0 == last) {
        // It is back in a frame or two, and catches up.
        state().wheel += notches;
        return false;
    }
    let mut rolling = rolling.filter(|r| there(r.0));
    if notches != 0 {
        // SAFETY: the phone's widgets shown now, on the thread of their screens, before their update.
        let (lists, found) =
            unsafe { scroller_there(base, view.root, at, &focus, None, f32::INFINITY) };
        let found = found.or_else(|| {
            let way = RANGE.lock().unwrap_or_else(PoisonError::into_inner).1;
            moving_on(last)
                .then(|| which_way(way, None))
                .flatten()
                .map(|way| (last, way))
        });
        let Some((w, way)) = found else {
            // SAFETY: as above.
            let places: Vec<[f32; 4]> = unsafe {
                lists
                    .iter()
                    .flat_map(|l| items(base, l.1))
                    .filter_map(|w| widget_bounds(base, w))
                    .collect()
            };
            // SAFETY: as above.
            let on = selected(base, &focus).and_then(|w| unsafe { widget_bounds(base, w) });
            let all = !more(&places, on, view.screen[1], notches < 0);
            let mut st = state();
            st.roll = None;
            if !all {
                st.arrows = (st.arrows + notches).clamp(-10, 10);
            }
            return false;
        };
        let by = way.map(|v| v * NOTCH * -notches as f32);
        rolling = Some(match rolling {
            // Turned back, the rest of the old way is dropped.
            Some((old, left, when)) if old == w && left[0] * by[0] + left[1] * by[1] > 0.0 => {
                (w, [left[0] + by[0], left[1] + by[1]], when)
            }
            _ => (w, by, now.saturating_sub(16_000)),
        });
    }
    let next = rolling.and_then(|(w, left, when)| {
        let step = left.map(|l| glide(l, now.saturating_sub(when)));
        // SAFETY: it scrolls and is shown now, on the thread of its screens, before their update.
        let went = unsafe { scroll(base, w, step) }?;
        let left = [left[0] - step[0], left[1] - step[1]];
        (went && left != [0.0, 0.0]).then_some((w, left, now))
    });
    let mut st = state();
    st.roll = next;
    // Something else is under the finger.
    st.hover = true;
    false
}

/// There may be more to see that way (`down` or up): not all of `places` is on a screen this `high`, and the
/// selection `on` is not the last of them. From the last, the title's arrows go round to the first.
fn more(places: &[[f32; 4]], on: Option<[f32; 4]>, high: f32, down: bool) -> bool {
    let off = |p: &[f32; 4]| if down { p[1] + p[3] > high } else { p[1] < 0.0 };
    let past = |p: &[f32; 4], on: [f32; 4]| {
        if down {
            p[1] > on[1] + 1.0
        } else {
            p[1] < on[1] - 1.0
        }
    };
    places.is_empty()
        || (places.iter().any(off) && on.is_none_or(|on| places.iter().any(|p| past(p, on))))
}

/// The topmost layer of the phone's `root`, or 0.
fn layer(base: usize, root: u64) -> u64 {
    let children = |w: u64| {
        let (count, at) = (u64::from(u32_at(w + 0x16c)), u64_at(w + 0x170));
        (0..if count <= 64 && ptr_ok(at) { count } else { 0 }).map(move |i| u64_at(at + i * 8))
    };
    children(root)
        .flat_map(children)
        .find(|&w| class(base, w) == Some(LAYER.0) && u32_at(w + 0x134) == LAYER.1 && visible(w))
        .unwrap_or(0)
}

/// Each input update: whether the phone is out.
pub fn set_out(out: bool) {
    if OUT.swap(out, Ordering::AcqRel) == out {
        return;
    }
    let mut st = state();
    // Opening it selected something before this was known.
    (st.finger, st.view) = (None, None);
    st.used = false;
    st.heart = false;
    st.like = None;
    (st.hover, st.tap, st.asked, st.lead, st.empty) = (false, None, None, false, None);
    (st.wheel, st.arrows, st.roll, st.press, st.fling) = (0, 0, None, None, None);
    st.refused.clear();
    (st.picked, st.again, st.swipe, st.hidden_at) = (None, 0, 0, 0);
    st.hidden.clear();
    st.over.clear();
    if !out {
        THEIRS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}

unsafe extern "C" fn on_target(_: usize, regs: *mut Regs) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if !INSTALLED.load(Ordering::Relaxed) || regs.is_null() {
            return;
        }
        let regs = unsafe { &*regs };
        if regs.rcx != 0 && ptr_ok(regs.rdx) {
            focused(regs.rcx, u64_at(regs.rdx));
        }
    }));
}
unsafe extern "C" fn on_widget(_: usize, regs: *mut Regs) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if !INSTALLED.load(Ordering::Relaxed) || regs.is_null() {
            return;
        }
        let regs = unsafe { &*regs };
        focused(regs.rcx.wrapping_sub(0x78), regs.r8);
    }));
}

/// The finger just selected something, and what the title does now may follow from that.
fn following() -> bool {
    state()
        .picked
        .is_some_and(|p| now_us().saturating_sub(p.2) < FOLLOWS_US)
}

/// On the thread of `screens`, before their update: a list the title made anew because of what the finger selected
/// in it (it moves a long list's widgets, and the list is at its start) is put back where it was.
fn steady(base: usize, screens: u64) {
    let Some(view) = state().view else { return };
    if !touch() || !following() || !on_screens(screens, view.widget) {
        return;
    }
    let theirs = THEIRS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    for (w, left) in theirs {
        let now = if scrolls(base, w) {
            scrolled_to(w)
        } else {
            continue;
        };
        let step = [left[0] - now[0], left[1] - now[1]];
        if step.iter().all(|v| v.abs() < 1.0) || !shown(base, w) || top(base, w) != view.root {
            continue;
        }
        // SAFETY: it scrolls and is shown now, on the thread of its screens, before their update.
        let went = unsafe { scroll(base, w, step) };
        let to = scrolled_to(w);
        // As far as it goes yet; the rest once it has its size again.
        if went.is_some() && to != left {
            keep_at(w, left);
        }
    }
}

/// Whether the title is to leave the scroller `w` where it is.
fn stays(w: u64) -> bool {
    if !touch() || !OUT.load(Ordering::Relaxed) {
        return false;
    }
    let now = scrolled_to(w);
    // Before the lock: [`focused`] takes the two the other way round.
    let follows = following();
    let left = {
        let mut theirs = THEIRS.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(i) = theirs.iter().position(|t| t.0 == w) else {
            return false;
        };
        // Then it is for the title to find the way back; or for [`steady`], which has to know where to.
        match theirs[i].1 {
            left if !anew(now, left) => now,
            left if follows => left,
            _ => theirs.remove(i).1,
        }
    };
    left == now
}

unsafe extern "C" fn on_show_item(_: usize, regs: *mut Regs) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        static NO_PATH: [u64; 2] = [0; 2];
        if !INSTALLED.load(Ordering::Relaxed) || regs.is_null() {
            return;
        }
        let regs = unsafe { &mut *regs };
        if ptr_ok(regs.rdx) && u64_at(regs.rdx + 8) != 0 && stays(regs.rcx) {
            regs.rdx = NO_PATH.as_ptr() as u64;
        }
    }));
}

unsafe extern "C" fn on_show_part(_: usize, regs: *mut Regs) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        thread_local!(static PART: std::cell::Cell<[f32; 2]> = const { std::cell::Cell::new([0.0; 2]) });
        if !INSTALLED.load(Ordering::Relaxed) || regs.is_null() {
            return;
        }
        let regs = unsafe { &mut *regs };
        let w = regs.rcx;
        if !stays(w) {
            return;
        }
        // Where it is already. SAFETY: the title is about to ask the same of it.
        let Some(range) = (unsafe { title_range(base_addr(), w) }) else {
            return;
        };
        let part = [0, 1].map(|i| {
            let part = f32_at(w + 0x3b0 + 4 * i as u64) / range[i];
            if part.is_finite() {
                part.clamp(0.0, 1.0)
            } else {
                0.0
            }
        });
        // Read before this thread comes here again.
        PART.with(|p| {
            p.set(part);
            regs.rdx = p.as_ptr() as u64;
        });
    }));
}

/// A controller selects `widget`, or nothing (0).
fn focused(controller: u64, widget: u64) {
    let base = base_addr();
    if base == 0 || class(base, controller) != Some(CONTROLLER) {
        return;
    }
    let selecting = SELECTING.load(Ordering::Relaxed);
    let mut st = state();
    let picked = st
        .picked
        .filter(|p| !selecting && now_us().saturating_sub(p.2) < FOLLOWS_US);
    let before = st
        .focus
        .iter()
        .position(|f| f.0 == controller)
        .map(|i| st.focus.remove(i).1);
    if widget != 0 {
        // The title does not say again what a page that is still there has selected when it is back.
        st.focus.retain(|f| alive(base, f.0));
        if st.focus.len() >= MOST_CONTROLLERS {
            st.focus.remove(0);
        }
        // A list that follows another does not have the selection: the contacts' letters, with the contacts.
        let last = st
            .focus
            .iter()
            .position(|f| picked.is_some_and(|p| p.0 == f.0 && p.0 != controller));
        let at = last.unwrap_or(st.focus.len());
        st.focus.insert(at, (controller, widget));
    }
    st.moves += 1;
    if let Some((by, item, _)) = picked {
        if by == controller {
            // Back to the first contact of that letter, say: the finger is still on its item.
            if widget != item && st.again != item {
                (st.again, st.hover) = (item, true);
            }
        } else {
            // Only what it is in may move, to show it.
            THEIRS
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .retain(|t| !inside(widget, t.0));
        }
    } else if !selecting {
        st.picked = None;
        // A long list's widgets moved on: not a selection of its own.
        if before != Some(widget) && !shifting() {
            // A page opened or the arrows: the title shows what it selected.
            THEIRS
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clear();
        }
    }
}

/// Verifies the title's phone UI functions and stages the touch hooks.
/// Returns whether the hooks are in.
pub(crate) unsafe fn install_phone(host: Host, bridge: Arc<Bridge>) -> bool {
    let _ = HOST.set(host);
    let _ = BRIDGE.set(bridge);
    let base = host.title_base();
    if base == 0 {
        return false;
    }
    TITLE_BASE.store(base, Ordering::Release);
    let called: [(usize, &[u8]); 26] = [
        (ITEM_PLACE, &ITEM_PLACE_PROLOGUE),
        (LIST_WIDGET, &LIST_WIDGET_PROLOGUE),
        (CONTEXT, &CONTEXT_PROLOGUE),
        (SET_COLUMN, &SET_COLUMN_PROLOGUE),
        (SET_ROW, &SET_ROW_PROLOGUE),
        (SET_ACTIVE, &SET_ACTIVE_PROLOGUE),
        (NO_REPEAT, &NO_REPEAT_PROLOGUE),
        (TAKE_OVER, &TAKE_OVER_PROLOGUE),
        (ITEM_INDEX, &ITEM_INDEX_PROLOGUE),
        (SEND, &SEND_PROLOGUE),
        (EVENTS, &EVENTS_PROLOGUE),
        (SCROLL_RANGE, &SCROLL_RANGE_PROLOGUE),
        (SCROLL_TO, &SCROLL_TO_PROLOGUE),
        (SCROLLED, &SCROLLED_PROLOGUE),
        (UNSELECT, &UNSELECT_PROLOGUE),
        (LEAVE_LIST, &LEAVE_LIST_PROLOGUE),
        (SELECT_NEAREST, &SELECT_NEAREST_PROLOGUE),
        (SELECTABLE, &SELECTABLE_PROLOGUE),
        (INVALIDATE, &INVALIDATE_PROLOGUE),
        (FWUI_GET_BOUNDS, &FWUI_GET_BOUNDS_PROLOGUE),
        (FWUI_CTRL_SET_TARGET, &FWUI_CTRL_SET_TARGET_PROLOGUE),
        (FOCUS_WIDGET, &FOCUS_WIDGET_PROLOGUE),
        (PAINT_PASS, &PAINT_PASS_PROLOGUE),
        (SCREENS_UPDATE, &SCREENS_UPDATE_PROLOGUE),
        (SHOW_ITEM, &SHOW_ITEM_PROLOGUE),
        (SHOW_PART, &SHOW_PART_PROLOGUE),
    ];
    for (at, prologue) in called {
        let mut got = [0u8; 32];
        let n = prologue.len();
        if !host.memory().read(base + at, &mut got[..n]) || &got[..n] != prologue {
            log_msg(&format!(
                "iFruit Companion: phone touch: title bytes differ at +{at:#x}; touch disabled"
            ));
            return false;
        }
    }
    let set_target_body: [u8; 8] = [0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x38];
    let mut got_target = [0u8; 8];
    let target_at = FWUI_CTRL_SET_TARGET + FWUI_CTRL_SET_TARGET_PROLOGUE.len();
    if !host.memory().read(base + target_at, &mut got_target) || got_target != set_target_body {
        log_msg(&format!(
            "iFruit Companion: phone touch: title bytes differ at +{target_at:#x}; touch disabled"
        ));
        return false;
    }
    let hooks: [(usize, &[u8], pengvin_mod::hooks::HookCallback); 6] = [
        // Behind its first pushes, as the original does.
        (target_at, &set_target_body, on_target),
        (FOCUS_WIDGET, &FOCUS_WIDGET_PROLOGUE, on_widget),
        (PAINT_PASS, &PAINT_PASS_PROLOGUE, before_paint_pass),
        (SCREENS_UPDATE, &SCREENS_UPDATE_PROLOGUE, before_update),
        (SHOW_ITEM, &SHOW_ITEM_PROLOGUE, on_show_item),
        (SHOW_PART, &SHOW_PART_PROLOGUE, on_show_part),
    ];
    // Keep the shared hook gate closed until all 6 hooks succeed so a partial stage stays inert.
    HOOK_GATE.store(0, Ordering::Release);
    INSTALLED.store(false, Ordering::Release);
    set_touch(false);
    for (at, prologue, before) in hooks {
        // SAFETY: whole instructions verified above, in the mapped image before the title runs.
        if !unsafe {
            host.hooks()
                .stage_entry(base + at, prologue, Some(before), None, 0, Some(&HOOK_GATE))
        } {
            log_msg(&format!(
                "iFruit Companion: phone touch: failed to stage hook at +{at:#x}; leaving all touch hooks disabled"
            ));
            HOOK_GATE.store(0, Ordering::Release);
            set_touch(false);
            INSTALLED.store(false, Ordering::Release);
            return false;
        }
    }
    #[cfg(not(feature = "standalone"))]
    observer::install(host, base);
    set_touch(true);
    INSTALLED.store(true, Ordering::Release);
    HOOK_GATE.store(1, Ordering::Release);
    log_msg("iFruit Companion: phone touch hooks staged");
    true
}

/// Preserve press and release edges across game ticks. Only the latest move
/// in a drag is useful. A release may carry the final (or only) displacement.
struct Pending {
    epoch: u64,
    interrupted: bool,
    cancelled: bool,
    pos: Option<[f32; 2]>,
    down: bool,
    samples: std::collections::VecDeque<([f32; 2], bool)>,
    wheel: i32,
}

impl Pending {
    const fn new() -> Self {
        Self {
            epoch: 0,
            interrupted: false,
            cancelled: false,
            pos: None,
            down: false,
            samples: std::collections::VecDeque::new(),
            wheel: 0,
        }
    }

    fn interrupt(&mut self) {
        *self = Self {
            epoch: self.epoch.wrapping_add(1),
            interrupted: true,
            ..Self::new()
        };
    }

    fn cancel(&mut self) {
        // Discard only the unfinished gesture. Completed taps may still be waiting
        // for the UI thread, including a release for the currently sampled press.
        while self.samples.back().is_some_and(|(_, down)| *down) {
            self.samples.pop_back();
        }
        if self.samples.is_empty() && self.down {
            self.cancelled = true;
            self.down = false;
            self.pos = None;
        }
    }

    fn push(&mut self, pos: [f32; 2], down: bool) {
        let (last, held) = self
            .samples
            .back()
            .map_or((self.pos, self.down), |&(p, d)| (Some(p), d));
        if held && last != Some(pos) {
            let n = self.samples.len();
            if n > 0
                && (if n == 1 {
                    self.down
                } else {
                    self.samples[n - 2].1
                })
            {
                self.samples.pop_back();
            }
            self.samples.push_back((pos, true));
        }
        if down != held {
            self.samples.push_back((pos, down));
        }
        // Bound overload and discard old gestures without stranding a held finger.
        if self.samples.len() > 12 {
            self.samples.clear();
            if self.down {
                self.samples.push_back((self.pos.unwrap_or(pos), false));
            }
            if down {
                self.samples.push_back((pos, true));
            }
        }
    }

    fn sample(&mut self) -> (Option<[f32; 2]>, bool) {
        if let Some((pos, down)) = self.samples.pop_front() {
            self.pos = Some(pos);
            self.down = down;
        }
        (self.pos, self.down)
    }
}

static PENDING: Mutex<Pending> = Mutex::new(Pending::new());
static WAS_DOWN: AtomicBool = AtomicBool::new(false);
static PRESS_PENDING: AtomicBool = AtomicBool::new(false);

fn log_msg(message: &str) {
    if let Some(host) = host() {
        host.log(pengvin_mod::LogLevel::Info, message);
    }
}

fn pending_input() -> Option<std::sync::MutexGuard<'static, Pending>> {
    if !INSTALLED.load(Ordering::Relaxed) {
        return None;
    }
    let p = PENDING.lock().unwrap_or_else(PoisonError::into_inner);
    // Check under the same lock as the reset in set_active(false). A late
    // sample must never refill the queue after the native grid lost focus.
    #[cfg(unix)]
    if !OUT.load(Ordering::Acquire) {
        return None;
    }
    Some(p)
}

/// The companion app's latest finger state: normalized (0..1) position and whether it is down.
pub fn set_pointer(x: f32, y: f32, down: bool) {
    if let Some(mut p) = pending_input() {
        p.push([x, y], down);
    }
}

/// Keep game state changes on the UI thread. An ordinary up would activate a tap.
pub(crate) fn cancel_pointer() {
    PENDING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .cancel();
}

/// Called with the command lock held. A deliberate Back supersedes even
/// a completed tap that has not yet reached the game.
pub(crate) fn interrupt() {
    PENDING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .interrupt();
}

/// Scroll wheel notches, up positive.
pub fn add_wheel(notches: i32) {
    if let Some(mut p) = pending_input() {
        p.wheel = (p.wheel + notches).clamp(-10, 10);
    }
}

/// Resume fast screen reads as soon as a gesture arrives. Never wait for
/// the input thread, and never consume a sample on behalf of the title.
#[cfg(unix)]
pub(super) fn capture_input() -> bool {
    WAS_DOWN.load(Ordering::Acquire)
        || PRESS_PENDING.load(Ordering::Acquire)
        || PENDING
            .try_lock()
            .map_or(true, |p| p.down || p.wheel != 0 || !p.samples.is_empty())
}

/// VISE wake readiness uses only the UI thread's last painted selection.
/// Never wait for the paint lock or dereference a title pointer on a game tick.
#[cfg(windows)]
pub(crate) fn wake_selection() -> Option<server::WakeSelection> {
    if !available() || !OUT.load(Ordering::Acquire) {
        return None;
    }
    let view = STATE.try_lock().ok()?.view?;
    // A retained layer with no live selection (kept) cannot prove readiness.
    (view.active_selection && now_us().saturating_sub(view.at) < 80_000).then_some(
        server::WakeSelection {
            identity: [view.root, view.layer, view.list, view.widget],
            centre: view.centre.map(|v| v.round() as i32),
            painted_us: view.at,
        },
    )
}

/// Copy an already inspected widget identity. Never read title memory on
/// the game tick or use a cached page layer as a selected item.
#[cfg(unix)]
pub(crate) fn visible_selection() -> Option<crate::navigation::Selection> {
    if !OUT.load(Ordering::Acquire)
        || PRESS_PENDING.load(Ordering::Acquire)
        || WAS_DOWN.load(Ordering::Acquire)
    {
        return None;
    }
    let state = STATE.try_lock().ok()?;
    let view = state.view?;
    (view.list != 0 && now_us().saturating_sub(view.at) < 120_000).then_some(
        crate::navigation::Selection {
            root: view.root,
            layer: view.layer,
            item: view.audio_widget,
        },
    )
}

/// Updates whether positional phone touch is active. Closing the phone or entering
/// the camera resets queued touches immediately even if `SCREENS_UPDATE` pauses.
pub fn set_active(active: bool) {
    if !INSTALLED.load(Ordering::Relaxed) {
        return;
    }
    if active {
        set_out(true);
        return;
    }
    let was_out = OUT.load(Ordering::Relaxed);
    let had_pending = PRESS_PENDING.load(Ordering::Relaxed) || WAS_DOWN.load(Ordering::Relaxed);
    PRESS_PENDING.store(false, Ordering::Relaxed);
    WAS_DOWN.store(false, Ordering::Relaxed);
    if was_out {
        set_out(false);
        lift();
    }
    if was_out || had_pending {
        interrupt();
    }
}

// Direct movement never enqueues a key. Drop the click if input dispatch
// is busy or the contact ended while the screen was updating.
#[cfg(unix)]
fn report_drag(bridge: &Bridge, epoch: u64, contact: &Mutex<Pending>) {
    let Ok(commands) = bridge.commands.try_lock() else {
        return;
    };
    if !commands.ready || commands.call_only || !bridge.accepts_native_touch() {
        return;
    }
    // Home already has feedback from the selected tile changing.
    if !bridge
        .grid
        .try_lock()
        .is_ok_and(|grid| !grid.tracks_focus())
    {
        return;
    }
    if let Ok(p) = contact.try_lock()
        && p.epoch == epoch
        && p.down
        && !p.cancelled
        && !p.interrupted
    {
        bridge.phone_sound(server::cues::Cue::Move);
    }
}

fn enqueue_keys(bridge: &Bridge, keys: &[u8], epoch: u64) {
    let mut pending = bridge
        .commands
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    // Back or a route switch may have retired this batch during step_input.
    if PENDING.lock().unwrap_or_else(PoisonError::into_inner).epoch != epoch {
        return;
    }
    #[cfg(unix)]
    if !OUT.load(Ordering::Acquire) || !bridge.accepts_native_touch() {
        return;
    }
    if pending.ready && !bridge.stow_active.load(Ordering::Relaxed) {
        for &vk in keys {
            if pending.queue.len() >= server::MAX_QUEUE_LEN {
                break;
            }
            pending.queue.push_back(Control::Button(
                vk,
                std::time::Duration::from_millis(server::DEFAULT_BUTTON_MS),
            ));
        }
    }
}

/// Pops one pending sample and drives the finger state before `point`/`roll`/`refill`.
fn step_input(keys: &mut Vec<u8>) -> u64 {
    let (pos, down, wheel, cancelled, interrupted, epoch) = {
        let mut p = PENDING.lock().unwrap_or_else(PoisonError::into_inner);
        let (pos, down) = p.sample();
        (
            pos,
            down,
            std::mem::take(&mut p.wheel),
            std::mem::take(&mut p.cancelled),
            std::mem::take(&mut p.interrupted),
            p.epoch,
        )
    };
    if interrupted || cancelled {
        PRESS_PENDING.store(false, Ordering::Relaxed);
        WAS_DOWN.store(false, Ordering::Relaxed);
        if interrupted {
            state().interrupt();
        } else {
            lift();
        }
    }
    if wheel != 0 {
        self::wheel(wheel);
    }
    let was_down = WAS_DOWN.load(Ordering::Relaxed);
    let rising = down && !was_down;
    WAS_DOWN.store(down, Ordering::Relaxed);
    if rising {
        PRESS_PENDING.store(true, Ordering::Relaxed);
    }
    let way = steer_norm(pos, down);
    if down && PRESS_PENDING.load(Ordering::Relaxed) && press() {
        PRESS_PENDING.store(false, Ordering::Relaxed);
    }
    if !down {
        PRESS_PENDING.store(false, Ordering::Relaxed);
    }
    match way {
        Some([x, _]) if x != 0 => keys.push(if x > 0 { 0x27 } else { 0x25 }),
        Some([_, y]) if y != 0 => keys.push(if y > 0 { 0x28 } else { 0x26 }),
        _ => {}
    }
    epoch
}

/// Harvests taps, Snapmatic heart likes, sideways swipes, and wheel-arrow fallbacks
/// immediately after `point`/`roll` in the same UI update tick.
fn drain_actions(keys: &mut Vec<u8>) {
    let swipe = {
        let mut st = state();
        std::mem::take(&mut st.swipe)
    };
    if swipe != 0 {
        keys.push(if swipe > 0 { 0x27 } else { 0x25 });
    }
    if tapped() {
        if state().heart {
            // Snapmatic heart: the Post options menu opens with Like focused.
            keys.push(0x46); // F
            state().like = Some((0, now_us()));
        } else {
            keys.push(0x0D);
        }
    }
    {
        let now = now_us();
        let mut st = state();
        if let Some((stage, at)) = st.like {
            let elapsed = now.saturating_sub(at);
            if stage == 0 && elapsed >= 420_000 {
                keys.push(0x0D); // Accept: Like
                st.like = Some((1, now));
            } else if stage == 1 && elapsed >= 420_000 {
                keys.push(0x1B); // Back: close the Post menu
                st.like = None;
            }
        }
    }
    let arrows = arrows();
    for _ in 0..arrows.abs() {
        keys.push(if arrows > 0 { 0x26 } else { 0x28 });
    }
}

#[cfg(test)]
mod touch_tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn native_keys_generated_before_an_app_switch_are_discarded() {
        let bridge = Bridge::new(server::Config::test_config());
        let _viewer = bridge.latest.subscribe();
        bridge.ready.store(true, Ordering::Release);
        bridge.visible.store(true, Ordering::Release);
        bridge.interactive.store(true, Ordering::Release);
        bridge.window_focused.store(true, Ordering::Release);
        assert!(bridge.accepts_native_touch());
        bridge.switch_route(crate::mirror::Route::Managed {
            ticket: 0,
            app: 123,
            screen: 1,
            landscape: false,
        });
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        bridge.commands.lock().unwrap().ready = true;
        assert!(!bridge.accepts_native_touch());
        let epoch = PENDING.lock().unwrap().epoch;
        enqueue_keys(&bridge, &[0x0D, 0x28], epoch);
        assert!(bridge.pop_command().is_none());
    }

    #[test]
    fn vertical_drag_never_selects_a_message() {
        let mut st = EMPTY_STATE;
        st.hover = true;
        st.press = Some(Press {
            at: 100,
            from: [258., 815.],
            far: 0.,
            stopped: false,
            drag: Drag::Unknown,
        });
        assert!(
            !st.wants_selection(),
            "finger down can still become a scroll"
        );
        let p = st.press.as_mut().unwrap();
        p.far = 630.;
        p.drag = Drag::On(Scroll::start(1, [0., 1.], p.from, p.at));
        assert!(!st.wants_selection());
        let_go(&mut st, 520_100);
        assert!(
            !st.wants_selection(),
            "lifting after scrolling must not move focus"
        );
    }

    #[test]
    fn contacts_index_moves_focus_without_confirming_the_first_contact() {
        for start in [24., -386.] {
            let mut index = ContactIndex::default();
            for offset in [0., 80., 160., 241.] {
                index.observe([start + offset, 117.33, 62., 64.], [512., 1024.]);
            }
            let letter = [420.38, 117.33, 67.91, 64.];
            assert!(index.matches(letter, [512., 1024.]));
            let mut st = EMPTY_STATE;
            tap(&mut st, 50);
            st.selected_target(index.matches(letter, [512., 1024.]));
            assert!(st.tap.is_none());
            assert!(!st.wants_selection());

            // A contact still needs the game's Accept, as do sheet actions.
            for other in [[23.7, 840., 464.6, 120.], [24., 765., 464., 80.]] {
                tap(&mut st, 100);
                st.selected_target(index.matches(other, [512., 1024.]));
                assert_eq!(st.tap, Some((100, true)));
            }
        }
    }

    #[test]
    fn contacts_index_requires_a_row_of_letters_in_the_same_list() {
        let mut index = ContactIndex::default();
        let letter = [24., 117., 62., 64.];
        for x in [57., 161., 265., 370.] {
            index.observe([x, 325.6, 85.3, 96.], [512., 1024.]);
        }
        for _ in 0..4 {
            index.observe(letter, [512., 1024.]);
        }
        assert!(!index.matches(letter, [512., 1024.]));
        let mut scaled = ContactIndex::default();
        for x in [48., 208., 368.] {
            scaled.observe([x, 234., 122., 128.], [1024., 2048.]);
        }
        assert!(scaled.matches([48., 234., 122., 128.], [1024., 2048.]));
        assert!(!scaled.matches([48., 234., 122., 128.], [2048., 1024.]));
    }

    #[test]
    fn tap_selects_only_after_release() {
        let mut st = EMPTY_STATE;
        st.press = Some(Press {
            at: 100,
            from: [100., 315.],
            far: 3.,
            stopped: false,
            drag: Drag::Unknown,
        });
        let_go(&mut st, 80_100);
        assert!(st.wants_selection());
    }

    #[test]
    fn manual_back_retires_taps_motion_and_both_stages_of_like() {
        for stage in [0, 1] {
            let mut p = Pending::new();
            let epoch = p.epoch;
            let pos = [0.34, 0.24];
            p.push(pos, true);
            p.push(pos, false);
            p.wheel = 2;
            p.interrupt();
            assert_ne!(p.epoch, epoch);
            assert!(p.interrupted);
            assert_eq!(p.sample(), (None, false));
            assert_eq!(p.wheel, 0);
            p.push(pos, true);
            assert_eq!(p.sample(), (Some(pos), true));
            let mut st = State {
                tap: Some((1, true)),
                swipe: 1,
                arrows: 2,
                heart: true,
                like: Some((stage, 10)),
                ..EMPTY_STATE
            };
            st.interrupt();
            assert_eq!(st.like, None);
            assert_eq!(st.tap, None);
            assert!(!st.heart);
            assert_eq!((st.swipe, st.arrows), (0, 0));
        }
    }

    #[test]
    fn cancel_drops_only_the_incomplete_gesture_and_arms_a_fresh_press() {
        let mut p = Pending::new();
        let a = [0.1, 0.1];
        let b = [0.5, 0.2];
        p.push(a, true);
        p.push(a, false);
        p.push(b, true);
        p.cancel();
        assert!(!p.cancelled);
        assert_eq!(p.sample(), (Some(a), true));
        assert_eq!(p.sample(), (Some(a), false));
        assert!(p.samples.is_empty());
        p.push(b, true);
        assert_eq!(p.sample(), (Some(b), true));
        p.push(a, true);
        p.cancel();
        assert!(p.cancelled);
        assert_eq!(p.sample(), (None, false));
        p.push(a, true);
        assert_eq!(p.sample(), (Some(a), true));
    }

    #[test]
    fn short_flick_keeps_down_and_final_motion_before_lift() {
        let mut p = Pending::new();
        p.push([0.3, 0.9], true);
        p.push([0.3, 0.8], true);
        p.push([0.3, 0.7], true);
        p.push([0.3, 0.5], false);
        assert_eq!(p.sample(), (Some([0.3, 0.9]), true));
        assert_eq!(p.sample(), (Some([0.3, 0.5]), true));
        assert_eq!(p.sample(), (Some([0.3, 0.5]), false));
    }

    #[test]
    fn fast_taps_stay_separate_and_no_move_is_invented() {
        let mut p = Pending::new();
        for x in [0.4, 0.6] {
            p.push([x, 0.2], true);
            p.push([x, 0.2], false);
        }
        for x in [0.4, 0.6] {
            assert_eq!(p.sample(), (Some([x, 0.2]), true));
            assert_eq!(p.sample(), (Some([x, 0.2]), false));
        }
    }

    #[test]
    fn first_drag_step_includes_motion_past_threshold() {
        let mut scroll = Scroll::start(1, [0., 1.], [80., 320.], 20_000);
        assert_eq!(scroll.follow([75., 240.], 50_000), [0., 80.]);
        let initial_speed = 80.0 / 30_000.0;
        assert!((scroll.speed[1] - initial_speed).abs() < 1e-9);
        assert!(scroll.started);
        assert_eq!(scroll.follow([75., 220.], 80_000), [0., 20.]);
        let next_inst = 20.0 / 30_000.0;
        // Subsequent sample blends smoothly between initial and instantaneous speed.
        assert!(scroll.speed[1] > next_inst && scroll.speed[1] < initial_speed);
    }

    #[test]
    fn scroll_follow_ignores_zero_step_before_initializing_speed() {
        let mut scroll = Scroll::start(1, [0., 1.], [80., 320.], 10_000);
        assert_eq!(scroll.follow([80., 320.], 20_000), [0., 0.]);
        assert!(!scroll.started);
        assert_eq!(scroll.speed, [0., 0.]);
        assert_eq!(scroll.follow([80., 280.], 30_000), [0., 40.]);
        assert!(scroll.started);
        assert!((scroll.speed[1] - 40.0 / 10_000.0).abs() < 1e-9);
    }

    #[test]
    fn direct_drag_clicks_only_on_its_first_real_move() {
        let mut press = Press {
            at: 10_000,
            from: [80., 320.],
            far: 80.,
            stopped: false,
            drag: Drag::Unknown,
        };
        let mut scroll = Scroll::start(1, [0., 1.], press.from, press.at);
        for (y, result, expected) in [
            (320., Some(true), false),  // no displacement
            (360., Some(false), false), // already at the edge
            (380., None, false),
            (300., Some(true), true),
            (240., Some(true), false),
            (220., Some(false), false),
            (280., Some(true), false),
        ] {
            let next = scroll.apply([80., y], scroll.at + 20_000, |_, step| {
                assert_ne!(step, [0.; 2]);
                result
            });
            assert_eq!(press.update_drag(next), expected);
            let Drag::On(updated) = next else {
                panic!("lost the active scroll")
            };
            scroll = updated;
        }
        let mut st = State {
            press: Some(press),
            ..EMPTY_STATE
        };
        let_go(&mut st, 180_000);
        assert!(st.press.is_none() && st.fling.is_some());
        assert!(st.tap.is_none());
        for next in [Drag::Nothing, Drag::Swipe(1), Drag::Swiped] {
            assert!(!press.update_drag(next));
        }
        let fresh = Scroll::start(1, [0., 1.], press.from, 200_000);
        press.drag = Drag::Unknown;
        assert!(press.update_drag(fresh.apply([80., 240.], 230_000, |_, _| Some(true))));
    }

    #[cfg(unix)]
    #[test]
    fn direct_drag_sound_requires_the_current_native_contact() {
        use pengvin_mod::phone::PhoneState;

        let bridge = Bridge::new(server::Config::test_config());
        let _viewer = bridge.latest.subscribe();
        let mut sounds = bridge.sounds.subscribe();
        bridge.ready.store(true, Ordering::Release);
        bridge.visible.store(true, Ordering::Release);
        bridge.interactive.store(true, Ordering::Release);
        bridge.window_focused.store(true, Ordering::Release);
        bridge.commands.lock().unwrap().ready = true;
        let contact = Mutex::new(Pending::new());
        let press = || {
            let mut input = contact.lock().unwrap();
            input.push([0.2, 0.8], true);
            assert!(input.sample().1);
            input.epoch
        };
        let old = press();
        contact.lock().unwrap().cancel();
        report_drag(&bridge, old, &contact);
        contact.lock().unwrap().interrupt();
        let epoch = press();
        contact.lock().unwrap().interrupted = false;
        report_drag(&bridge, old, &contact);
        bridge.commands.lock().unwrap().call_only = true;
        report_drag(&bridge, epoch, &contact);
        bridge.commands.lock().unwrap().call_only = false;
        bridge.window_focused.store(false, Ordering::Release);
        report_drag(&bridge, epoch, &contact);
        bridge.window_focused.store(true, Ordering::Release);
        bridge.stow_active.store(true, Ordering::Release);
        report_drag(&bridge, epoch, &contact);
        bridge.stow_active.store(false, Ordering::Release);
        bridge.grid.lock().unwrap().update(
            PhoneState {
                flags: PhoneState::HOME | PhoneState::FREE,
                selected: 42,
                ..Default::default()
            },
            Vec::new,
        );
        report_drag(&bridge, epoch, &contact);
        bridge
            .grid
            .lock()
            .unwrap()
            .update(Default::default(), Vec::new);
        assert!(sounds.try_recv().is_err());
        report_drag(&bridge, epoch, &contact);
        let event = sounds
            .try_recv()
            .unwrap()
            .message(std::time::Instant::now())
            .unwrap();
        assert!(event.contains(r#""cue":"move""#));
        assert!(bridge.pop_command().is_none());
    }
}
