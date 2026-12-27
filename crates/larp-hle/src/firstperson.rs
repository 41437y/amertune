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

/// The title's view mode at its last camera selection (as made, with the option on).
static VIEW_MODE: AtomicU32 = AtomicU32::new(0);

/// Whether the title's camera is the first-person one (its last selection).
pub fn in_first_person() -> bool {
    VIEW_MODE.load(Ordering::Relaxed) == FIRST_PERSON
}

pub fn on() -> bool {
    ON.load(Ordering::Acquire)
}

/// Whether the player looks through the character's eyes: by the option, or
/// by the title's camera button (`crate::fp_view`), which leaves it off.
pub fn active() -> bool {
    on() || in_first_person()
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

/// The first-person view in the title's camera cycle (F10, the settings'
/// `first_person_cycle`; `gameinput::fp_cycle`).
static CYCLE: AtomicBool = AtomicBool::new(true);

pub fn set_cycle(on: bool) {
    CYCLE.store(on, Ordering::Release);
    // The title's own cycle with a 4th step, where its bytes allowed the hook.
    crate::fp_view::set_enabled(on);
}

pub fn cycle() -> bool {
    CYCLE.load(Ordering::Acquire)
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
    VIEW_MODE.store(if on() { FIRST_PERSON } else { now }, Ordering::Relaxed);
    // The camera the title shows in its list (1 / 2 / 3 in its camera
    // menu): the same object's +0xac, the view mode's +0x98 (`crate::fp_view`'s
    // list fill reads both).
    // SAFETY: the caller's view mode lies in that object, whose list fill
    // reads up to +0xf0.
    let camera = unsafe { mode.cast::<u8>().add(0xac - 0x98).cast::<u32>().read_unaligned() };
    crate::fg_vehicle_mask::update(if on() { FIRST_PERSON } else { now }, camera);
    if on() {
        if now != FIRST_PERSON {
            if !HELD.swap(true, Ordering::Relaxed) {
                SAVED.store(now, Ordering::Relaxed);
            }
            // SAFETY: as above.
            unsafe { mode.write_unaligned(FIRST_PERSON) };
        }
    } else if HELD.swap(false, Ordering::Relaxed) {
        // SAFETY: as above.
        unsafe { mode.write_unaligned(SAVED.load(Ordering::Relaxed)) };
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
