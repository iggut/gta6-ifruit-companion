// Read-only observations of retail 1.0.2.1 UI providers. Layout references:
// elmariolo/vice-versa 3d2d55b (phone_state.cpp), VISE text_labels profile.
use super::*;
use crate::server::handset::{Call, Drive, Vehicle, directions};
use std::time::Instant;

static SCREEN_AT: AtomicU64 = AtomicU64::new(0);
static SCREEN: AtomicU64 = AtomicU64::new(0);
static PROVIDER: AtomicU64 = AtomicU64::new(0);
static TONE: Mutex<Ring> = Mutex::new(Ring {
    handle: None,
    packed: 0,
    confirmed: false,
});
static TRACE: AtomicBool = AtomicBool::new(false);
static REGISTRY: AtomicBool = AtomicBool::new(false);
static LABELS: AtomicBool = AtomicBool::new(false);
static HISTORY: std::sync::LazyLock<Mutex<Inbox>> = std::sync::LazyLock::new(Default::default);
static LAST_MOBILE_STATE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

pub(crate) fn last_mobile_state() -> i32 {
    LAST_MOBILE_STATE.load(Ordering::Acquire)
}

fn class(obj: u64) -> u32 {
    u32_at(u64_at(obj).wrapping_add(24))
}
#[cfg(windows)]
fn args(ctx: u64) -> u64 {
    u64_at(ctx)
}
#[cfg(windows)]
unsafe extern "C" fn register(_: usize, regs: *mut Regs) {
    // SAFETY: host provides the saved registers while this callback runs.
    let Some(r) = (unsafe { regs.as_ref() }) else {
        return;
    };
    let a = args(r.rcx);
    let obj = u64_at(a.wrapping_add(8));
    registered(u32_at(a), obj);
}
fn registered(name: u32, obj: u64) {
    if !ptr_ok(obj) {
        return;
    }
    if TRACE.load(Ordering::Relaxed)
        && matches!(name, 0xdd4396c6 | 0x82ea56e5 | 0x5af9e133 | 0xc863ac9e)
    {
        log_msg(&format!(
            "iFruit handset UI {name:08x} class={:08x}",
            class(obj)
        ));
    }
    match name {
        0xdd4396c6 => {
            SCREEN_AT.store(now_us(), Ordering::Release);
            SCREEN.store(obj, Ordering::Release);
        }
        0x82ea56e5 => PROVIDER.store(obj, Ordering::Release),
        _ => {}
    }
}
#[cfg(windows)]
unsafe extern "C" fn unregister(_: usize, regs: *mut Regs) {
    // SAFETY: host provides the saved registers while this callback runs.
    let Some(r) = (unsafe { regs.as_ref() }) else {
        return;
    };
    removed(u64_at(args(r.rcx)));
}
fn removed(obj: u64) {
    if obj != 0 {
        if SCREEN
            .compare_exchange(obj, 0, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
        {
            *active_ring() = Ring::default();
        }
        let _ = PROVIDER.compare_exchange(obj, 0, Ordering::AcqRel, Ordering::Relaxed);
    }
}
// VISE also owns the title entries. On PengVIn always use the host
// observer API, which can coexist with other mods and never skips a native.
#[cfg(unix)]
pub(crate) const UI_EVENTS: [u64; 2] = [0x74ec2c525d399f5c, 0xa6f162820ac173a1];

#[cfg(unix)]
pub(crate) unsafe extern "C" fn observe(
    _: usize,
    op: u64,
    args: *const u64,
    argc: u32,
    _: *mut u64,
) -> bool {
    if !args.is_null() && argc > 0 {
        // SAFETY: the host lends argc argument cells during this callback.
        let first = unsafe { args.read_unaligned() };
        if op == UI_EVENTS[0] {
            removed(first);
        } else if op == UI_EVENTS[1] && argc >= 2 {
            // SAFETY: checked argc above.
            registered(first as u32, unsafe { args.add(1).read_unaligned() });
        }
    }
    false
}
const RINGS: [u32; 10] = [
    0x5f82227d, 0x1aac98d3, 0x40cce513, 0xa8503420, 0x969790af, 0x55960ea5, 0x843aebee, 0xc53dedf7,
    0xb3064988, 0x21752790,
];
// The game can leave UiCallScreen registered after hanging up. Bind the
// ringtone to the returned sound handle. A late cleanup must not cancel a
// new call. Never hold this lock while reading title memory or calling it.
#[derive(Default)]
struct Ring {
    handle: Option<u32>,
    packed: u64,
    confirmed: bool,
}
impl Ring {
    fn created(&mut self, bank: u32, cue: u32, id: u32, at: u64) {
        self.stop(id);
        if bank == 4
            && id <= i32::MAX as u32
            && let Some(n) = RINGS.iter().position(|&x| x == cue)
        {
            self.confirmed = false;
            self.handle = Some(id);
            self.packed = (at << 8) | (n + 1) as u64;
        }
    }
    fn stop(&mut self, id: u32) {
        if self.handle == Some(id) {
            *self = Self::default();
        }
    }
    fn live(&self, registered: u64, now: u64) -> Option<u8> {
        live_tone(self.packed, registered, now)
    }
    // The first part of a story ring can play while the handset is
    // still stowed. Only suppress that exact bank/cue for the short
    // confirmation window. Never grant input or dialogue from this hint.
    fn starting(&self, mobile: Option<i32>, now: u64) -> bool {
        mobile == Some(-1)
            && self.handle.is_some()
            && !self.confirmed
            && now.saturating_sub(self.packed >> 8) <= 2_000_000
    }
    // The title can start its ring several seconds before UiCallScreen.
    // An early player state 15 confirms this particular sound. A preview
    // without that evidence still needs a timely screen registration.
    fn incoming(&mut self, screen_at: Option<u64>, now: u64, state: u32) -> Option<(u64, u8)> {
        if state != 15 {
            return None;
        }
        let anchor = if self.confirmed {
            0
        } else {
            screen_at.unwrap_or(now)
        };
        let tone = self.live(anchor, now)?;
        self.confirmed = true;
        Some((self.packed, tone))
    }
}
fn active_ring() -> std::sync::MutexGuard<'static, Ring> {
    TONE.lock().unwrap_or_else(|e| e.into_inner())
}
pub(crate) fn sound_created(bank: u32, cue: u32, id: u32) {
    active_ring().created(bank, cue, id, now_us());
    if TRACE.load(Ordering::Relaxed) && RINGS.contains(&cue) {
        log_msg(&format!(
            "iFruit handset sound bank={bank} cue={cue:08x} id={id}"
        ));
    }
}
pub(crate) fn sound_stopped(id: u32) {
    let mut ring = active_ring();
    if ring.handle == Some(id) {
        ring.stop(id);
        crate::story_call_audio::set_ring_mute(false);
        drop(ring);
        if TRACE.load(Ordering::Relaxed) {
            log_msg("iFruit handset ringtone retired");
        }
    }
}
#[cfg(windows)]
unsafe extern "C" fn sound(_: usize, regs: *mut Regs) {
    // SAFETY: at the checked return from sound creation, RSI still owns
    // the argument cells and EAX is the result, before any aliased write.
    if let Some(r) = unsafe { regs.as_ref() } {
        let a = args(r.rsi);
        sound_created(u32_at(a), u32_at(a.wrapping_add(8)), r.rax as u32);
    }
}
#[cfg(windows)]
unsafe extern "C" fn stop(_: usize, regs: *mut Regs) {
    // SAFETY: checked prologue, same argument layout as unregister.
    if let Some(r) = unsafe { regs.as_ref() }
        && let Some(id) = copy::<4>(args(r.rcx))
    {
        sound_stopped(u32::from_le_bytes(id));
    }
}
pub(super) fn install(host: Host, base: usize) {
    TRACE.store(
        std::env::var_os("IFRUIT_TRACE_PHONE_CUES").is_some_and(|v| v == "1"),
        Ordering::Relaxed,
    );
    let matches = |rva: usize, expected: &[u8]| {
        let mut bytes = vec![0; expected.len()];
        host.memory().read(base + rva, &mut bytes) && bytes == expected
    };
    // Validate each label dependency before calling the game's text table.
    LABELS.store(
        matches(
            0x1cd5270,
            &[
                0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30, 0x48, 0x8d, 0x3d, 0x3a, 0xf2, 0xe6, 0x08,
            ],
        ) && matches(
            0x4b40,
            &[
                0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28,
            ],
        ) && matches(0x4d9dab0, &[0x48, 0x8b, 0x01, 0xff, 0x49, 0x10, 0x75])
            && matches(
                0x37580d0,
                &[
                    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48,
                    0x83, 0xec, 0x78,
                ],
            )
            && matches(0x3756770, &[0x48, 0x8b, 0x41, 0x08, 0xc5, 0xf8, 0x57, 0xc0]),
        Ordering::Release,
    );
    REGISTRY.store(
        LABELS.load(Ordering::Acquire)
            && matches(
                0x1540fd0,
                &[
                    0x56, 0x48, 0x83, 0xec, 0x30, 0x85, 0xc9, 0x0f, 0x84, 0x8d, 0, 0, 0, 0x89, 0xce,
                ],
            ),
        Ordering::Release,
    );
    #[cfg(windows)]
    let watching = {
        // VISE owns the five-byte function prologue. Its original path
        // rejoins after push rsi / sub rsp,0x30 with rcx still intact.
        const ENTRY: [u8; 7] = [0x83, 0x79, 0x10, 0, 0x48, 0x89, 0xce];
        let stage = |at: usize, tail: &[u8], cb: pengvin_mod::hooks::HookCallback| {
            // The one-argument sound handlers save one extra register.
            let at = at
                + if matches!(at, 0x4bf2340 | 0x4bf1f70) {
                    6
                } else {
                    5
                };
            let full = [&ENTRY[..], tail].concat();
            // SAFETY: the next seven bytes are whole non-relative instructions. The
            // conditional jump is checked for identification but never displaced.
            matches(at, &full)
                && unsafe {
                    host.hooks()
                        .stage_entry(base + at, &ENTRY, Some(cb), None, 0, Some(&HOOK_GATE))
                }
        };
        let watching = stage(0x44ce460, &[0x78, 0x7f], unregister)
            && stage(0x44ccee0, &[15, 136, 137, 0, 0, 0], register);
        // The first two instructions load the result cell and sign-extend
        // EAX. Check both sides of the call and leave the store in place.
        const RESULT: [u8; 6] = [0x48, 0x8b, 0x4e, 0x08, 0x48, 0x98];
        watching
            && stage(0x4bf2340, &[0x78, 0x2a], stop)
            && stage(0x4bf1f70, &[0x78, 0x27], stop)
            && matches(0x4bf2046, &[0xe8,0x75,0xc9,1,0,0x48,0x8b,0x4e,8,0x48,0x98,0x48,0x89,1])
            // SAFETY: complete non-relative instructions, aligned frame and preserved RAX.
            && unsafe { host.hooks().stage_entry(base + 0x4bf204b, &RESULT, Some(sound), None, 0, Some(&HOOK_GATE)) }
    };
    #[cfg(unix)]
    let watching = "native-watch";
    log_msg(&format!(
        "iFruit Companion: handset observers={watching} labels={}",
        LABELS.load(Ordering::Acquire)
    ));
}
fn label(id: u32) -> Option<String> {
    if id == 0 || !LABELS.load(Ordering::Acquire) {
        return None;
    }
    let base = TITLE_BASE.load(Ordering::Acquire) as u64;
    let lock = base + 0xab444b8;
    let mut selector = 0xffffffff00000000u64;
    call_rva(0x4b40, &[lock]);
    let entry = call_rva(
        0x37580d0,
        &[(&mut selector as *mut u64) as u64, id.into(), 1, 0],
    );
    let ptr = if ptr_ok(entry) && u64_at(u64_at(entry).wrapping_add(8)) == base + 0x3756770 {
        u64_at(entry + 8)
    } else {
        0
    };
    // PengVIn reserves 0x5065xxxx for phone labels and supplies them
    // through CText::Get, outside the retail string table. Check the
    // instructions beyond its seven-byte entry and the find-entry call.
    #[cfg(unix)]
    let ptr = if ptr == 0
        && id >> 16 == 0x5065
        && copy::<10>(base + 0x375d287)
            == Some([0x45, 0x31, 0xc9, 0x31, 0xf6, 0xe8, 0x3f, 0xae, 0xff, 0xff])
    {
        call_rva(
            0x375d280,
            &[(&mut selector as *mut u64) as u64, id.into(), 1],
        )
    } else {
        ptr
    };
    let mut bytes = [0u8; 512];
    let mut count = 0;
    if (0x10000..(1 << 47)).contains(&ptr) {
        while count < bytes.len() {
            let Some(part) = copy::<16>(ptr + count as u64) else {
                break;
            };
            let n = part.iter().position(|&b| b == 0).unwrap_or(part.len());
            bytes[count..count + n].copy_from_slice(&part[..n]);
            count += n;
            if n < 16 {
                break;
            }
        }
    }
    call_rva(0x4d9dab0, &[lock]);
    let text = std::str::from_utf8(&bytes[..count]).ok()?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}
