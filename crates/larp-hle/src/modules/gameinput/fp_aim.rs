//! First-person aim (F10, the settings' `first_person_aim`;
//! `crate::firstperson`): how each on-foot aim starts while the
//! first-person view is on, build 1.0.2.1 only.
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
//! a left trigger press on foot is not-aiming -> assisted, the one that
//! follows a right stick click in assisted aim is assisted -> precise. They
//! are learnt anew at every press, as not every aim enters the same state:
//! the first one of a new game was seen to enter another than the aims with
//! a weapon after it, and learnt once it left those without their click for
//! the whole session. How long a change may take after its press is a time,
//! not a number of frames: a weapon put away is drawn first.
//!
//! `LARP_AIM_TRACE=1` says in the log what each press on foot led to.
//!
//! Nothing is pressed in the third-person view, in a vehicle (left trigger
//! = brake, right stick click = look behind), out of play, on the map, or
//! while the settings overlay or a pipeline prewarm holds the input.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use super::{PadState, RIGHT_STICK};
use crate::firstperson::{AIM_IRONSIGHT, AIM_REMEMBER};

/// The first 16 hex digits of build 1.0.2.1's BLAKE3 hash.
const BUILD_1_0_2_1: &str = "b99f876b74d4a77f";
/// The listener of the aim's state changes, and its first bytes
/// (push r15; push r14; push r13).
const LISTENER_RVA: usize = 0x0110_9dd0;
const LISTENER_ENTRY: &[u8] = &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
/// The local player's ped (a `.data` global; `crate::vehicle`'s).
const LOCAL_PLAYER: usize = 0x0ab5_6e38;

/// Trigger past this: aiming.
const TRIGGER_DOWN: f32 = 0.5;
/// A state change this long or less after a press is that press's (ms): the
/// trigger's while it is still held, and the right stick click's.
const TRIGGER_MS: u64 = 1500;
const CLICK_MS: u64 = 500;
/// Frames the click is held, at least (and one poll).
const CLICK_FRAMES: u64 = 2;

static BASE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);

/// The aim's states, as last learnt (0: not yet).
static IDLE: AtomicU64 = AtomicU64::new(0);
static ASSISTED: AtomicU64 = AtomicU64::new(0);
static PRECISE: AtomicU64 = AtomicU64::new(0);
/// When the left trigger was pressed on foot (until a change follows, or it is
/// let go), and the last right stick click ([`ms`]; 0: none).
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

fn frame() -> u64 {
    larp_gpu::queue::presented() + 1
}

/// The time since the first call, in ms (+1: 0 is "none").
fn ms() -> u64 {
    static START: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(std::time::Instant::now);
    START.elapsed().as_millis() as u64 + 1
}

/// Whether what is noted in `at` was `within` ms or less before `now`.
fn recent(at: &AtomicU64, now: u64, within: u64) -> bool {
    let at = at.load(Ordering::Relaxed);
    at != 0 && now.saturating_sub(at) <= within
}

/// Whether every press is told in the log (`LARP_AIM_TRACE=1`).
fn traced() -> bool {
    static ON: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("LARP_AIM_TRACE").is_ok_and(|v| v.trim() == "1"));
    *ON
}

/// Learns the aim's states from a change that follows a press of the player's:
/// at every press, as the first aim's state may not be the next one's.
/// `now`: [`ms`].
fn learn(from: u64, to: u64, now: u64) {
    let precise = PRECISE.load(Ordering::Relaxed);
    // Assisted -> precise teaches nothing. An aim that starts in what was learnt
    // as the precise state does: that one was an assisted state, entered from
    // another one shortly after a click.
    let made_precise = to == precise && from == ASSISTED.load(Ordering::Relaxed);
    if recent(&TRIGGER_AT, now, TRIGGER_MS) && !made_precise {
        // (Only the first change after the press is the press's.)
        TRIGGER_AT.store(0, Ordering::Relaxed);
        IDLE.store(from, Ordering::Relaxed);
        if ASSISTED.swap(to, Ordering::Relaxed) != to || to == precise {
            // (The precise state was the one reached from the assisted one before.)
            PRECISE.store(0, Ordering::Relaxed);
            tracing::debug!("first-person aim: the aim's states learnt (not aiming, assisted)");
        }
        return;
    }
    let assisted = ASSISTED.load(Ordering::Relaxed);
    let clicked = recent(&CLICK_AT, now, CLICK_MS);
    if assisted != 0 && from == assisted && to != IDLE.load(Ordering::Relaxed) && clicked && precise != to {
        PRECISE.store(to, Ordering::Relaxed);
        if traced() {
            let after_ms = now.saturating_sub(CLICK_AT.load(Ordering::Relaxed));
            tracing::info!(from, to, after_ms, "first-person aim: the aim's precise state learnt from the click");
        }
    }
}

