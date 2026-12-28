//! The mouse in the title's menus (build 1.0.2.1; RVAs from the preferred base `0x140000000`): the
//! item under the cursor is selected, a left click presses A, a right click B, the wheel the
//! D-pad's up and down, the side buttons LB and RB. The world map has its own (`crate::mapmouse`).
//!
//! From Darner (GPL-3.0, TrustNo1) by way of Tequila (`crates/larp-hle/src/mouselook.rs` and
//! `modules/gameinput/menumouse.rs`, GPL-3.0-or-later, recompdev and Xmarc).
//!
//! The mouse is let go only once it moves in a menu, so that a player on a pad sees no cursor, and
//! `gameinput::mouse` takes it back in play. `LARP_MENU_MOUSE=0` turns this off.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use larp_loader::callhook::{self, Regs};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

/// The update of the title's pages, each frame, on the thread that opens and moves them (Tequila
/// looks where a layer of screens opens, `0x22bf310`, which is once, before the mouse moves in it).
const PAGES_UPDATE: usize = 0x00ca_b350;
const PAGES_UPDATE_PROLOGUE: [u8; 9] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x48, 0x89, 0xce];
/// The pages by their keys: groups of 16, a mark for each of a group's places first.
const PAGES: usize = 0x074e_2c58;
const PAGES_LOCK: usize = PAGES + 0x1420;
/// The key of the settings' page: joaat("settings_menu_scene").
const SETTINGS_PAGE: u32 = 0x2e95_ba1e;
/// The settings' page is open, as last looked at while the title is paused.
static SETTINGS_OPEN: AtomicBool = AtomicBool::new(false);
const LOCK: usize = 0x4b40;
const UNLOCK: usize = 0x04d9_dab0;
const LOCK_CHECK: [u8; 12] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28];
const UNLOCK_CHECK: [u8; 10] = [0x48, 0x8b, 0x01, 0xff, 0x49, 0x10, 0x75, 0x2a, 0x49, 0xb8];
/// The controller of a page that has layers of screens, by its table of functions.
const LAYERS_VTABLE: usize = 0x0619_e180;
const FWUI_GET_BOUNDS: usize = 0x0108_abf0;
const FWUI_GET_BOUNDS_PROLOGUE: [u8; 8] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x40, 0x48];
const FWUI_IS_FOCUSABLE_1: usize = 0x0232_f250;
const FWUI_IS_FOCUSABLE_1_PROLOGUE: [u8; 8] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x48, 0x8d];
const FWUI_IS_FOCUSABLE_2: usize = 0x02a2_95f0;
const FWUI_IS_FOCUSABLE_2_PROLOGUE: [u8; 8] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x48, 0x8d];
const FWUI_DYN_LIST_WIDGET: usize = 0x008e_84e0;
const FWUI_DYN_LIST_WIDGET_PROLOGUE: [u8; 8] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x48, 0x8d];
const FWUI_LIST_ITEM_ID0: usize = 0x02a2_bc50;
const FWUI_LIST_ITEM_ID0_PROLOGUE: [u8; 8] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x89, 0xd6];
/// Whether a widget can be selected: what the title asks of each of a group's as the stick moves.
const FWUI_SELECTABLE: usize = 0x00c8_0b90;
const FWUI_SELECTABLE_PROLOGUE: [u8; 10] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30, 0x48, 0x89, 0xce];
/// Where a widget is in its group, as the stick's selection (`0x232ed00`) asks it: place, part and
/// the two ids of a [`HitTarget`].
const FWUI_PLACE_IN_GROUP: usize = 0x02a2_94d0;
const FWUI_PLACE_IN_GROUP_PROLOGUE: [u8; 13] = [0x48, 0x8b, 0x01, 0x48, 0x8b, 0x80, 0xd0, 0x02, 0x00, 0x00, 0x48, 0xff, 0xe0];
/// The root a focus node's widget is under, by its holder, and the widget a node has selected (a
/// count and ids kept by the node), as the title compares it before it selects another.
const FWUI_ROOT_OF: usize = 0x0160_1b90;
const FWUI_ROOT_OF_PROLOGUE: [u8; 5] = [0x48, 0x83, 0xec, 0x28, 0xe8];
const FWUI_SELECTED: usize = 0x01a3_f1e0;
const FWUI_SELECTED_PROLOGUE: [u8; 16] =
    [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x48, 0x8d, 0x7c, 0x24, 0x20, 0x4c, 0x89, 0xc6, 0x49, 0x89];
