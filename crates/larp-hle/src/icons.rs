//! Which button icons the title shows: the player's choice, asked once at the first start on the
//! title screen, before the save profiles, and changed since in the settings menu. The title's
//! prompts follow it at once (`larp_game::prompts::hook`). It never follows the device in use:
//! keyboard, mouse and pads all work whatever the choice.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use larp_game::prompts::Style;
use larp_gpu::overlay::{self, IconsAsk, KeysInvite};

use crate::modules::gameinput::{self, mouse::ControlsMode};
use crate::profiles::picker::Key;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icons {
    Keys,
    Xbox,
    PlayStation,
}

/// In the order they are shown.
const ALL: [Icons; 3] = [Icons::Keys, Icons::Xbox, Icons::PlayStation];

impl Icons {
    /// As kept in the menu's file.
    pub fn name(self) -> &'static str {
        match self {
            Icons::Keys => "keys",
            Icons::Xbox => "xbox",
            Icons::PlayStation => "playstation",
        }
    }

    /// The one kept as `name`; none for `auto`, as of an earlier version.
    pub fn from_name(name: &str) -> Option<Icons> {
        ALL.into_iter().find(|i| i.name().eq_ignore_ascii_case(name.trim()))
    }

    /// What the title's pictures become; none leaves its own, the Xbox ones.
    pub fn style(self) -> Option<Style> {
        match self {
            Icons::Keys => Some(Style::KeyCaps),
            Icons::Xbox => None,
            Icons::PlayStation => Some(Style::PlayStation),
        }
    }
}

/// The choice, from 1 by [`ALL`]; 0 while none was made.
static CHOSEN: AtomicU8 = AtomicU8::new(0);
/// The question is still to be asked in this run.
static WANTED: AtomicBool = AtomicBool::new(false);
/// The keyboard was chosen: the player is told where its keys are changed.
static INVITING: AtomicBool = AtomicBool::new(false);

fn chosen() -> Option<Icons> {
    ALL.get(usize::from(CHOSEN.load(Ordering::Relaxed)).checked_sub(1)?).copied()
}

/// The choice is `icons` from now on; there is nothing more to ask.
pub fn choose(icons: Icons) {
    let i = ALL.iter().position(|&a| a == icons).unwrap_or(0);
    CHOSEN.store(i as u8 + 1, Ordering::Relaxed);
    WANTED.store(false, Ordering::Release);
}

/// What the title shows now: the choice, [`usual`] until there is one.
pub fn now() -> Icons {
    chosen().unwrap_or_else(usual)
}

/// Without a choice: by the controls asked for and the pads there were at the start.
pub fn usual() -> Icons {
    static USUAL: OnceLock<Icons> = OnceLock::new();
    *USUAL.get_or_init(|| {
        by_pads(gameinput::mouse::controls_mode(), gameinput::playstation_pad_present, gameinput::xinput_pad_present)
    })
}

/// [`usual`]'s rule; the pad checks are asked only when needed (an empty XInput slot is slow to
/// answer).
fn by_pads(mode: ControlsMode, playstation_pad: impl FnOnce() -> bool, xinput_pad: impl FnOnce() -> bool) -> Icons {
    if mode == ControlsMode::Mnk {
        Icons::Keys
    } else if playstation_pad() {
        Icons::PlayStation
    } else if mode == ControlsMode::Pad || xinput_pad() {
        Icons::Xbox
    } else {
        Icons::Keys
    }
}

/// The question is asked on the title screen if no choice was made, but in a run nobody plays:
/// the benchmark, scripted input.
pub fn ask_if_new() {
    let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    let alone = larp_gpu::bench::locks_input() || set("LARP_BENCH") || set("LARP_INPUT_SCRIPT");
    WANTED.store(asks(chosen(), alone), Ordering::Release);
}

fn asks(chosen: Option<Icons>, alone: bool) -> bool {
    chosen.is_none() && !alone
}

/// Whether the question is still to be asked, or is being.
pub(crate) fn wanted() -> bool {
    WANTED.load(Ordering::Acquire) || INVITING.load(Ordering::Acquire)
}

