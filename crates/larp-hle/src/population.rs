//! Crowd and traffic density, live, and a regulator that keeps the game's frames under the
//! processor's budget by thinning them.
//!
//! The title's population density getters return an `f32` multiplier in `xmm0`; `apps/larp`
//! `hooks.rs` detours them (from VODKA v0.6.3, github.com/skuza-oss/vodka, GPL-3.0-or-later, after
//! larp #2563, as GIMZZY larp carries them) and multiplies what they return by the scale here. Fewer
//! ambient pedestrians, scenario peds, cars on the road and parked cars: less simulation and fewer
//! draws for the processor. Pedestrians and traffic always take the same scale.
//!
//! `LARP_DENSITY`:
//! - unset, `off` or `1`: the title's own density (the hooks multiply by 1);
//! - `auto`: the regulator, between 75 % and 100 %, from the processor's time per game frame;
//! - a fixed value, `0.75`..`1.0` (or `75`..`100`).
//!
//! Parked cars keep the title's own density: the title takes cars away to meet a lower one,
//! and a parked car that vanishes as the player drives up to it is the most visible of all.
//! Steps down are small and slow for the same reason (amertune 2026-12-22).
//!
//! `LARP_DENSITY_TARGET_FPS` (default 30): the game frames a second (before frame generation) the
//! regulator aims for. The time it measures is the game frame's minus the waits outside the
//! processor's work (the driver's Reflex sleep and the wait for the card before a game tick): a
//! frame the graphics card holds back does not thin the city. Each change of density is logged.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

/// The lowest and highest scale.
pub const FLOOR: f32 = 0.75;
pub const CEILING: f32 = 1.0;

/// Seconds over the budget before the first step down, then between steps.
const DOWN_AFTER_S: f32 = 3.0;
/// Each step down.
const DOWN_STEP: f32 = 0.025;
/// Seconds well under the budget before each step up.
const UP_AFTER_S: f32 = 5.0;
/// Each step up.
const UP_STEP: f32 = 0.02;
/// Over the budget: above `1 + OVER` of it; well under: below `1 - UNDER`.
const OVER: f32 = 0.05;
const UNDER: f32 = 0.15;
/// The weight of each new frame in the average.
const SMOOTHING: f32 = 0.1;
/// A gap longer than this between two game ticks (a pause, a load) is not a frame.
const GAP_US: u64 = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Mode {
    Off,
    Fixed(f32),
    Auto,
}

fn parse_mode(value: Option<&str>) -> Mode {
    let Some(v) = value.map(str::trim).filter(|v| !v.is_empty()) else {
        return Mode::Off;
    };
    if v.eq_ignore_ascii_case("auto") {
        return Mode::Auto;
    }
    if v.eq_ignore_ascii_case("off") {
        return Mode::Off;
    }
    match v.trim_end_matches('%').parse::<f32>() {
        Ok(n) if n.is_finite() => {
            let scale = if n > 1.5 { n / 100.0 } else { n };
            if scale >= CEILING { Mode::Off } else { Mode::Fixed(scale.clamp(FLOOR, CEILING)) }
        }
        _ => Mode::Off,
    }
}

fn parse_target_ms(value: Option<&str>) -> f32 {
    let fps = value.and_then(|v| v.trim().parse::<f32>().ok()).filter(|f| f.is_finite() && *f >= 10.0 && *f <= 240.0);
    1000.0 / fps.unwrap_or(30.0)
}

/// Steps the scale from the processor's time per game frame.
#[derive(Debug, Clone)]
pub(crate) struct Regulator {
    target_ms: f32,
    average_ms: Option<f32>,
    over_s: f32,
    under_s: f32,
    scale: f32,
}

impl Regulator {
    pub(crate) fn new(target_ms: f32) -> Self {
        Self { target_ms, average_ms: None, over_s: 0.0, under_s: 0.0, scale: CEILING }
    }