fn reference(raw: u64) -> u32 {
    if raw <= u32::MAX as u64 {
        return raw as u32;
    }
    let value = u64_at(u64_at(raw.wrapping_add(24)).wrapping_add(40));
    if value >> 56 == 4 { value as u32 } else { 0 }
}
fn items(list: u64) -> Option<Vec<(u64, u32)>> {
    if !ptr_ok(list) {
        return None;
    }
    let data = u64_at(list + 8);
    let n = u32_at(list + 16);
    if n == 0 {
        return Some(Vec::new());
    }
    if !ptr_ok(data) {
        return None;
    }
    let length = u32_at(data + 8);
    let cap = u32_at(data + 12);
    if n > length || length > cap || cap > 4096 {
        return None;
    }
    (n.saturating_sub(32)..n)
        .map(|i| {
            let wrapper = u64_at(data + 40 + 8 * u64::from(i));
            if !ptr_ok(wrapper) || class(wrapper) != 0x3300f2b0 {
                return None;
            }
            let item = u64_at(wrapper + 8);
            ptr_ok(item).then_some((item, u32_at(wrapper + 16)))
        })
        .collect()
}
// The title compacts the script heap after registration. Its UI registry
// keeps a collector number, not a permanent object pointer. See PengVIn
// pengvin-runtime/src/phone/title.rs (1.0.2.1). Resolve on the game thread.
fn registered_holder(group: &[u8; 400], name: u32) -> Option<u64> {
    for (tag, slot) in group[..16].iter().zip(group[16..].as_chunks::<24>().0) {
        if tag & 0x80 == 0 && slot[..4] == name.to_le_bytes() {
            let holder = u64::from_le_bytes(slot[8..16].try_into().ok()?);
            if ptr_ok(holder) {
                return Some(holder);
            }
        }
    }
    None
}
fn registered_number(base: u64, name: u32) -> Option<u32> {
    let table = base + 0x9e24948;
    let groups = u32_at(table);
    let start = u64_at(table + 8);
    if !ptr_ok(start) || !(1..=64).contains(&groups) {
        return None;
    }
    for i in 0..groups {
        let group = copy::<400>(start + u64::from(i) * 400)?;
        if let Some(holder) = registered_holder(&group, name) {
            let n = u32_at(holder + 0x4c0);
            return (n != 0).then_some(n);
        }
    }
    None
}
fn live_object(name: u32, expected: u32, previous: &AtomicU64) -> Option<(u64, u64)> {
    let saved = previous.load(Ordering::Acquire);
    if REGISTRY.load(Ordering::Acquire) {
        let base = base_addr() as u64;
        let lock = base + 0xaad44e0;
        call_rva(0x4b40, &[lock]);
        let number = registered_number(base, name);
        call_rva(0x4d9dab0, &[lock]);
        if let Some(number) = number {
            let obj = call_rva(0x1540fd0, &[u64::from(number)]);
            if ptr_ok(obj) && class(obj) == expected {
                return Some((obj, u64::from(number)));
            }
        }
    }
    (ptr_ok(saved) && class(saved) == expected).then_some((saved, saved))
}
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Body {
    Label(u32),
    Rendered(String),
}
impl Body {
    fn resolve(&self, lookup: &impl Fn(u32) -> Option<String>) -> Option<String> {
        match self {
            Self::Label(id) => lookup(*id),
            Self::Rendered(text) => Some(text.clone()),
        }
    }
}