const TICK: Duration = Duration::from_millis(33);
/// The question must be on the screen this soon, or the title goes on without it.
const DRAWN_WITHIN: Duration = Duration::from_secs(3);
/// A press this soon after it came up was meant for the title.
const TOO_SOON: Duration = Duration::from_millis(500);

/// The question is on the screen: keys, mouse and pads are its own.
static ASKING: AtomicBool = AtomicBool::new(false);
static MARKED: AtomicUsize = AtomicUsize::new(0);
/// What was down at the last poll; everything while the question does not show, so that a key
/// held as it comes up is no press.
static DOWN: AtomicU32 = AtomicU32::new(u32::MAX);
static SINCE: Mutex<Option<Instant>> = Mutex::new(None);

pub(crate) fn asking() -> bool {
    ASKING.load(Ordering::Acquire)
}

fn show_up(on: bool) {
    if on != asking() {
        DOWN.store(u32::MAX, Ordering::Relaxed);
        *SINCE.lock().unwrap_or_else(|e| e.into_inner()) = on.then(Instant::now);
        ASKING.store(on, Ordering::Release);
    }
}

fn too_soon() -> bool {
    SINCE.lock().unwrap_or_else(|e| e.into_inner()).is_none_or(|s| s.elapsed() < TOO_SOON)
}

/// Asks, if there is to be a question, until it is answered or `still` says that the title
/// screen is gone.
pub(crate) fn ask(still: impl Fn() -> bool) {
    if !wanted() || !still() {
        return;
    }
    let text = larp_core::i18n::text;
    // Without the mouse and keyboard controls, a pad once used leaves the keyboard out.
    let all_work = gameinput::mouse::mnk_enabled();
    let note = if all_work { format!("{} {}", text("icons.ask.change"), text("icons.ask.work")) } else { text("icons.ask.change").to_owned() };
    MARKED.store(ALL.iter().position(|&i| i == usual()).unwrap_or(0), Ordering::Relaxed);
    let mut last = None;
    let mut waiting: Option<Instant> = None;
    while wanted() && still() {
        // As for the save profiles: the settings menu and the pipelines' wait have the place first.
        let menu = crate::settings::is_open();
        if menu || larp_gpu::pipeline::holding_input() {
            show_up(false);
            overlay::icons_gone();
            waiting = None;
            if last.take().is_some() && !menu {
                overlay::hide();
            }
        } else {
            let inviting = INVITING.load(Ordering::Acquire);
            let marked = MARKED.load(Ordering::Relaxed);
            if last != Some((inviting, marked)) {
                if inviting {
                    overlay::show_keys_invite(KeysInvite {
                        title: text("icons.keys.title").to_owned(),
                        text: text("icons.keys.text").to_owned(),
                        button: text("icons.keys.done").to_owned(),
                    });
                } else {
                    overlay::show_icons(IconsAsk {
                        title: text("icons.ask.title").to_owned(),
                        names: ["icons.ask.keys", "icons.ask.xbox", "icons.ask.playstation"].map(|k| text(k).to_owned()),
                        note: note.clone(),
                        marked,
                    });
                }
                last = Some((inviting, marked));
            }
            if overlay::icons_painted() {
                if !asking() {
                    tracing::info!("button icons: asked on the title screen");
                }
                show_up(true);
                waiting = None;
            } else if waiting.get_or_insert_with(Instant::now).elapsed() > DRAWN_WITHIN {
                tracing::warn!("button icons: the question cannot be drawn; the title goes on without it");
                WANTED.store(false, Ordering::Release);
                INVITING.store(false, Ordering::Release);
            }
        }
        std::thread::sleep(TICK);
    }
    INVITING.store(false, Ordering::Release);
    show_up(false);
    overlay::icons_gone();
    if last.is_some() && !crate::settings::is_open() {
        overlay::hide();
    }
}

