//! First-person aim (the setting `first_person_aim`): how each on-foot aim
//! starts while the first-person view is on. From amertune's classic version
//! (`larp-hle` `fp_aim.rs`).
//!
//! - Classic: the title's own start, its assisted aim; nothing is pressed.
//! - Ironsight: every aim starts precise.
//! - Remember: each aim starts in the mode the last one ended in (a right
//!   stick click of the player's during an aim switches it, and is kept).
//!
//! How: the title's aim is a state machine whose changes reach a listener
//! method (title+0x1109dd0, a virtual of the player's) with an event: type
//! 1 at +0, the state left at +0x10, the state entered at +0x20. The hook
//! there sees the local player's aim enter its assisted state and, when the
//! aim is to start precise, has the right stick clicked for the title on the
//! very next pad poll, held for two presented frames: the click the title
//! itself switches to precise aim on, at the first moment it takes it (a
//! fixed delay after the trigger was later, or too early on a slow frame).
//! Where the title keeps the mode itself, so that it could be set without a
//! click, is not known: it is a rule of the aim's state graph, in the
//! title's data.
//!
//! The states are learnt from what the player does: the change that follows
//! a left trigger press is not-aiming -> assisted, the one that follows a
//! right stick click in assisted aim is assisted -> precise. They are learnt
//! again at every press, so that a wrong one does not last.
//!
//! Nothing is pressed in the third-person view, in a vehicle (left trigger
//! = brake, right stick click = look behind), out of play, on the map, or
//! while a menu of ours holds the input.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};

use std::sync::LazyLock;
use std::time::{Duration, Instant};

use crate::pad::{PadState, RIGHT_STICK};

/// How an aim starts: as the title has it (assisted; nothing is pressed), precise, or as the last one ended.
const CLASSIC: u8 = 0;
const IRONSIGHT: u8 = 1;
const REMEMBER: u8 = 2;

/// The listener of the aim's state changes, and its first bytes
/// (push r15; push r14; push r13).
const LISTENER_RVA: usize = 0x0110_9dd0;
const LISTENER_ENTRY: &[u8] = &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
/// The local player's ped (a `.data` global; `crate::vehicle`'s).
const LOCAL_PLAYER: usize = 0x0ab5_6e38;

/// Trigger past this: aiming.
const TRIGGER_DOWN: f32 = 0.5;
/// A state change so long after a press, in ms, is still that press's: for the trigger, while it is held (a weapon that is put away has to be drawn
/// first, 0.6 s and more), and for the click.
const DRAWN_MS: u64 = 1500;
const CLICKED_MS: u64 = 500;
/// Frames the click is held, at least (and one poll).
const CLICK_FRAMES: u64 = 2;

static BASE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);

/// The aim's states, learnt (0: not yet).
static IDLE: AtomicU64 = AtomicU64::new(0);
static ASSISTED: AtomicU64 = AtomicU64::new(0);
static PRECISE: AtomicU64 = AtomicU64::new(0);
/// The frames of the last left trigger press and right stick click (+1; 0: none).
static TRIGGER_AT: AtomicU64 = AtomicU64::new(0);
static CLICK_AT: AtomicU64 = AtomicU64::new(0);
/// And their times, in ms since the start.
static TRIGGER_MS: AtomicU64 = AtomicU64::new(0);
static CLICK_MS: AtomicU64 = AtomicU64::new(0);
/// Remember: the last aim ended precise.
static ENDED_PRECISE: AtomicBool = AtomicBool::new(false);
/// The click asked for: from this frame (+1; 0: none), and whether no poll has
/// carried it yet.
static CLICK_FROM: AtomicU64 = AtomicU64::new(0);
static CLICK_UNSEEN: AtomicBool = AtomicBool::new(false);
/// Whether the layer may press now (first-person view, on foot, in play, no
/// overlay): the last poll's answer, for the hook.
static MAY_PRESS: AtomicBool = AtomicBool::new(false);

/// The player looks through the character's eyes.
static THROUGH_THE_EYES: AtomicBool = AtomicBool::new(false);
static MODE: AtomicU8 = AtomicU8::new(CLASSIC);
/// The aim is precise now, and when that last changed (ms since start).
static PRECISE_NOW: AtomicBool = AtomicBool::new(false);
static CHANGED_MS: AtomicU64 = AtomicU64::new(0);
static START: LazyLock<Instant> = LazyLock::new(Instant::now);

/// Whether the view is the first-person one: said at every choice of the camera.
pub fn through_the_eyes(yes: bool) {
    THROUGH_THE_EYES.store(yes, Ordering::Relaxed);
}

/// The option's value.
pub fn set(mode: u8) {
    MODE.store(mode.min(REMEMBER), Ordering::Release);
}

