//! A control on the game's Settings screen waits for its new key: a row of the "Keyboard and mouse" tab given its second value. While it waits, and
//! until that key is up again, keys, pads and the mouse are the panels' (`crate::panels::open`) and the game gets none of them. From amertune's classic
//! version.
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::time::{Duration, Instant};

use crate::panels::f1::base::mouse;

const ESCAPE: u8 = 0x1B;
const DELETE: u8 = 0x2E;
pub(crate) const F10: u8 = 0x79;

/// No key pressed for this long: the wait ends, nothing changed.
const LISTEN: Duration = Duration::from_secs(10);
/// The longest a key still down holds the title's input before and after the wait.
const RELEASE: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    Key(u8),
    Remove,
    Cancel,
}

#[derive(Clone, Copy, Debug)]
enum Capture {
    Idle,
    /// The press that chose the row is still down.
    Armed(usize, Instant),
    Listening(usize, Instant),
    /// Answered: the title sees nothing of the answer's key.
    Release(Instant),
}

static CAPTURE: Mutex<Capture> = Mutex::new(Capture::Idle);

/// What is down at a poll of the input.
struct Down<'a> {
    keys: &'a [u8],
    mouse: Option<u8>,
    pad: bool,
    focused: bool,
}

impl Capture {
    fn start(&mut self, at: usize, now: Instant) {
        *self = Capture::Armed(at, now);
    }

    fn at(&self) -> Option<usize> {
        match *self {
            Capture::Armed(at, _) | Capture::Listening(at, _) => Some(at),
            _ => None,
        }
    }

    /// One poll: whether the title gets no input, and the answer if there is one.
    fn step(&mut self, down: &Down, now: Instant) -> (bool, Option<(usize, Answer)>) {
        let up = down.keys.is_empty() && !down.pad;
        match *self {
            Capture::Idle => (false, None),
            Capture::Release(since) => {
                if up || now.duration_since(since) >= RELEASE {
                    *self = Capture::Idle;
                }
                (true, None)
            }
            Capture::Armed(at, _) | Capture::Listening(at, _) if !down.focused => {
                *self = Capture::Idle;
                (true, Some((at, Answer::Cancel)))
            }
            Capture::Armed(at, since) => {
                if up {
                    *self = Capture::Listening(at, now);
                } else if now.duration_since(since) >= RELEASE {
                    *self = Capture::Idle;
                    return (true, Some((at, Answer::Cancel)));
                }
                (true, None)
            }
            // The F10 menu's key keeps its use.
            Capture::Listening(at, _) if down.keys.contains(&F10) => {
                *self = Capture::Idle;
                (false, Some((at, Answer::Cancel)))
            }
            Capture::Listening(at, since) => {
                let modifier = |k: u8| matches!(k, 0x10..=0x12 | 0xA0..=0xA5);
                let key = down
                    .mouse
                    .or_else(|| down.keys.iter().copied().find(|&k| !modifier(k)))
                    .or_else(|| down.keys.first().copied());
                let answer = match key {
                    _ if down.pad || now.duration_since(since) >= LISTEN => Answer::Cancel,
                    Some(ESCAPE) => Answer::Cancel,
                    Some(DELETE) => Answer::Remove,
                    Some(key) => Answer::Key(key),
                    None => return (true, None),
                };
                *self = Capture::Release(now);
                (true, Some((at, answer)))
            }
        }
    }
}

/// Not [`Capture::Idle`]: asked at every message and every frame.
static BUSY: AtomicBool = AtomicBool::new(false);

fn capture() -> std::sync::MutexGuard<'static, Capture> {
    CAPTURE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Whether keys and pads are this module's now.
pub(crate) fn waiting() -> bool {
    BUSY.load(Acquire)
}

/// The control (of `mouse::CONTROLS`) that waits for its key.
pub(crate) fn waits() -> Option<usize> {
    if waiting() { capture().at() } else { None }
}

/// The control `at` waits for its key from now on.
pub(crate) fn start(at: usize) {
    // (Without the panels' thread nobody would end it.)
    if at >= mouse::CONTROLS.len() || !crate::panels::there_are_any() {
        return;
    }
    mouse::set_capturing_rebind(true);
    capture().start(at, Instant::now());
    BUSY.store(true, Release);
}

