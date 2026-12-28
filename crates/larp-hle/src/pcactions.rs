//! The title's own keyboard and mouse actions, for build 1.0.2.1 (RVAs from the preferred base
//! `0x140000000`): what a pad has no button for, or shares with another action. The wheel takes the
//! next or previous weapon, and the headlights, the quick throw, the shoulder switch, the dive and
//! the aim from a vehicle each have a key of their own, without the pad button that does something
//! else too. The keys are `controls.ini`'s, held as `gameinput::mouse` finds them; everything else
//! still goes through the pad it makes. The map has a key too, by the title's own function for it
//! (`OPEN_SCREEN`).
//!
//! Ported from Tequila (`crates/larp-hle/src/native_actions.rs`, GPL-3.0-or-later, recompdev and
//! Xmarc): the title's keyboard and mouse device is subscribed to its control system, each action's
//! mappings get one more source (their own set of sources, cloned: the pad's stay), and the two
//! weapon actions the build has no mapping for get one. Runs in `minigame`'s hook of the title's
//! input update, the title's own thread, and only from the first use of the keyboard or the mouse
//! in play: with a pad alone the title's tables are never written. `LARP_PC_ACTIONS=0` turns it off.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Instant;

use crate::minigame::{CONTROL_ENABLED, CONTROL_FLAGS, CONTROL_SIZE, CONTROLS_COUNT, SOURCES, control_hash, joaat, ptr_ok};

const SUBSCRIBE: usize = 0x041c_9310;
const GAME_ALLOC: usize = 0x04d9_c140;
const MAP_FIND_INSERT: usize = 0x0509_1ff0;
const LIST_APPEND: usize = 0x001d_69d0;
const MAPPING_CTOR: usize = 0x0140_5630;
const MAPPING_SET_ACTIVE: usize = 0x001d_6990;
const KBM_SET_SOURCE: usize = 0x00a7_5a50;

/// Opens one of the title's own screens by its name, with an entry (0: its usual one), from any of
/// its threads: what its scripts call. 3: refused.
const OPEN_SCREEN: usize = 0x01db_5050;
const OPEN_SCREEN_BYTES: [u8; 13] = [0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x48, 0x89, 0xd3, 0x89, 0xce];
/// Where the title keeps those screens (null before there are any).
const SCREENS: usize = 0x0999_abd8;

/// The functions called, by their first bytes.
const CHECKS: [(usize, &[u8]); 7] = [
    (SUBSCRIBE, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0x80]),
    (GAME_ALLOC, &[0x48, 0x89, 0xc8, 0x48, 0x89, 0xd1]),
    (MAP_FIND_INSERT, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x54]),
    (LIST_APPEND, &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57]),
    (MAPPING_CTOR, &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48]),
    (MAPPING_SET_ACTIVE, &[0x88, 0x51, 0x41, 0x8b, 0x41, 0x1c]),
    (KBM_SET_SOURCE, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x70]),
];

/// The devices the control system listens to: 8 records, the device's number in each.
const SUB_SLOTS: usize = 0x0ab7_a0c0;
const KBM_DEVICE: usize = 0x09ab_1bc0;

/// The classes of mappings, by their tables of functions.
const CLASS_PLAIN: u64 = 0x065b_4c80;
const CLASS_STEPS: u64 = 0x065b_4e00;
const CLASS_THRESHOLD: u64 = 0x065b_4f20;

/// A source's second half when there is none.
const NO_SOURCE: u32 = 0xf000;
const PAD_SOURCES: std::ops::RangeInclusive<u32> = 0x3000..=0x3013;
const STICKS: std::ops::RangeInclusive<u32> = 0x3010..=0x3013;
/// Sources of the keyboard and mouse device no key of the title has: a button and an analogue one
/// for each action (never `0x1040` / `0x1041`, its cursor's buttons).
const BUTTON_SOURCES: u32 = 0x1020;
const COMBO_SOURCES: u32 = 0x2200;

/// Frames between two looks for new mappings (each context of play makes its own).
const LOOK_EVERY: u64 = 30;

/// What a key or the wheel does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Action {
    NextWeapon,
    PreviousWeapon,
    /// In the open weapon wheel.
    NextItem,
    PreviousItem,
    Headlights,
    QuickThrow,
    SwitchShoulder,
    Dive,
    VehicleAim,
}

const ACTIONS: usize = 9;

impl Action {
    /// Its bit in [`hold`]'s set.
    pub const fn bit(self) -> u32 {
        1 << self as u32
    }

    const fn button(self) -> u32 {
        BUTTON_SOURCES + self as u32
    }

    const fn combo(self) -> u32 {
        COMBO_SOURCES + self as u32
    }
}

const ALL: [Action; ACTIONS] = [
    Action::NextWeapon,
    Action::PreviousWeapon,
    Action::NextItem,
    Action::PreviousItem,
    Action::Headlights,
    Action::QuickThrow,
    Action::SwitchShoulder,
    Action::Dive,
    Action::VehicleAim,
];

