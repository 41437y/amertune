//! What keeps a small card, and a PC with little memory to spare, from being
//! filled past what it can hold. From Palmline (DismalWraps) by way of
//! GimzzyLarp #155 (GPL-3.0).
//!
//! - `LARP_VRAM_RESERVE` (on for cards under 10 GiB; `0` off, `1` on for any
//!   card with memory of its own): the system is asked to keep the card's
//!   memory this process uses as its own. Without it, memory moved to the
//!   PC's in one spike past the budget may not come back: Palmline saw an
//!   8 GB card stay 30 to 50% slower until the title was started again.
//! - `LARP_COMMIT_ROOM` (on; `0` off): Windows charges the card's memory to
//!   the PC's memory and page file as well, so the target leaves an eighth
//!   of that limit free, at least 4 GiB. With room to spare it changes
//!   nothing.
//!
//! Palmline's third guard, an 85% target on small budgets, is left out:
//! amertune keeps its own bound for 8 GB cards (`elastic_cap_for`), and a
//! lower target would thin textures sooner.

use std::sync::{Mutex, OnceLock, TryLockError};
use std::time::{Duration, Instant};

use super::Figures;

const GIB: u64 = 1 << 30;
/// The memory under which a card's memory is reserved.
const SMALL_UNDER: u64 = 10 * GIB;
/// Below this the card is taken for one that shares the PC's memory, which
/// is never reserved.
const OWN_LEAST: u64 = GIB;
/// The least of the PC's commit kept free.
const COMMIT_RESERVE_LEAST: u64 = 4 * GIB;
/// How often the reservation and the PC's commit are looked at.
const EVERY: Duration = Duration::from_secs(1);
/// The change that sets the reservation again.
const STEP: u64 = 32 << 20;
/// Refusals in a row after which it is not asked again.
const TRIES: u32 = 5;

/// What `text` says of a switch: on, off, or nothing.
fn said(text: Option<&str>) -> Option<bool> {
    match text?.trim().to_ascii_lowercase().as_str() {
        "0" | "off" | "false" | "no" => Some(false),
        "1" | "on" | "true" | "yes" => Some(true),
        _ => None,
    }
}

fn asked(name: &str) -> Option<bool> {
    said(std::env::var(name).ok().as_deref())
}

/// What the target may be at most, with `used` of the card in use: `used`
/// plus the PC's commit room ([`commit_room`]); no bound with the switch off.
pub(super) fn cap(used: u64) -> u64 {
    if cfg!(test) {
        return u64::MAX;
    }
    static ON: OnceLock<bool> = OnceLock::new();
    if !*ON.get_or_init(|| asked("LARP_COMMIT_ROOM").unwrap_or(true)) {
        return u64::MAX;
    }
    used.saturating_add(commit_room())
}

/// What the card's use may grow by with `avail` of the commit `limit` free.
fn room_of(avail: u64, limit: u64) -> u64 {
    avail.saturating_sub((limit / 8).max(COMMIT_RESERVE_LEAST))
}

/// [`room_of`] the system's figures, asked at most once a second; no bound
/// where it gives none.
fn commit_room() -> u64 {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    static LAST: Mutex<Option<(Instant, u64)>> = Mutex::new(None);
    let mut last = LAST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((at, room)) = *last
        && at.elapsed() < EVERY
    {
        return room;
    }
    // SAFETY: plain data the call fills in.
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: a sized structure.
    let room = if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 || m.ullTotalPageFile == 0 {
        u64::MAX
    } else {
        room_of(m.ullAvailPageFile, m.ullTotalPageFile)
    };
    *last = Some((Instant::now(), room));
    room
}

/// Whether the card's memory is reserved: as `asked`, else on a card of
/// `memory` bytes under [`SMALL_UNDER`]; never on one under [`OWN_LEAST`]
/// (the PC's memory).
fn reserves(asked: Option<bool>, memory: u64) -> bool {
    memory >= OWN_LEAST && asked.unwrap_or(memory < SMALL_UNDER)
}

/// Whether the reservation is set for `target`: none `set` yet, the target
/// moved by [`STEP`] since, or the system holds (`current`) that much less.
fn due(target: u64, set: Option<u64>, current: u64) -> bool {
    target != 0
        && set.is_none_or(|s| s.abs_diff(target) >= STEP || current.saturating_add(STEP) < target)
}

struct Reservation {
    at: Option<Instant>,
    set: Option<u64>,
    refused: u32,
}

static RESERVATION: Mutex<Reservation> = Mutex::new(Reservation {
    at: None,
    set: None,
    refused: 0,
});

/// Asks for the reservation, at most once a second, after a look with
/// `figures` and with no lock of the layer's held.
pub(super) fn reserve(figures: Option<Figures>) {
    if cfg!(test) {
        return;
    }
    let (Some(f), Some(host)) = (figures, crate::host::host_if_initialized()) else {
        return;
    };
    static ON: OnceLock<bool> = OnceLock::new();
    if !*ON.get_or_init(|| reserves(asked("LARP_VRAM_RESERVE"), host.adapter_memory())) {
        return;
    }
    let mut r = match RESERVATION.try_lock() {
        Ok(r) => r,
        Err(TryLockError::Poisoned(e)) => e.into_inner(),
        Err(TryLockError::WouldBlock) => return,
    };
    if r.refused >= TRIES || r.at.is_some_and(|at| at.elapsed() < EVERY) {
        return;
    }
    r.at = Some(Instant::now());
    let Some([[_, _, available, current], _]) = host.video_memory_groups() else {
        return;
    };
    let target = available.max(current).min(f.budget);
    if !due(target, r.set, current) {
        return;
    }
    let mb = |bytes: u64| bytes >> 20;
    match host.reserve_video_memory(target) {
        Ok(()) => {
            if r.set.is_none() {
                tracing::info!(
                    "card memory: {} MB of the card kept for this process, budget {} MB (LARP_VRAM_RESERVE=0 turns this off)",
                    mb(target),
                    mb(f.budget)
                );
            }
            (r.set, r.refused) = (Some(target), 0);
        }
        Err(error) => {
            r.refused += 1;
            if r.refused == 1 {
                tracing::warn!(%error, "card memory: the system refused to keep {} MB of the card for this process", mb(target));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_commit_keeps_an_eighth_free() {
        assert_eq!(room_of(40 * GIB, 64 * GIB), 32 * GIB);
        assert_eq!(room_of(5 * GIB, 16 * GIB), GIB);
        assert_eq!(room_of(3 * GIB, 16 * GIB), 0);
    }

    #[test]
    fn small_cards_are_reserved_unless_said_otherwise() {
        assert!(reserves(None, 8 * GIB) && !reserves(None, 12 * GIB) && !reserves(None, 0));
        assert!(reserves(said(Some("1")), 12 * GIB) && !reserves(said(Some("off")), 8 * GIB));
        assert!(!reserves(Some(true), GIB / 2), "the PC's own memory");
        assert_eq!(said(Some("auto")), None);
    }

    #[test]
    fn it_is_set_again_only_when_it_moved_or_was_lost() {
        assert!(due(7 * GIB, None, 0) && !due(0, None, 0));
        assert!(
            !due(7 * GIB, Some(7 * GIB), 7 * GIB)
                && !due(7 * GIB + STEP - 1, Some(7 * GIB), 7 * GIB)
        );
        assert!(
            due(7 * GIB + STEP, Some(7 * GIB), 7 * GIB) && due(7 * GIB, Some(7 * GIB), 6 * GIB)
        );
    }
}