/// The panels' thread has looked: `keys` and `pad` are down.
pub(crate) fn poll(keys: &[u8], pad: u32) {
    let mut now = capture();
    let listening = matches!(*now, Capture::Listening(..));
    // (A click from before the wait is no answer.)
    let click = if now.at().is_some() { mouse::take_rebind_mouse_vk().filter(|_| listening) } else { None };
    let (_, answer) = now.step(&Down { keys, mouse: click, pad: pad != 0, focused: focused() }, Instant::now());
    BUSY.store(!matches!(*now, Capture::Idle), Release);
    drop(now);
    mouse::clear_menu_clicks();
    let Some((at, answer)) = answer else { return };
    mouse::set_capturing_rebind(false);
    let key = mouse::CONTROLS[at].key;
    let done = match answer {
        // (Esc always opens the pause menu.)
        Answer::Key(vk) if key == "menu" => mouse::clear_control(key).and_then(|_| mouse::add_control_key(key, ESCAPE)).and_then(|_| mouse::add_control_key(key, vk)).map(drop),
        Answer::Remove if key == "menu" => mouse::clear_control(key).and_then(|_| mouse::add_control_key(key, ESCAPE)).map(drop),
        Answer::Key(vk) => mouse::rebind_control(key, vk).map(drop),
        Answer::Remove => mouse::clear_control(key).map(drop),
        Answer::Cancel => Ok(()),
    };
    match (answer, done) {
        (Answer::Cancel, _) => {}
        (_, Ok(())) => tracing::info!("the game's settings screen: {key} = {}", mouse::format_binding(key)),
        (_, Err(why)) => tracing::warn!("the game's settings screen: {key} is not kept: {why}"),
    }
    super::changed_elsewhere();
}

/// The foreground window is one of ours.
fn focused() -> bool {
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut process = 0;
    // SAFETY: plain queries; a null window gives process 0.
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), &mut process);
        process == GetCurrentProcessId()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn down(keys: &[u8]) -> Down<'_> {
        Down { keys, mouse: None, pad: false, focused: true }
    }

    fn listening() -> (Capture, Instant) {
        let now = Instant::now();
        let mut c = Capture::Idle;
        c.start(4, now);
        // The key that chose the row is no answer.
        assert_eq!(c.step(&down(&[0x27]), now), (true, None));
        assert_eq!(c.step(&down(&[]), now), (true, None));
        assert_eq!(c.at(), Some(4));
        (c, now)
    }

    #[test]
    fn the_next_key_answers_and_the_title_never_sees_it() {
        let (mut c, now) = listening();
        assert_eq!(c.step(&down(&[b'K']), now), (true, Some((4, Answer::Key(b'K')))));
        assert_eq!(c.step(&down(&[b'K']), now), (true, None));
        assert_eq!(c.step(&down(&[]), now), (true, None));
        assert_eq!(c.step(&down(&[b'K']), now), (false, None));
    }

    #[test]
    fn a_mouse_button_answers_and_a_modifier_only_alone() {
        let (mut c, now) = listening();
        assert_eq!(c.step(&Down { mouse: Some(5), ..down(&[]) }, now).1, Some((4, Answer::Key(5))));
        let (mut c, now) = listening();
        assert_eq!(c.step(&down(&[0xA0, b'K']), now).1, Some((4, Answer::Key(b'K'))));
        let (mut c, now) = listening();
        assert_eq!(c.step(&down(&[0xA0]), now).1, Some((4, Answer::Key(0xA0))));
    }

    #[test]
    fn the_wait_ends_without_a_change() {
        for (keys, pad, focused, after) in [
            (&[ESCAPE][..], false, true, 0),
            (&[], true, true, 0),
            (&[], false, false, 0),
            (&[], false, true, 10),
            (&[F10], false, true, 0),
        ] {
            let (mut c, now) = listening();
            let answer = c.step(&Down { keys, mouse: None, pad, focused }, now + Duration::from_secs(after)).1;
            assert_eq!(answer, Some((4, Answer::Cancel)), "{keys:?} {pad} {focused} {after}");
            assert_eq!(c.at(), None);
        }
        let (mut c, now) = listening();
        assert_eq!(c.step(&down(&[DELETE]), now).1, Some((4, Answer::Remove)));
        // A key stuck down does not hold the title's input for ever.
        assert!(c.step(&down(&[DELETE]), now + RELEASE).0);
        assert!(!c.step(&down(&[DELETE]), now + RELEASE).0);
    }
}