/// The controls whose mappings get a source more.
const PATCHED: [(u32, Action, &str); 10] = [
    (joaat("INPUT_HUD_QUICK_SELECT_NEXT_ITEM"), Action::NextItem, "next item in the wheel"),
    (joaat("INPUT_HUD_QUICK_SELECT_PREV_ITEM"), Action::PreviousItem, "previous item in the wheel"),
    (joaat("INPUT_VEH_HEADLIGHT_NEXT"), Action::Headlights, "headlights"),
    (joaat("INPUT_QUICK_THROW_AIM"), Action::QuickThrow, "quick throw"),
    (joaat("INPUT_DETONATE"), Action::QuickThrow, "detonate"),
    (joaat("INPUT_SCOPED_DETONATE"), Action::QuickThrow, "detonate, scoped"),
    (joaat("INPUT_SWITCH_SHOULDER"), Action::SwitchShoulder, "switch shoulder"),
    (joaat("INPUT_DIVE"), Action::Dive, "dive"),
    (joaat("INPUT_VEH_CAR_AIM"), Action::VehicleAim, "aim from a car"),
    (joaat("INPUT_VEH_BOAT_AIM"), Action::VehicleAim, "aim from a boat"),
];

/// The controls without a mapping in this build: one is made, on while the jump's is.
const CREATED: [(u32, Action, &str); 2] = [
    (joaat("INPUT_NEXT_WEAPON"), Action::NextWeapon, "next weapon"),
    (joaat("INPUT_PREV_WEAPON"), Action::PreviousWeapon, "previous weapon"),
];
const JUMP: u32 = joaat("INPUT_JUMP");

// ---- What the player holds (the input poll's side) ----

/// The functions are the known build's and `LARP_PC_ACTIONS` leaves this on.
static READY: AtomicBool = AtomicBool::new(false);
/// The keyboard or the mouse was used in play.
static AWAKE: AtomicBool = AtomicBool::new(false);
static SUBSCRIBED: AtomicBool = AtomicBool::new(false);
/// The jump's control is on: the player walks, free to act.
static FREE: AtomicBool = AtomicBool::new(false);
/// The actions held at the last poll, and all those held since the title last looked.
static HELD: AtomicU32 = AtomicU32::new(0);
static PRESSED: AtomicU32 = AtomicU32::new(0);
/// When [`hold`] last spoke (µs since [`START`]).
static HELD_US: AtomicU64 = AtomicU64::new(0);
/// Whether the weapon wheel is open, for the mouse wheel.
static IN_WHEEL: AtomicBool = AtomicBool::new(false);
/// A weapon key not yet acted on (1 to 6; 0: none).
static WEAPON: AtomicU8 = AtomicU8::new(0);
/// The actions some mapping listens to.
static BOUND: AtomicU32 = AtomicU32::new(0);
static START: LazyLock<Instant> = LazyLock::new(Instant::now);

/// What is held counts this long without a new word from the poll.
const FRESH_US: u64 = 250_000;

fn now_us() -> u64 {
    START.elapsed().as_micros() as u64 + 1
}

/// The title's functions are there: the keys may do more than a pad.
pub fn ready() -> bool {
    READY.load(Ordering::Acquire)
}

/// The actions some mapping listens to (bits of [`Action::bit`]).
pub fn bound() -> u32 {
    if SUBSCRIBED.load(Ordering::Acquire) { BOUND.load(Ordering::Acquire) } else { 0 }
}

/// The map is to open at the title's next look.
static MAP_ASKED: AtomicBool = AtomicBool::new(false);
/// The function that opens the map is the known one.
static MAP_READY: AtomicBool = AtomicBool::new(false);
/// How many times in a row no map came.
static MAP_FAILED: AtomicU8 = AtomicU8::new(0);
const MAP_TRIES: u8 = 2;

pub fn map_ready() -> bool {
    ready() && MAP_READY.load(Ordering::Acquire) && MAP_FAILED.load(Ordering::Acquire) < MAP_TRIES
}

/// The map's key went down in play. (With the title's options the pad's View button is the camera
/// or the map: this opens it either way.)
pub fn open_map() {
    wake();
    MAP_ASKED.store(true, Ordering::Release);
}

/// Whether a map came after [`open_map`]. After two that did not, its key opens the pause menu, until
/// one is seen.
pub fn map_came(came: bool) {
    let failed = if came { 0 } else { MAP_FAILED.load(Ordering::Acquire).saturating_add(1) };
    MAP_FAILED.store(failed, Ordering::Release);
    if !came {
        tracing::warn!(failed, "keyboard and mouse actions: the title opened no map");
    }
}

/// The player walks, free to act.
pub fn free() -> bool {
    FREE.load(Ordering::Acquire)
}

/// The weapon keys act now: the player is on foot and free to act.
pub fn weapon_keys_live() -> bool {
    ready() && FREE.load(Ordering::Acquire) && crate::weaponkeys::ready()
}

/// The keyboard or the mouse is in use, in play.
pub fn wake() {
    if ready() && !AWAKE.swap(true, Ordering::AcqRel) {
        tracing::info!("keyboard and mouse actions: first use in play");
    }
}

/// The actions held now (bits of [`Action::bit`]), with the weapon wheel open or not.
pub fn hold(actions: u32, in_wheel: bool) {
    PRESSED.fetch_or(actions, Ordering::AcqRel);
    HELD.store(actions, Ordering::Release);
    IN_WHEEL.store(in_wheel, Ordering::Release);
    HELD_US.store(now_us(), Ordering::Release);
}