    /// One game frame: `busy_ms` of the processor's work in a frame `frame_s` long. Returns the
    /// scale.
    pub(crate) fn feed(&mut self, busy_ms: f32, frame_s: f32) -> f32 {
        // One long hitch (a streaming stall) weighs no more than twice the budget.
        let sample = busy_ms.clamp(0.0, 2.0 * self.target_ms);
        let average = match self.average_ms {
            Some(a) => a + SMOOTHING * (sample - a),
            None => sample,
        };
        self.average_ms = Some(average);
        if average > self.target_ms * (1.0 + OVER) {
            self.under_s = 0.0;
            self.over_s += frame_s;
            if self.over_s >= DOWN_AFTER_S {
                self.over_s = 0.0;
                self.scale = (self.scale - DOWN_STEP).max(FLOOR);
            }
        } else if average < self.target_ms * (1.0 - UNDER) {
            self.over_s = 0.0;
            self.under_s += frame_s;
            if self.under_s >= UP_AFTER_S {
                self.under_s = 0.0;
                self.scale = (self.scale + UP_STEP).min(CEILING);
            }
        } else {
            self.over_s = 0.0;
            self.under_s = 0.0;
        }
        self.scale
    }
}

struct Targets {
    crowd_cap: &'static AtomicU32,
    crowd: &'static AtomicU32,
    traffic: &'static AtomicU32,
}

static TARGETS: OnceLock<Targets> = OnceLock::new();
static HOOKED: AtomicBool = AtomicBool::new(false);
static MODE: OnceLock<Mode> = OnceLock::new();
static REGULATOR: Mutex<Option<Regulator>> = Mutex::new(None);
static START: OnceLock<Instant> = OnceLock::new();
static LAST_ENTERED_US: AtomicU64 = AtomicU64::new(0);

fn mode() -> Mode {
    *MODE.get_or_init(|| parse_mode(std::env::var("LARP_DENSITY").ok().as_deref()))
}

fn apply(scale: f32) {
    let Some(t) = TARGETS.get() else { return };
    let scale = scale.clamp(FLOOR, CEILING);
    t.crowd_cap.store(scale.to_bits(), Ordering::Release);
    t.crowd.store(scale.to_bits(), Ordering::Release);
    t.traffic.store(scale.to_bits(), Ordering::Release);
}

/// Whether the hooks need placing at all.
pub fn wanted() -> bool {
    mode() != Mode::Off
}

/// The detours are in place (all five, or none: `placed`), multiplying by these.
pub fn hooked(placed: bool, crowd_cap: &'static AtomicU32, crowd: &'static AtomicU32, traffic: &'static AtomicU32) {
    if !placed {
        return;
    }
    let _ = TARGETS.set(Targets { crowd_cap, crowd, traffic });
    HOOKED.store(true, Ordering::Release);
    match mode() {
        Mode::Off => {}
        Mode::Fixed(scale) => {
            apply(scale);
            tracing::info!("density: crowd and traffic at {:.0} % (LARP_DENSITY)", scale * 100.0);
        }
        Mode::Auto => {
            let target_ms = parse_target_ms(std::env::var("LARP_DENSITY_TARGET_FPS").ok().as_deref());
            *REGULATOR.lock().unwrap_or_else(|e| e.into_inner()) = Some(Regulator::new(target_ms));
            apply(CEILING);
            tracing::info!(
                "density: crowd and traffic between {:.0} and {:.0} %, aiming at {:.0} game frames a second",
                FLOOR * 100.0,
                CEILING * 100.0,
                1000.0 / target_ms
            );
        }
    }
}

fn now_us() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_micros() as u64
}

/// The update thread enters a game tick: the time, for [`tick_begun`].
pub fn tick_entered() -> u64 {
    now_us()
}

