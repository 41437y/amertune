//! The save profiles on the title screen, as amertune's classic version has them: shown from the moment the game asks for its settings until it lists
//! its saves ([`profiles::settle`]), with the keys that change them ([`picker`]). This has a thread of its own for that time; the panels' thread paints
//! the row ([`row`]), and `tequila_input` asks about every frame's input ([`look`]) and whose the mouse is ([`shown`]).
mod backspace;
mod naming;
mod picker;
pub(super) mod pictures;
pub(crate) mod progress;

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Once};
use std::time::{Duration, Instant};

use tequila_input::pad::{self, PadState};
use tequila_input::Look;
use windows_sys::Win32::Foundation::{HWND, RECT};

use super::profiles;
use crate::panels::title_row::{self, ProfileHit, ProfileKeyboard, ProfileRow};
use crate::render;
use naming::{Naming, Step};
use picker::{Key, Outcome, Picker};

macro_rules! portrait {
    ($n:literal) => {
        include_bytes!(concat!("../../../../assets/profiles/profile-", $n, ".rgb"))
    };
}
pub(crate) static PORTRAITS: [&[u8]; profiles::COUNT] = [portrait!("1"), portrait!("2"), portrait!("3"), portrait!("4"), portrait!("5")];

/// Time from the title's first frame to [`start_later`]'s start, past the usual query.
const FIRST_FRAME: Duration = Duration::from_secs(8);
const TICK: Duration = Duration::from_millis(33);
/// How long at most the row's place says that the game loads.
const LOADS: Duration = Duration::from_secs(180);

static ON: AtomicBool = AtomicBool::new(false);
/// Play was asked for with the mouse ([`starting`]).
static START: AtomicBool = AtomicBool::new(false);
/// How long the play button is held for it, and how often: the row is there as soon as the title draws, which may not take a press yet. It is pressed
/// again until the title lists its saves.
const PRESS: Duration = Duration::from_millis(150);
const AGAIN: Duration = Duration::from_secs(1);
const PRESSES_FOR: Duration = Duration::from_secs(15);
/// A name changed since the row was last made.
static RENAMED: AtomicBool = AtomicBool::new(false);

struct Keys {
    picker: Picker,
    /// The profile whose name is being written, and the name.
    naming: Option<(usize, Naming)>,
    /// What was down at the last poll.
    down: u32,
    typed: Vec<char>,
    /// Ours until every key is up: the title must not see the end of a press.
    swallow: bool,
    /// The profile under the mouse.
    hover: Option<usize>,
    /// The profile picked with a click: another one on it plays.
    clicked: Option<usize>,
    /// What the player used last on this screen.
    by: By,
}

/// With what the player picks, for the line under the profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum By {
    Mouse,
    Keyboard,
    /// A pad, and whether it is a PlayStation's.
    Pad(bool),
}

static KEYS: Mutex<Keys> = Mutex::new(Keys::new());

fn keys() -> std::sync::MutexGuard<'static, Keys> {
    KEYS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The title asked for its settings, there or not: its title screen comes next.
/// `LARP_PROFILES=0` leaves the row out.
pub(crate) fn start(why: &'static str) {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        if profiles::off() || crate::scene::bench::runs() || crate::bench::locks_input() {
            return;
        }
        tracing::info!(why, "save profiles: the title screen comes next");
        let _ = std::thread::Builder::new().name("pc-profiles".into()).spawn(show);
    });
}

/// For a profile without settings, should the title ask for them in no way we see: [`start`]
/// a while after its first frame.
pub(crate) fn start_later(why: &'static str) {
    static WAITING: Once = Once::new();
    WAITING.call_once(|| {
        if profiles::off() || crate::scene::bench::runs() || crate::bench::locks_input() {
            return;
        }
        let _ = std::thread::Builder::new().name("pc-profiles-late".into()).spawn(move || {
            while render::frames::now() == 0 {
                std::thread::sleep(Duration::from_millis(250));
            }
            std::thread::sleep(FIRST_FRAME);
            start(why);
        });
    });
}

/// What is painted now, and how often it was another.
static ROW: Mutex<Option<Arc<ProfileRow>>> = Mutex::new(None);
static ROWS: AtomicU64 = AtomicU64::new(0);