fn rendered_text(read: impl Fn(usize) -> Option<[u8; 16]>) -> Option<String> {
    let mut bytes = Vec::new();
    for offset in (0..512).step_by(16) {
        let part = read(offset)?;
        if let Some(n) = part.iter().position(|&b| b == 0) {
            bytes.extend_from_slice(&part[..n]);
            let text = std::str::from_utf8(&bytes).ok()?.trim();
            return (!text.is_empty()
                && !text.chars().any(|c| c.is_control() && !c.is_whitespace()))
            .then(|| text.to_owned());
        }
        bytes.extend_from_slice(&part);
    }
    None
}

// The 1.0.2.1 WhatUp HUD also uses a localized text box with a
// preformatted UTF-8 result. Its zero-tagged word is NOT a label.
fn message_body(obj: u64, kind: u32) -> Option<Body> {
    let id = match kind {
        0xf1d96bc4 => u32_at(obj + 16),
        0x903cfebb | 0xcc2e90b3 => u32_at(obj + 20),
        _ => return None,
    };
    if id != 0 {
        return Some(Body::Label(id));
    }
    if kind == 0xf1d96bc4 {
        return None;
    }
    let raw = u64_at(obj + 24);
    let hash = reference(raw);
    if hash != 0 {
        return Some(Body::Label(hash));
    }
    if kind != 0x903cfebb || !ptr_ok(raw) || class(raw) != 0xa37b6922 {
        return None;
    }
    let value = u64_at(raw + 24);
    if !ptr_ok(value) || u64::from_le_bytes(copy(value + 40)?) >> 56 != 0 {
        return None;
    }
    let ptr = u64_at(value + 16);
    if !(0x10000..(1 << 47)).contains(&ptr) {
        return None;
    }
    rendered_text(|off| copy(ptr + off as u64)).map(Body::Rendered)
}

