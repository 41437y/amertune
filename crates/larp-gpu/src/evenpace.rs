// SPDX-License-Identifier: GPL-3.0-or-later
// After AURA 1.1.6 (git.gtahub.st/github/nogueiraaaabb--aura, `even_hold` in crates/larp-gpu/src/frame.rs).
// Modified for amertune by 41437, 2026-12-28: AMD cards only, held at the flip, another length to hold to.
//! Even pacing below the frame cap, on AMD cards.
//!
//! Below the cap a present comes as soon as its frame is done: on AMD cards with a frame generated to
//! each, 25 ms at the median but 5 to 16 from one to the next (players' logs, 2026-12). A present that
//! would come sooner than the frames before it did is held a little.
//!
//! AURA holds the wait for the frame's origin; here the title polls that one and blocks for the flip
//! before each present, so the hold is there. AURA holds to the 45th percentile of the last frames'
//! lengths with the holds in them, which stays at the old pace once the work gets lighter (simulated:
//! 28 fps for 36). Here it is their mean without the longest tenth, and as soon as two thirds of the
//! frames are being held, the mean of what they would have taken without.
//!
//! `LARP_EVEN_PACE=0` turns it off; `ab` turns it on and off every 30 seconds and says which, so that
//! one session compares both.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const FRAMES: usize = 32;
/// A slower scene is not held further.
const MOST: u32 = 66_667;
/// A longer stop (a load, a menu) is no frame of the scene's.
const A_STOP: u32 = 1_000_000;
const AB: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Off,
    On,
    Ab,
}

fn mode(value: Option<&str>) -> Mode {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("0" | "off" | "false" | "no") => Mode::Off,
        Some("ab") => Mode::Ab,
        _ => Mode::On,
    }
}

/// The last frames in microseconds: as they would have been (`free`) and as they were (`real`).
struct Pace {
    free: [u32; FRAMES],
    real: [u32; FRAMES],
    n: usize,
    at: usize,
}

impl Pace {
    const fn new() -> Self {
        Self { free: [0; FRAMES], real: [0; FRAMES], n: 0, at: 0 }
    }

    /// The length frames are held to, 0 while too few are known.
    fn target(&self, interval: u32) -> u32 {
        if self.n < FRAMES / 2 {
            return 0;
        }
        let held = (0..self.n).filter(|&i| self.real[i] > self.free[i] + 300).count();
        let mut lengths = if held * 3 < self.n * 2 { self.real } else { self.free };
        let lengths = &mut lengths[..self.n];
        lengths.sort_unstable();
        let kept = &lengths[..(self.n * 9 / 10).max(1)];
        let mean = (kept.iter().map(|&v| u64::from(v)).sum::<u64>() / kept.len() as u64) as u32;
        mean.clamp(interval.min(MOST), MOST)
    }

    /// How long a frame that is ready `free` after the one before is held.
    fn hold(&self, free: u32, interval: u32) -> u32 {
        self.target(interval).saturating_sub(free)
    }

    fn record(&mut self, free: u32, real: u32) {
        if real < A_STOP {
            (self.free[self.at], self.real[self.at]) = (free, real);
            self.at = (self.at + 1) % FRAMES;
            self.n = (self.n + 1).min(FRAMES);
        }
    }
}

struct State {
    pace: Pace,
    last: Option<Instant>,
    /// `ab`: the half under way and when it began.
    half: Option<(bool, Instant)>,
}

static AMD: AtomicBool = AtomicBool::new(false);
static STATE: Mutex<State> = Mutex::new(State { pace: Pace::new(), last: None, half: None });

fn chosen() -> Mode {
    static MODE: OnceLock<Mode> = OnceLock::new();
    *MODE.get_or_init(|| mode(std::env::var("LARP_EVEN_PACE").ok().as_deref()))
}

/// Whether the card of `vendor` is paced at all: AMD's alone.
fn paced(vendor: u32) -> bool {
    vendor == 0x1002
}

/// Called once the card is known.
pub(crate) fn card(vendor: u32) {
    let on = paced(vendor) && chosen() != Mode::Off;
    AMD.store(on, Ordering::Release);
    if on {
        tracing::info!(mode = ?chosen(), "frames are held to an even pace below the cap (LARP_EVEN_PACE)");
    }
}