/// The row to paint, if there is one.
pub(crate) fn row() -> Option<Arc<ProfileRow>> {
    ROW.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Another number whenever [`row`] says something else.
pub(crate) fn changed() -> u64 {
    ROWS.load(Ordering::Acquire)
}

fn paint(row: Option<ProfileRow>) {
    *ROW.lock().unwrap_or_else(|e| e.into_inner()) = row.map(Arc::new);
    ROWS.fetch_add(1, Ordering::AcqRel);
    crate::panels::changed();
}

fn show() {
    let portraits = pictures::portraits(PORTRAITS);
    // (No other wait, as the classic version needs one: this one draws the title's first screens at once.)
    while render::frames::now() == 0 {
        std::thread::sleep(TICK);
    }
    let mut names = profiles::load().names.to_vec();
    let details = details();
    let mut last: Option<ProfileRow> = None;
    if profiles::can_switch() {
        tracing::info!("save profiles: shown on the title screen");
    }
    while profiles::can_switch() {
        // (The menu has the same place on the screen.)
        if crate::panels::open() {
            ON.store(false, Ordering::Release);
            if last.take().is_some() {
                paint(None);
            }
        } else {
            ON.store(true, Ordering::Release);
            if RENAMED.swap(false, Ordering::AcqRel) {
                names = profiles::load().names.to_vec();
            }
            let (picker, naming, hover) = {
                let k = keys();
                (k.picker, k.naming.clone(), k.hover)
            };
            let hint = if naming.is_some() { String::new() } else { keys().hint().to_owned() };
            let mut names = names.clone();
            let keyboard = naming.map(|(p, n)| {
                names[p] = format!("{}|", n.text);
                ProfileKeyboard { rows: n.rows(), at: n.at }
            });
            let row = ProfileRow {
                names,
                details: details.clone(),
                portraits: portraits.to_vec(),
                marked: picker.marked(profiles::running()),
                choosing: picker.is_open(),
                hover,
                keyboard,
                hint,
                loading: String::new(),
            };
            if last.as_ref() != Some(&row) {
                last = Some(row.clone());
                paint(Some(row));
            }
        }
        std::thread::sleep(TICK);
    }
    ON.store(false, Ordering::Release);
    leave_mouse();
    // The game loads, behind a film: it says so until the world is there.
    if !profiles::can_switch() {
        let name = profiles::load().names[profiles::running()].clone();
        paint(Some(ProfileRow { loading: larp_core::i18n::format("profiles.loading", &[&name]), ..ProfileRow::default() }));
        let began = Instant::now();
        while !render::frames::world_drawn() && began.elapsed() < LOADS {
            std::thread::sleep(TICK);
        }
    }
    paint(None);
}

/// Under each name: how far the profile's newest save is in the story.
fn details() -> Vec<String> {
    let saves = profiles::data_folder().unwrap_or_default().join("saves");
    let language = larp_core::i18n::language();
    (0..profiles::COUNT)
        .map(|p| detail(progress::completion_in(&profiles::folder_of(&saves, p)), language))
        .collect()
}

fn detail(completion: Option<f32>, language: &str) -> String {
    match completion {
        None => larp_core::i18n::text("profiles.new").to_owned(),
        Some(c) if language == "en" || language.starts_with("zh") => format!("{c:.1}%"),
        Some(c) => format!("{c:.1} %").replace('.', ","),
    }
}

/// The order keys count in when several go down in one poll.
const ORDER: [Key; 10] = [
    Key::Cancel,
    Key::Enter,
    Key::Confirm,
    Key::Left,
    Key::Right,
    Key::Up,
    Key::Down,
    Key::Profile,
    Key::Rename,
    Key::Erase,
];

/// What a poll asks of the profiles.
#[derive(Debug, PartialEq, Eq)]
enum Act {
    Nothing,
    Choose(usize),
    Name(usize, String),
    /// Play with the profile in use, picked by a first click.
    Start,
}

/// Whether a name is being written: the characters typed are wanted ([`input`]).
fn naming() -> bool {
    ON.load(Ordering::Acquire) && keys().naming.is_some()
}

/// One poll of the host's pads and keys: what is down of [`Key`]s, the characters of the keys
/// down (only while [`naming`]), and whether anything at all is. True when the title must get
/// none of it.
fn input(down: &[Key], typed: &[char], anything: bool) -> bool {
    let shown = ON.load(Ordering::Acquire);
    let (blocked, act) = {
        let mut k = keys();
        for _ in 0..backspace::presses() {
            if let Some((_, name)) = &mut k.naming {
                name.press(Key::Erase);
            }
        }
        let was = k.naming.is_some();
        let polled = k.poll(down, typed, anything, shown, profiles::running());
        if !was && k.naming.is_some() {
            keep_backspace();
        }
        polled
    };
    perform(act);
    blocked
}

/// A name is begun: Backspace is for it, not for the MFG Unlocker's menu.
fn keep_backspace() {
    if render::unlocker_loaded() {
        backspace::keep(naming);
    }
}

fn perform(act: Act) {
    match act {
        Act::Nothing => {}
        Act::Start => {
            tracing::info!(profile = profiles::running() + 1, "save profile: play asked for with the mouse");
            START.store(true, Ordering::Release);
        }
        Act::Choose(profile) => {
            START.store(false, Ordering::Release);
            profiles::switch(profile);
        }
        Act::Name(profile, name) => {
            match profiles::rename(profile, &name) {
                Ok(()) => tracing::info!(profile = profile + 1, "save profile renamed"),
                Err(e) => tracing::warn!(%e, "save profile: the new name is not kept"),
            }
            RENAMED.store(true, Ordering::Release);
        }
    }
}

/// A frame's input before the game has any of it (`tequila_input::Host::title`): what all pads together read, and whether a key is down. None: the
/// profiles have nothing to do with it.
pub(crate) fn look(pads: &PadState, down: &dyn Fn(u8) -> bool) -> Option<Look> {
    // The keyboard's own keys on the title screen: F is its profile key (the title's Y) and Space
    // its play key (A). While a name is written they are characters.
    const LETTERS: [(u8, Key); 2] = [(0x46, Key::Profile), (0x20, Key::Confirm)];
    const KEYS: [(u8, Key); 9] = [
        (0x09, Key::Profile),
        (0x25, Key::Left),
        (0x27, Key::Right),
        (0x26, Key::Up),
        (0x28, Key::Down),
        (0x0D, Key::Enter),
        (0x1B, Key::Cancel),
        (0x71, Key::Rename),
        (0x08, Key::Erase),
    ];
    const BUTTONS: [(u32, Key); 10] = [
        (pad::Y, Key::Profile),
        (pad::LEFT, Key::Left),
        (pad::RIGHT, Key::Right),
        (pad::UP, Key::Up),
        (pad::DOWN, Key::Down),
        (pad::A, Key::Confirm),
        (pad::B, Key::Cancel),
        (pad::X, Key::Rename),
        (pad::X, Key::Erase),
        (pad::MENU, Key::Enter),
    ];
    if !shown() && !keys().swallow && !START.load(Ordering::Acquire) {
        return None;
    }
    if starting() {
        return Some(Look::Play);
    }
    if pads.buttons != 0 || pads.left_x.abs() > 0.5 || pads.left_y.abs() > 0.5 {
        keys().by = By::Pad(tequila_input::last_pad_used() == Some(true));
    } else if (7..=254).any(down) {
        keys().by = By::Keyboard;
    }
    let of = |keys: &[(u8, Key)]| keys.iter().filter(|(vk, _)| down(*vk)).map(|(_, key)| *key).collect::<Vec<_>>();
    let mut pressed = of(&KEYS);
    pressed.extend(BUTTONS.iter().filter(|(bit, _)| pads.buttons & bit != 0).map(|(_, key)| *key));
    match pads.left_x {
        ..-0.5 => pressed.push(Key::Left),
        x if x > 0.5 => pressed.push(Key::Right),
        _ => {}
    }
    match pads.left_y {
        ..-0.5 => pressed.push(Key::Down),
        y if y > 0.5 => pressed.push(Key::Up),
        _ => {}
    }
    // (1 to 6 but for 3 are the mouse's buttons, which say where they were pressed: `message`.)
    let mouse = [1, 2, 4, 5, 6].into_iter().any(down);
    let keyboard: Vec<u8> = (7..=254).filter(|&vk| down(vk)).collect();
    let naming = naming();
    if !naming {
        pressed.extend(of(&LETTERS));
    }
    let typed = if naming { characters(&keyboard) } else { Vec::new() };
    // (A drifting stick alone does not count as something held.)
    let anything = pads.buttons != 0 || !keyboard.is_empty() || !pressed.is_empty();
    let ours = input(&pressed, &typed, anything);
    // (A click on the row is none on the title's own.)
    (ours || mouse && shown()).then_some(Look::Ours)
}

/// The characters of the keys that are down, in the window's layout.
fn characters(keys: &[u8]) -> Vec<char> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, GetKeyboardLayout, MAPVK_VK_TO_VSC_EX, MapVirtualKeyW, ToUnicodeEx};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    const SHIFT: usize = 0x10;
    const CONTROL: usize = 0x11;
    const ALT: usize = 0x12;
    const CAPS: usize = 0x14;
    let mut state = [0u8; 256];
    for &vk in keys {
        state[usize::from(vk)] = 0x80;
    }
    for (either, left, right) in [(SHIFT, 0xA0, 0xA1), (CONTROL, 0xA2, 0xA3), (ALT, 0xA4, 0xA5)] {
        state[either] |= state[left] | state[right];
    }
    // SAFETY: plain queries.
    let layout = unsafe {
        state[CAPS] = (GetKeyState(CAPS as i32) & 1) as u8;
        GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut()))
    };
    // A shortcut (Ctrl or Alt alone) writes nothing.
    if (state[CONTROL] != 0) != (state[ALT] != 0) {
        return Vec::new();
    }
    let character = |&vk: &u8| {
        let mut out = [0u16; 8];
        // SAFETY: the state is 256 bytes and the output's length is given; 4 leaves Windows' own keyboard state alone.
        let n = unsafe {
            let scan = MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC_EX);
            ToUnicodeEx(u32::from(vk), scan, state.as_ptr(), out.as_mut_ptr(), out.len() as i32, 4, layout)
        };
        (n == 1).then(|| char::from_u32(u32::from(out[0]))).flatten().filter(|c| !c.is_control())
    };
    keys.iter().filter_map(character).collect()
}

