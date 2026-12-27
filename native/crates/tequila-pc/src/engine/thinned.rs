//! Fewer people and cars on the road while the processor is what holds the frames up, amertune's own (its classic version's
//! `larp-hle/population.rs`): on top of what the player chose ([`super::crowds`]). Parked cars keep their number: one that vanishes as the player
//! drives up to it is the most visible of all, and the steps down are small and slow for the same reason.
//!
//! `LARP_DENSITY`: unset, `off` or `1` leaves the streets as they are; `auto` keeps them between 75 % and 100 % by the processor's time for a
//! frame; `0.75`..`1.0` (or `75`..`100`) is a share that stays. `LARP_DENSITY_TARGET_FPS` (30): the engine's frames a second that `auto` aims
//! for, the generated ones not counted. What a frame waited for the card or for its turn is no work of the processor's
//! ([`crate::render::waited`]).
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

/// The lowest and highest scale.
const FLOOR: f32 = 0.75;
const CEILING: f32 = 1.0;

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
struct Regulator {
    target_ms: f32,
    average_ms: Option<f32>,
    over_s: f32,
    under_s: f32,
    scale: f32,
}

impl Regulator {
    fn new(target_ms: f32) -> Self {
        Self { target_ms, average_ms: None, over_s: 0.0, under_s: 0.0, scale: CEILING }
    }

    /// One game frame: `busy_ms` of the processor's work in a frame `frame_s` long. Returns the
    /// scale.
    fn feed(&mut self, busy_ms: f32, frame_s: f32) -> f32 {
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

/// Longer than this it is a pause or a load.
const GAP: Duration = Duration::from_secs(1);

fn mode() -> Mode {
    static MODE: OnceLock<Mode> = OnceLock::new();
    *MODE.get_or_init(|| {
        let mode = parse_mode(std::env::var("LARP_DENSITY").ok().as_deref());
        match mode {
            Mode::Off => {}
            Mode::Fixed(scale) => tracing::info!("density: people and traffic at {:.0} % (LARP_DENSITY)", scale * 100.0),
            Mode::Auto => tracing::info!("density: people and traffic between {:.0} and {:.0} %, by the processor's time for a frame", FLOOR * 100.0, CEILING * 100.0),
        }
        mode
    })
}

/// A frame of the world was shown, `took` after the one before it.
pub(super) fn frame(took: Duration) {
    static STATE: Mutex<Option<(Regulator, Duration)>> = Mutex::new(None);
    match mode() {
        Mode::Off => {}
        Mode::Fixed(scale) => super::crowds::thin(scale),
        Mode::Auto => {
            let waited = crate::render::waited();
            let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
            let (r, before) = state.get_or_insert_with(|| (Regulator::new(parse_target_ms(std::env::var("LARP_DENSITY_TARGET_FPS").ok().as_deref())), waited));
            let idle = waited.saturating_sub(std::mem::replace(before, waited));
            if took > GAP {
                return;
            }
            let was = r.scale;
            let now = r.feed(took.saturating_sub(idle).as_secs_f32() * 1000.0, took.as_secs_f32());
            if now != was {
                super::crowds::thin(now);
                tracing::info!("density: people and traffic at {:.0} %", now * 100.0);
            }
        }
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
