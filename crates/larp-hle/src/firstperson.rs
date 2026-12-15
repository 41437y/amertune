//! The title's first-person view, which no control of its reaches
//! (`larp_game::hooks::FirstPerson`): the settings' `first_person`, its
//! row of the menu, or F7.
//!
//! The title's own test for that view is true when its view mode is 2; its
//! camera selector then picks the first-person camera. While the option is
//! on, the mode is kept at 2 from the selector's entry ([`selecting`]),
//! which runs on the title's camera thread; switched off, the value found
//! there is put back. A short black cut, as when the title changes view.
//! The hook: `apps/larp` `hooks.rs` `first_person`.
//!
//! Its aim (the settings' `first_person_aim`): how each on-foot aim starts
//! while the view is on, applied to the pad by `gameinput::fp_aim`.
//!
//! In the camera cycle (the settings' `first_person_cycle`,
//! `gameinput::fp_cycle`): the view button (Back) cycles the title's
//! camera distances; with the option on, the first-person view comes after
//! the last of them, before the cycle wraps to the first. The cycle is
//! learnt from the title: each change of its view mode that follows a press
//! of the view button is one step (the mode `from`, the mode `to`); the
//! step whose `to` is the lowest mode seen is the wrap, and the first-person
//! view goes in its place.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};

const FIRST_PERSON: u32 = 2;

static ON: AtomicBool = AtomicBool::new(false);
/// The mode is ours, and what the title's was.
static HELD: AtomicBool = AtomicBool::new(false);
static SAVED: AtomicU32 = AtomicU32::new(0);

/// The option's value (`crate::settings`).
pub fn set(on: bool) {
    ON.store(on, Ordering::Release);
}

pub fn on() -> bool {
    ON.load(Ordering::Acquire)
}

/// The camera cycle option's value (`crate::settings`).
static CYCLE: AtomicBool = AtomicBool::new(false);

pub fn set_cycle(on: bool) {
    CYCLE.store(on, Ordering::Release);
}

pub fn cycle() -> bool {
    CYCLE.load(Ordering::Acquire)
}

/// The title's own view mode as last seen (none while ours is held).
const UNKNOWN: u32 = u32::MAX;
static TITLE_MODE: AtomicU32 = AtomicU32::new(UNKNOWN);
/// The cycle's steps learnt: `from << 32 | to`, 0 for none.
const STEPS: usize = 8;
static STEP: [std::sync::atomic::AtomicU64; STEPS] = [const { std::sync::atomic::AtomicU64::new(0) }; STEPS];
/// When the view button was last pressed (ms since start).
static VIEW_AT_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// A change of mode this soon after the press is that press's step.
const STEP_WITHIN_MS: u64 = 800;
/// The mode to give back when the view is switched off, instead of the one
/// found when it was switched on (none: that one).
static RESTORE_TO: AtomicU32 = AtomicU32::new(UNKNOWN);

fn ms() -> u64 {
    START.elapsed().as_millis() as u64
}

/// The view button was pressed (`gameinput::fp_cycle`).
pub fn view_pressed() {
    VIEW_AT_MS.store(ms().max(1), Ordering::Release);
    TRACE_UNTIL_MS.store(ms() + 2000, Ordering::Release);
    TRACE_LINES.store(0, Ordering::Relaxed);
    crate::cycleprobe::pressed(MODE_AT.load(Ordering::Acquire), on());
    tracing::info!(mode = TITLE_MODE.load(Ordering::Relaxed), steps = ?steps().collect::<Vec<_>>(), "first-person cycle: view pressed");
}

/// The cycle's trace: changes of the selector's mode (and the mode's
/// address) for a while after a press of the view button, in play.log.
static TRACE_UNTIL_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static MODE_AT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static TRACE_LINES: AtomicU32 = AtomicU32::new(0);
static TRACE_LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(u64::MAX);

fn trace(at: usize, now: u32) {
    let key = (at as u64) << 8 ^ now as u64;
    if TRACE_LAST.swap(key, Ordering::Relaxed) == key || ms() > TRACE_UNTIL_MS.load(Ordering::Acquire) {
        return;
    }
    if TRACE_LINES.fetch_add(1, Ordering::Relaxed) < 24 {
        tracing::info!(at = format_args!("{at:#x}"), mode = now, after_ms = ms().saturating_sub(VIEW_AT_MS.load(Ordering::Relaxed)), "first-person cycle: selector mode");
    }
}

fn learn(from: u32, to: u32) {
    let packed = (u64::from(from) << 32) | u64::from(to);
    for slot in &STEP {
        let cur = slot.load(Ordering::Relaxed);
        if cur != 0 && (cur >> 32) as u32 == from {
            slot.store(packed, Ordering::Relaxed);
            return;
        }
        if cur == 0 && slot.compare_exchange(0, packed, Ordering::AcqRel, Ordering::Relaxed).is_ok() {
            return;
        }
    }
}

fn steps() -> impl Iterator<Item = (u32, u32)> {
    STEP.iter().map(|s| s.load(Ordering::Relaxed)).filter(|&p| p != 0).map(|p| ((p >> 32) as u32, p as u32))
}