/// The profiles' share of the window's messages: a pointer once the mouse is moved, and its buttons, which the game does not get. True: ours alone.
pub(crate) fn message(window: HWND, message: u32, lparam: isize) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging as wm;
    if !shown() {
        return false;
    }
    let at = || {
        let mut inside = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: a plain question about the window whose message this is.
        let known = unsafe { wm::GetClientRect(window, &mut inside) } != 0 && inside.right > 0 && inside.bottom > 0;
        let (x, y) = (f32::from(lparam as i16), f32::from((lparam >> 16) as i16));
        known.then(|| (x / inside.right as f32, y / inside.bottom as f32))
    };
    match message {
        wm::WM_SETCURSOR if u32::from(lparam as u16) == wm::HTCLIENT && pointer() => {
            // SAFETY: Windows' own arrow, on the window's thread.
            unsafe { wm::SetCursor(wm::LoadCursorW(std::ptr::null_mut(), wm::IDC_ARROW)) };
            true
        }
        wm::WM_MOUSEMOVE => {
            if let Some(at) = at() {
                mouse_moved(window as usize, at);
            }
            false
        }
        wm::WM_LBUTTONDOWN | wm::WM_RBUTTONDOWN | wm::WM_LBUTTONDBLCLK | wm::WM_RBUTTONDBLCLK => {
            if let Some(at) = at() {
                mouse_pressed(at, matches!(message, wm::WM_RBUTTONDOWN | wm::WM_RBUTTONDBLCLK));
            }
            true
        }
        _ => false,
    }
}

