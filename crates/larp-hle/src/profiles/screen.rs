//! The save profiles on the title screen: shown from the moment the title asks for its settings
//! until it lists its saves ([`super::settle`]), with the keys that change them ([`picker`]).

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};

use larp_gpu::overlay::{self, ProfileHit, ProfileKeyboard, ProfileRow};

use super::naming::{Naming, Step};
use super::picker::{Key, Outcome, Picker};

macro_rules! portrait {
    ($n:literal) => {
        include_bytes!(concat!("../../../../assets/profiles/profile-", $n, ".rgb"))
    };
}
static PORTRAITS: [&[u8]; super::COUNT] = [portrait!("1"), portrait!("2"), portrait!("3"), portrait!("4"), portrait!("5")];

/// Time from the title's own settings being read to the row: its grey screen is well there by
/// then. Until the row shows, the keys and the mouse are the title's ([`ON`]).
const AFTER_SETTINGS: Duration = Duration::from_millis(5500);
/// Time from the title's first frame to [`start_later`]'s start, past the usual query.
const FIRST_FRAME: Duration = Duration::from_secs(8);
const TICK: Duration = Duration::from_millis(33);
/// Two clicks this close are a double one.
const DOUBLE: Duration = Duration::from_millis(500);

static ON: AtomicBool = AtomicBool::new(false);
/// Play was asked for with a double click ([`starting`]).
static START: AtomicBool = AtomicBool::new(false);
/// How long the play button is held for it.
const PRESS: Duration = Duration::from_millis(150);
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
    /// The last left click on a profile, for a double one.
    clicked: Option<(usize, Instant)>,
}
static KEYS: Mutex<Keys> = Mutex::new(Keys::new());

fn keys() -> std::sync::MutexGuard<'static, Keys> {
    KEYS.lock().unwrap_or_else(|e| e.into_inner())
}

fn off() -> bool {
    std::env::var("LARP_PROFILES").is_ok_and(|v| v.trim() == "0")
}

/// The title asked for its settings, there or not: its title screen comes next.
/// `LARP_PROFILES=0` leaves the row out.
pub fn start(why: &'static str) {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        if off() && !crate::icons::wanted() {
            return;
        }
        tracing::info!(why, "save profiles: the title screen comes next");
        let _ = std::thread::Builder::new().name("larp-profiles".into()).spawn(show);
    });
}

/// For a profile without settings, should the title ask for them in no way we see: [`start`]
/// a while after its first frame.
pub fn start_later(why: &'static str) {
    static WAITING: Once = Once::new();
    WAITING.call_once(|| {
        if off() && !crate::icons::wanted() {
            return;
        }
        let _ = std::thread::Builder::new().name("larp-profiles-late".into()).spawn(move || {
            while larp_gpu::queue::presented() == 0 {
                std::thread::sleep(Duration::from_millis(250));
            }
            std::thread::sleep(FIRST_FRAME);
            start(why);
        });
    });
}

fn show() {
    let began = Instant::now();
    let portraits = super::pictures::portraits(PORTRAITS);
    std::thread::sleep(AFTER_SETTINGS.saturating_sub(began.elapsed()));
    // The first start's question comes before the profiles, on the same grey screen.
    crate::icons::ask(super::can_switch);
    if off() {
        leave_mouse();
        return;
    }
    let mut names = super::load().names.to_vec();
    let details = details();
    let mut last: Option<ProfileRow> = None;
    if super::can_switch() {
        tracing::info!("save profiles: shown on the title screen");
    }
    while super::can_switch() {
        // The settings menu has the same place on the screen; the pipelines' wait its own.
        if crate::settings::is_open() || larp_gpu::pipeline::holding_input() {
            ON.store(false, Ordering::Release);
            if last.take().is_some() && !crate::settings::is_open() {
                overlay::hide();
            }
        } else {
            ON.store(true, Ordering::Release);
            if RENAMED.swap(false, Ordering::AcqRel) {
                names = super::load().names.to_vec();
            }
            let (picker, naming, hover) = {
                let k = keys();
                (k.picker, k.naming.clone(), k.hover)
            };
            let mut names = names.clone();
            let keyboard = naming.map(|(p, n)| {
                names[p] = format!("{}|", n.text);
                ProfileKeyboard { rows: n.rows(), at: n.at }
            });
            let row = ProfileRow {
                names,
                details: details.clone(),
                portraits: portraits.to_vec(),
                marked: picker.marked(super::running()),
                choosing: picker.is_open(),
                hover,
                keyboard,
            };
            if last.as_ref() != Some(&row) {
                overlay::show_profiles(row.clone());
                last = Some(row);
            }
        }
        std::thread::sleep(TICK);
    }
    ON.store(false, Ordering::Release);
    if last.is_some() && !crate::settings::is_open() {
        overlay::hide();
    }
    leave_mouse();
}