/// The mouse wheel turned in play (`delta`: 120 a notch, up positive).
pub fn scroll(delta: i32) {
    wheel().scroll(delta);
}

/// A weapon key (1 to 6) went down.
pub fn weapon(key: u8) {
    WEAPON.store(key, Ordering::Release);
}

// ---- The mouse wheel: one press a notch ----

const NOTCH: i32 = 120;
const WHEEL_HOLD_US: u64 = 100_000;
const WHEEL_GAP_US: u64 = 60_000;
const WHEEL_MOST: usize = 8;

#[derive(Default)]
struct Wheel {
    rest: i32,
    /// Up (the previous weapon) or down, a press each.
    waiting: VecDeque<bool>,
    now: Option<(bool, u64)>,
    free_at: u64,
}

impl Wheel {
    fn scroll(&mut self, delta: i32) {
        if delta == 0 {
            return;
        }
        let up = delta > 0;
        // Turned the other way: what was left of the first way is dropped.
        if self.rest != 0 && (self.rest > 0) != up {
            self.rest = 0;
        }
        if self.waiting.front().is_some_and(|&way| way != up) {
            self.waiting.clear();
        }
        self.rest = self.rest.saturating_add(delta);
        let notches = (self.rest / NOTCH).unsigned_abs() as usize;
        self.rest %= NOTCH;
        for _ in 0..notches.min(WHEEL_MOST - self.waiting.len().min(WHEEL_MOST)) {
            self.waiting.push_back(up);
        }
    }

    fn clear(&mut self) {
        *self = Wheel::default();
    }

    /// The way pressed at `now` (µs).
    fn poll(&mut self, now: u64) -> Option<bool> {
        if let Some((up, until)) = self.now {
            if now < until {
                return Some(up);
            }
            self.now = None;
            // After a long frame the title has yet to see the button up: the next notch waits
            // for a later one, or both would be one press.
            self.free_at = (until + WHEEL_GAP_US).max(now + 1);
        }
        if now < self.free_at {
            return None;
        }
        let up = self.waiting.pop_front()?;
        self.now = Some((up, now + WHEEL_HOLD_US));
        Some(up)
    }
}

fn wheel() -> MutexGuard<'static, Wheel> {
    static WHEEL: LazyLock<Mutex<Wheel>> = LazyLock::new(Mutex::default);
    WHEEL.lock().unwrap_or_else(|e| e.into_inner())
}

// ---- The title's side (its input thread, from `minigame`'s hook) ----

struct Made {
    action: Action,
    mapping: u64,
}

#[derive(Default)]
struct State {
    frame: u64,
    /// The controls' table the numbers below are for.
    table: (usize, u64),
    /// The controls of [`PATCHED`] and the jump's, by number.
    wanted: Vec<usize>,
    jump: Option<usize>,
    /// Mappings done, with the set of sources given to each: the title may use an address again
    /// for another mapping, with a set of its own.
    done: HashMap<u64, u64>,
    named: Vec<u32>,
    made: Vec<Made>,
    sources_known: bool,
    /// What each source was last given.
    buttons: [f32; ACTIONS],
    combos: [f32; ACTIONS],
}

fn state() -> MutexGuard<'static, State> {
    static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

static USES_BUTTON: AtomicU32 = AtomicU32::new(0);
static USES_COMBO: AtomicU32 = AtomicU32::new(0);

/// Checks the functions called; nothing is changed yet.
///
/// # Safety
/// `base` is the mapped image of build 1.0.2.1.
pub unsafe fn prepare(base: usize) {
    if std::env::var("LARP_PC_ACTIONS").is_ok_and(|v| matches!(v.trim(), "0" | "off" | "false")) {
        tracing::info!("keyboard and mouse actions: off (LARP_PC_ACTIONS)");
        return;
    }
    for (at, expected) in CHECKS {
        // SAFETY: inside the known build's code.
        let found = unsafe { std::slice::from_raw_parts((base + at) as *const u8, expected.len()) };
        if found != expected {
            tracing::warn!(at = format_args!("{at:#x}"), ?found, "keyboard and mouse actions: the title's code differs: the keys stay a pad's");
            return;
        }
    }
    // SAFETY: the caller's promise.
    unsafe { crate::weaponkeys::prepare(base) };
    // SAFETY: inside the known build's code.
    let found = unsafe { &*((base + OPEN_SCREEN) as *const [u8; OPEN_SCREEN_BYTES.len()]) };
    if *found == OPEN_SCREEN_BYTES {
        MAP_READY.store(true, Ordering::Release);
    } else {
        tracing::warn!(?found, "keyboard and mouse actions: the title's code differs: the map's key opens the pause menu");
    }
    READY.store(true, Ordering::Release);
}

