//! The map, by the game's own function for its screens: what its scripts call. (From amertune's classic version, where it was found and played;
//! the control `INPUT_MAP` alone was seen to open nothing there.) Refused, or with code that is not the known one, the control is held instead.
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::scripthook;

/// `INPUT_MAP`, by which the keys ask for it.
pub(super) const CONTROL: u32 = 0xe31c_6a41;
/// "map", the screen's name.
const SCREEN: u32 = 0x8646_b488;
/// Opens a screen by its name, at an entry (0: its usual one). From any of the game's threads: it queues what is not its own's. 3: refused.
const OPEN: usize = 0x01db_5050;
const OPEN_BYTES: [u8; 13] = [0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x48, 0x89, 0xd3, 0x89, 0xce];
const REFUSED: i32 = 3;
/// Where the game keeps its screens (null before there are any).
const SCREENS: usize = 0x0999_abd8;

/// The key went down, and the scripts have not run since.
static ASKED: Mutex<Option<Instant>> = Mutex::new(None);
/// ... which they may not for a while: older than this it is forgotten.
const LATE: Duration = Duration::from_millis(500);
/// The last press opened nothing: the control is held as long as the key is.
static BY_CONTROL: AtomicBool = AtomicBool::new(false);

fn asked() -> std::sync::MutexGuard<'static, Option<Instant>> {
    ASKED.lock().unwrap_or_else(|e| e.into_inner())
}

/// From the input poll: the controls held until now, and those from now on.
pub(super) fn held(before: &[u32], now: &[u32]) {
    if now.contains(&CONTROL) && !before.contains(&CONTROL) {
        *asked() = Some(Instant::now());
    }
}

/// Whether the map's control is held for its key.
pub(super) fn by_control() -> bool {
    BY_CONTROL.load(Ordering::Relaxed)
}

/// On the script thread, after its update: opens the map if its key went down.
pub(super) fn tick() {
    if asked().take().is_none_or(|at| at.elapsed() > LATE) {
        return;
    }
    // SAFETY: on the script thread of the known build.
    let answer = unsafe { open(scripthook::base()) };
    BY_CONTROL.store(answer.is_none_or(|a| a == REFUSED), Ordering::Relaxed);
    tracing::info!(?answer, "keyboard: the map asked for");
}

/// # Safety
/// `base` is 0 or the known build's, on one of its threads.
unsafe fn open(base: usize) -> Option<i32> {
    // SAFETY: inside the build's code and data; the function is called only with its known first bytes.
    unsafe {
        if base == 0 || *((base + OPEN) as *const [u8; OPEN_BYTES.len()]) != OPEN_BYTES || ((base + SCREENS) as *const u64).read_unaligned() == 0 {
            return None;
        }
        let open: unsafe extern "system" fn(u32, u32) -> i32 = std::mem::transmute(base + OPEN);
        Some(open(SCREEN, 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_press_asks_once() {
        held(&[], &[1]);
        assert!(asked().is_none(), "another control");
        held(&[1], &[1, CONTROL]);
        assert!(asked().take().is_some());
        held(&[1, CONTROL], &[CONTROL]);
        held(&[CONTROL], &[]);
        assert!(asked().is_none(), "still down, then let go");
    }
}