/// Under each name: how far the profile's newest save is in the story.
fn details() -> Vec<String> {
    let saves = crate::runtime::title().saves();
    let language = larp_core::i18n::language();
    (0..super::COUNT)
        .map(|p| detail(crate::discord::completion_in(&super::folder_of(&saves, p)), language))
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
pub fn naming() -> bool {
    ON.load(Ordering::Acquire) && keys().naming.is_some()
}

/// One poll of the host's pads and keys: what is down of [`Key`]s, the characters of the keys
/// down (only while [`naming`]), and whether anything at all is. True when the title must get
/// none of it.
pub fn input(down: &[Key], typed: &[char], anything: bool) -> bool {
    if crate::icons::asking() {
        let bits = down.iter().fold(0, |all, k| all | 1 << *k as u32);
        // What answers it is no press for the profiles or the title: ours until every key is up.
        let mut k = keys();
        (k.down, k.swallow) = (bits, true);
        drop(k);
        crate::icons::input(bits);
        return true;
    }
    let shown = ON.load(Ordering::Acquire);
    let (blocked, act) = {
        let mut k = keys();
        for _ in 0..super::backspace::presses() {
            if let Some((_, name)) = &mut k.naming {
                name.press(Key::Erase);
            }
        }
        let was = k.naming.is_some();
        let polled = k.poll(down, typed, anything, shown, super::running());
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
    if larp_gpu::mfg::external_loaded() {
        super::backspace::keep(naming);
    }
}

fn perform(act: Act) {
    match act {
        Act::Nothing => {}
        Act::Start => {
            tracing::info!(profile = super::running() + 1, "save profile: play asked for with the mouse");
            START.store(true, Ordering::Release);
        }
        Act::Choose(profile) => {
            super::switch(profile);
        }
        Act::Name(profile, name) => {
            match super::rename(profile, &name) {
                Ok(()) => tracing::info!(profile = profile + 1, "save profile renamed"),
                Err(e) => tracing::warn!(%e, "save profile: the new name is not kept"),
            }
            RENAMED.store(true, Ordering::Release);
        }
    }
}

/// Whether the title is to get its play button now: for [`PRESS`] from the first poll that asks
/// after a double click.
pub fn starting() -> bool {
    static SINCE: Mutex<Option<Instant>> = Mutex::new(None);
    if !START.load(Ordering::Acquire) {
        return false;
    }
    let mut since = SINCE.lock().unwrap_or_else(|e| e.into_inner());
    let on = since.get_or_insert_with(Instant::now).elapsed() < PRESS;
    if !on {
        *since = None;
        START.store(false, Ordering::Release);
    }
    on
}

/// Whether the profiles show, or the question before them: the mouse is free then, and its
/// buttons are ours.
pub fn shown() -> bool {
    ON.load(Ordering::Acquire) || crate::icons::asking()
}

/// Whether the mouse was moved while the profiles showed: its pointer is seen from then on.
static POINTER: AtomicBool = AtomicBool::new(false);
/// The window it moved over.
static WINDOW: AtomicUsize = AtomicUsize::new(0);
static LAST_AT: Mutex<Option<(f32, f32)>> = Mutex::new(None);

pub fn pointer() -> bool {
    POINTER.load(Ordering::Acquire)
}

/// The mouse at `at` (0 to 1 of the window).
pub fn mouse_moved(window: usize, at: (f32, f32)) {
    let last = LAST_AT.lock().unwrap_or_else(|e| e.into_inner()).replace(at);
    // (Windows also sends a move that is none, as a window comes under the pointer.)
    if last.is_some_and(|l| l != at) {
        WINDOW.store(window, Ordering::Relaxed);
        POINTER.store(true, Ordering::Release);
        if crate::icons::asking() {
            crate::icons::mouse_moved(at);
            return;
        }
        let mut k = keys();
        let hit = k.hit(at);
        k.over(hit);
    }
}

pub fn mouse_pressed(at: (f32, f32), right: bool) {
    if crate::icons::asking() {
        if !right {
            crate::icons::mouse_pressed(at);
        }
        return;
    }
    let act = {
        let mut k = keys();
        let hit = k.hit(at);
        let was = k.naming.is_some();
        let act = k.click(hit, right, super::running(), Instant::now());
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
        Keys { picker: Picker::closed(), naming: None, down: 0, typed: Vec::new(), swallow: false, hover: None, clicked: None }
    }

    fn hit(&self, at: (f32, f32)) -> Option<ProfileHit> {
        let places = self.naming.as_ref().map(|(_, n)| n.places());
        overlay::profile_hit(super::COUNT, places.as_ref().map(|p| &p[..]), at)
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

    /// A button went down: the left one picks a profile, and starts play when pressed twice; the
    /// right one names it.
    fn click(&mut self, hit: Option<ProfileHit>, right: bool, running: usize, now: Instant) -> Act {
        self.over(hit);
        let twice = self.clicked.take();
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
        let twice = twice.is_some_and(|(before, at)| before == p && now.duration_since(at) < DOUBLE);
        if twice && !right && p == running {
            return Act::Start;
        }
        if right {
            self.naming = Some((p, Naming::new(&super::load().names[p])));
            self.hover = None;
            if p != running {
                self.picker = Picker::at(p);
            }
            return Act::Nothing;
        }
        self.clicked = Some((p, now));
        self.picker = Picker::closed();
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
                    self.naming = Some((p, Naming::new(&super::load().names[p])));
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
        let now = Instant::now();
        let on = |p| Some(ProfileHit::Portrait(p));
        k.over(on(2));
        assert_eq!((k.hover, k.picker.is_open()), (Some(2), false));
        assert_eq!(k.click(on(2), false, 0, now), Act::Choose(2));
        assert_eq!(k.click(None, false, 2, now), Act::Nothing);
        // Two slow clicks pick; two quick ones on the same start play.
        k.click(on(2), false, 2, now);
        assert_eq!(k.click(on(2), false, 2, now + DOUBLE * 2), Act::Nothing);
        assert!(k.naming.is_none());
        assert_eq!(k.click(on(2), false, 2, now + DOUBLE * 2), Act::Start);
        assert_eq!(k.poll(&[], &[], false, true, 2), (false, Act::Nothing), "the title gets its button");
        k.click(on(1), false, 2, now);
        assert_eq!(k.click(on(2), false, 1, now), Act::Choose(2), "two profiles, no double click");
        k.click(None, false, 2, now);
        k.click(on(2), true, 2, now);
        assert_eq!(k.naming.as_ref().map(|n| n.0), Some(2));
        assert!(k.poll(&[], &[], false, true, 2).0, "the title gets nothing meanwhile");
        // A letter, then OK.
        k.click(Some(ProfileHit::Letter(3, 7)), false, 2, now);
        assert_eq!(k.click(Some(ProfileHit::Letter(4, 3)), false, 2, now), Act::Name(2, "Mattia7".into()));
        k.click(on(4), true, 2, now);
        assert_eq!((k.naming.as_ref().map(|n| n.0), k.picker.marked(2)), (Some(4), 4));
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
            assert_eq!(p.len(), overlay::PROFILE_SIDE * overlay::PROFILE_SIDE * 3);
        }
    }
}
