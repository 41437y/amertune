//! How large the pool of what is streamed is ([`super::streamed`]).
//!
//! The engine sizes it for the console, 6.09 GiB. On a card with room for more it then reads the same textures again on every way back. So on a card with
//! 14 GiB or more it begins with 8 GiB, and from 19.5 GiB on with 12 (60 hundredths of the card at the most, and of the pool's addresses three quarters),
//! each kind of thing with its part of that (`LARP_STREAM_POOL_12G=0`: the engine's own; `LARP_STREAM_POOL_16G_CAP=0`: a card of 16 GiB gets its 60
//! hundredths; `LARP_STREAM_BUDGET_MB`: so much, up to 16 GiB). And while a new scene is refused memory because the old one still holds it, the pool
//! grows from frame to frame as long as the card has room, and shrinks again when nothing was refused for a while. A card without room makes it shrink
//! at once, down to the engine's own size.
//!
//! A small card (under 10 GiB) begins with less than the engine's own, as amertune's classic version has it: a third of what Windows gives, 2,880 MiB at
//! the least. It grows towards the engine's own only while something is refused and the card stays under a ceiling below its budget ([`ceiling`]), and
//! shrinks as soon as the card is over that: so the world gives way before Windows puts parts of the picture away.
//!
//! From Tequila's `crates/larp-gpu/src/pager.rs` and `apps/larp/src/hooks.rs` (GPL-3.0-or-later), there after larp-more-better v0.6.3, LarpCity's #5691
//! and VODKA v0.8.1 and v0.9.1. What is told of the card is not: the textures nobody shows, which stay on it only while there is room, do not count.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::*};

const GIB: u64 = 1 << 30;
/// Cards with less than this keep the engine's own size. (One of 16 GB says 15.6 GiB.)
const LEAST_CARD: u64 = 14 * GIB;
/// From here on a card is a large one.
const LARGE_CARD: u64 = 19_968 << 20;
const USUAL: u64 = 12 * GIB;
const USUAL_MIDDLE: u64 = 8 * GIB;
const MOST_ASKED: u64 = 16 * GIB;
/// It grows and shrinks by so much in a frame.
const STEP: u64 = 32 << 20;
/// After so many frames without a refusal it shrinks, but for some steps; after so many more those go too.
const SETTLED: u64 = 90;
const CALM: u64 = 300;
/// With less of the PC's memory left it does not grow, until there is as much as the second again.
const SHORT_OF_MEMORY: [u64; 2] = [2 * GIB, 3 * GIB];
/// The engine keeps the free pages of 64 KiB as a number of 16 bits with a sign.
const MOST_FREE_PAGES: u64 = 0x7fff;