/// Whether the title is to get its play button now: after a click on the profile in use, as [`pressed_at`] has it, from the first poll that asks.
fn starting() -> bool {
    static SINCE: Mutex<Option<Instant>> = Mutex::new(None);
    let mut since = SINCE.lock().unwrap_or_else(|e| e.into_inner());
    if !START.load(Ordering::Acquire) {
        *since = None;
        return false;
    }
    let on = pressed_at(since.get_or_insert_with(Instant::now).elapsed(), profiles::can_switch() && !naming());
    if on.is_none() {
        *since = None;
        START.store(false, Ordering::Release);
    }
    on == Some(true)
}

/// Whether the play button is down `after` it was asked for, while the title waits for it or not; none: it is let go for good. The first press is a
/// whole one whatever the title does.
fn pressed_at(after: Duration, waits: bool) -> Option<bool> {
    if after >= PRESS && (!waits || after >= PRESSES_FOR) {
        return None;
    }
    Some(after.as_millis() % AGAIN.as_millis() < PRESS.as_millis())
}

/// Whether the profiles show: the mouse is free then, and its buttons are ours.
pub(crate) fn shown() -> bool {
    ON.load(Ordering::Acquire)
}

/// Whether the mouse was moved while the profiles showed: its pointer is seen from then on.
static POINTER: AtomicBool = AtomicBool::new(false);
/// The window it moved over.
static WINDOW: AtomicUsize = AtomicUsize::new(0);
static LAST_AT: Mutex<Option<(f32, f32)>> = Mutex::new(None);