const FWUI_CTRL_PROCESS_FOCUS: usize = 0x0232_e580;
const FWUI_CTRL_PROCESS_FOCUS_PROLOGUE: [u8; 8] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57];
const FWUI_CTRL_SET_TARGET: usize = 0x0232_f300;
const FWUI_CTRL_SET_TARGET_PROLOGUE: [u8; 8] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54];
const FWUI_MGR_PROCESS_FOCUS: usize = 0x02a2_8670;
const FWUI_MGR_PROCESS_FOCUS_PROLOGUE: [u8; 8] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53];
const FWUI_MGR_SET_TARGET: usize = 0x02a2_8820;
const FWUI_MGR_SET_TARGET_PROLOGUE: [u8; 8] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57];
/// Tells a focus node that a child of its has the focus; goes on to the top by itself.
const FWUI_CTRL_CHILD_FOCUSED: usize = 0x0232_e720;
const FWUI_CTRL_CHILD_FOCUSED_PROLOGUE: [u8; 30] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x48, 0x48, 0x89, 0xd7, 0x48, 0x89,
    0xce, 0x0f, 0xb7, 0x56, 0x68, 0x48, 0x8b, 0x49, 0x60,
];
const FWUI_MGR_CHILD_FOCUSED: usize = 0x02a2_8a30;
const FWUI_MGR_CHILD_FOCUSED_PROLOGUE: [u8; 30] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x48, 0x48, 0x89, 0xd7, 0x48, 0x89,
    0xce, 0x0f, 0xb7, 0x56, 0x60, 0x48, 0x8b, 0x49, 0x58,
];
/// The child of a focus node that has the focus, if any.
const FWUI_CTRL_FOCUSED_CHILD: usize = 0x01a3_f180;
const FWUI_CTRL_FOCUSED_CHILD_PROLOGUE: [u8; 14] =
    [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x48, 0x89, 0xce, 0x48, 0x8b, 0x49, 0x30, 0xe8];
const FWUI_MGR_FOCUSED_CHILD: usize = 0x02a2_7e70;
const FWUI_MGR_FOCUSED_CHILD_PROLOGUE: [u8; 14] = FWUI_CTRL_FOCUSED_CHILD_PROLOGUE;

/// How long a click's button is pressed.
const PULSE: Duration = Duration::from_millis(80);
/// A wheel notch: pressed this long, then let go this long.
const WHEEL_PULSE: Duration = Duration::from_millis(70);
const WHEEL_GAP: Duration = Duration::from_millis(40);
const WHEEL_MOST: i32 = 16;
/// What the poll last said counts this long: with a pad in use it does not speak.
const FRESH_US: u64 = 250_000;

/// The image, once hooked (0: not).
static BASE: AtomicUsize = AtomicUsize::new(0);
/// A menu shows, and when the poll last said so (µs since [`START`]).
static SHOWN: AtomicBool = AtomicBool::new(false);
static SHOWN_US: AtomicU64 = AtomicU64::new(0);
static START: LazyLock<Instant> = LazyLock::new(Instant::now);
/// The cursor, as a share of the window's client area.
static CURSOR: [AtomicU32; 2] = [const { AtomicU32::new(0x3f00_0000) }; 2];
/// How many more times a menu looks for what the cursor moved onto: a list still moving under it
/// has it a few frames later.
static LOOKS: AtomicU32 = AtomicU32::new(0);
const LOOKS_A_MOVE: u32 = 8;

/// What the mouse presses in a menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Press {
    Confirm,
    Back,
    Left,
    Right,
    Up,
    Down,
}

/// Its buttons, as [`Ui`] keeps them: what each presses, and its virtual key.
const BUTTONS: [(Press, i32); 4] = [(Press::Confirm, 1), (Press::Back, 2), (Press::Left, 5), (Press::Right, 6)];

#[derive(Debug)]
struct Ui {
    down: [bool; 4],
    /// When each was last pressed.
    since: [Option<Instant>; 4],
    /// Notches not yet pressed (up positive), and what is left of one.
    steps: i32,
    rest: i32,
    now: Option<(bool, Instant)>,
    free_at: Option<Instant>,
}

impl Ui {
    const NEW: Ui = Ui { down: [false; 4], since: [None; 4], steps: 0, rest: 0, now: None, free_at: None };

    fn button(&mut self, i: usize, down: bool, now: Instant) {
        self.down[i] = down;
        if down {
            self.since[i] = Some(now);
        }
    }

    fn wheel(&mut self, delta: i32) {
        if delta != 0 && self.steps != 0 && (delta > 0) != (self.steps > 0) {
            self.steps = 0;
        }
        self.rest += delta;
        self.steps = (self.steps + self.rest / 120).clamp(-WHEEL_MOST, WHEEL_MOST);
        self.rest %= 120;
    }

    /// What is pressed at `now`; `held`: the buttons really down (a release over another window is
    /// never told).
    fn poll(&mut self, now: Instant, held: [bool; 4]) -> Vec<Press> {
        let mut out = Vec::new();
        for (i, (press, _)) in BUTTONS.into_iter().enumerate() {
            self.down[i] &= held[i];
            if self.down[i] || self.since[i].is_some_and(|at| now.duration_since(at) < PULSE) {
                out.push(press);
            }
        }
        if self.now.is_some_and(|(_, since)| now.duration_since(since) >= WHEEL_PULSE) {
            self.now = None;
            self.free_at = Some(now + WHEEL_GAP);
        }
        if self.now.is_none() && self.steps != 0 && self.free_at.is_none_or(|at| now >= at) {
            let up = self.steps > 0;
            self.steps -= self.steps.signum();
            self.now = Some((up, now));
        }
        if let Some((up, _)) = self.now {
            out.push(if up { Press::Up } else { Press::Down });
        }
        out
    }
}

static UI: Mutex<Ui> = Mutex::new(Ui::NEW);

fn ui() -> MutexGuard<'static, Ui> {
    UI.lock().unwrap_or_else(|e| e.into_inner())
}

fn now_us() -> u64 {
    START.elapsed().as_micros() as u64 + 1
}