#[derive(Clone)]
struct Row {
    uid: u32,
    position: u32,
    body: Body,
    sender: u32,
    incoming: bool,
}

// Seed from the first valid snapshot. Stable game IDs and body ordinals
// survive heap compaction and distinguish two identical replies. A missing
// label can be transient while the game streams its language resources.
#[derive(Default)]
struct Inbox {
    provider: Option<u64>,
    rows: std::collections::BTreeMap<(u32, u32, Body), Option<Instant>>,
}
impl Inbox {
    fn scan(
        &mut self,
        now: Instant,
        provider: u64,
        rows: &[Row],
        lookup: impl Fn(u32) -> Option<String>,
    ) -> Vec<(String, String)> {
        let initialized = self.provider.replace(provider) == Some(provider);
        let mut next = std::collections::BTreeMap::new();
        let mut messages = Vec::new();
        for row in rows {
            let key = (row.uid, row.position, row.body.clone());
            let pending = next
                .entry(key)
                .or_insert_with_key(|key| self.rows.get(key).copied().unwrap_or(Some(now)));
            if !initialized || !row.incoming {
                *pending = None;
            }
            let Some(since) = *pending else {
                continue;
            };
            if now.duration_since(since) >= std::time::Duration::from_secs(8) {
                *pending = None;
            } else if messages.len() < 8
                && let Some(body) = row.body.resolve(&lookup)
            {
                let sender = lookup(row.sender);
                if row.sender != 0
                    && sender.is_none()
                    && now.duration_since(since) < std::time::Duration::from_millis(1200)
                {
                    continue;
                }
                messages.push((sender.unwrap_or_else(|| "iFruit".into()), body));
                *pending = None;
            }
        }
        self.rows = next;
        messages
    }
}
// Incoming SMS bubbles can have _hasUnreadMessages clear even while
// WhatUp marks them new. Only alert on insertion after the initial scan.
fn incoming_body(template: u32, kind: u32, unread: bool) -> bool {
    // VISE game_ui.cpp: the outer context chooses Message_Incoming.
    // A ringing call also has a BodyText and must not post another alert.
    if kind == 0x903cfebb {
        template == 0xa71d97b9
    } else {
        unread
    }
}
fn messages(now: Instant) -> Option<Vec<(String, String)>> {
    let (provider, sequence) = live_object(0x82ea56e5, 0x16978fa7, &PROVIDER)?;
    let list = items(u64_at(provider + 40))?;
    let mut rows = Vec::new();
    for (obj, template) in list {
        if class(obj) != 0x4c7e4923 {
            continue;
        }
        let uid = u32_at(obj + 8);
        let sender = match u32_at(obj + 20) {
            0 => reference(u64_at(obj + 24)),
            id => id,
        };
        let unread = u8_at(obj + 32) != 0;
        let list = u64_at(obj + 40);
        if list == 0 {
            continue;
        }
        let bodies = items(list)?;
        let offset = u32_at(list + 16).checked_sub(bodies.len() as u32)?;
        for (i, (body, _)) in bodies.into_iter().enumerate() {
            let kind = class(body);
            if let Some(body) = message_body(body, kind) {
                rows.push(Row {
                    uid,
                    position: offset + i as u32,
                    body,
                    sender,
                    incoming: incoming_body(template, kind, unread),
                });
            }
        }
    }
    let mut history = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    if TRACE.load(Ordering::Relaxed) && history.provider != Some(sequence) {
        log_msg(&format!(
            "iFruit handset inbox initialized, existing rows={}",
            rows.len()
        ));
    }
    let fresh = history.scan(now, sequence, &rows, label);
    if TRACE.load(Ordering::Relaxed) && !fresh.is_empty() {
        log_msg(&format!("iFruit handset fresh text count={}", fresh.len()));
    }
    Some(fresh)
}
fn live_tone(tone: u64, registered: u64, now: u64) -> Option<u8> {
    let played = tone >> 8;
    (tone != 0
        && registered.saturating_sub(played) <= 2_000_000
        && now.saturating_sub(played) <= 60_000_000)
        .then_some(tone as u8)
}
// Retail 1.0.2.1 call screens own game input. This observation alone
// grants no Answer, Hang Up or PhoneComms action.
pub(crate) fn game_call_state(state: i32) -> bool {
    matches!(state, 0 | 4 | 7 | 15)
}