/// One input update of the title, its control tables locked.
///
/// # Safety
/// In `minigame`'s hook: the known build's image at `base`, on the title's input thread, with the
/// lock of its control system held.
pub(crate) unsafe fn locked(base: usize) {
    if !ready() || !AWAKE.load(Ordering::Acquire) {
        return;
    }
    // SAFETY: the caller's promise, for all that follows.
    unsafe {
        subscribe(base);
        let Some((count, controls)) = controls_table(base) else {
            FREE.store(false, Ordering::Release);
            return;
        };
        let mut st = state();
        let new_table = st.table != (count, controls);
        if new_table {
            st.table = (count, controls);
            st.wanted.clear();
            st.jump = None;
            for i in 0..count {
                let hash = control_hash(controls, i);
                if hash == JUMP {
                    st.jump = Some(i);
                }
                if hash == JUMP || PATCHED.iter().any(|p| p.0 == hash) {
                    st.wanted.push(i);
                }
            }
        }
        let look = new_table || st.frame % LOOK_EVERY == 0;
        st.frame = st.frame.wrapping_add(1);
        if !SUBSCRIBED.load(Ordering::Acquire) {
            FREE.store(false, Ordering::Release);
            return;
        }
        if look {
            bind(base, &mut st, count, controls);
        }
        let on = jump_on(base, &st, count, controls);
        FREE.store(on && st.jump.is_some_and(|j| enabled(controls, j)), Ordering::Release);
        keep_made(base, &st, on);
    }
}

/// The rest of the update, the lock let go: the sources' values and the weapon keys.
///
/// # Safety
/// As [`locked`], without the lock.
pub(crate) unsafe fn unlocked(base: usize) {
    if !ready() || !AWAKE.load(Ordering::Acquire) {
        return;
    }
    let now = now_us();
    let fresh = now.saturating_sub(HELD_US.load(Ordering::Acquire)) <= FRESH_US;
    if MAP_ASKED.swap(false, Ordering::AcqRel) && fresh && MAP_READY.load(Ordering::Acquire) {
        // SAFETY: the known build's `.data`, and the function whose first bytes `prepare` checked: it
        // queues what is asked from another thread than its own.
        unsafe {
            if ((base + SCREENS) as *const u64).read_unaligned() != 0 {
                let open: extern "C" fn(u32, u32) -> i32 = std::mem::transmute(base + OPEN_SCREEN);
                let answer = open(joaat("map"), 0);
                tracing::info!(answer, "keyboard and mouse actions: the map asked for");
            }
        }
    }
    let taken = PRESSED.swap(0, Ordering::AcqRel) | HELD.load(Ordering::Acquire);
    let mut held = if fresh { taken } else { 0 };
    if fresh {
        let up = wheel().poll(now);
        held |= match (up, IN_WHEEL.load(Ordering::Acquire)) {
            (Some(true), false) => Action::PreviousWeapon.bit(),
            (Some(false), false) => Action::NextWeapon.bit(),
            (Some(true), true) => Action::PreviousItem.bit(),
            (Some(false), true) => Action::NextItem.bit(),
            (None, _) => 0,
        };
    } else {
        wheel().clear();
    }
    let key = WEAPON.swap(0, Ordering::AcqRel);
    if key != 0 && fresh && FREE.load(Ordering::Acquire) {
        // SAFETY: the caller's promise.
        unsafe { crate::weaponkeys::press(base, key) };
    }
    if !SUBSCRIBED.load(Ordering::Acquire) {
        return;
    }
    // SAFETY: the function whose first bytes `prepare` checked, on the title's own thread.
    let set: extern "C" fn(usize, *mut f32, u32, *const u32, f32) = unsafe { std::mem::transmute(base + KBM_SET_SOURCE) };
    let mut st = state();
    for action in ALL {
        let (i, down) = (action as usize, held & action.bit() != 0);
        let value = if down { 1.0f32 } else { 0.0 };
        if USES_BUTTON.load(Ordering::Acquire) & action.bit() != 0 && st.buttons[i] != value {
            let flags: u32 = if down { 7 } else { 0xb };
            let mut was = st.buttons[i];
            set(base + KBM_DEVICE, &mut was, action.button(), &flags, value);
            st.buttons[i] = value;
        }
        if USES_COMBO.load(Ordering::Acquire) & action.bit() != 0 && st.combos[i] != value {
            let flags: u32 = 3;
            let mut was = st.combos[i];
            set(base + KBM_DEVICE, &mut was, action.combo(), &flags, value);
            st.combos[i] = value;
        }
    }
}

/// The title listens to its keyboard and mouse device (number 0) beside the pad's, once there is
/// one; again if it stopped.
unsafe fn subscribe(base: usize) {
    // SAFETY: the known build's `.data`; the function was checked by `prepare` and does nothing
    // for a device already listened to.
    unsafe {
        let devices: [u8; 8] = std::array::from_fn(|n| ((base + SUB_SLOTS + n * 0x30 + 0x28) as *const u8).read_volatile());
        let pad = devices.iter().any(|d| (1..0x20).contains(d));
        if pad && devices.contains(&0) {
            if !SUBSCRIBED.swap(true, Ordering::AcqRel) {
                tracing::info!(?devices, "keyboard and mouse actions: the title listens to them");
            }
            return;
        }
        if SUBSCRIBED.swap(false, Ordering::AcqRel) {
            let mut st = state();
            st.buttons = [0.0; ACTIONS];
            st.combos = [0.0; ACTIONS];
        }
        if pad {
            let subscribe: extern "C" fn(u8) = std::mem::transmute(base + SUBSCRIBE);
            subscribe(0);
        }
    }
}