/// Hooks the listener of the aim's state changes, if the image is build
/// 1.0.2.1. Call before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    if !blake3_hex.to_ascii_lowercase().starts_with(BUILD_1_0_2_1) {
        return;
    }
    BASE.store(base, Ordering::Release);
    // SAFETY: the image is build 1.0.2.1 (its hash), mapped at `base`, and no title thread runs
    // yet; the hook keeps the method's registers and stack.
    match unsafe {
        larp_loader::detour(base + LISTENER_RVA, LISTENER_ENTRY, &[], listener_hook as *const () as usize, &ORIGINAL)
    } {
        Ok(()) => tracing::debug!("first-person aim: the aim's state listener hooked"),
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

/// Whether this change is an aim that starts assisted and is to start precise.
fn click_wanted(from: u64, to: u64, mode: u8) -> bool {
    let starts = from == IDLE.load(Ordering::Relaxed) && to == ASSISTED.load(Ordering::Relaxed);
    starts && (mode == AIM_IRONSIGHT || (mode == AIM_REMEMBER && ENDED_PRECISE.load(Ordering::Relaxed)))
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
    let now = ms();
    let pressed = traced() && recent(&TRIGGER_AT, now, TRIGGER_MS);
    learn(from, to, now);
    let (idle, assisted) = (IDLE.load(Ordering::Relaxed), ASSISTED.load(Ordering::Relaxed));
    let precise = PRECISE.load(Ordering::Relaxed);
    if pressed {
        tracing::info!(
            from, to, idle, assisted, precise,
            option = crate::firstperson::aim(),
            may_press = MAY_PRESS.load(Ordering::Relaxed),
            "first-person aim: the change after the trigger"
        );
    }
    if assisted == 0 {
        return;
    }
    // For the ironsight field of view: whether the aim is precise now.
    crate::firstperson::set_aim_precise(precise != 0 && to == precise);
    // An aim ends: its mode, for Remember.
    if to == idle && precise != 0 {
        if from == precise {
            ENDED_PRECISE.store(true, Ordering::Relaxed);
        } else if from == assisted {
            ENDED_PRECISE.store(false, Ordering::Relaxed);
        }
    }
    // An aim starts assisted: the click, if it is to start precise.
    if MAY_PRESS.load(Ordering::Relaxed) && click_wanted(from, to, crate::firstperson::aim()) {
        CLICK_FROM.store(frame(), Ordering::Release);
        CLICK_UNSEEN.store(true, Ordering::Release);
        if traced() {
            tracing::info!("first-person aim: the click is asked for");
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

/// Notes the left trigger's press, if an aim can follow it (`may_aim`), and forgets it when it is let go.
fn note_trigger(down: bool, now: u64, may_aim: impl FnOnce() -> bool) -> bool {
    if !down {
        TRIGGER_WAS.store(false, Ordering::Relaxed);
        TRIGGER_AT.store(0, Ordering::Relaxed);
        return false;
    }
    if TRIGGER_WAS.swap(true, Ordering::Relaxed) {
        return false;
    }
    let noted = may_aim();
    TRIGGER_AT.store(if noted { now } else { 0 }, Ordering::Relaxed);
    noted
}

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
/// when it holds one. `blocked`: the settings overlay or a pipeline prewarm
/// holds the input.
pub(super) fn filter(mut pad: PadState, blocked: bool) -> PadState {
    if BASE.load(Ordering::Relaxed) == 0 {
        return pad;
    }
    let now = frame();
    let at = ms();
    // (In a vehicle it brakes, in a menu it turns pages: no aim follows.)
    let may_aim = || !blocked && crate::vehicle::on_foot_in_play();
    if note_trigger(pad.left_trigger > TRIGGER_DOWN, at, may_aim) && traced() {
        tracing::info!(
            option = crate::firstperson::aim(),
            first_person = crate::firstperson::active(),
            idle = IDLE.load(Ordering::Relaxed),
            assisted = ASSISTED.load(Ordering::Relaxed),
            precise = PRECISE.load(Ordering::Relaxed),
            "first-person aim: the trigger is pressed on foot"
        );
    }
    let click = pad.buttons & RIGHT_STICK != 0;
    if click && !CLICK_WAS.swap(true, Ordering::Relaxed) {
        CLICK_AT.store(at, Ordering::Relaxed);
    } else if !click {
        CLICK_WAS.store(false, Ordering::Relaxed);
    }
    // Asked only when an aim is to be pressed for: the seat is read then.
    // First person by the option, or by the camera cycle (View), which
    // leaves the option off and puts the title's own view in first person.
    let first_person = crate::firstperson::active();
    let wanted = first_person && crate::firstperson::aim() != crate::firstperson::AIM_CLASSIC;
    let may = wanted && !blocked && crate::vehicle::on_foot_in_play();
    MAY_PRESS.store(may, Ordering::Relaxed);
    if click_now(now) && may {
        pad.buttons |= RIGHT_STICK;
        CLICK_AT.store(at, Ordering::Relaxed);
    }
    pad
}

#[cfg(test)]
mod tests {
    use super::*;

    fn states() -> (u64, u64, u64) {
        (IDLE.load(Ordering::Relaxed), ASSISTED.load(Ordering::Relaxed), PRECISE.load(Ordering::Relaxed))
    }

    // One test, as the states are one: the time is told, not the clock's.
    #[test]
    fn the_states_are_learnt_at_every_press() {
        let press = |now| assert!(note_trigger(true, now, || true));
        let release = |now| assert!(!note_trigger(false, now, || true));
        let click = |now| CLICK_AT.store(now, Ordering::Relaxed);
        for state in [&IDLE, &ASSISTED, &PRECISE, &TRIGGER_AT, &CLICK_AT] {
            state.store(0, Ordering::Relaxed);
        }
        // Without a press nothing is learnt.
        learn(8, 9, 1000);
        assert_eq!(states(), (0, 0, 0));

        // A first change that is not the aim's, and its end: not kept.
        press(2000);
        learn(1, 2, 2050);
        learn(2, 1, 2100);
        assert_eq!(states(), (1, 2, 0));
        release(2200);
        press(3000);
        learn(1, 3, 3050);
        click(3060);
        learn(3, 4, 3100);
        assert_eq!(states(), (1, 3, 4));
        // The end of the aim and the next one leave them as they are.
        release(3500);
        learn(4, 1, 3510);
        press(4000);
        learn(1, 3, 4050);
        assert_eq!(states(), (1, 3, 4));
        release(4500);

        // Held on, a second change is not the press's.
        press(5000);
        learn(1, 3, 5050);
        learn(3, 7, 5100);
        assert_eq!(states(), (1, 3, 4));
        release(5500);

        // A weapon that is drawn first: 13 frames at 22 FPS (590 ms), and up to 1.5 s.
        press(6000);
        learn(1, 5, 6590);
        assert_eq!(states(), (1, 5, 0));
        release(7000);
        press(8000);
        learn(1, 3, 9500);
        assert_eq!(states(), (1, 3, 0));
        release(9600);
        press(10_000);
        learn(1, 5, 11_501);
        assert_eq!(states(), (1, 3, 0));
        // Let go before the change: not the press's.
        release(12_000);
        press(13_000);
        release(13_100);
        learn(1, 5, 13_200);
        assert_eq!(states(), (1, 3, 0));

        // The click's half second.
        click(14_000);
        learn(3, 4, 14_501);
        assert_eq!(states(), (1, 3, 0));
        click(15_000);
        learn(3, 4, 15_500);
        assert_eq!(states(), (1, 3, 4));

        // Pressed in a vehicle or a menu: nothing, also once out of it with the trigger still held.
        assert!(!note_trigger(true, 16_000, || false));
        assert!(!note_trigger(true, 16_100, || true));
        learn(1, 9, 16_200);
        assert_eq!(states(), (1, 3, 4));
        release(16_300);

        // Other states altogether: learnt at the next aim, the old precise one dropped.
        press(17_000);
        learn(0x101, 0x103, 17_050);
        assert_eq!(states(), (0x101, 0x103, 0));
        click(17_060);
        learn(0x103, 0x104, 17_100);
        assert_eq!(states(), (0x101, 0x103, 0x104));
        release(17_500);

        // From the assisted state to the precise one: nothing changes.
        press(19_000);
        learn(0x103, 0x104, 19_050);
        assert_eq!(states(), (0x101, 0x103, 0x104));
        release(19_500);

        // The old precise address as the assisted state, reached from an unknown one.
        press(20_000);
        learn(0x201, 0x104, 20_050);
        assert_eq!(states(), (0x201, 0x104, 0));
        click(20_060);
        learn(0x104, 0x205, 20_100);
        assert_eq!(states(), (0x201, 0x104, 0x205));
        release(20_500);
        // An aim that starts in the precise state: that is the assisted one.
        press(21_000);
        learn(0x201, 0x205, 21_050);
        assert_eq!(states(), (0x201, 0x205, 0));
        release(21_500);

        // A new game as a log has it (2026-12-27): the first aim enters another state than those with a weapon.
        const NONE: u64 = 0x1_2c1d_dd60;
        const FIRST: u64 = NONE + 0x100;
        const WEAPON: u64 = NONE + 0xe0;
        const IRONSIGHT: u64 = NONE + 0xc0;
        for state in [&IDLE, &ASSISTED, &PRECISE, &TRIGGER_AT, &CLICK_AT] {
            state.store(0, Ordering::Relaxed);
        }
        // An aim to `to`: whether the click is asked for, as the hook does it.
        let aim = |to, now| {
            press(now);
            learn(NONE, to, now + 50);
            click_wanted(NONE, to, AIM_IRONSIGHT)
        };
        // The first one: its click leads to no precise state.
        assert!(aim(FIRST, 30_000));
        click(30_060);
        learn(FIRST, NONE, 31_000);
        assert_eq!(states(), (NONE, FIRST, 0));
        release(31_010);
        // With a weapon: the click is asked for, and leads to the precise state.
        assert!(aim(WEAPON, 40_000));
        click(40_060);
        learn(WEAPON, IRONSIGHT, 40_100);
        assert_eq!(states(), (NONE, WEAPON, IRONSIGHT));
        learn(IRONSIGHT, NONE, 41_000);
        release(41_010);
        assert!(aim(WEAPON, 42_000));
        assert_eq!(states(), (NONE, WEAPON, IRONSIGHT));
        release(43_000);
        // As the first one again, then with the weapon again.
        assert!(aim(FIRST, 50_000));
        release(51_000);
        assert!(aim(WEAPON, 60_000));
        click(60_060);
        learn(WEAPON, IRONSIGHT, 60_100);
        assert_eq!(states(), (NONE, WEAPON, IRONSIGHT));
        assert!(!click_wanted(NONE, WEAPON, crate::firstperson::AIM_CLASSIC));
        release(61_000);
        // From the first one straight to the weapon's, just after the click: learnt as precise, until the next aim.
        assert!(aim(FIRST, 70_000));
        click(70_060);
        learn(FIRST, WEAPON, 70_300);
        assert_eq!(states(), (NONE, FIRST, WEAPON));
        learn(WEAPON, NONE, 71_000);
        release(71_010);
        assert!(aim(WEAPON, 80_000));
        assert_eq!(states(), (NONE, WEAPON, 0));
        click(80_060);
        learn(WEAPON, IRONSIGHT, 80_100);
        assert_eq!(states(), (NONE, WEAPON, IRONSIGHT));
        release(81_000);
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