pub(crate) fn mobile_state(invoke: &Native<'_>) -> Option<i32> {
    let ped = invoke(0x6471f11ff69d8a77, &[])?;
    // A missing ped during a scene transition is not state zero (dialing).
    if ped == [0, 0] {
        return None;
    }
    Some(invoke(0xa0567ffc02a30d36, &ped)?[0] as i32)
}

fn call(mobile: Option<i32>) -> Option<Call> {
    let handle = active_ring().handle;
    if !TRACE.load(Ordering::Relaxed) && handle.is_none() {
        return None;
    }
    let screen = live_object(0xdd4396c6, 0x15d17818, &SCREEN).map(|(obj, _)| obj);
    if let Some(obj) = screen
        && TRACE.load(Ordering::Relaxed)
    {
        // Diagnostics include only game asset keys, never a message or caller name.
        static LAST: Mutex<Option<(u32, u64)>> = Mutex::new(None);
        let key = (reference(u64_at(obj + 56)), u64_at(obj + 72));
        let changed = LAST.lock().unwrap_or_else(|e| e.into_inner()).replace(key) != Some(key);
        if changed {
            let resolved = label(key.0).is_some();
            log_msg(&format!(
                "iFruit handset contact label={:08x} resolved={resolved} texture={:016x}",
                key.0, key.1
            ));
        }
    }
    handle?;
    if let Some(obj) = screen
        && copy::<1>(obj + 88)?[0] != 0
    {
        return None;
    }
    let state = mobile? as u32;
    let registered = screen.map(|_| SCREEN_AT.load(Ordering::Acquire));
    let (object, tone) = active_ring().incoming(registered, now_us(), state)?;
    // Keep the notification, Silence action and audio intact when the
    // title replaces the placeholder with the real contact.
    Some(Call {
        object,
        icon: screen.map_or(0, |obj| u64_at(obj + 72)),
        name: screen
            .and_then(|obj| label(reference(u64_at(obj + 56))))
            .unwrap_or_else(|| "iFruit".into()),
        tone,
    })
}
#[path = "gps.rs"]
mod gps;
#[path = "gps_map.rs"]
pub(crate) mod gps_map;