fn is_precise(precise: bool) {
    if PRECISE_NOW.swap(precise, Ordering::AcqRel) != precise {
        CHANGED_MS.store(START.elapsed().as_millis() as u64, Ordering::Release);
    }
}

/// Whether the aim is precise now, and how long since it last switched.
pub fn now() -> (bool, Duration) {
    let since = (START.elapsed().as_millis() as u64).saturating_sub(CHANGED_MS.load(Ordering::Acquire));
    (PRECISE_NOW.load(Ordering::Acquire), Duration::from_millis(since))
}

fn frame() -> u64 {
    crate::progress().0 + 1
}

fn ms() -> u64 {
    START.elapsed().as_millis() as u64
}

/// Whether a change at `now` is that of the press of the trigger (a press teaches once), or of the click.
fn of_trigger(now: u64) -> bool {
    let waits = TRIGGER_AT.load(Ordering::Relaxed) != 0 && TRIGGER_WAS.load(Ordering::Relaxed);
    waits && now.saturating_sub(TRIGGER_MS.load(Ordering::Relaxed)) <= DRAWN_MS
}

fn of_click(now: u64) -> bool {
    CLICK_AT.load(Ordering::Relaxed) != 0 && now.saturating_sub(CLICK_MS.load(Ordering::Relaxed)) <= CLICKED_MS
}

/// Hooks the listener of the aim's state changes.
///
/// # Safety
/// The program of this build is mapped at `base` and nothing of it runs yet.
pub(super) unsafe fn install(base: usize) {
    // SAFETY: by contract; the bytes are compared, and the hook keeps the method's registers and stack.
    match unsafe { larp_loader::detour(base + LISTENER_RVA, LISTENER_ENTRY, &[], listener_hook as *const () as usize, &ORIGINAL) } {
        Ok(()) => BASE.store(base, Ordering::Release),
        Err(e) => tracing::warn!("first-person aim: the aim's state listener not hooked: {e}; the option does nothing"),
    }
}

fn read_u64(at: u64) -> Option<u64> {
    if at < 0x1_0000 || (at >> 47) != 0 {
        return None;
    }
    // SAFETY: checked to be a user-space address; the title's objects, read as the title reads them.
    Some(unsafe { (at as *const u64).read_unaligned() })
}

/// Learns the aim's states from the change that follows a press of the player's: one change for each press of the trigger.
fn learn(from: u64, to: u64, now: u64) {
    let precise = PRECISE.load(Ordering::Relaxed);
    let (idle, assisted) = (IDLE.load(Ordering::Relaxed), ASSISTED.load(Ordering::Relaxed));
    // (The title can make its states again, one of them where another was: the known precise state is it only when reached from the
    // assisted one.)
    let is_precise = to == precise && from == assisted;
    if of_trigger(now) && !is_precise {
        TRIGGER_AT.store(0, Ordering::Relaxed);
        IDLE.store(from, Ordering::Relaxed);
        if ASSISTED.swap(to, Ordering::Relaxed) != to {
            // (The precise state belongs to the assisted one it was reached from.)
            PRECISE.store(0, Ordering::Relaxed);
            tracing::debug!("first-person aim: the aim's states learnt (not aiming, assisted)");
        }
        return;
    }
    if assisted != 0 && from == assisted && to != idle && of_click(now) && precise != to {
        PRECISE.store(to, Ordering::Relaxed);
        tracing::debug!("first-person aim: the aim's precise state learnt");
    }
}

/// At the listener's entry, on the title's thread: `this`, the event.
extern "C" fn state_event(this: usize, event: usize) {
    let b = BASE.load(Ordering::Relaxed) as u64;
    if b == 0 || this == 0 || event == 0 {
        return;
    }
    // SAFETY: the title's own event, as the listener reads it.
    if unsafe { (event as *const u32).read_unaligned() } != 1 {
        return;
    }
    let player = read_u64(b + LOCAL_PLAYER as u64);
    if player.is_none() || read_u64(this as u64 + 0x10) != player {
        return;
    }
    let (Some(from), Some(to)) = (read_u64(event as u64 + 0x10), read_u64(event as u64 + 0x20)) else { return };
    if from == 0 || to == 0 || from == to {
        return;
    }
    learn(from, to, ms());
    let (idle, assisted) = (IDLE.load(Ordering::Relaxed), ASSISTED.load(Ordering::Relaxed));
    if assisted == 0 {
        return;
    }
    let precise = PRECISE.load(Ordering::Relaxed);
    // For the ironsight field of view: whether the aim is precise now.
    is_precise(precise != 0 && to == precise);
    // An aim ends: its mode, for Remember.
    if to == idle && precise != 0 {
        if from == precise {
            ENDED_PRECISE.store(true, Ordering::Relaxed);
        } else if from == assisted {
            ENDED_PRECISE.store(false, Ordering::Relaxed);
        }
    }
    // An aim starts assisted: the click, if it is to start precise.
    if from == idle && to == assisted && MAY_PRESS.load(Ordering::Relaxed) {
        let mode = MODE.load(Ordering::Acquire);
        let precise_wanted =
            mode == IRONSIGHT || (mode == REMEMBER && ENDED_PRECISE.load(Ordering::Relaxed));
        if precise_wanted {
            CLICK_FROM.store(frame(), Ordering::Release);
            CLICK_UNSEEN.store(true, Ordering::Release);
        }
    }
}