fn ptr_ok(at: u64) -> bool {
    at >= 0x1_0000 && (at >> 47) == 0 && (at & 3) == 0
}

/// The mouse is a menu's now, as the poll last said, or looked at here when it did not speak.
pub(crate) fn shown() -> bool {
    if now_us().saturating_sub(SHOWN_US.load(Ordering::Acquire)) <= FRESH_US {
        return SHOWN.load(Ordering::Acquire);
    }
    look()
}

fn look() -> bool {
    let base = BASE.load(Ordering::Acquire);
    base != 0
        && !crate::settings::is_open()
        && !crate::profiles::screen::shown()
        && !crate::mapmouse::is_map_active()
        // SAFETY: `BASE` is set only for the known build's image.
        && unsafe { crate::mousehook::menu_shown(base, SETTINGS_OPEN.load(Ordering::Acquire)) }
}

/// The input poll's look at the menus: what the mouse presses there.
pub(crate) fn poll() -> Vec<Press> {
    let on = look();
    if SHOWN.swap(on, Ordering::AcqRel) != on {
        // A button held across the change is a click in neither.
        *ui() = Ui::NEW;
        LOOKS.store(0, Ordering::Release);
    }
    SHOWN_US.store(now_us(), Ordering::Release);
    if !on {
        return Vec::new();
    }
    // SAFETY: plain key state queries.
    let held = BUTTONS.map(|(_, vk)| unsafe { GetAsyncKeyState(vk) } < 0);
    ui().poll(Instant::now(), held)
}

