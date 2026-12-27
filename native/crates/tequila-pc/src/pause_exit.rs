//! "Exit Game" in the game's own pause menu, as amertune's classic version has it (its `larp-hle` `native_pause` and `scriptevents.rs`): the row is the
//! game's, which a console never shows, and choosing it ends the game as closing its window does. On the known build only, after its code is checked.
//! `LARP_EXIT_GAME=0` leaves the menu as it is.
use std::sync::atomic::{AtomicUsize, Ordering::*};

use larp_loader::callhook;

/// The place in the engine's table for a script event that begins, and the function that is there.
const EVENT_SLOT: usize = 0x062f_1010;
const ENTER: usize = 0x027d_d320;
const ENTER_CODE: [u8; 11] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x38, 0x48, 0x8d, 0x7c, 0x24, 0x20];
/// Where the event's name is in what that function is given.
const NAME: usize = 0x20;
/// "EXIT_GAME", as the engine has names.
const EXIT_GAME: u32 = 0xf352_993a;

/// The menu, as it opens, says whether the row is seen: whether this is a certain console, handed to a function of its own.
const ARGUMENT: usize = 0x0235_6cc2;
const SETTER: usize = 0x023a_d380;
const SETTER_CODE: [u8; 15] = [0x48, 0x83, 0xc1, 0x0c, 0x41, 0xb8, 0xd2, 0x6a, 0xc4, 0x01, 0xe9, 0xb1, 0xfe, 0xff, 0xff];
const CALL: [u8; 8] = [0x44, 0x89, 0xf2, 0xe8, 0xb6, 0x66, 0x05, 0x00];
/// `mov dl, 1; nop`, and the same call.
const ALWAYS: [u8; 8] = [0xb2, 0x01, 0x90, 0xe8, 0xb6, 0x66, 0x05, 0x00];

type Enter = unsafe extern "system" fn(*mut u8);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);

fn wanted(value: Option<&str>) -> bool {
    !value.is_some_and(|v| v.trim() == "0")
}

/// Whether the event is ours: the game's end then is asked for.
fn takes(name: u32, end: impl FnOnce()) -> bool {
    if name == EXIT_GAME {
        end();
    }
    name == EXIT_GAME
}

unsafe extern "system" fn entered(event: *mut u8) {
    // SAFETY: the engine's event, whose name its own function reads there.
    let name = unsafe { event.add(NAME).cast::<u32>().read_unaligned() };
    if takes(name, || crate::system::ending::end("Exit Game in the pause menu")) {
        return;
    }
    // SAFETY: the function that was in the slot, stored before ours went there.
    unsafe { std::mem::transmute::<usize, Enter>(ORIGINAL.load(Acquire))(event) }
}

/// Puts the row in the menu of the program mapped at `base`, `size` bytes of it; with anything unexpected the menu stays the game's.
///
/// # Safety
/// The program of this build is mapped at `base` and nothing of it runs yet.
pub(crate) unsafe fn install(base: usize, size: usize) {
    if !wanted(std::env::var("LARP_EXIT_GAME").ok().as_deref()) {
        return tracing::info!("pause menu: no Exit Game (LARP_EXIT_GAME=0)");
    }
    // SAFETY: by contract.
    match unsafe { put(base, size) } {
        Ok(()) => tracing::info!("pause menu: Exit Game ends the game (LARP_EXIT_GAME=0 leaves it out)"),
        Err(why) => tracing::warn!("pause menu: no Exit Game: {why}"),
    }
}

/// # Safety
/// As [`install`].
unsafe fn put(base: usize, size: usize) -> Result<(), String> {
    // SAFETY: inside the mapped program.
    let there = |at: usize, code: &[u8]| at + code.len() <= size && unsafe { std::slice::from_raw_parts((base + at) as *const u8, code.len()) } == code;
    if !there(ENTER, &ENTER_CODE) || !there(EVENT_SLOT, &(base + ENTER).to_le_bytes()) {
        return Err("another script event dispatcher".into());
    }
    if !there(SETTER, &SETTER_CODE) || !there(ARGUMENT, &CALL) {
        return Err("another way to show the row".into());
    }
    ORIGINAL.store(base + ENTER, Release);
    // (The slot first: a row that does nothing would be worse than none.)
    if !crate::achievements::pause::swap_slot(base + EVENT_SLOT, base + ENTER, entered as Enter as usize) {
        return Err("the dispatcher's place cannot be written".into());
    }
    // SAFETY: the code was compared, and nothing runs yet.
    unsafe { callhook::patch_bytes(base + ARGUMENT, &CALL, &ALWAYS) }.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn larp_exit_game_0_leaves_the_menu_alone() {
        assert!(!wanted(Some("0")) && !wanted(Some(" 0 ")));
        assert!(wanted(None) && wanted(Some("1")) && wanted(Some("")));
    }

    #[test]
    fn only_the_exit_ends_the_game_and_every_other_event_is_the_games() {
        let mut ended = 0;
        assert!(takes(EXIT_GAME, || ended += 1));
        for name in [0, 1, EXIT_GAME - 1, EXIT_GAME + 1, EXIT_GAME ^ 0x8000_0000, u32::MAX] {
            assert!(!takes(name, || ended += 1), "{name:#x}");
        }
        assert_eq!(ended, 1);
    }

    #[test]
    fn the_same_call_is_made_with_another_answer() {
        assert_eq!(ALWAYS[3..], CALL[3..]);
        assert_eq!(ARGUMENT + 8 + u32::from_le_bytes(CALL[4..].try_into().unwrap()) as usize, SETTER);
    }

    #[test]
    fn the_name_is_that_of_the_row() {
        let mut h: u32 = 0;
        for b in "exit_game".bytes() {
            h = h.wrapping_add(u32::from(b));
            h = h.wrapping_add(h << 10);
            h ^= h >> 6;
        }
        h = h.wrapping_add(h << 3);
        h ^= h >> 11;
        assert_eq!(h.wrapping_add(h << 15), EXIT_GAME);
    }
}