fn on(name: &str) -> bool {
    std::env::var(name).map_or(true, |v| !matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// What a card of `card` bytes begins with in the place of the engine's `own`, in a pool with `addresses` for so many bytes; nothing: with that.
/// (`asked`: what the player wants; `middle`: whether cards of 16 GB get 8 GiB at the most.)
fn begins_with(asked: Option<u64>, own: u64, addresses: u64, card: u64, middle: bool) -> Option<u64> {
    if own == 0 || card < LEAST_CARD {
        return None;
    }
    let mut size = match asked {
        Some(asked) if asked > own => asked.min(MOST_ASKED).min(card / 4 * 3),
        Some(_) => return None,
        None => USUAL.min(card / 5 * 3),
    };
    if middle && card < LARGE_CARD {
        size = size.min(USUAL_MIDDLE);
    }
    size = size.min(addresses / 4 * 3) & !0xffff;
    (size > own).then_some(size)
}

/// Cards with less than this begin with less than the engine's own. (By the card's own memory: a large one whose room others take is not small.)
const SMALL_CARD: u64 = 10 * GIB;
/// The least a small card begins with: below it the engine asks again without end for what it has to show.
const SMALL_LEAST: u64 = 2880 << 20;
/// The parts of the pool up to this size stay as they are: the map's, for one, has nobody to make room for it.
const SMALL_PART: u64 = 16 << 20;

/// What a card of `card` bytes, of which Windows gives `given`, begins with in the place of `own`, when that is less. (`asked`: by the player.)
fn lowered(asked: Option<u64>, own: u64, card: u64, given: u64) -> Option<u64> {
    let size = match asked {
        Some(asked) => asked,
        None if card == 0 || given == 0 || card >= SMALL_CARD => return None,
        None => (given.min(card) / 3).max(SMALL_LEAST),
    } & !0xffff;
    (size != 0 && size < own).then_some(size)
}

/// How much of a budget of `room` a small card may have in use while its pool grows: 128 MiB less, and with 8 GiB 6,800 MiB at the most.
fn ceiling(room: u64) -> u64 {
    let near = room.saturating_sub(128 << 20);
    if (6657 << 20..=9216 << 20).contains(&room) { near.min(6800 << 20) } else { near }
}

/// A part of the pool of `own` bytes when it has `now`.
fn part(share: u64, now: u64, own: u64) -> u64 {
    if share <= SMALL_PART || own == 0 { share } else { ((u128::from(share) * u128::from(now) / u128::from(own)) as u64) & !0xffff }
}

/// What the pool is measured against.
#[derive(Clone, Copy)]
struct Sizes {
    /// It shrinks to this, or to the engine's own while the card has no room.
    usual: u64,
    own: u64,
    most: u64,
}

/// How large it is to be next, from `now` with `used` bytes in use. `refused`: something was, since the last time; `calm`: so many frames before this one
/// nothing was. `card`: what has to be on the card, and what may be.
fn next(now: u64, used: u64, of: Sizes, refused: bool, calm: u64, [has, may]: [u64; 2]) -> u64 {
    if refused && has + STEP <= may && now <= of.most {
        return (now + STEP).min(of.most);
    }
    let least = if has > may { of.own.min(of.usual) } else { of.usual };
    if now > least && ((!refused && calm >= SETTLED) || has > may) {
        // Never less than what is in use: the engine would ask thousands of times a frame, and let go of things slowly.
        let some = if has <= may && calm < CALM { 4 * STEP } else { 0 };
        return now.saturating_sub(STEP).max(least.max(used.next_multiple_of(STEP) + some)).min(now);
    }
    now
}

/// Whether the engine's job for textures can be told of more than it can count ([`install`]). Without that nothing grows.
static CAN_GROW: AtomicBool = AtomicBool::new(false);
static OWN: AtomicU64 = AtomicU64::new(0);
static BEGAN: AtomicU64 = AtomicU64::new(0);
static MOST: AtomicU64 = AtomicU64::new(0);
/// How often something was refused because the pool was full.
static REFUSED: AtomicU64 = AtomicU64::new(0);
static QUIET: AtomicU64 = AtomicU64::new(0);
/// What has to be on the card and what may be, as it was looked at last (0: not yet).
static CARD: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// The pool began with less than the engine's own, for the card is small.
static SMALL: AtomicBool = AtomicBool::new(false);

/// The pool is set up, of `own` bytes by the engine's will and with so many addresses: how large it is to be. (`asked`: by the player's; `given`: what
/// Windows gives of the card.)
pub(super) fn begins(own: u64, asked: Option<u64>, addresses: u64, card: u64, given: u64) -> u64 {
    if let Some(size) = lowered(asked, own, card, given) {
        OWN.store(own, Relaxed);
        // (What the player asked for stays.)
        MOST.store(if asked.is_some() { size } else { own }, Relaxed);
        SMALL.store(true, Relaxed);
        BEGAN.store(size, Release);
        return size;
    }
    if !CAN_GROW.load(Relaxed) {
        return own;
    }
    // (NVIDIA's card under Wine counts its memory otherwise: as in Tequila it keeps the engine's size.)
    let wine = crate::panels::f1::base::rig::on_wine() && crate::render::is_nvidia();
    let size = (on("LARP_STREAM_POOL_12G") && !wine).then(|| begins_with(asked, own, addresses, card, on("LARP_STREAM_POOL_16G_CAP"))).flatten().unwrap_or(own);
    OWN.store(own, Relaxed);
    MOST.store(addresses.max(own), Relaxed);
    BEGAN.store(size, Release);
    size
}

pub(super) fn refused() {
    REFUSED.fetch_add(1, Relaxed);
}

/// The parts of the pool, when it has `now` bytes and is a small card's; nothing: they are not to change.
pub(super) fn parts(own: &[u64; 10], now: u64) -> Option<[u64; 10]> {
    SMALL.load(Relaxed).then(|| own.map(|share| part(share, now, OWN.load(Relaxed))))
}

/// How much the parts of a small card's pool count with, after `now`, when the pool has `pool` bytes: as much, unless the card is over its ceiling. Then less
/// from frame to frame, down to `usual`, though all of the pool is in use: that makes the engine let go of what matters least, and the pool can follow.
fn aimed(now: u64, pool: u64, usual: u64, over: bool) -> u64 {
    if over { now.min(pool).saturating_sub(STEP).max(usual.min(pool)) } else { now.saturating_add(STEP).min(pool) }
}

/// A frame is over, and the pool has `pool` bytes: what its parts count with from now on, if that is something else than before.
pub(super) fn aim(pool: u64) -> Option<u64> {
    static AIM: AtomicU64 = AtomicU64::new(0);
    if !SMALL.load(Relaxed) {
        return None;
    }
    let usual = BEGAN.load(Acquire);
    let before = match AIM.load(Relaxed) {
        0 => usual,
        aim => aim,
    };
    let aim = aimed(before, pool, usual, CARD[0].load(Relaxed) > CARD[1].load(Relaxed));
    AIM.store(aim, Relaxed);
    (aim != before).then_some(aim)
}

/// So many bytes have to be on the card, and so many may be, of a budget of `room`.
pub(crate) fn card(has: u64, may: u64, room: u64) {
    let may = if SMALL.load(Relaxed) { ceiling(room) } else { may };
    CARD[0].store(has, Relaxed);
    CARD[1].store(may, Relaxed);
}

/// A frame is over: how large the pool is to be now that it is `now`, with `used` bytes in use.
pub(super) fn frame(now: u64, used: u64) -> u64 {
    static SEEN: AtomicU64 = AtomicU64::new(0);
    let (usual, may) = (BEGAN.load(Acquire), CARD[1].load(Relaxed));
    if usual == 0 || may == 0 {
        return now;
    }
    let refusals = REFUSED.load(Relaxed);
    let refused = SEEN.swap(refusals, Relaxed) != refusals;
    let calm = if refused { 0 } else { QUIET.load(Relaxed) + 1 };
    QUIET.store(calm, Relaxed);
    let sizes = Sizes { usual, own: OWN.load(Relaxed), most: MOST.load(Relaxed) };
    let next = next(now, used, sizes, refused, calm, [CARD[0].load(Relaxed), may]);
    if next > now && short_of_memory() { now } else { next }
}

/// Whether the PC itself has little memory left.
fn short_of_memory() -> bool {
    static SHORT: AtomicBool = AtomicBool::new(false);
    let Some(left) = crate::render::limit::ordinary_left() else { return SHORT.load(Relaxed) };
    let short = left < SHORT_OF_MEMORY[usize::from(SHORT.load(Relaxed))];
    SHORT.store(short, Relaxed);
    short
}

// ---- The engine's job ----------------------------------------------------------------------------------------------------------------------

/// So many free bytes as the engine can count, at the most. (More become a number below nought, and it brings no more textures.)
fn countable(free: u64) -> u64 {
    if (free as i64) <= 0 { free } else { (free >> 16).min(MOST_FREE_PAGES) << 16 }
}

static JOB: AtomicUsize = AtomicUsize::new(0);

/// In the place of the engine's function that begins a job for textures, with the pool's free bytes first.
extern "system" fn job(free: u64, b: u64, c: u64, d: u64) -> usize {
    // SAFETY: the function whose place this took ([`install`]), with its caller's arguments.
    let engines: extern "system" fn(u64, u64, u64, u64) -> usize = unsafe { std::mem::transmute(JOB.load(Acquire)) };
    // (As long as the pool is the engine's own there is nothing to be careful with, as before.)
    let more = MOST.load(Relaxed) != 0 && super::streamed::larger_than(OWN.load(Relaxed));
    engines(if more { countable(free) } else { free }, b, c, d)
}

/// # Safety
/// `base` is where the game's program is mapped, of the build this is for, and nothing of it runs yet.
pub(super) unsafe fn install(base: usize) {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        const AT: usize = 0x20C_F700;
        const ENTRY: [u8; 9] = [0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89, 0xCF];
        // SAFETY: compared with how it begins; ours takes what it takes.
        match unsafe { larp_loader::detour(base + AT, &ENTRY, &[], job as *const () as usize, &JOB) } {
            Ok(()) => CAN_GROW.store(true, Release),
            Err(e) => tracing::warn!("streamed memory: the pool keeps the engine's own size, for its job for textures at +{AT:x} is another: {e}"),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The engine's own, as it says at the start.
    const OWN: u64 = 6236 << 20;

    #[test]
    fn a_card_with_room_begins_with_more() {
        let of = |asked: Option<u64>, card: u64, addresses: u64, middle: bool| begins_with(asked, OWN, addresses, card, middle);
        let (addresses, card) = (24 * GIB, 16_048 << 20);
        // One of 16 GB: 8 GiB (as Tequila says of this very card), or its 60 hundredths.
        assert_eq!(of(None, card, addresses, true), Some(8 * GIB));
        assert_eq!(of(None, card, addresses, false), Some(card / 5 * 3 & !0xffff));
        assert_eq!((of(None, 24 * GIB, addresses, true), of(None, 32 * GIB, addresses, true)), (Some(12 * GIB), Some(12 * GIB)));
        // Small ones, those with few addresses, and an engine that has said nothing keep theirs.
        assert_eq!((of(None, 12 * GIB, addresses, true), of(None, card, 8 * GIB, true), begins_with(None, 0, addresses, card, true)), (None, None, None));
        // The player's word, up and down.
        assert_eq!((of(Some(4 * GIB), card, addresses, true), of(Some(30 * GIB), 32 * GIB, 32 * GIB, true)), (None, Some(16 * GIB)));
        assert_eq!(of(Some(9 * GIB), 24 * GIB, addresses, true), Some(9 * GIB));
    }

    #[test]
    fn a_small_card_begins_with_less_and_stays_below_its_budget() {
        const MIB: u64 = 1 << 20;
        let (own, card, given) = (3977 * MIB, 8034 * MIB, 7266 * MIB);
        // As the classic version: 2,880 MiB on cards of 6 and 8 GB, a third from there on, nothing from 10 GiB on or while Windows says nothing.
        assert_eq!(lowered(None, own, card, given), Some(2880 * MIB));
        assert_eq!(lowered(None, own, 6000 * MIB, 5226 * MIB), Some(2880 * MIB));
        assert_eq!(lowered(None, own, 9 * GIB, 9 * GIB), Some(3 * GIB));
        assert_eq!([lowered(None, own, 10 * GIB, 8 * GIB), lowered(None, own, 0, 0), lowered(None, own, card, 0)], [None; 3]);
        assert_eq!([lowered(None, 2000 * MIB, card, given), lowered(Some(5000 * MIB), own, card, given)], [None; 2], "never more than the engine's");
        assert_eq!(lowered(Some(1500 * MIB), own, 24 * GIB, 23 * GIB), Some(1500 * MIB));
        // The ceiling is below every budget.
        assert_eq!([ceiling(7166 * MIB), ceiling(6700 * MIB), ceiling(5226 * MIB)], [6800 * MIB, 6572 * MIB, 5098 * MIB]);
        // Refused with room: more, up to the engine's own. Over the ceiling: less at once, though Windows' budget is not reached.
        let of = Sizes { usual: 2880 * MIB, own, most: own };
        let may = ceiling(7166 * MIB);
        assert_eq!(next(2880 * MIB, 2880 * MIB, of, true, 0, [6000 * MIB, may]), 2880 * MIB + STEP);
        assert_eq!(next(own, own, of, true, 0, [6000 * MIB, may]), own);
        assert_eq!(next(2880 * MIB, 2880 * MIB, of, true, 0, [6790 * MIB, may]), 2880 * MIB, "no room for a step");
        assert_eq!(next(3604 * MIB, 3000 * MIB, of, false, 1, [6900 * MIB, may]), 3604 * MIB - STEP);
        assert_eq!(next(2880 * MIB, 100 * MIB, of, false, CALM, [6900 * MIB, may]), 2880 * MIB);
    }

    #[test]
    fn a_full_pool_gives_way_too_when_the_card_is_over_its_ceiling() {
        const MIB: u64 = 1 << 20;
        let (pool, usual) = (3600 * MIB, 2880 * MIB);
        // The pool cannot shrink below what is in use; what its parts aim for can, down to the usual size.
        let of = Sizes { usual, own: 3977 * MIB, most: 3977 * MIB };
        assert_eq!(next(pool, pool, of, true, 0, [6900 * MIB, 6800 * MIB]), pool);
        let mut aim = pool;
        for _ in 0..100 {
            aim = aimed(aim, pool, usual, true);
        }
        assert_eq!((aimed(pool, pool, usual, true), aim), (pool - STEP, usual));
        // With room again it comes back in steps, and never past the pool.
        assert_eq!((aimed(usual, pool, usual, false), aimed(pool, pool, usual, false), aimed(pool, usual, usual, false)), (usual + STEP, pool, usual));
    }

    #[test]
    fn small_parts_stay_and_the_others_follow_the_pool() {
        const MIB: u64 = 1 << 20;
        assert_eq!(part(16 * MIB, 2880 * MIB, 3977 * MIB), 16 * MIB);
        assert_eq!(part(1000 * MIB, 2000 * MIB, 4000 * MIB), 500 * MIB);
        assert_eq!(part(1029 * MIB, 3977 * MIB, 3977 * MIB), 1029 * MIB, "back to the engine's own");
        assert_eq!(part(100 * MIB, 1, 0), 100 * MIB);
    }

    #[test]
    fn it_grows_while_something_is_refused_and_shrinks_when_it_is_quiet() {
        let of = Sizes { usual: 8 * GIB, own: 6 * GIB, most: 24 * GIB };
        let room = [8 * GIB, 13 * GIB];
        assert_eq!(next(8 * GIB, 8 * GIB, of, true, 0, room), 8 * GIB + STEP);
        assert_eq!(next(24 * GIB, 24 * GIB, of, true, 0, room), 24 * GIB, "no more than there are addresses");
        // Quiet: not at once, then with some to spare, then without.
        let (large, used) = (12 * GIB, 11 * GIB);
        assert_eq!(next(large, used, of, false, SETTLED - 1, room), large);
        assert_eq!(next(large, used, of, false, SETTLED, room), large - STEP);
        assert_eq!(next(used + 4 * STEP, used, of, false, SETTLED, room), used + 4 * STEP);
        assert_eq!(next(used + 4 * STEP, used, of, false, CALM, room), used + 3 * STEP);
        assert_eq!(next(used, used, of, false, CALM, room), used, "never less than is in use");
        assert_eq!(next(8 * GIB, GIB, of, false, CALM, room), 8 * GIB, "that is its usual size");
        // No room on the card: down at once, also below the usual size, whatever is refused.
        let full = [14 * GIB, 13 * GIB];
        assert_eq!(next(8 * GIB, 5 * GIB, of, true, 0, full), 8 * GIB - STEP);
        assert_eq!((next(6 * GIB, 5 * GIB, of, true, 0, full), next(7 * GIB, 7 * GIB, of, true, 0, full)), (6 * GIB, 7 * GIB));
    }

    #[test]
    fn the_engine_is_told_of_as_much_as_it_can_count() {
        assert_eq!((countable(0), countable(5 << 16), countable(GIB)), (0, 5 << 16, GIB));
        assert_eq!((countable(2 * GIB), countable(9 * GIB)), (0x7fff << 16, 0x7fff << 16));
        assert_eq!(countable(-5i64 as u64), -5i64 as u64);
        // What it makes of that again stays above nought.
        assert!(((countable(9 * GIB) >> 16) as i16) > 0 && ((countable(9 * GIB) >> 16) as i32) << 16 > 0);
    }

    /// With the game's program: `TEQUILA_TEST_PROGRAM=<its exe>`, which is only read.
    #[test]
    #[ignore = "wants the game's program"]
    fn the_engines_job_begins_as_expected() {
        let laid = crate::engine::program_tests::lay_out();
        // SAFETY: the program of this build, of which nothing ever runs.
        unsafe { install(laid.base) };
        assert!(CAN_GROW.load(Relaxed));
    }
}