unsafe fn controls_table(base: usize) -> Option<(usize, u64)> {
    // SAFETY: the known build's `.data`.
    let (count, at) = unsafe {
        (
            ((base + CONTROLS_COUNT) as *const u32).read_unaligned() as usize,
            ((base + CONTROLS_COUNT + 4) as *const u64).read_unaligned(),
        )
    };
    (count != 0 && count < 60_000 && ptr_ok(at)).then_some((count, at))
}

unsafe fn enabled(controls: u64, i: usize) -> bool {
    // SAFETY: the caller's table has more than `i` controls.
    unsafe { ((controls + (i * CONTROL_SIZE) as u64 + CONTROL_FLAGS) as *const u8).read() & CONTROL_ENABLED != 0 }
}

unsafe fn mapping_on(mapping: u64) -> bool {
    // SAFETY: the caller's mapping.
    unsafe { ((mapping + 0x41) as *const u8).read() == 1 }
}

unsafe fn control_of(mapping: u64) -> usize {
    // SAFETY: the caller's mapping.
    usize::from(unsafe { ((mapping + 0x18) as *const u16).read_unaligned() })
}

/// A control's own mappings.
unsafe fn own_mappings(controls: u64, i: usize) -> Vec<u64> {
    let at = controls + (i * CONTROL_SIZE) as u64;
    // SAFETY: the caller's table; the list is checked before it is read.
    unsafe {
        let n = ((at + 4) as *const u32).read_unaligned() as u64;
        let list = ((at + 8) as *const u64).read_unaligned();
        if n == 0 || n > 16 || !ptr_ok(list) {
            return Vec::new();
        }
        (0..n).map(|k| ((list + k * 8) as *const u64).read_unaligned()).filter(|&m| ptr_ok(m)).collect()
    }
}

/// Every mapping listed under a pad's source in a table of `groups` of 16 records (as
/// `minigame::scan` has it), until `each` says stop.
unsafe fn pad_mappings(groups: usize, table: u64, mut each: impl FnMut(u64) -> bool) {
    if groups == 0 || groups >= 4096 || !ptr_ok(table) {
        return;
    }
    for record in 0..groups * 16 {
        let group = table + (record / 16 * 0x790) as u64;
        let slot = (record % 16) as u64;
        // SAFETY: the caller's table; lists and mappings are checked first.
        unsafe {
            if ((group + slot) as *const u8).read() >= 0x80 {
                continue;
            }
            let rec = group + 0x10 + slot * 0x78;
            if !PAD_SOURCES.contains(&(rec as *const u32).read_unaligned()) {
                continue;
            }
            for (len_at, list_at) in [(0x0c, 0x10), (0x1c, 0x20)] {
                let len = ((rec + len_at) as *const u32).read_unaligned() as u64;
                let list = ((rec + list_at) as *const u64).read_unaligned();
                if len == 0 || len > 256 || !ptr_ok(list) {
                    continue;
                }
                for q in 0..len {
                    let mapping = ((list + q * 8) as *const u64).read_unaligned();
                    if ptr_ok(mapping) && !each(mapping) {
                        return;
                    }
                }
            }
        }
    }
}

unsafe fn sources_table(base: usize) -> (usize, u64) {
    // SAFETY: the known build's `.data`.
    unsafe {
        (
            (((base + SOURCES) as *const u32).read_unaligned() & 0x0fff_ffff) as usize,
            ((base + SOURCES + 8) as *const u64).read_unaligned(),
        )
    }
}

type FindInsert = extern "C" fn(usize, *mut u8, *const u32) -> usize;
type Append = extern "C" fn(usize, usize, usize);
type Alloc = extern "C" fn(usize, usize) -> usize;

/// Where the title keeps the two lists of the mappings `source` moves.
unsafe fn lists_of(find: FindInsert, base: usize, source: u32) -> Option<u64> {
    let mut out = [0u8; 0x40];
    find(base + SOURCES, out.as_mut_ptr(), &source);
    let group = u64::from_le_bytes(out[0..8].try_into().ok()?);
    let i = u64::from(u32::from_le_bytes(out[0xc..0x10].try_into().ok()?));
    let record = group.checked_add((i >> 4) * 0x790 + (i & 0xf) * 0x78 + 0x10)?;
    // SAFETY: a record the title's own function gave, checked by its source.
    (ptr_ok(group) && ptr_ok(record) && unsafe { (record as *const u32).read_unaligned() } == source).then_some(record + 8)
}

/// Whether `mapping` is in `list`; true too for a list not as expected, so that nothing is added.
unsafe fn listed(list: u64, mapping: u64) -> bool {
    if !ptr_ok(list) {
        return true;
    }
    // SAFETY: a list of the title's, its pointer checked.
    unsafe {
        let len = ((list + 4) as *const u32).read_unaligned() as u64;
        let at = ((list + 8) as *const u64).read_unaligned();
        if len == 0 {
            return false;
        }
        len > 4096 || !ptr_ok(at) || (0..len).any(|q| ((at + q * 8) as *const u64).read_unaligned() == mapping)
    }
}

/// One source of a mapping: the source, the one held with it, how it is read.
type Entry = [u32; 3];