/// In place of the listener: every register a caller may pass something in
/// is kept over [`state_event`] (called with its shadow space, the stack on
/// 16 bytes), then the listener runs as it was.
#[unsafe(naked)]
extern "C" fn listener_hook() {
    core::arch::naked_asm!(
        "pushfq",
        "push rax",
        "push rcx",
        "push rdx",
        "push r8",
        "push r9",
        "push r10",
        "push r11",
        "sub rsp, 0x88",
        "movups [rsp + 0x20], xmm0",
        "movups [rsp + 0x30], xmm1",
        "movups [rsp + 0x40], xmm2",
        "movups [rsp + 0x50], xmm3",
        "movups [rsp + 0x60], xmm4",
        "movups [rsp + 0x70], xmm5",
        "call {event}",
        "movups xmm0, [rsp + 0x20]",
        "movups xmm1, [rsp + 0x30]",
        "movups xmm2, [rsp + 0x40]",
        "movups xmm3, [rsp + 0x50]",
        "movups xmm4, [rsp + 0x60]",
        "movups xmm5, [rsp + 0x70]",
        "add rsp, 0x88",
        "pop r11",
        "pop r10",
        "pop r9",
        "pop r8",
        "pop rdx",
        "pop rcx",
        "pop rax",
        "popfq",
        "jmp qword ptr [rip + {original}]",
        event = sym state_event,
        original = sym ORIGINAL,
    )
}

/// The press edges seen by the polls.
static TRIGGER_WAS: AtomicBool = AtomicBool::new(false);
static CLICK_WAS: AtomicBool = AtomicBool::new(false);

/// Whether the click is held in this poll (see [`CLICK_FROM`]).
fn click_now(now: u64) -> bool {
    let from = CLICK_FROM.load(Ordering::Acquire);
    if from == 0 {
        return false;
    }
    if CLICK_UNSEEN.swap(false, Ordering::AcqRel) || now < from + CLICK_FRAMES {
        return true;
    }
    CLICK_FROM.store(0, Ordering::Release);
    false
}