fn pointer() -> bool {
    POINTER.load(Ordering::Acquire)
}

/// The mouse at `at` (0 to 1 of the window).
fn mouse_moved(window: usize, at: (f32, f32)) {
    let last = LAST_AT.lock().unwrap_or_else(|e| e.into_inner()).replace(at);
    // (Windows also sends a move that is none, as a window comes under the pointer.)
    if last.is_some_and(|l| l != at) {
        WINDOW.store(window, Ordering::Relaxed);
        POINTER.store(true, Ordering::Release);
        let mut k = keys();
        k.by = By::Mouse;
        let hit = k.hit(at);
        k.over(hit);
    }
}

fn mouse_pressed(at: (f32, f32), right: bool) {
    let act = {
        let mut k = keys();
        let hit = k.hit(at);
        let was = k.naming.is_some();
        let act = k.click(hit, right, profiles::running());
        if !was && k.naming.is_some() {
            keep_backspace();
        }
        act
    };
    perform(act);
}

/// The profiles are gone: the window sets its pointer anew (a pad's play shows none).
fn leave_mouse() {
    use windows_sys::Win32::UI::WindowsAndMessaging as wm;
    let window = WINDOW.load(Ordering::Relaxed);
    if POINTER.swap(false, Ordering::AcqRel) && window != 0 {
        let what = (wm::HTCLIENT | (wm::WM_MOUSEMOVE << 16)) as isize;
        // SAFETY: a message to a window of ours; one that is gone gets none.
        unsafe { wm::PostMessageW(window as _, wm::WM_SETCURSOR, window, what) };
    }
}

impl Keys {
    const fn new() -> Keys {
        Keys { picker: Picker::closed(), naming: None, down: 0, typed: Vec::new(), swallow: false, hover: None, clicked: None, by: By::Mouse }
    }

    fn hit(&self, at: (f32, f32)) -> Option<ProfileHit> {
        let places = self.naming.as_ref().map(|(_, n)| n.places());
        title_row::hit(profiles::COUNT, places.as_ref().map(|p| &p[..]), crate::panels::picture(), at)
    }