type Native<'a> = dyn Fn(u64, &[u64]) -> Option<[u64; 2]> + 'a;
fn drive(invoke: &Native<'_>, delivery: Option<(f32, f32)>) -> Drive {
    let [a, b] = invoke(0x6471f11ff69d8a77, &[])?;
    if (a == 0 && b == 0) || invoke(0xe2da35f466854298, &[a, b, 0, 0, 0])?[0] & 1 == 0 {
        return None;
    }
    let xy = |v: u64| (f32::from_bits(v as u32), f32::from_bits((v >> 32) as u32));
    let position = invoke(0x6c660bb25792a0f9, &[a, b, 1])
        .map(|v| xy(v[0]))
        .filter(|(x, y)| x.is_finite() && y.is_finite());
    let target = || {
        let here = position?;
        // Only use a mod destination when we know there is no player pin.
        // Never set a map waypoint or replace a player's chosen destination.
        let goal = if invoke(0x3954a11bdfd4e440, &[])?[0] & 1 != 0 {
            xy(invoke(0x3c0878c4d64cf2f8, &[])?[0])
        } else {
            delivery?
        };
        let heading_radians = f32::from_bits(invoke(0x91d0aaf83dcf226a, &[a, b])?[0] as u32);
        Some((directions(here, goal, heading_radians)?, goal))
    };
    let target = target();
    let entity = invoke(0xe5d157829f6b52fe, &[a, b, 0]).filter(|v| *v != [0, 0]);
    let speed = entity
        .and_then(|v| invoke(0x5acc207e04945aef, &v))
        .map(|v| f32::from_bits(v[0] as u32))
        .filter(|mps| (0.0..=150.0).contains(mps));
    Some(Vehicle {
        player: [a, b],
        entity,
        position,
        waypoint: target.map(|t| t.0),
        road: target.and_then(|(_, goal)| gps::read_route([a, b], position?, goal, None)),
        speed,
    })
}
pub(crate) fn sample(
    bridge: &Bridge,
    playing: bool,
    game_focused: bool,
    ring_transition: bool,
    invoke: &Native<'_>,
) {
    let now = Instant::now();
    #[cfg(unix)]
    if !playing {
        bridge.trap_route.clear();
    }
    bridge.gps.tick(bridge, playing, game_focused, now, invoke);
    let ring_id = active_ring().handle;
    let tracking = bridge.events.tracking_call();
    let observing = bridge.status_tx.receiver_count() != 0;
    if !observing && !tracking {
        return;
    }
    // A ring can precede the title's Answer prompt by several seconds.
    // Watch the screen registration as well as the ped, never pressing Up
    // against an unrelated menu or a stale call screen.
    let mobile = if playing && (tracking || ring_id.is_some() || ring_transition) {
        mobile_state(invoke)
    } else {
        None
    };
    let screen_at = SCREEN_AT.load(Ordering::Acquire);
    let input_state = match mobile {
        Some(15)
            if SCREEN.load(Ordering::Acquire) == 0
                || screen_at.saturating_add(950_000) > now_us()
                || screen_at.saturating_add(500_000) < (active_ring().packed >> 8) =>
        {
            -1
        }
        other => other.unwrap_or(-1),
    };
    let changed = LAST_MOBILE_STATE.swap(input_state, Ordering::AcqRel) != input_state;
    let due = bridge.events.due(
        now,
        ring_transition || changed || (tracking && (!playing || !observing)),
    );
    if due {
        if playing && observing {
            #[cfg(unix)]
            let delivery = bridge.trap_route.current(now);
            #[cfg(windows)]
            let delivery = None;
            let vehicle = drive(invoke, delivery);
            if vehicle.is_none_or(|v| v.waypoint.is_none()) {
                gps::reset();
            }
            bridge.events.sample(
                now,
                call(mobile),
                mobile,
                messages(now).unwrap_or_default(),
                vehicle,
            );
        } else {
            gps::reset();
            bridge.events.sample(now, None, None, vec![], None);
        }
    }
    // Read the voice assignments on every game tick while a call is active.
    // The regular handset snapshot (inbox, GPS, contacts) stays at 450 ms.
    if tracking || ring_id.is_some() || ring_transition {
        let snap = bridge.events.call_snapshot(now);
        let ringing = (snap.is_some_and(|(_, _, connected)| !connected) && mobile == Some(15))
            || (snap.is_none() && active_ring().starting(mobile, now_us()));
        let connected = snap.is_some_and(|(_, _, connected)| connected) && mobile == Some(4);
        let cid = snap.map_or(0, |(id, _, _)| id);
        bridge
            .story_call
            .refresh_gates(ringing, connected, cid, now);
        if crate::story_call_audio::hook_ready() {
            crate::story_call_audio::refresh_voices(
                &|addr, out| host().is_some_and(|h| h.memory().read(addr, out)),
                base_addr(),
                ring_id,
                mobile,
                connected,
                &|msg| log_msg(msg),
            );
        }
    }
    if due {
        bridge.notify_status();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localized_message_requires_a_bounded_terminated_utf8_string() {
        let mut bytes = [0u8; 32];
        let body = "Meet me at café 🚕".as_bytes();
        bytes[..body.len()].copy_from_slice(body);
        assert_eq!(
            rendered_text(|off| Some(bytes[off..off + 16].try_into().unwrap())).as_deref(),
            Some("Meet me at café 🚕")
        );
        assert_eq!(rendered_text(|_| Some([b'x'; 16])), None);
        assert_eq!(rendered_text(|_| None), None);
        assert_eq!(rendered_text(|_| Some([0; 16])), None);
        bytes[0] = 0xff;
        assert_eq!(
            rendered_text(|off| Some(bytes[off..off + 16].try_into().unwrap())),
            None
        );
    }

    #[test]
    fn whatup_hud_is_new_even_if_the_condensed_unread_flag_is_clear() {
        let mut inbox = Inbox::default();
        let now = Instant::now();
        let lookup = |n: u32| Some(n.to_string());
        let mut row = Row {
            uid: 5,
            position: 0,
            sender: 6,
            body: Body::Rendered("Checked in".into()),
            incoming: incoming_body(0xa71d97b9, 0x903cfebb, false),
        };
        // The first scan only seeds history. Delivery is based on a new
        // HUD row, never on toggling an old conversation's unread flag.
        assert!(
            inbox
                .scan(now, 1, std::slice::from_ref(&row), lookup)
                .is_empty()
        );
        row.uid += 1;
        assert_eq!(
            inbox.scan(now, 1, std::slice::from_ref(&row), lookup),
            [("6".into(), "Checked in".into())]
        );
        assert!(
            inbox
                .scan(now, 1, std::slice::from_ref(&row), lookup)
                .is_empty()
        );
        assert!(!incoming_body(0xe6c53148, 0xcc2e90b3, false));
        assert!(
            !incoming_body(0xe6c53148, 0x903cfebb, false),
            "a call card is not a text"
        );
    }

    #[test]
    fn inbox_ignores_backlog_and_retries_missing_text_across_compaction() {
        let mut inbox = Inbox::default();
        let now = Instant::now();
        let seed = Row {
            uid: 90,
            position: 0,
            body: Body::Label(70),
            sender: 5,
            incoming: true,
        };
        let later = Row {
            position: 1,
            ..seed.clone()
        };
        let other = Row {
            uid: 91,
            body: Body::Label(71),
            sender: 6,
            ..seed.clone()
        };
        let lookup = |n: u32| Some(n.to_string());
        assert!(
            inbox
                .scan(now, 1, std::slice::from_ref(&seed), lookup)
                .is_empty()
        );
        let rows = [seed.clone(), later, other.clone()];
        assert_eq!(
            inbox.scan(now, 1, &rows, |n| (n != 70).then(|| n.to_string())),
            [("6".into(), "71".into())]
        );
        assert_eq!(
            inbox.scan(now, 1, &rows, lookup),
            [("5".into(), "70".into())]
        );
        assert!(inbox.scan(now, 1, &rows, lookup).is_empty());
        assert!(inbox.scan(now, 2, &rows, lookup).is_empty());
        assert!(inbox.scan(now, 2, &[], lookup).is_empty());
        assert_eq!(
            inbox.scan(now, 2, &[seed, other], lookup),
            [("5".into(), "70".into()), ("6".into(), "71".into())]
        );
    }

    #[test]
    fn inbox_waits_for_sender_and_bounds_an_unusually_large_burst() {
        let mut inbox = Inbox::default();
        let now = Instant::now();
        let rows: Vec<Row> = (0..10)
            .map(|position| Row {
                uid: 1,
                position,
                body: Body::Label(90),
                sender: 3,
                incoming: true,
            })
            .collect();
        let lookup = |n: u32| Some(n.to_string());
        inbox.scan(now, 5, &[], lookup);
        assert!(
            inbox
                .scan(now, 5, &rows, |n| (n != 3).then(|| n.to_string()))
                .is_empty()
        );
        let first = inbox.scan(now, 5, &rows, lookup);
        assert_eq!(first.len(), 8);
        assert!(first.iter().all(|(who, _)| who == "3"));
        assert_eq!(inbox.scan(now, 5, &rows, lookup).len(), 2);
        assert!(inbox.scan(now, 5, &rows, lookup).is_empty());
    }

    #[test]
    fn inbox_never_replays_read_or_expired_messages() {
        let mut inbox = Inbox::default();
        let now = Instant::now();
        let row = Row {
            uid: 8,
            position: 0,
            body: Body::Label(99),
            sender: 6,
            incoming: true,
        };
        let read = Row {
            incoming: false,
            ..row.clone()
        };
        let lookup = |n: u32| Some(n.to_string());
        assert!(inbox.scan(now, 1, &[], lookup).is_empty());
        assert!(inbox.scan(now, 1, &[read], lookup).is_empty());
        assert!(
            inbox
                .scan(now, 1, std::slice::from_ref(&row), lookup)
                .is_empty()
        );
        let fresh = Row { uid: 9, ..row };
        assert!(
            inbox
                .scan(now, 1, std::slice::from_ref(&fresh), |_| None)
                .is_empty()
        );
        let late = now + std::time::Duration::from_secs(12);
        assert!(
            inbox
                .scan(late, 1, std::slice::from_ref(&fresh), lookup)
                .is_empty()
        );
    }

    #[test]
    fn registry_ignores_vacant_entries_and_selects_named_holder() {
        let name = 0xdd4396c6u32;
        let mut group = [0u8; 400];
        for (i, holder) in [(0, 0x18000u64), (15, 0x20000)] {
            let base = 16 + 24 * i;
            group[base..base + 4].copy_from_slice(&name.to_le_bytes());
            group[base + 8..base + 16].copy_from_slice(&holder.to_le_bytes());
        }
        group[0] = 0xff;
        assert_eq!(registered_holder(&group, name), Some(0x20000));
        group[15] = 0x80;
        assert_eq!(registered_holder(&group, name), None);
        assert_eq!(registered_holder(&group, 0x82ea56e5), None);
    }

    #[test]
    fn speed_estimate_does_not_bridge_a_vehicle_swap_between_samples() {
        use crate::server::handset::Handset;
        let h = Handset::default();
        let start = Instant::now();
        let sample = |ms, x: f32, vehicle: Option<[u64; 2]>, speed: Option<f32>| {
            let car = drive(
                &|hash, args| match hash {
                    0x6471f11ff69d8a77 => Some([77, 8]),
                    0xe2da35f466854298 => Some([1, 0]),
                    0x6c660bb25792a0f9 => Some([u64::from(x.to_bits()), 0]),
                    0xe5d157829f6b52fe => vehicle,
                    0x5acc207e04945aef => {
                        assert_ne!(args, [0, 0]);
                        assert_eq!(args, vehicle.unwrap());
                        Some([u64::from(speed?.to_bits()), 0])
                    }
                    _ => None,
                },
                None,
            );
            h.update(
                start + std::time::Duration::from_millis(ms),
                None,
                vec![],
                car,
            );
            let mut packet = serde_json::json!({});
            h.write(&mut packet);
            let d = packet["drive"].clone();
            assert_eq!(d["vehicle"], true);
            assert_eq!(d["vehicle_mps"], serde_json::json!(speed));
            let estimate = d.get("ground_mps").and_then(|v| v.as_f64());
            // Only the flag, lifetime and optional speeds belong on the wire.
            assert_eq!(
                d.as_object().unwrap().len(),
                2 + usize::from(speed.is_some()) + usize::from(estimate.is_some())
            );
            estimate
        };
        let a = Some([11, 22]);
        let b = Some([11, 23]);
        assert_eq!(sample(0, 0., a, Some(4.)), None);
        assert_eq!(sample(500, 2., a, None), Some(4.));
        assert_eq!(sample(1000, 14., b, None), None);
        assert_eq!(sample(1500, 15., b, None), Some(2.));
        assert_eq!(sample(2000, 23., a, Some(0.)), None);
        assert_eq!(sample(2500, 24., Some([0, 0]), None), None);
        // Preserve fallback on runners that never supply the vehicle native.
        assert_eq!(sample(3000, 25., None, None), Some(2.));
        assert_eq!(sample(3500, 26., a, None), None);
    }

    #[test]
    fn driving_is_optional_and_only_enabled_in_a_vehicle() {
        assert_eq!(drive(&|_, _| None, None), None);
        let xy = |x: f32, y: f32| u64::from(x.to_bits()) | (u64::from(y.to_bits()) << 32);
        for (car, map, result) in [
            (0, 0, None),
            (1, 0, Some(None)),
            (1, 1, Some(Some((50., 90.)))),
        ] {
            let handler = |hash, args: &[u64]| {
                Some(match hash {
                    0x6471f11ff69d8a77 => [77, 8],
                    0xe2da35f466854298 => {
                        assert_eq!(args, [77, 8, 0, 0, 0]);
                        [car, 0]
                    }
                    0xe5d157829f6b52fe => {
                        assert_eq!(args, [77, 8, 0]);
                        [11, 22]
                    }
                    0x5acc207e04945aef => {
                        assert_eq!(args, [11, 22]);
                        [14f32.to_bits() as u64, 0]
                    }
                    0x3954a11bdfd4e440 => [map, 0],
                    0x3c0878c4d64cf2f8 => [xy(80., -1.), 0],
                    0x6c660bb25792a0f9 => [xy(30., -1.), 0],
                    0x91d0aaf83dcf226a => [0, 0],
                    _ => panic!("unexpected native"),
                })
            };
            let fallback = drive(&handler, Some((30., 19.)));
            let expected = if car == 1 && map == 0 {
                Some(Some((20., 0.)))
            } else {
                result
            };
            assert_eq!(fallback.map(|car| car.waypoint), expected);
            let observation = drive(&handler, None);
            assert_eq!(observation.map(|car| car.waypoint), result);
            if let Some(car) = observation {
                assert_eq!(car.position, Some((30., -1.)));
                assert_eq!(car.player, [77, 8]);
                assert_eq!(car.speed, Some(14.0));
            }
        }
    }

    #[test]
    fn ringtone_lifetime_tracks_the_matching_sound_even_with_a_persistent_screen() {
        let mut ring = Ring::default();
        ring.created(4, RINGS[1], u32::MAX, 100);
        assert_eq!(ring.live(10, 200), None);
        ring.created(4, RINGS[1], 17, 300);
        assert_eq!(ring.live(10, 400), Some(2));
        ring.created(8, RINGS[0], 19, 500);
        ring.stop(19);
        assert_eq!(ring.live(10, 600), Some(2));
        ring.stop(17);
        assert_eq!(ring.live(10, 700), None);
        ring.created(4, RINGS[5], 18, 800);
        ring.created(9, 0x12345678, 18, 900);
        assert_eq!(ring.live(10, 1000), None);
    }

    #[test]
    fn replacing_a_ring_ignores_late_cleanup_of_the_previous_handle() {
        let mut ring = Ring::default();
        ring.created(4, RINGS[4], 12, 100);
        ring.created(4, RINGS[9], 13, 200);
        ring.stop(12);
        assert_eq!(ring.live(10, 300), Some(10));
        assert_eq!(ring.live(10, 61_000_000), None);
    }

    #[test]
    fn story_ring_precedes_the_contact_and_keeps_one_call_id() {
        // Jason waking up in Feng Shui: the phone rings, then the player
        // enters state 15, then the contact registers more than 2s later.
        let mut ring = Ring::default();
        ring.created(4, RINGS[1], 1, 1_000_000);
        assert!(ring.starting(Some(-1), 1_400_000));
        assert!(!ring.starting(Some(0), 1_400_000));
        assert!(!ring.starting(None, 1_400_000));
        assert!(!ring.starting(Some(-1), 3_400_000));
        assert_eq!(ring.incoming(None, 1_400_000, 5), None);
        let early = ring.incoming(None, 1_893_000, 15).unwrap();
        assert_eq!(early.1, 2);
        assert!(!ring.starting(Some(-1), 1_900_000));
        let screen = Some(3_183_000);
        assert_eq!(ring.incoming(screen, 3_343_000, 15), Some(early));
        assert_eq!(ring.incoming(screen, 13_000_000, 15), Some(early));
        assert_eq!(ring.incoming(screen, 13_100_000, 5), None);
        ring.stop(1);
        assert_eq!(ring.incoming(screen, 13_200_000, 15), None);
    }

    #[test]
    fn unconfirmed_preview_cannot_inherit_a_previous_incoming_ring() {
        let mut ring = Ring::default();
        ring.created(4, RINGS[1], 1, 1_000_000);
        assert!(ring.incoming(None, 1_600_000, 15).is_some());
        ring.created(4, RINGS[2], 2, 1_900_000);
        assert_eq!(ring.incoming(None, 2_100_000, 0), None);
        assert_eq!(ring.incoming(Some(4_900_000), 5_000_000, 15), None);
        assert_eq!(ring.incoming(None, 5_100_000, 15), None);
    }

    #[test]
    fn native_call_state_uses_the_complete_player_handle() {
        for state in [-1_i32, 0, 4, 5, 7, 9, 15] {
            let seen = mobile_state(&|hash, args| match hash {
                0x6471f11ff69d8a77 if args.is_empty() => Some([0, 123]),
                0xa0567ffc02a30d36 if args == [0, 123] => Some([state as u32 as u64, 0]),
                _ => panic!("unexpected native or truncated ped"),
            });
            assert_eq!(seen, Some(state));
            assert_eq!(
                seen.is_some_and(game_call_state),
                [0, 4, 7, 15].contains(&state)
            );
        }
        assert_eq!(mobile_state(&|_, _| None), None);
        assert_eq!(
            mobile_state(&|_, args| {
                assert!(args.is_empty());
                Some([0, 0])
            }),
            None
        );
        assert_eq!(
            mobile_state(&|_, args| args.is_empty().then_some([1, 2])),
            None
        );
    }

    #[test]
    fn preview_from_an_earlier_screen_is_not_a_call() {
        assert_eq!(live_tone((1_000_000 << 8) | 2, 4_000_000, 4_100_000), None);
        assert_eq!(
            live_tone((1_000_000 << 8) | 2, 2_000_000, 2_100_000),
            Some(2)
        );
        assert_eq!(live_tone((1_000_000 << 8) | 2, 2_000_000, 62_000_000), None);
        assert_eq!(live_tone(0, 2, 3), None);
    }
}