/// The title's pad for this poll: the host's, with the layer's click on top
/// when it holds one. `blocked`: the settings menu holds the
/// input.
pub(super) fn filter(mut pad: PadState, blocked: bool) -> PadState {
    if BASE.load(Ordering::Relaxed) == 0 {
        return pad;
    }
    let now = frame();
    let trigger = pad.left_trigger > TRIGGER_DOWN;
    if trigger && !TRIGGER_WAS.swap(true, Ordering::Relaxed) {
        // (The brake of a vehicle, or a press out of play, teaches nothing.)
        let aims = !blocked && crate::vehicle::on_foot_in_play();
        TRIGGER_MS.store(ms(), Ordering::Relaxed);
        TRIGGER_AT.store(if aims { now } else { 0 }, Ordering::Relaxed);
    } else if !trigger {
        TRIGGER_WAS.store(false, Ordering::Relaxed);
        TRIGGER_AT.store(0, Ordering::Relaxed);
    }
    let click = pad.buttons & RIGHT_STICK != 0;
    if click && !CLICK_WAS.swap(true, Ordering::Relaxed) {
        CLICK_MS.store(ms(), Ordering::Relaxed);
        CLICK_AT.store(now, Ordering::Relaxed);
    } else if !click {
        CLICK_WAS.store(false, Ordering::Relaxed);
    }
    // Asked only when an aim is to be pressed for: the seat is read then.
    // First person by the option, or by the camera cycle (View), which
    // leaves the option off and puts the title's own view in first person.
    let wanted = THROUGH_THE_EYES.load(Ordering::Relaxed) && MODE.load(Ordering::Acquire) != CLASSIC;
    let may = wanted && !blocked && crate::vehicle::on_foot_in_play();
    MAY_PRESS.store(may, Ordering::Relaxed);
    if click_now(now) && may {
        pad.buttons |= RIGHT_STICK;
        CLICK_MS.store(ms(), Ordering::Relaxed);
        CLICK_AT.store(now, Ordering::Relaxed);
    }
    pad
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrong_first_change_does_not_last_and_a_late_one_counts_while_the_trigger_is_held() {
        const NOT_AIMING: u64 = 1;
        const OTHER: u64 = 2;
        const WEAPON: u64 = 3;
        const WEAPON_PRECISE: u64 = 4;
        let states = || [&IDLE, &ASSISTED, &PRECISE].map(|state| state.load(Ordering::Relaxed));
        let trigger = |at: u64| {
            TRIGGER_AT.store(1, Ordering::Relaxed);
            TRIGGER_MS.store(at, Ordering::Relaxed);
            TRIGGER_WAS.store(true, Ordering::Relaxed);
        };
        trigger(1000);
        learn(NOT_AIMING, OTHER, 1000);
        assert_eq!(states(), [NOT_AIMING, OTHER, 0]);
        // (A press teaches once.)
        learn(OTHER, NOT_AIMING, 1100);
        assert_eq!(states(), [NOT_AIMING, OTHER, 0]);
        // Too late; then the trigger let go meanwhile.
        trigger(2000);
        learn(NOT_AIMING, WEAPON, 2001 + DRAWN_MS);
        trigger(4000);
        TRIGGER_WAS.store(false, Ordering::Relaxed);
        learn(NOT_AIMING, WEAPON, 4100);
        assert_eq!(states(), [NOT_AIMING, OTHER, 0]);
        // The weapon is drawn first.
        trigger(5000);
        learn(NOT_AIMING, WEAPON, 5000 + DRAWN_MS);
        assert_eq!(states(), [NOT_AIMING, WEAPON, 0]);
        CLICK_AT.store(1, Ordering::Relaxed);
        CLICK_MS.store(7000, Ordering::Relaxed);
        learn(WEAPON, WEAPON_PRECISE, 7001 + CLICKED_MS);
        assert_eq!(states(), [NOT_AIMING, WEAPON, 0]);
        learn(WEAPON, WEAPON_PRECISE, 7200);
        assert_eq!(states(), [NOT_AIMING, WEAPON, WEAPON_PRECISE]);
        learn(WEAPON_PRECISE, NOT_AIMING, 7300);
        trigger(8000);
        learn(NOT_AIMING, WEAPON, 8000);
        assert_eq!(states(), [NOT_AIMING, WEAPON, WEAPON_PRECISE]);
        // The precise state, reached from the assisted one.
        trigger(9000);
        learn(WEAPON, WEAPON_PRECISE, 9000);
        assert_eq!(states(), [NOT_AIMING, WEAPON, WEAPON_PRECISE]);
        // The states are made again: the new assisted one is where the precise one was.
        const NEW_NOT_AIMING: u64 = 5;
        trigger(10_000);
        learn(NEW_NOT_AIMING, WEAPON_PRECISE, 10_000);
        assert_eq!(states(), [NEW_NOT_AIMING, WEAPON_PRECISE, 0]);
        // As seen in a new game: the first aim is of another kind (0x100 after the state of who does not aim), all those that follow are the weapon's.
        const REST: u64 = 0x12c1ddd60;
        trigger(20_000);
        learn(REST, REST + 0x100, 20_089);
        assert_eq!(states(), [REST, REST + 0x100, 0]);
        trigger(30_000);
        learn(REST, REST + 0xe0, 30_005);
        assert_eq!(states(), [REST, REST + 0xe0, 0]);
        // The click goes out in that other aim, and the weapon's own comes right after it: taken for the precise one, until the next press.
        trigger(40_000);
        learn(REST, REST + 0x100, 40_000);
        CLICK_AT.store(1, Ordering::Relaxed);
        CLICK_MS.store(40_020, Ordering::Relaxed);
        learn(REST + 0x100, REST + 0xe0, 40_300);
        learn(REST + 0xe0, REST, 41_000);
        trigger(42_000);
        learn(REST, REST + 0xe0, 42_000);
        assert_eq!(states(), [REST, REST + 0xe0, 0]);
        TRIGGER_WAS.store(false, Ordering::Relaxed);
    }

    #[test]
    fn the_click_lasts_one_poll_and_two_frames() {
        CLICK_FROM.store(10, Ordering::Release);
        CLICK_UNSEEN.store(true, Ordering::Release);
        // The first poll carries it whatever the frame.
        assert!(click_now(50));
        CLICK_FROM.store(10, Ordering::Release);
        assert!(click_now(10));
        assert!(click_now(11));
        assert!(!click_now(12));
        assert!(!click_now(13));
    }
}