unsafe fn entries(set: u64) -> Option<Vec<Entry>> {
    if !ptr_ok(set) {
        return None;
    }
    // SAFETY: a set of sources of the title's, its pointers checked.
    unsafe {
        let capacity = (set as *const u32).read_unaligned();
        let count = ((set + 4) as *const u32).read_unaligned();
        let at = ((set + 8) as *const u64).read_unaligned();
        if count == 0 || count > 32 || capacity < count || !ptr_ok(at) {
            return None;
        }
        Some((0..u64::from(count)).map(|i| ((at + i * 12) as *const Entry).read_unaligned()).collect())
    }
}

/// A new set of sources in the title's memory (0: none).
unsafe fn new_set(alloc: Alloc, entries: &[Entry]) -> u64 {
    let set = alloc(8, 0x10 + entries.len() * 12) as u64;
    if set == 0 {
        return 0;
    }
    // SAFETY: memory just allocated for this.
    unsafe {
        (set as *mut u32).write_unaligned(entries.len() as u32);
        ((set + 4) as *mut u32).write_unaligned(entries.len() as u32);
        ((set + 8) as *mut u64).write_unaligned(set + 0x10);
        for (i, e) in entries.iter().enumerate() {
            ((set + 0x10 + i as u64 * 12) as *mut Entry).write_unaligned(*e);
        }
    }
    set
}

/// What the sources of a mapping of class `class` become for `action`: the new set, and the source
/// that was added to it. None: nothing to add.
fn with_key(class: u64, had: &[Entry], action: Action) -> Option<(Vec<Entry>, u32)> {
    let button = |e: &Entry| e[0] >= 0x3000 && !STICKS.contains(&e[0]);
    let mut new = had.to_vec();
    match class {
        CLASS_PLAIN => {
            let how = had.iter().find(|e| button(e)).map_or(0, |e| e[2]);
            new.push([action.button(), NO_SOURCE, how]);
            Some((new, action.button()))
        }
        // As many entries as before: the mapping keeps a stage for each. The key is held "with"
        // the pad's button instead.
        CLASS_STEPS | CLASS_THRESHOLD => {
            let mut changed = false;
            for e in new.iter_mut().filter(|e| button(e) && e[1] == NO_SOURCE) {
                e[1] = action.combo();
                changed = true;
            }
            changed.then(|| (new, action.combo()))
        }
        _ => None,
    }
}

/// Gives their key to the mappings of [`PATCHED`] that lack it, and makes those of [`CREATED`].
unsafe fn bind(base: usize, st: &mut State, count: usize, controls: u64) {
    // SAFETY: the functions `prepare` checked; the caller's promise for the tables.
    unsafe {
        let alloc: Alloc = std::mem::transmute(base + GAME_ALLOC);
        let find: FindInsert = std::mem::transmute(base + MAP_FIND_INSERT);
        let append: Append = std::mem::transmute(base + LIST_APPEND);

        // The table of sources can move as it grows: grown first, before it is gone through.
        if !st.sources_known {
            for source in ALL.iter().flat_map(|a| [a.button(), a.combo()]) {
                let mut out = [0u8; 0x40];
                find(base + SOURCES, out.as_mut_ptr(), &source);
            }
            st.sources_known = true;
        }

        let mut found: Vec<u64> = Vec::with_capacity(64);
        for &i in &st.wanted {
            for mapping in own_mappings(controls, i) {
                if !found.contains(&mapping) {
                    found.push(mapping);
                }
            }
        }
        let (groups, table) = sources_table(base);
        pad_mappings(groups, table, |mapping| {
            if st.wanted.binary_search(&control_of(mapping)).is_ok() && !found.contains(&mapping) {
                found.push(mapping);
            }
            true
        });

        for &mapping in &found {
            let control = control_of(mapping);
            if control >= count {
                continue;
            }
            let hash = control_hash(controls, control);
            let Some(&(_, action, name)) = PATCHED.iter().find(|p| p.0 == hash) else { continue };
            let set = ((mapping + 0x10) as *const u64).read_unaligned();
            if st.done.get(&mapping) == Some(&set) {
                continue;
            }
            let Some(had) = entries(set) else { continue };
            let class = (mapping as *const u64).read_unaligned().wrapping_sub(base as u64);
            if had.iter().any(|e| e[0] == action.button() || e[1] == action.combo()) {
                st.done.insert(mapping, set);
                continue;
            }
            let Some((new, source)) = with_key(class, &had, action) else { continue };
            let set = if class == CLASS_PLAIN {
                give_plain(alloc, mapping, had.len(), &new)
            } else {
                let set = new_set(alloc, &new);
                if set != 0 {
                    std::sync::atomic::fence(Ordering::Release);
                    ((mapping + 0x10) as *mut u64).write_volatile(set);
                }
                set
            };
            if set == 0 {
                continue;
            }
            let on = mapping_on(mapping);
            if on {
                list_as_the_pad(find, append, base, mapping, &had, source);
            }
            let uses = if class == CLASS_PLAIN { &USES_BUTTON } else { &USES_COMBO };
            uses.fetch_or(action.bit(), Ordering::AcqRel);
            BOUND.fetch_or(action.bit(), Ordering::AcqRel);
            st.done.insert(mapping, set);
            if !st.named.contains(&hash) {
                st.named.push(hash);
                tracing::info!(action = name, on, sources = had.len(), "keyboard and mouse actions: key given");
            }
        }
        make(base, st, count, controls, &found, alloc);
    }
}