/// The game tick entered at `entered` (from [`tick_entered`]) is past its waits (the driver's
/// sleep, the wait for the card): the frame since the last tick, minus these waits, is the
/// processor's work.
pub fn tick_begun(entered: u64) {
    if !HOOKED.load(Ordering::Acquire) || mode() != Mode::Auto {
        return;
    }
    let begun = now_us();
    let last = LAST_ENTERED_US.swap(entered, Ordering::AcqRel);
    if last == 0 || entered <= last {
        return;
    }
    let frame_us = entered - last;
    if frame_us > GAP_US {
        return;
    }
    // The waits of the tick just entered belong to the frame that follows; those of the
    // previous tick are inside `frame_us`, taken off with the previous one's.
    static LAST_WAIT_US: AtomicU64 = AtomicU64::new(0);
    let wait_us = begun.saturating_sub(entered);
    let previous_wait = LAST_WAIT_US.swap(wait_us, Ordering::AcqRel);
    let busy_us = frame_us.saturating_sub(previous_wait);
    let mut regulator = REGULATOR.lock().unwrap_or_else(|e| e.into_inner());
    let Some(r) = regulator.as_mut() else { return };
    let before = r.scale;
    let after = r.feed(busy_us as f32 / 1000.0, frame_us as f32 / 1_000_000.0);
    drop(regulator);
    if after != before {
        apply(after);
        tracing::info!("density: crowd and traffic at {:.0} %", after * 100.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn density_setting_reads_auto_fixed_and_off() {
        assert_eq!(parse_mode(None), Mode::Off);
        assert_eq!(parse_mode(Some("")), Mode::Off);
        assert_eq!(parse_mode(Some("off")), Mode::Off);
        assert_eq!(parse_mode(Some("1")), Mode::Off);
        assert_eq!(parse_mode(Some("100")), Mode::Off);
        assert_eq!(parse_mode(Some(" Auto ")), Mode::Auto);
        assert_eq!(parse_mode(Some("0.8")), Mode::Fixed(0.8));
        assert_eq!(parse_mode(Some("80")), Mode::Fixed(0.8));
        assert_eq!(parse_mode(Some("80%")), Mode::Fixed(0.8));
        assert_eq!(parse_mode(Some("0.2")), Mode::Fixed(FLOOR));
        assert_eq!(parse_mode(Some("nonsense")), Mode::Off);
    }

    #[test]
    fn target_defaults_to_30_game_frames() {
        assert!((parse_target_ms(None) - 33.333).abs() < 0.01);
        assert!((parse_target_ms(Some("40")) - 25.0).abs() < 0.01);
        assert!((parse_target_ms(Some("3")) - 33.333).abs() < 0.01);
    }

    fn run(r: &mut Regulator, busy_ms: f32, seconds: f32) -> f32 {
        let frame_s = busy_ms.max(16.0) / 1000.0;
        let mut scale = r.scale;
        let mut t = 0.0;
        while t < seconds {
            scale = r.feed(busy_ms, frame_s);
            t += frame_s;
        }
        scale
    }

    #[test]
    fn an_overloaded_processor_thins_the_city_slowly_down_to_the_floor_and_no_lower() {
        let mut r = Regulator::new(33.3);
        let after_4s = run(&mut r, 50.0, 4.0);
        assert!(after_4s < 1.0 && after_4s >= 1.0 - DOWN_STEP - 1e-6, "{after_4s}");
        let after_long = run(&mut r, 50.0, 120.0);
        assert_eq!(after_long, FLOOR);
    }

    #[test]
    fn headroom_brings_it_back_slowly_to_100_percent_and_no_higher() {
        let mut r = Regulator::new(33.3);
        run(&mut r, 60.0, 60.0);
        assert_eq!(r.scale, FLOOR);
        let after_6s = run(&mut r, 20.0, 6.0);
        assert!(after_6s > FLOOR && after_6s <= FLOOR + 2.0 * UP_STEP + 1e-6, "{after_6s}");
        let after_long = run(&mut r, 20.0, 200.0);
        assert_eq!(after_long, CEILING);
    }

    #[test]
    fn near_the_budget_it_holds_still() {
        let mut r = Regulator::new(33.3);
        run(&mut r, 60.0, 8.0);
        run(&mut r, 31.0, 2.0);
        let held = r.scale;
        assert!(held < CEILING);
        assert_eq!(run(&mut r, 31.0, 30.0), held);
    }

    #[test]
    fn a_single_hitch_does_not_move_it() {
        let mut r = Regulator::new(33.3);
        run(&mut r, 20.0, 2.0);
        r.feed(900.0, 0.9);
        assert_eq!(run(&mut r, 20.0, 2.0), CEILING);
    }
}