/// Called when the title's blocking wait for the flip ends, just before its present: holds the
/// present that comes too soon, `most` at the longest, by `wait`. Gives how long it held.
pub(crate) fn before_present(interval: Duration, most: Duration, wait: impl FnOnce(Duration)) -> Duration {
    if !AMD.load(Ordering::Acquire) {
        return Duration::ZERO;
    }
    let us = |d: Duration| d.as_micros().min(u128::from(u32::MAX)) as u32;
    let ready = Instant::now();
    let (hold, last) = {
        let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let on = match chosen() {
            Mode::Off => false,
            Mode::On => true,
            Mode::Ab => {
                let (on, since) = *state.half.get_or_insert((true, ready));
                if ready.duration_since(since) >= AB {
                    state.half = Some((!on, ready));
                    state.pace = Pace::new();
                    tracing::info!(on = !on, "even pace: the other half begins (LARP_EVEN_PACE=ab)");
                    !on
                } else {
                    on
                }
            }
        };
        let hold = match state.last {
            Some(last) if on => state.pace.hold(us(ready.duration_since(last)), us(interval)),
            _ => 0,
        };
        (Duration::from_micros(u64::from(hold)).min(most), state.last)
    };
    if !hold.is_zero() {
        wait(hold);
    }
    let now = Instant::now();
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(last) = last {
        state.pace.record(us(ready.duration_since(last)), us(now.duration_since(last)));
    }
    state.last = Some(now);
    now.duration_since(ready)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIXTIETH: u32 = 16_667;

    /// The lengths of the frames, each begun `ahead` of the present before (the card works on while
    /// a present is held) or after it.
    fn play(work: impl Iterator<Item = u32>, ahead: bool) -> Vec<u32> {
        let mut pace = Pace::new();
        let (mut before, mut last, mut done, mut out) = (0u32, 0u32, 0u32, Vec::new());
        for w in work {
            done = if ahead { done.max(before) } else { last } + w;
            let free = done.max(last) - last;
            let real = free + pace.hold(free, SIXTIETH);
            pace.record(free, real);
            out.push(real);
            (before, last) = (last, last + real);
        }
        out
    }

    fn mean(v: &[u32]) -> f64 {
        v.iter().map(|&x| f64::from(x)).sum::<f64>() / v.len() as f64
    }

    #[test]
    fn alternating_frames_are_evened_at_no_cost_where_the_card_is_the_limit() {
        let work = || (0..2_000u32).map(|i| if i % 2 == 0 { 25_000 } else { 45_000 });
        let out = play(work(), true);
        let out = &out[200..];
        assert!((mean(out) - 35_000.0).abs() < 400.0, "{}", mean(out));
        let mut steps: Vec<u32> = out.windows(2).map(|w| w[0].abs_diff(w[1])).collect();
        steps.sort_unstable();
        assert!(steps[steps.len() / 2] < 8_000, "{}", steps[steps.len() / 2]);
    }

    #[test]
    fn a_lighter_scene_gets_its_frames_back() {
        for ahead in [false, true] {
            let out = play((0..1_200u32).map(|i| if i < 600 { 35_000 } else { 20_000 }), ahead);
            assert!(mean(&out[700..]) < 20_600.0, "{}", mean(&out[700..]));
        }
    }

    #[test]
    fn steady_frames_and_the_first_ones_are_not_held() {
        assert_eq!(play((0..500).map(|_| 30_000), false), vec![30_000; 500]);
        assert_eq!(Pace::new().hold(1_000, SIXTIETH), 0);
    }

    #[test]
    fn a_long_stop_is_forgotten() {
        let mut pace = Pace::new();
        (0..FRAMES).for_each(|_| pace.record(20_000, 20_000));
        pace.record(3_000_000, 3_000_000);
        assert_eq!(pace.target(SIXTIETH), 20_000);
    }

    #[test]
    fn only_amd_cards_are_paced() {
        assert!(paced(0x1002));
        assert!(!paced(0x10de) && !paced(0x8086) && !paced(0));
    }

    #[test]
    fn the_switch() {
        assert_eq!(mode(None), Mode::On);
        assert_eq!(mode(Some("0")), Mode::Off);
        assert_eq!(mode(Some(" AB ")), Mode::Ab);
    }
}