/// A plain mapping has a state for each source: both grow, the states first, so that there are
/// never more sources than states. The set given, or 0.
unsafe fn give_plain(alloc: Alloc, mapping: u64, had: usize, new: &[Entry]) -> u64 {
    // SAFETY: a plain mapping of the title's under its lock, every pointer checked.
    unsafe {
        let results = ((mapping + 0x2c) as *const u32).read_unaligned() as usize;
        let states = ((mapping + 0x4c) as *const u32).read_unaligned() as usize;
        let states_at = ((mapping + 0x50) as *const u64).read_unaligned();
        let owner = ((mapping + 0x08) as *const u64).read_unaligned();
        if states != had || results != had || !ptr_ok(states_at) || !ptr_ok(owner) {
            return 0;
        }
        let first = u64::from(((owner + 0x10) as *const u32).read_unaligned());
        let grown = alloc(8, new.len() * 8) as u64;
        let set = new_set(alloc, new);
        if grown == 0 || set == 0 {
            return 0;
        }
        std::ptr::copy_nonoverlapping(states_at as *const u8, grown as *mut u8, had * 8);
        ((grown + had as u64 * 8) as *mut u64).write_unaligned(first);
        std::sync::atomic::fence(Ordering::Release);
        ((mapping + 0x50) as *mut u64).write_volatile(grown);
        ((mapping + 0x48) as *mut u32).write_volatile(new.len() as u32);
        ((mapping + 0x4c) as *mut u32).write_volatile(new.len() as u32);
        std::sync::atomic::fence(Ordering::Release);
        ((mapping + 0x10) as *mut u64).write_volatile(set);
        set
    }
}

/// A mapping already on is in the lists of its pad's sources: in `source`'s too now. (The title
/// does it for one it switches on later.)
unsafe fn list_as_the_pad(find: FindInsert, append: Append, base: usize, mapping: u64, had: &[Entry], source: u32) {
    // SAFETY: the caller's functions and mapping.
    unsafe {
        let Some(mine) = lists_of(find, base, source) else { return };
        for entry in had.iter().filter(|e| PAD_SOURCES.contains(&e[0])) {
            let Some(pad) = lists_of(find, base, entry[0]) else { continue };
            for list in [0, 0x10] {
                if listed(pad + list, mapping) && ptr_ok(pad + list) && !listed(mine + list, mapping) {
                    append(mine as usize, (mine + list) as usize, mapping as usize);
                }
            }
        }
    }
}

/// Makes the mappings of [`CREATED`], once, in the jump's context.
unsafe fn make(base: usize, st: &mut State, count: usize, controls: u64, found: &[u64], alloc: Alloc) {
    let Some(jump) = st.jump.filter(|_| st.made.len() < CREATED.len()) else { return };
    // SAFETY: the caller's tables and mappings.
    unsafe {
        let owner_of = |m: u64| ((m + 0x08) as *const u64).read_unaligned();
        let of_jump = || found.iter().copied().filter(|&m| control_of(m) == jump && ptr_ok(owner_of(m)));
        let Some(anchor) = of_jump().find(|&m| mapping_on(m)).or_else(|| of_jump().next()) else { return };
        let stamp = ((anchor + 0x1a) as *const u8).read();
        let ctor: extern "C" fn(usize, usize, *const u8) -> usize = std::mem::transmute(base + MAPPING_CTOR);
        for (hash, action, name) in CREATED {
            if st.made.iter().any(|m| m.action == action) {
                continue;
            }
            let Some(control) = (0..count).find(|&i| control_hash(controls, i) == hash) else { continue };
            // (With a mapping of its own the title would do it already.)
            if ((controls + (control * CONTROL_SIZE) as u64 + 4) as *const u32).read_unaligned() != 0 {
                continue;
            }
            let set = new_set(alloc, &[[action.button(), NO_SOURCE, 0]]);
            if set == 0 {
                continue;
            }
            let id = [control as u8, (control >> 8) as u8, stamp, 0];
            let mapping = ctor(owner_of(anchor) as usize, set as usize, id.as_ptr()) as u64;
            if ptr_ok(mapping) {
                USES_BUTTON.fetch_or(action.bit(), Ordering::AcqRel);
                BOUND.fetch_or(action.bit(), Ordering::AcqRel);
                st.made.push(Made { action, mapping });
                tracing::info!(action = name, control, "keyboard and mouse actions: mapping made");
            }
        }
    }
}

/// Whether the title listens to the jump now.
unsafe fn jump_on(base: usize, st: &State, count: usize, controls: u64) -> bool {
    let Some(jump) = st.jump.filter(|&j| j < count) else { return false };
    // SAFETY: the caller's tables.
    unsafe {
        if own_mappings(controls, jump).into_iter().any(|m| mapping_on(m)) {
            return true;
        }
        let (groups, table) = sources_table(base);
        let mut on = false;
        pad_mappings(groups, table, |m| {
            on = control_of(m) == jump && mapping_on(m);
            !on
        });
        on
    }
}