    /// The line under the marked profile: what plays with it, or picks it.
    fn hint(&self) -> &'static str {
        larp_core::i18n::text(match (self.by, self.picker.is_open()) {
            (By::Mouse, false) if self.clicked.is_some() => "profiles.hint.click_again",
            (By::Mouse, _) => "profiles.hint.click",
            (By::Keyboard, false) => "profiles.hint.enter",
            (By::Keyboard, true) => "profiles.hint.enter_picks",
            (By::Pad(false), false) => "profiles.hint.a",
            (By::Pad(false), true) => "profiles.hint.a_picks",
            (By::Pad(true), false) => "profiles.hint.cross",
            (By::Pad(true), true) => "profiles.hint.cross_picks",
        })
    }

    /// What the mouse came over.
    fn over(&mut self, hit: Option<ProfileHit>) {
        self.hover = match hit {
            Some(ProfileHit::Portrait(p)) if self.naming.is_none() => Some(p),
            _ => None,
        };
        if let (Some(ProfileHit::Letter(row, column)), Some((_, n))) = (hit, &mut self.naming) {
            n.at = (row, column);
        }
    }

    /// A button went down: the left one picks a profile, and plays with the one in use; the
    /// right one names it.
    fn click(&mut self, hit: Option<ProfileHit>, right: bool, running: usize) -> Act {
        self.over(hit);
        if let Some((profile, name)) = &mut self.naming {
            if !right && matches!(hit, Some(ProfileHit::Letter(..))) {
                let step = name.press(Key::Confirm);
                let act = if step == Step::Done { Act::Name(*profile, std::mem::take(&mut name.text)) } else { Act::Nothing };
                if step != Step::Going {
                    self.naming = None;
                }
                return act;
            }
            return Act::Nothing;
        }
        let Some(ProfileHit::Portrait(p)) = hit else { return Act::Nothing };
        if right {
            self.clicked = None;
            self.naming = Some((p, Naming::new(&profiles::load().names[p])));
            self.hover = None;
            if p != running {
                self.picker = Picker::at(p);
            }
            return Act::Nothing;
        }
        // (While a pad or the keyboard has another one marked, the first click only picks.)
        let marked = self.picker.marked(running);
        self.picker = Picker::closed();
        if p == running && marked == running {
            return Act::Start;
        }
        self.clicked = Some(p);
        if p == running { Act::Nothing } else { Act::Choose(p) }
    }

    fn poll(&mut self, down: &[Key], typed: &[char], anything: bool, shown: bool, running: usize) -> (bool, Act) {
        let bits = down.iter().fold(0, |all, k| all | 1 << *k as u32);
        let new = bits & !std::mem::replace(&mut self.down, bits);
        let before = std::mem::replace(&mut self.typed, typed.to_vec());
        if !shown {
            self.picker = Picker::closed();
            self.naming = None;
        }
        let mut act = Act::Nothing;
        let pressed = ORDER.into_iter().filter(|&k| shown && new & (1 << k as u32) != 0);
        if let Some((profile, name)) = &mut self.naming {
            for c in typed.iter().filter(|c| !before.contains(c)) {
                name.write(*c);
            }
            // (X both opens the name and takes a letter away.)
            let step = pressed.into_iter().find(|k| *k != Key::Rename).map_or(Step::Going, |k| name.press(k));
            if step == Step::Done {
                act = Act::Name(*profile, std::mem::take(&mut name.text));
            }
            if step != Step::Going {
                self.naming = None;
            }
            self.swallow = true;
        } else if let Some(key) = pressed.into_iter().next() {
            match self.picker.press(key, running) {
                Outcome::Title => {}
                Outcome::Kept => self.swallow = true,
                Outcome::Chosen(p) => {
                    self.swallow = true;
                    act = Act::Choose(p);
                }
                Outcome::Rename(p) => {
                    self.swallow = true;
                    self.naming = Some((p, Naming::new(&profiles::load().names[p])));
                }
            }
        }
        let blocked = self.picker.is_open() || self.swallow;
        if !anything {
            self.swallow = false;
        }
        (blocked, act)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> Keys {
        Keys::new()
    }

    #[test]
    fn play_is_pressed_until_the_title_lists_its_saves() {
        let at = |ms, waits| pressed_at(Duration::from_millis(ms), waits);
        assert_eq!([0, 149, 150, 999, 1000, 1149, 1150].map(|ms| at(ms, true)), [true, true, false, false, true, true, false].map(Some));
        assert_eq!([at(0, false), at(149, false), at(150, false), at(1000, false)], [Some(true), Some(true), None, None], "one whole press, and no more");
        assert_eq!(at(15_000, true), None, "a title that never takes it");
    }

    #[test]
    fn the_confirming_press_never_reaches_the_title() {
        let mut k = fresh();
        assert_eq!(k.poll(&[Key::Profile], &[], true, true, 0), (true, Act::Nothing));
        assert!(k.poll(&[], &[], false, true, 0).0, "open: all keys are ours");
        k.poll(&[Key::Right], &[], true, true, 0);
        k.poll(&[], &[], false, true, 0);
        assert_eq!(k.poll(&[Key::Confirm], &[], true, true, 0), (true, Act::Choose(1)));
        // Still held: the title must not start play with it.
        assert_eq!(k.poll(&[Key::Confirm], &[], true, true, 1), (true, Act::Nothing));
        assert_eq!(k.poll(&[], &[], false, true, 1), (true, Act::Nothing));
        // A new press is the title's.
        assert_eq!(k.poll(&[Key::Confirm], &[], true, true, 1), (false, Act::Nothing));
    }

    #[test]
    fn a_name_is_typed_and_none_of_it_reaches_the_title() {
        let mut k = fresh();
        k.poll(&[Key::Profile], &[], true, true, 0);
        k.poll(&[], &[], false, true, 0);
        assert_eq!(k.poll(&[Key::Rename, Key::Erase], &[], true, true, 0), (true, Act::Nothing));
        assert_eq!(k.naming.as_ref().map(|(p, n)| (*p, n.text.as_str())), Some((0, "Cal")), "X opens, erases nothing");
        k.poll(&[], &[], false, true, 0);
        for _ in 0..3 {
            k.poll(&[Key::Rename, Key::Erase], &[], true, true, 0);
            k.poll(&[], &[], false, true, 0);
        }
        // Held over two polls, written once; two keys rolled over each other, both.
        for typed in [&['M'][..], &['M'], &['M', 'o'], &['o'], &[], &['o']] {
            assert!(k.poll(&[], typed, true, true, 0).0);
        }
        assert_eq!(k.poll(&[Key::Enter], &[], true, true, 0), (true, Act::Name(0, "Moo".into())));
        assert!(k.naming.is_none() && k.picker.is_open());
    }

    #[test]
    fn the_mouse_picks_and_names() {
        let mut k = fresh();
        let on = |p| Some(ProfileHit::Portrait(p));
        k.over(on(2));
        assert_eq!((k.hover, k.picker.is_open()), (Some(2), false));
        assert_eq!(k.click(on(2), false, 0), Act::Choose(2));
        assert_eq!(k.click(None, false, 2), Act::Nothing);
        // Picked, it plays with another click, however late.
        assert_eq!(k.hint(), larp_core::i18n::text("profiles.hint.click_again"));
        assert_eq!(k.click(on(2), false, 2), Act::Start);
        assert!(k.naming.is_none());
        assert_eq!(k.poll(&[], &[], false, true, 2), (false, Act::Nothing), "the title gets its button");
        assert_eq!(k.click(on(1), false, 2), Act::Choose(1));
        assert_eq!(k.click(on(2), false, 1), Act::Choose(2), "two profiles: each click picks");
        // A pad stands on another: the click only comes back.
        k.picker = Picker::at(4);
        assert_eq!((k.click(on(2), false, 2), k.picker.is_open()), (Act::Nothing, false));
        k.click(None, false, 2);
        k.click(on(2), true, 2);
        assert_eq!(k.naming.as_ref().map(|n| n.0), Some(2));
        assert!(k.poll(&[], &[], false, true, 2).0, "the title gets nothing meanwhile");
        // A letter, then OK.
        k.click(Some(ProfileHit::Letter(3, 7)), false, 2);
        assert_eq!(k.click(Some(ProfileHit::Letter(4, 3)), false, 2), Act::Name(2, "Mattia7".into()));
        k.click(on(4), true, 2);
        assert_eq!((k.naming.as_ref().map(|n| n.0), k.picker.marked(2)), (Some(4), 4));
    }

    #[test]
    fn the_line_says_what_the_player_has_in_hand() {
        let mut k = fresh();
        larp_core::i18n::in_english(|| {
            let mut said = Vec::new();
            for by in [By::Mouse, By::Keyboard, By::Pad(false), By::Pad(true)] {
                k.by = by;
                k.picker = Picker::closed();
                said.push(k.hint());
                k.picker = Picker::at(1);
                said.push(k.hint());
            }
            assert_eq!(said, ["Click it to play", "Click it to play", "Enter to play", "Enter to choose", "Press A to play", "Press A to choose", "Press \u{2715} to play", "Press \u{2715} to choose"]);
        });
    }

    #[test]
    fn a_held_key_moves_once() {
        let mut k = fresh();
        k.poll(&[Key::Profile], &[], true, true, 0);
        k.poll(&[], &[], false, true, 0);
        for _ in 0..5 {
            k.poll(&[Key::Right], &[], true, true, 0);
        }
        assert_eq!(k.picker.marked(0), 1);
    }

    #[test]
    fn away_from_the_title_screen_nothing_is_taken() {
        let mut k = fresh();
        for key in ORDER {
            assert_eq!(k.poll(&[key], &[], true, false, 0), (false, Act::Nothing));
            k.poll(&[], &[], false, false, 0);
        }
    }

    #[test]
    fn the_completion_is_written_as_the_language_does() {
        assert_eq!(detail(Some(6.93), "fr"), "6,9 %");
        assert_eq!(detail(Some(100.0), "en"), "100.0%");
        assert!(!detail(None, "fr").is_empty());
    }

    #[test]
    fn the_portraits_are_whole() {
        for p in PORTRAITS {
            assert_eq!(p.len(), title_row::SIDE * title_row::SIDE * 3);
        }
    }
}
