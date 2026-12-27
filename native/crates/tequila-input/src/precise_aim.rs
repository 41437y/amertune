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
//! right stick click in assisted aim is assisted -> precise.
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
/// A state change this many frames or fewer after a press is that press's.
const PRESS_FRAMES: u64 = 12;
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

fn recent(at: &AtomicU64) -> bool {
    let at = at.load(Ordering::Relaxed);
    at != 0 && frame().saturating_sub(at) <= PRESS_FRAMES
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
    // Learning, from the player's presses.
    if ASSISTED.load(Ordering::Relaxed) == 0 && recent(&TRIGGER_AT) {
        IDLE.store(from, Ordering::Relaxed);
        ASSISTED.store(to, Ordering::Relaxed);
        tracing::debug!("first-person aim: the aim's states learnt (not aiming, assisted)");
    }
    let (idle, assisted) = (IDLE.load(Ordering::Relaxed), ASSISTED.load(Ordering::Relaxed));
    if assisted == 0 {
        return;
    }
    if PRECISE.load(Ordering::Relaxed) == 0 && from == assisted && to != idle && recent(&CLICK_AT) {
        PRECISE.store(to, Ordering::Relaxed);
        tracing::debug!("first-person aim: the aim's precise state learnt");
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
        TRIGGER_AT.store(now, Ordering::Relaxed);
    } else if !trigger {
        TRIGGER_WAS.store(false, Ordering::Relaxed);
    }
    let click = pad.buttons & RIGHT_STICK != 0;
    if click && !CLICK_WAS.swap(true, Ordering::Relaxed) {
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
        CLICK_AT.store(now, Ordering::Relaxed);
    }
    pad
}

#[cfg(test)]
mod tests {
    use super::*;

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