/// The mappings made are on while the jump's is, and in their source's list then.
unsafe fn keep_made(base: usize, st: &State, on: bool) {
    // SAFETY: the functions `prepare` checked, on mappings made by `make`.
    unsafe {
        let set_active: extern "C" fn(usize, u8) = std::mem::transmute(base + MAPPING_SET_ACTIVE);
        let find: FindInsert = std::mem::transmute(base + MAP_FIND_INSERT);
        let append: Append = std::mem::transmute(base + LIST_APPEND);
        for made in &st.made {
            if mapping_on(made.mapping) != on {
                set_active(made.mapping as usize, u8::from(on));
            }
            if on
                && let Some(lists) = lists_of(find, base, made.action.button())
                && !listed(lists, made.mapping)
            {
                append(lists as usize, lists as usize, made.mapping as usize);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_are_the_titles() {
        for (name, hash) in [
            ("INPUT_NEXT_WEAPON", 0xfd0f_0c2c),
            ("INPUT_PREV_WEAPON", 0xcc10_75a7),
            ("INPUT_JUMP", 0xd9d0_e1c0),
            ("INPUT_HUD_QUICK_SELECT_NEXT_ITEM", 0x1dfc_62af),
            ("INPUT_HUD_QUICK_SELECT_PREV_ITEM", 0x038a_c8cf),
            ("INPUT_VEH_HEADLIGHT_NEXT", 0xde54_e22b),
            ("INPUT_QUICK_THROW_AIM", 0x2bec_bdec),
            ("INPUT_DETONATE", 0x7384_6677),
            ("INPUT_SCOPED_DETONATE", 0xf2b5_002a),
            ("INPUT_SWITCH_SHOULDER", 0x827e_9ee8),
            ("map", 0x8646_b488),
            ("INPUT_DIVE", 0x0605_2d11),
            ("INPUT_VEH_CAR_AIM", 0x6777_b840),
            ("INPUT_VEH_BOAT_AIM", 0x92f5_f01e),
        ] {
            assert_eq!(joaat(name), hash, "{name}");
        }
    }

    #[test]
    fn each_action_has_its_place_and_its_sources() {
        for (i, a) in ALL.into_iter().enumerate() {
            assert_eq!(a as usize, i);
            assert!(a.button() < 0x1040, "never the cursor's buttons");
        }
    }

    #[test]
    fn a_notch_is_one_press_with_a_gap_after_it() {
        let mut w = Wheel::default();
        w.scroll(-240);
        assert_eq!(w.poll(0), Some(false));
        assert_eq!(w.poll(99_999), Some(false));
        assert_eq!(w.poll(100_000), None);
        assert_eq!(w.poll(159_999), None);
        assert_eq!(w.poll(160_000), Some(false));
        assert_eq!(w.poll(500_000), None, "a long frame still sees the button up");
        assert_eq!(w.poll(500_001), None, "and there is no third notch");
    }

    #[test]
    fn a_fine_wheel_adds_up_and_the_other_way_starts_again() {
        let mut w = Wheel::default();
        for _ in 0..3 {
            w.scroll(30);
        }
        assert_eq!(w.poll(0), None);
        w.scroll(-30);
        w.scroll(-90);
        assert_eq!(w.poll(0), Some(false), "down: the 90 up are forgotten");
        let mut w = Wheel::default();
        w.scroll(120 * 50);
        assert_eq!(w.waiting.len(), WHEEL_MOST);
        w.scroll(-120);
        assert_eq!(w.waiting, [false]);
    }

    #[test]
    fn a_plain_mapping_gets_the_key_beside_its_button_and_a_stepped_one_with_it() {
        let had = [[0x3012, NO_SOURCE, 9], [0x3007, NO_SOURCE, 4]];
        let (new, source) = with_key(CLASS_PLAIN, &had, Action::Dive).unwrap();
        assert_eq!((new[..2].to_vec(), new[2], source), (had.to_vec(), [0x1027, NO_SOURCE, 4], 0x1027));
        for class in [CLASS_STEPS, CLASS_THRESHOLD] {
            let (new, source) = with_key(class, &had, Action::VehicleAim).unwrap();
            assert_eq!((new, source), (vec![had[0], [0x3007, 0x2208, 4]], 0x2208), "the stick is left");
            assert!(with_key(class, &[[0x3007, 0x300a, 0]], Action::VehicleAim).is_none(), "two buttons already");
        }
        assert!(with_key(0x1234, &had, Action::Dive).is_none(), "a class not known");
    }

    #[test]
    fn sets_are_read_as_written_and_nothing_strange_is() {
        #[repr(align(8))]
        struct Memory([u8; 256]);
        static MEMORY: Mutex<Memory> = Mutex::new(Memory([0; 256]));
        extern "C" fn alloc(_: usize, _: usize) -> usize {
            MEMORY.lock().unwrap().0.as_mut_ptr() as usize
        }
        let set = [[0x3007, NO_SOURCE, 4], [0x1020, NO_SOURCE, 4]];
        // SAFETY: the memory above.
        unsafe {
            let at = new_set(alloc, &set);
            assert_eq!(entries(at).as_deref(), Some(&set[..]));
            (at as *mut u32).write(1);
            assert_eq!(entries(at), None, "more sources than room");
            assert_eq!(entries(0), None);
            assert!(listed(0, 5), "never added to a list not as expected");
        }
    }
}