/// What a press does: the card marked then, and whether it is the answer.
fn press(marked: usize, new: u32) -> (usize, bool) {
    let on = |k: Key| new & (1 << k as u32) != 0;
    if on(Key::Confirm) || on(Key::Enter) {
        (marked, true)
    } else if on(Key::Left) {
        (marked.saturating_sub(1), false)
    } else if on(Key::Right) {
        ((marked + 1).min(ALL.len() - 1), false)
    } else {
        (marked, false)
    }
}

/// One poll of the host's pads and keys while [`asking`].
pub(crate) fn input(down: u32) {
    let new = down & !DOWN.swap(down, Ordering::Relaxed);
    if new == 0 {
        return;
    }
    if INVITING.load(Ordering::Acquire) {
        let closes = [Key::Confirm, Key::Enter, Key::Cancel].iter().any(|&k| new & (1 << k as u32) != 0);
        if closes && !too_soon() {
            INVITING.store(false, Ordering::Release);
        }
        return;
    }
    let (marked, answered) = press(MARKED.load(Ordering::Relaxed), new);
    MARKED.store(marked, Ordering::Relaxed);
    if answered && !too_soon() {
        answer(marked);
    }
}

/// The mouse came to `at` (0 to 1 of the window).
pub(crate) fn mouse_moved(at: (f32, f32)) {
    if let Some(card) = overlay::icons_hit(at).filter(|_| !INVITING.load(Ordering::Acquire)) {
        MARKED.store(card, Ordering::Relaxed);
    }
}

/// The left button went down at `at`.
pub(crate) fn mouse_pressed(at: (f32, f32)) {
    if let Some(card) = overlay::icons_hit(at).filter(|_| !too_soon()) {
        if !INVITING.swap(false, Ordering::AcqRel) {
            answer(card);
        }
    }
}

fn answer(card: usize) {
    let icons = ALL[card];
    if icons == Icons::Keys && gameinput::mouse::mnk_enabled() {
        // (Until the invitation is drawn, the question's places are no longer the mouse's.)
        overlay::icons_gone();
        *SINCE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        INVITING.store(true, Ordering::Release);
    }
    choose(icons);
    let kept = crate::settings::keep_icons(icons);
    tracing::info!(icons = icons.name(), kept, "button icons: chosen by the player");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_choice_is_read_back_and_auto_is_none() {
        for icons in ALL {
            assert_eq!(Icons::from_name(icons.name()), Some(icons));
        }
        assert_eq!(Icons::from_name(" Xbox "), Some(Icons::Xbox));
        for name in ["auto", "", "mouse"] {
            assert_eq!(Icons::from_name(name), None, "{name:?}");
        }
    }

    #[test]
    fn without_a_choice_the_controls_and_pads_decide() {
        assert_eq!(by_pads(ControlsMode::Mnk, || panic!("asked"), || panic!("asked")), Icons::Keys);
        for mode in [ControlsMode::Auto, ControlsMode::Pad] {
            assert_eq!(by_pads(mode, || true, || panic!("asked")), Icons::PlayStation);
        }
        assert_eq!(by_pads(ControlsMode::Auto, || false, || true), Icons::Xbox);
        assert_eq!(by_pads(ControlsMode::Pad, || false, || false), Icons::Xbox);
        assert_eq!(by_pads(ControlsMode::Auto, || false, || false), Icons::Keys);
    }

    #[test]
    fn the_question_is_for_a_player_who_has_not_chosen() {
        assert!(asks(None, false));
        assert!(!asks(None, true));
        assert!(!asks(Some(Icons::Xbox), false));
    }

    #[test]
    fn left_and_right_move_and_only_play_or_enter_answers() {
        let bit = |k: Key| 1u32 << k as u32;
        assert_eq!(press(0, bit(Key::Left)), (0, false));
        assert_eq!(press(0, bit(Key::Right)), (1, false));
        assert_eq!(press(2, bit(Key::Right)), (2, false));
        for key in [Key::Confirm, Key::Enter] {
            assert_eq!(press(1, bit(key)), (1, true));
        }
        for key in [Key::Cancel, Key::Profile, Key::Rename, Key::Erase, Key::Up, Key::Down] {
            assert_eq!(press(1, bit(key)), (1, false), "{key:?}");
        }
    }
}