/// The lowest mode the cycle goes through (its first camera).
fn first_mode() -> Option<u32> {
    steps().flat_map(|(a, b)| [a, b]).min()
}

/// The view button, pressed now, would wrap the title's cycle: the
/// first-person view goes there instead.
pub fn cycle_wraps_now() -> bool {
    let wraps = cycle_wraps_now_();
    tracing::info!(wraps, "first-person cycle: wrap?");
    wraps
}

fn cycle_wraps_now_() -> bool {
    let now = TITLE_MODE.load(Ordering::Acquire);
    let Some(first) = first_mode() else { return false };
    now != UNKNOWN && steps().any(|(a, b)| a == now && b == first)
}

/// When the view is next switched off, the title gets its first camera back.
pub fn restore_first() {
    if let Some(first) = first_mode() {
        RESTORE_TO.store(first, Ordering::Release);
    }
}

/// How an aim starts in the first-person view: Classic, the title's own
/// start (assisted aim); the layer presses nothing.
pub const AIM_CLASSIC: u8 = 0;
/// Ironsight: every aim starts precise.
pub const AIM_IRONSIGHT: u8 = 1;
/// Remember: each aim starts in the mode the last one ended in.
pub const AIM_REMEMBER: u8 = 2;

static AIM: AtomicU8 = AtomicU8::new(AIM_CLASSIC);

/// The `first_person_aim` option's value (`crate::settings`): 0 to 2.
pub fn set_aim(mode: u8) {
    AIM.store(mode.min(AIM_REMEMBER), Ordering::Release);
}

/// The aim is in its precise state now (`gameinput::fp_aim` follows the
/// title's aim state changes), and when that last changed (ms since start).
static PRECISE_NOW: AtomicBool = AtomicBool::new(false);
static PRECISE_CHANGED_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static START: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(std::time::Instant::now);

/// Notes whether the aim is precise now (`gameinput::fp_aim`).
pub fn set_aim_precise(precise: bool) {
    if PRECISE_NOW.swap(precise, Ordering::AcqRel) != precise {
        PRECISE_CHANGED_MS.store(START.elapsed().as_millis() as u64, Ordering::Release);
    }
}

/// Whether the aim is precise now, and how long since it last switched.
pub fn aim_precise() -> (bool, std::time::Duration) {
    let now = START.elapsed().as_millis() as u64;
    let since = now.saturating_sub(PRECISE_CHANGED_MS.load(Ordering::Acquire));
    (PRECISE_NOW.load(Ordering::Acquire), std::time::Duration::from_millis(since))
}

/// How an aim starts while the view is on.
pub fn aim() -> u8 {
    AIM.load(Ordering::Acquire)
}

/// At the entry of the title's camera selector: the view mode at `mode`
/// is made first person while the option is on, and the title's own again
/// once it is off.
///
/// # Safety
/// `mode` is the title's view mode, readable and writable, on the thread
/// that selects the camera.
pub unsafe fn selecting(mode: *mut u32) {
    // SAFETY: the caller's view mode.
    let now = unsafe { mode.read_unaligned() };
    MODE_AT.store(mode as usize, Ordering::Release);
    trace(mode as usize, now);
    // The title's own mode, and its steps after the view button.
    if !HELD.load(Ordering::Relaxed) {
        let was = TITLE_MODE.swap(now, Ordering::AcqRel);
        let pressed = VIEW_AT_MS.load(Ordering::Acquire);
        if was != UNKNOWN && was != now && now != FIRST_PERSON && was != FIRST_PERSON && pressed != 0 {
            if ms().saturating_sub(pressed) <= STEP_WITHIN_MS {
                learn(was, now);
                tracing::info!(from = was, to = now, "first-person view: a step of the title's camera cycle");
            }
            VIEW_AT_MS.store(0, Ordering::Release);
        }
    }
    if on() {
        if now != FIRST_PERSON {
            if !HELD.swap(true, Ordering::Relaxed) {
                SAVED.store(now, Ordering::Relaxed);
            }
            // SAFETY: as above.
            unsafe { mode.write_unaligned(FIRST_PERSON) };
        }
    } else if HELD.swap(false, Ordering::Relaxed) {
        let back = match RESTORE_TO.swap(UNKNOWN, Ordering::AcqRel) {
            UNKNOWN => SAVED.load(Ordering::Relaxed),
            first => first,
        };
        // SAFETY: as above.
        unsafe { mode.write_unaligned(back) };
        TITLE_MODE.store(back, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_first_person_and_gives_the_titles_mode_back() {
        let mut mode = 1u32;
        // SAFETY: a u32 of the test's own.
        let mut select = || unsafe {
            selecting(&mut mode);
            mode
        };
        assert_eq!(select(), 1);
        set(true);
        assert_eq!(select(), FIRST_PERSON);
        // Held: a second look does not take 2 for the title's mode.
        assert_eq!(select(), FIRST_PERSON);
        set(false);
        assert_eq!(select(), 1);
        assert_eq!(select(), 1);
    }
}
