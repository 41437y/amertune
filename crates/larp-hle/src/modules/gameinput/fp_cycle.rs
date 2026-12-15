//! The first-person view in the title's camera cycle (F10, the settings'
//! `first_person_cycle`; `crate::firstperson`), build 1.0.2.1 only.
//!
//! The view button (Back) cycles the title's camera distances. With the
//! option on, a press that would wrap the cycle (from its last camera back
//! to its first) switches the first-person view on instead, and the next
//! press switches it off on the first camera: the cycle then runs through
//! the title's cameras and the first-person view. The press is not given to
//! the title then (it would step its own cycle as well); the switch goes
//! through the menu, as F7's does, so the menu's option follows.
//!
//! The cycle is learnt from the title's own steps (`crate::firstperson`):
//! until the player has gone round it once, the view button is the
//! title's alone. Not with the view button held with Start or the
//! shoulders (the settings menu's chords), out of play, or with the menu
//! open.

use std::sync::atomic::{AtomicBool, Ordering};

use super::{LEFT_SHOULDER, MENU, PadState, RIGHT_SHOULDER, VIEW};

/// The view button was down at the last poll.
static WAS: AtomicBool = AtomicBool::new(false);
/// The press being swallowed (until the button is let go).
static SWALLOW: AtomicBool = AtomicBool::new(false);
/// A switch of the first-person view for the menu to make.
static SWITCH: AtomicBool = AtomicBool::new(false);

/// For the menu's poll: whether to switch the first-person view now (once).
pub(super) fn take_switch() -> bool {
    SWITCH.swap(false, Ordering::AcqRel)
}

/// The first pad of this poll: a press of the view button may switch the
/// first-person view, and is then kept from the title.
pub(super) fn filter(pad: &mut PadState) {
    let view = pad.buttons & VIEW != 0;
    let was = WAS.swap(view, Ordering::Relaxed);
    if !view {
        SWALLOW.store(false, Ordering::Relaxed);
        return;
    }
    if SWALLOW.load(Ordering::Relaxed) {
        pad.buttons &= !VIEW;
        return;
    }
    if was {
        return;
    }
    // A fresh press: ours, or the title's step to learn.
    let chord = pad.buttons & (MENU | LEFT_SHOULDER | RIGHT_SHOULDER) != 0;
    if !crate::firstperson::cycle() || chord || crate::settings::menu_open() || !crate::vehicle::in_play_known() {
        crate::firstperson::view_pressed();
        return;
    }
    let switch = if crate::firstperson::on() {
        // Out of the first-person view, on the title's first camera.
        crate::firstperson::restore_first();
        true
    } else {
        crate::firstperson::cycle_wraps_now()
    };
    if switch {
        SWITCH.store(true, Ordering::Release);
        SWALLOW.store(true, Ordering::Relaxed);
        pad.buttons &= !VIEW;
    } else {
        crate::firstperson::view_pressed();
    }
}