/// A message of the window's while a menu shows and the mouse is let go: true if it was the menu's.
pub(crate) fn on_message(hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> bool {
    let now = Instant::now();
    let point = || {
        let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: a window of this process and a rectangle to fill.
        if unsafe { wm::GetClientRect(hwnd, &mut rc) } == 0 || rc.right <= 0 || rc.bottom <= 0 {
            return;
        }
        let (x, y) = (f32::from(lparam as i16), f32::from((lparam >> 16) as i16));
        let mut moved = false;
        for (kept, at) in CURSOR.iter().zip([x / rc.right as f32, y / rc.bottom as f32]) {
            let bits = at.clamp(0.0, 1.0).to_bits();
            moved |= kept.swap(bits, Ordering::Relaxed) != bits;
        }
        if moved {
            LOOKS.store(LOOKS_A_MOVE, Ordering::Release);
        }
    };
    let side = if (wparam >> 16) as u16 == 2 { 3 } else { 2 };
    match message {
        wm::WM_MOUSEMOVE => point(),
        wm::WM_LBUTTONDOWN | wm::WM_LBUTTONDBLCLK => {
            point();
            ui().button(0, true, now);
        }
        wm::WM_LBUTTONUP => ui().button(0, false, now),
        wm::WM_RBUTTONDOWN | wm::WM_RBUTTONDBLCLK => ui().button(1, true, now),
        wm::WM_RBUTTONUP => ui().button(1, false, now),
        wm::WM_XBUTTONDOWN | wm::WM_XBUTTONDBLCLK => ui().button(side, true, now),
        wm::WM_XBUTTONUP => ui().button(side, false, now),
        wm::WM_MOUSEWHEEL => ui().wheel(i32::from((wparam >> 16) as u16 as i16)),
        _ => return false,
    }
    true
}

// ---- What is under the cursor (the title's own thread) ----

#[repr(C, align(16))]
struct Vec4([f32; 4]);

#[repr(C)]
struct HitTarget {
    widget: u64,
    slot_idx: i32,
    sub_idx: i32,
    item_id0: i32,
    item_id1: i32,
}

impl HitTarget {
    fn widget(widget: u64) -> Self {
        Self { widget, slot_idx: -1, sub_idx: -1, item_id0: -1, item_id1: -1 }
    }
}

unsafe fn widget_from_holder(holder: u64) -> Option<u64> {
    if !ptr_ok(holder) {
        return None;
    }
    // SAFETY: a widget holder (`0x14530dc70` reads `+0x10`).
    let w = unsafe { ((holder + 0x10) as *const u64).read_unaligned() };
    ptr_ok(w).then_some(w)
}

unsafe fn widget_visible(w: u64) -> bool {
    if !ptr_ok(w) {
        return false;
    }
    // SAFETY: an `fwuiWidget`; as `0x14530e200` reads its visibility.
    unsafe {
        ptr_ok((w as *const u64).read_unaligned())
            && ((w + 0x148) as *const u32).read_unaligned() & 0x400 == 0
            && ((w + 0x153) as *const u8).read() == 1
            && ((w + 0x155) as *const u8).read() == 1
    }
}

unsafe fn focus_input_active(node: u64) -> bool {
    // SAFETY: checked pointers; as `0x14232f2f0`.
    unsafe {
        ptr_ok(node) && {
            let p = ((node + 0x48) as *const u64).read_unaligned();
            ptr_ok(p) && ((p + 0x20) as *const u8).read() != 0
        }
    }
}

unsafe fn top_root_widget(mut w: u64) -> u64 {
    for _ in 0..16 {
        // SAFETY: checked pointers; the parent at `+0x70`.
        let parent = unsafe { ((w + 0x70) as *const u64).read_unaligned() };
        if !ptr_ok(parent) || parent == w {
            break;
        }
        w = parent;
    }
    w
}

unsafe fn widget_bounds(base: usize, w: u64) -> Option<[f32; 4]> {
    let mut rect = Vec4([0.0; 4]);
    // SAFETY: a live widget; the prologue checked.
    unsafe {
        let get: unsafe extern "C" fn(u64, *mut [f32; 4]) = std::mem::transmute(base + FWUI_GET_BOUNDS);
        get(w, &mut rect.0);
    }
    (rect.0.iter().all(|v| v.is_finite()) && rect.0[2] > 1e-4 && rect.0[3] > 1e-4).then_some(rect.0)
}

/// The area of `rect` (x, y, w, h) if it holds the point.
fn rect_area_at(rect: [f32; 4], px: f32, py: f32) -> Option<f32> {
    let [x, y, w, h] = rect;
    const EPS: f32 = 0.001;
    (w > 0.0 && h > 0.0 && px >= x - EPS && px <= x + w + EPS && py >= y - EPS && py <= y + h + EPS)
        .then_some(w * h)
}

#[derive(Clone, Copy)]
enum Hover {
    /// A focus controller's (`mgr == false`) or a focus manager's widget.
    Widget { mgr: bool, root: u64, widget: u64 },
    /// An item of a list.
    ListItem { mgr: bool, list: u64, id0: i32 },
    /// A button of a plain group: the pause menu's pages.
    Button { mgr: bool, node: u64, group: u64, button: u64 },
}

/// The smallest under the cursor wins.
fn consider(best: &mut Option<(f32, Hover)>, area: f32, hover: Hover) {
    if area > 0.0 && best.is_none_or(|(a, _)| area < a) {
        *best = Some((area, hover));
    }
}

/// Highlight background vtable present as a direct child of selectable Pause and
/// Settings list rows on build `1.0.2.1` (Settings group headers and separators
/// omit it; focusing a header snaps list selection back to item 0).
const ROW_HIGHLIGHT_VTABLE: u64 = 0x061a_0f90;

/// Whether `r` lies entirely inside `clip` (with a 2 px tolerance); no clip = yes.
/// Prevents hovering a partially scrolled row at a list's edge from causing the
/// game to auto-scroll and oscillate between two rows under a still cursor.
fn rect_inside(r: [f32; 4], clip: Option<[f32; 4]>) -> bool {
    let Some([cx, cy, cw, ch]) = clip else { return true };
    let [x, y, w, h] = r;
    const SLACK: f32 = 2.0;
    x >= cx - SLACK && y >= cy - SLACK && x + w <= cx + cw + SLACK && y + h <= cy + ch + SLACK
}

unsafe fn row_has_highlight(base: usize, row: u64) -> bool {
    if !ptr_ok(row) {
        return false;
    }
    let target = (base as u64).wrapping_add(ROW_HIGHLIGHT_VTABLE);
    // SAFETY: live widget checked with `ptr_ok`; child count/array at +0x16c/+0x170.
    unsafe {
        let count = ((row + 0x16c) as *const i32).read_unaligned();
        let children = ((row + 0x170) as *const u64).read_unaligned();
        if !(1..=64).contains(&count) || !ptr_ok(children) {
            return false;
        }
        for i in 0..count as usize {
            let child = ((children + (i * 8) as u64) as *const u64).read_unaligned();
            if ptr_ok(child) && (child as *const u64).read_unaligned() == target {
                return true;
            }
        }
        false
    }
}

unsafe fn hovered_list_item(
    base: usize,
    root: u64,
    px: f32,
    py: f32,
    depth: usize,
    clip: Option<[f32; 4]>,
) -> Option<(i32, f32)> {
    // SAFETY: live widgets; the prologues checked.
    unsafe {
        if depth > 5 || !widget_visible(root) {
            return None;
        }
        let count = ((root + 0x16c) as *const i32).read_unaligned();
        let children = ((root + 0x170) as *const u64).read_unaligned();
        if !(1..=512).contains(&count) || !ptr_ok(children) {
            return None;
        }
        let dyn_list: unsafe extern "C" fn(u64) -> u64 = std::mem::transmute(base + FWUI_DYN_LIST_WIDGET);
        let item_id0: unsafe extern "C" fn(u64, i32) -> i32 = std::mem::transmute(base + FWUI_LIST_ITEM_ID0);
        let is_list = dyn_list(root) != 0;
        // Only filter out non-highlight rows (Settings headers/separators) when the
        // list actually uses the selectable highlight child vtable; other lists keep
        // normal fallback hover behavior.
        let filter_highlight = is_list
            && (0..count as usize).any(|i| {
                let c = ((children + (i * 8) as u64) as *const u64).read_unaligned();
                widget_visible(c) && row_has_highlight(base, c)
            });
        let mut best: Option<(i32, f32)> = None;
        for i in 0..count as usize {
            let child = ((children + (i * 8) as u64) as *const u64).read_unaligned();
            if !widget_visible(child) {
                continue;
            }
            if let Some((id, area)) = hovered_list_item(base, child, px, py, depth + 1, clip)
                && best.is_none_or(|(_, a)| area < a)
            {
                best = Some((id, area));
            }
            if is_list
                && (!filter_highlight || row_has_highlight(base, child))
                && let Some(bounds) = widget_bounds(base, child)
                && rect_inside(bounds, clip)
                && let Some(area) = rect_area_at(bounds, px, py)
                && best.is_none_or(|(_, a)| area < a)
            {
                let id = item_id0(root, i as i32);
                if id != -1 {
                    best = Some((id, area));
                }
            }
        }
        best
    }
}

/// The button of a plain group (no list) under the point, and its area.
unsafe fn hovered_button(base: usize, group: u64, px: f32, py: f32, clip: Option<[f32; 4]>) -> Option<(u64, f32)> {
    // SAFETY: a live, visible widget; the functions checked.
    unsafe {
        let count = ((group + 0x16c) as *const i32).read_unaligned();
        let children = ((group + 0x170) as *const u64).read_unaligned();
        if !(1..=512).contains(&count) || !ptr_ok(children) {
            return None;
        }
        let dyn_list: unsafe extern "C" fn(u64) -> u64 = std::mem::transmute(base + FWUI_DYN_LIST_WIDGET);
        let selectable: unsafe extern "C" fn(u64) -> u8 = std::mem::transmute(base + FWUI_SELECTABLE);
        if dyn_list(group) != 0 {
            return None;
        }
        (0..count as u64)
            .filter_map(|i| {
                let button = ((children + i * 8) as *const u64).read_unaligned();
                if !widget_visible(button) || selectable(button) == 0 {
                    return None;
                }
                let bounds = widget_bounds(base, button).filter(|b| rect_inside(*b, clip))?;
                rect_area_at(bounds, px, py).map(|area| (button, area))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
}

/// Walks a focus controller's (`mgr == false`) or a sibling focus
/// manager's tree for what is under the cursor; their layouts differ by a
/// few offsets.
#[allow(clippy::too_many_arguments)]
unsafe fn walk_focus(
    base: usize,
    mgr: bool,
    root: u64,
    node: u64,
    px: f32,
    py: f32,
    depth: usize,
    best: &mut Option<(f32, Hover)>,
) {
    let (children_at, count_at, list_at, focusable) =
        if mgr { (0x58, 0x60, 0x198, base + FWUI_IS_FOCUSABLE_2) } else { (0x60, 0x68, 0x1a8, base + FWUI_IS_FOCUSABLE_1) };
    // SAFETY: live focus nodes (checked as they are reached); prologues checked.
    unsafe {
        if depth > 6 || !focus_input_active(node) {
            return;
        }
        // Asked of a node's widget, as the title does, never of the node.
        let focusable: unsafe extern "C" fn(u64) -> u8 = std::mem::transmute(focusable);
        let count = ((node + count_at) as *const u16).read_unaligned() as usize;
        let children = ((node + children_at) as *const u64).read_unaligned();
        if (1..=256).contains(&count) && ptr_ok(children) {
            for i in 0..count {
                let child = ((children + (i * 8) as u64) as *const u64).read_unaligned();
                if !focus_input_active(child) {
                    continue;
                }
                let Some(w) = widget_from_holder(((child + 0x30) as *const u64).read_unaligned()) else { continue };
                if !widget_visible(w) {
                    continue;
                }
                let sub = ((child + count_at) as *const u16).read_unaligned();
                if sub > 0 {
                    walk_focus(base, mgr, root, child, px, py, depth + 1, best);
                }
                if focusable(w) == 0 {
                    continue;
                }
                if ((child + list_at) as *const u32).read_unaligned() != 0 {
                    let clip = widget_bounds(base, w);
                    if let Some((id0, area)) = hovered_list_item(base, w, px, py, 0, clip) {
                        consider(best, area, Hover::ListItem { mgr, list: child, id0 });
                    } else if let Some((button, area)) = hovered_button(base, w, px, py, clip) {
                        consider(best, area, Hover::Button { mgr, node: child, group: w, button });
                    }
                } else if sub == 0
                    && let Some(bounds) = widget_bounds(base, w)
                    && let Some(area) = rect_area_at(bounds, px, py)
                {
                    consider(best, area, Hover::Widget { mgr, root, widget: w });
                }
            }
        } else if ((node + list_at) as *const u32).read_unaligned() != 0
            && let Some(w) = widget_from_holder(((node + 0x30) as *const u64).read_unaligned())
            && widget_visible(w)
            && focusable(w) != 0
        {
            let clip = widget_bounds(base, w);
            if let Some((id0, area)) = hovered_list_item(base, w, px, py, 0, clip) {
                consider(best, area, Hover::ListItem { mgr, list: node, id0 });
            } else if let Some((button, area)) = hovered_button(base, w, px, py, clip) {
                consider(best, area, Hover::Button { mgr, node, group: w, button });
            }
        }
    }
}

/// The widget `node` has selected, if any (0).
///
/// # Safety
/// A live focus node of the kind `mgr` says, on the thread of the title's interface, the functions
/// checked.
unsafe fn selected(base: usize, mgr: bool, node: u64) -> u64 {
    let at = node + if mgr { 0x70 } else { 0x78 };
    // SAFETY: the caller's promise; as `0x14232f300` and `0x142a28820` read it.
    unsafe {
        let root_of: unsafe extern "C" fn(u64) -> u64 = std::mem::transmute(base + FWUI_ROOT_OF);
        let selected: unsafe extern "C" fn(u64, u64, u64) -> u64 = std::mem::transmute(base + FWUI_SELECTED);
        let root = root_of(((node + 0x30) as *const u64).read_unaligned());
        selected((at as *const u64).read_unaligned(), ((at + 8) as *const u64).read_unaligned(), root)
    }
}

/// The groups above `node` learn that it has the focus, as the title does it: the first that has
/// another child of its focused is told, and tells those above it. Whether one was.
///
/// (Not where `node` is the focused one already: told again, it would lose the focus first.)
///
/// # Safety
/// A live focus node of the kind `mgr` says (those above it are of the same), on the thread of the
/// title's interface, the functions checked.
unsafe fn tell_groups(base: usize, mgr: bool, mut node: u64) -> bool {
    let (parent_at, child_at, tell_at) = if mgr {
        (0x68, FWUI_MGR_FOCUSED_CHILD, FWUI_MGR_CHILD_FOCUSED)
    } else {
        (0x70, FWUI_CTRL_FOCUSED_CHILD, FWUI_CTRL_CHILD_FOCUSED)
    };
    // SAFETY: the caller's promise.
    unsafe {
        let focused_child: unsafe extern "C" fn(u64) -> u64 = std::mem::transmute(base + child_at);
        let tell: unsafe extern "C" fn(u64, u64) = std::mem::transmute(base + tell_at);
        for _ in 0..16 {
            let parent = ((node + parent_at) as *const u64).read_unaligned();
            if !ptr_ok(parent) || parent == node {
                break;
            }
            if focused_child(parent) != node {
                tell(parent, node);
                return true;
            }
            node = parent;
        }
    }
    false
}

/// The title's lock of its pages, held while it gives them their focus too (the same thread may take
/// it again); let go when dropped.
struct PagesLock(usize);

impl PagesLock {
    /// # Safety
    /// The known build's image, its two functions checked, on a thread of the title's.
    unsafe fn take(base: usize) -> Self {
        // SAFETY: the caller's promise.
        unsafe {
            let lock: unsafe extern "C" fn(usize) = std::mem::transmute(base + LOCK);
            lock(base + PAGES_LOCK);
        }
        Self(base)
    }
}

impl Drop for PagesLock {
    fn drop(&mut self) {
        // SAFETY: taken by `take`, on this thread.
        unsafe {
            let unlock: unsafe extern "C" fn(usize) = std::mem::transmute(self.0 + UNLOCK);
            unlock(self.0 + PAGES_LOCK);
        }
    }
}

/// The controllers of the pages, each page's key first, the last of each: the title gives a page's
/// events to that one.
///
/// # Safety
/// The known build's image, on the thread of its interface, the lock of its pages held.
unsafe fn controllers(base: usize) -> Vec<(u32, u64)> {
    let mut out = Vec::new();
    // SAFETY: the title's own table, its lock held; every pointer is checked before it is read
    // through.
    unsafe {
        let groups = ((base + PAGES + 8) as *const u32).read_unaligned() as usize;
        let table = ((base + PAGES + 0x10) as *const u64).read_unaligned();
        if groups <= 64 && ptr_ok(table) {
            for at in 0..groups * 16 {
                let group = table + (at / 16 * 0x110) as u64;
                let place = (at % 16) as u64;
                if ((group + place) as *const u8).read() >= 0x80 {
                    continue;
                }
                let page = ((group + 0x18 + place * 0x10) as *const u64).read_unaligned();
                if !ptr_ok(page) {
                    continue;
                }
                let list = ((page + 0x228) as *const u64).read_unaligned();
                let count = u64::from(((page + 0x230) as *const u16).read_unaligned());
                if !(1..=64).contains(&count) || !ptr_ok(list) {
                    continue;
                }
                let last = ((list + (count - 1) * 8) as *const u64).read_unaligned();
                if ptr_ok(last) && (last as *const u64).read_unaligned() == (base + LAYERS_VTABLE) as u64 {
                    out.push((((group + 0x10 + place * 0x10) as *const u32).read_unaligned(), last));
                }
            }
        }
    }
    out
}

/// The screens of a controller's layer on top: where, and how many.
unsafe fn top_screens(controller: u64) -> Option<(u64, usize)> {
    // SAFETY: a controller of [`controllers`]', on the thread that changes its layers.
    unsafe {
        let layers = ((controller + 0x5c) as *const u32).read_unaligned();
        let list = ((controller + 0x60) as *const u64).read_unaligned();
        if !(1..=64).contains(&layers) || !ptr_ok(list) {
            return None;
        }
        let top = ((list + u64::from(layers - 1) * 8) as *const u64).read_unaligned();
        if !ptr_ok(top) {
            return None;
        }
        let count = ((top + 0x2c) as *const u32).read_unaligned() as usize;
        let screens = ((top + 0x30) as *const u64).read_unaligned();
        ((1..=64).contains(&count) && ptr_ok(screens)).then_some((screens, count))
    }
}

/// Whether the settings' page is open, with a screen: looked for only while the title is paused.
unsafe fn settings_page_open(base: usize) -> bool {
    // SAFETY: the known build's image, on the thread of its interface.
    unsafe {
        crate::mousehook::menus_pause(base) && {
            let _lock = PagesLock::take(base);
            controllers(base).into_iter().any(|(key, c)| key == SETTINGS_PAGE && top_screens(c).is_some())
        }
    }
}

/// The title's pages are updated: first, what the cursor moved onto is selected.
unsafe extern "C" fn pages_before(_regs: *mut Regs) {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return;
    }
    // SAFETY: the hook's place: the known build, its interface's thread.
    let settings = unsafe { settings_page_open(base) };
    if SETTINGS_OPEN.swap(settings, Ordering::AcqRel) != settings && settings {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| tracing::info!("menu mouse: the settings are open"));
    }
    if LOOKS.load(Ordering::Acquire) == 0 || !shown() {
        return;
    }
    // SAFETY: as above.
    let _lock = unsafe { PagesLock::take(base) };
    // SAFETY: as above, the lock held.
    let screens: Vec<(u64, usize)> = unsafe { controllers(base).into_iter().filter_map(|(_, c)| top_screens(c)).collect() };
    if screens.is_empty() {
        return;
    }
    let _ = LOOKS.fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_sub(1));
    let [nx, ny] = [0, 1].map(|i| f32::from_bits(CURSOR[i].load(Ordering::Relaxed)));
    let _ = std::panic::catch_unwind(|| {
        // SAFETY: the screens' live focus objects, checked as read; every function called had its
        // first bytes checked by `install`.
        unsafe {
            let mut best = None;
            for at in screens.iter().flat_map(|&(list, count)| (0..count as u64).map(move |i| list + i * 8)) {
                let wrapper = (at as *const u64).read_unaligned();
                if !ptr_ok(wrapper) {
                    continue;
                }
                let kind = ((wrapper + 8) as *const u8).read();
                let obj = (wrapper as *const u64).read_unaligned();
                if kind > 1 || !focus_input_active(obj) {
                    continue;
                }
                let Some(root_w) = widget_from_holder(((obj + 0x30) as *const u64).read_unaligned()) else {
                    continue;
                };
                if !widget_visible(root_w) {
                    continue;
                }
                let (px, py) = match widget_bounds(base, top_root_widget(root_w)) {
                    Some([rx, ry, rw, rh]) => (rx + nx * rw, ry + ny * rh),
                    None => (nx, ny),
                };
                walk_focus(base, kind == 1, obj, obj, px, py, 0, &mut best);
            }
            static SAID: [std::sync::Once; 2] = [const { std::sync::Once::new() }; 2];
            SAID[usize::from(best.is_some())].call_once(|| {
                tracing::info!(layers = screens.len(), found = best.is_some(), x = nx, y = ny, "menu mouse: looked under the cursor");
            });
            let Some((_, hover)) = best else { return };
            LOOKS.store(0, Ordering::Release);
            let set_target = |mgr: bool, root: u64, target: HitTarget| {
                let (at, how) = if mgr { (FWUI_MGR_SET_TARGET, 2) } else { (FWUI_CTRL_SET_TARGET, 3) };
                let f: unsafe extern "C" fn(u64, *const HitTarget, u32) = std::mem::transmute(base + at);
                f(root, &target, how);
            };
            match hover {
                Hover::Widget { mgr, root, widget } => set_target(mgr, root, HitTarget::widget(widget)),
                Hover::Button { mgr, node, group, button } => {
                    let place: unsafe extern "C" fn(u64, u64, *mut i32, *mut i32, *mut i32, *mut i32) =
                        std::mem::transmute(base + FWUI_PLACE_IN_GROUP);
                    let mut t = HitTarget::widget(button);
                    place(group, button, &mut t.slot_idx, &mut t.sub_idx, &mut t.item_id0, &mut t.item_id1);
                    if t.slot_idx < 0 {
                        return;
                    }
                    let at = t.slot_idx;
                    // (Selected already: neither its sound nor its movement again.)
                    if selected(base, mgr, node) != button {
                        set_target(mgr, node, t);
                    }
                    let told = tell_groups(base, mgr, node);
                    static SAID: std::sync::Once = std::sync::Once::new();
                    SAID.call_once(|| tracing::info!(mgr, at, told, "menu mouse: a button selected"));
                }
                Hover::ListItem { mgr, list, id0 } => {
                    let (current, wanted, how, process) =
                        if mgr { (0x190, 0x178, 2, FWUI_MGR_PROCESS_FOCUS) } else { (0x19c, 0x180, 3, FWUI_CTRL_PROCESS_FOCUS) };
                    if ((list + current) as *const i32).read_unaligned() != id0 {
                        ((list + wanted) as *mut u32).write_unaligned(id0 as u32);
                        ((list + wanted + 4) as *mut u32).write_unaligned(u32::MAX);
                        let f: unsafe extern "C" fn(u64, u32, u8) = std::mem::transmute(base + process);
                        f(list, how, 1);
                    }
                    let told = tell_groups(base, mgr, list);
                    static SAID: [std::sync::Once; 2] = [const { std::sync::Once::new() }; 2];
                    SAID[usize::from(mgr)].call_once(|| tracing::info!(mgr, id0, told, "menu mouse: an item selected"));
                }
            }
        }
    });
}

/// Places the hook, on build 1.0.2.1 with the direct mouse camera.
///
/// # Safety
/// `base` is the mapped image of build 1.0.2.1, and no title thread runs yet.
pub(crate) unsafe fn install(base: usize) {
    if std::env::var("LARP_MENU_MOUSE").is_ok_and(|v| matches!(v.trim(), "0" | "off" | "false")) {
        tracing::info!("menu mouse: off (LARP_MENU_MOUSE)");
        return;
    }
    let checks: [(usize, &[u8]); 19] = [
        (LOCK, &LOCK_CHECK),
        (UNLOCK, &UNLOCK_CHECK),
        (FWUI_GET_BOUNDS, &FWUI_GET_BOUNDS_PROLOGUE),
        (FWUI_IS_FOCUSABLE_1, &FWUI_IS_FOCUSABLE_1_PROLOGUE),
        (FWUI_IS_FOCUSABLE_2, &FWUI_IS_FOCUSABLE_2_PROLOGUE),
        (FWUI_DYN_LIST_WIDGET, &FWUI_DYN_LIST_WIDGET_PROLOGUE),
        (FWUI_LIST_ITEM_ID0, &FWUI_LIST_ITEM_ID0_PROLOGUE),
        (FWUI_SELECTABLE, &FWUI_SELECTABLE_PROLOGUE),
        (FWUI_PLACE_IN_GROUP, &FWUI_PLACE_IN_GROUP_PROLOGUE),
        (FWUI_ROOT_OF, &FWUI_ROOT_OF_PROLOGUE),
        (FWUI_SELECTED, &FWUI_SELECTED_PROLOGUE),
        (FWUI_CTRL_PROCESS_FOCUS, &FWUI_CTRL_PROCESS_FOCUS_PROLOGUE),
        (FWUI_CTRL_SET_TARGET, &FWUI_CTRL_SET_TARGET_PROLOGUE),
        (FWUI_MGR_PROCESS_FOCUS, &FWUI_MGR_PROCESS_FOCUS_PROLOGUE),
        (FWUI_MGR_SET_TARGET, &FWUI_MGR_SET_TARGET_PROLOGUE),
        (FWUI_CTRL_CHILD_FOCUSED, &FWUI_CTRL_CHILD_FOCUSED_PROLOGUE),
        (FWUI_MGR_CHILD_FOCUSED, &FWUI_MGR_CHILD_FOCUSED_PROLOGUE),
        (FWUI_CTRL_FOCUSED_CHILD, &FWUI_CTRL_FOCUSED_CHILD_PROLOGUE),
        (FWUI_MGR_FOCUSED_CHILD, &FWUI_MGR_FOCUSED_CHILD_PROLOGUE),
    ];
    for (at, expected) in checks {
        // SAFETY: inside the known build's code.
        let found = unsafe { std::slice::from_raw_parts((base + at) as *const u8, expected.len()) };
        if found != expected {
            tracing::warn!(at = format_args!("{at:#x}"), ?found, "menu mouse: the title's code differs: the menus stay the keys'");
            return;
        }
    }
    BASE.store(base, Ordering::Release);
    // SAFETY: the caller's promise; `hook_entry` checks the first bytes.
    match unsafe { callhook::hook_entry(base + PAGES_UPDATE, &PAGES_UPDATE_PROLOGUE, pages_before) } {
        Ok(()) => tracing::info!("menu mouse: the menus follow the mouse"),
        Err(e) => {
            BASE.store(0, Ordering::Release);
            tracing::warn!(error = %e, "menu mouse: hook not placed: the menus stay the keys'");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn a_quick_click_is_a_whole_press_and_a_long_one_is_held() {
        let (mut ui, t) = (Ui::NEW, Instant::now());
        ui.button(0, true, t);
        ui.button(0, false, t);
        assert_eq!(ui.poll(t + ms(8), [false; 4]), [Press::Confirm]);
        assert_eq!(ui.poll(t + ms(80), [false; 4]), []);
        ui.button(1, true, t);
        assert_eq!(ui.poll(t + ms(900), [false, true, false, false]), [Press::Back]);
        // Let go over another window: never told, but seen.
        assert_eq!(ui.poll(t + ms(908), [false; 4]), []);
        assert_eq!(ui.poll(t + ms(916), [false, true, false, false]), []);
    }

    #[test]
    fn the_wheel_is_a_press_a_notch() {
        let (mut ui, t) = (Ui::NEW, Instant::now());
        ui.wheel(60);
        assert_eq!(ui.poll(t, [false; 4]), []);
        ui.wheel(180);
        assert_eq!(ui.poll(t, [false; 4]), [Press::Up]);
        assert_eq!(ui.poll(t + ms(70), [false; 4]), []);
        assert_eq!(ui.poll(t + ms(110), [false; 4]), [Press::Up]);
        ui.wheel(240);
        ui.wheel(-120);
        assert_eq!(ui.poll(t + ms(180), [false; 4]), []);
        assert_eq!(ui.poll(t + ms(220), [false; 4]), [Press::Down], "the other way: what was left is dropped");
    }

    #[test]
    fn a_row_cut_by_the_edge_of_its_list_is_not_under_the_cursor() {
        let list = Some([0.0, 100.0, 400.0, 300.0]);
        assert!(rect_inside([0.0, 100.0, 400.0, 40.0], list));
        assert!(rect_inside([0.0, 99.0, 400.0, 40.0], list));
        assert!(!rect_inside([0.0, 380.0, 400.0, 40.0], list));
        assert_eq!(rect_area_at([10.0, 10.0, 20.0, 20.0], 15.0, 15.0), Some(400.0));
        assert_eq!(rect_area_at([10.0, 10.0, 20.0, 20.0], 31.0, 15.0), None);
    }
}
