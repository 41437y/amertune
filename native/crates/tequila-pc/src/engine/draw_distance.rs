//! How far things are drawn.
//!
//! The engine has the distance of its objects' detail in its settings and a second time as a scale of the world's, which it sets to one when its
//! levels of detail start, whatever the settings say. So the setting alone moves the grass and nothing else: the scale is put back in every frame.
//!
//! From Tequila (`crates/larp-hle/src/settings.rs`, `hold_lod_scale`), as larp-more-better v0.8.1 holds it (GPL-3.0-or-later).
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::*};

use larp_game::hooks::Hooks;

static AT: AtomicUsize = AtomicUsize::new(0);
/// The scale that is wanted (an `f32`'s bits; nought: the engine's own), the one we put there last, and the engine's own it stands for.
static WANTED: AtomicU32 = AtomicU32::new(0);
static PUT: AtomicU32 = AtomicU32::new(0);
static OWN: AtomicU32 = AtomicU32::new(0);

/// The player's distance of the objects' detail; none: the engine's own.
pub(crate) fn set(scale: Option<f64>) {
    WANTED.store(scale.filter(|v| *v > 0.0).map_or(0, |v| (v as f32).to_bits()), Relaxed);
}

/// Whether it follows the frame rate while the player has chosen nothing.
pub(crate) fn follows() -> bool {
    by_rate::on()
}

/// With `now` there, ours `put` last, `own` the engine's: what to write, if anything, and the engine's own from here on.
fn step(want: u32, now: u32, put: u32, own: u32) -> (Option<u32>, u32) {
    let own = if now != 0 && now != put { now } else { own };
    if want != 0 {
        ((now != want).then_some(want), own)
    } else {
        ((put != 0 && now == put && own != 0 && own != now).then_some(own), own)
    }
}

pub(super) fn frame() {
    let (at, asked, put) = (AT.load(Acquire), WANTED.load(Relaxed), PUT.load(Relaxed));
    if at == 0 {
        return;
    }
    let want = zoom::hold(by_rate::tick(asked).unwrap_or(asked));
    if want == 0 && put == 0 {
        return;
    }
    // SAFETY: the engine's own aligned number, which it reads and writes whole.
    let scale = unsafe { AtomicU32::from_ptr(at as *mut u32) };
    let now = scale.load(Relaxed);
    let (write, own) = step(want, now, put, OWN.load(Relaxed));
    OWN.store(own, Relaxed);
    if let Some(back) = write {
        scale.store(back, Relaxed);
        static SAID: AtomicU32 = AtomicU32::new(0);
        if SAID.fetch_add(1, Relaxed) < 8 {
            tracing::info!("the engine: the scale of its distances is {} where {} stood", f32::from_bits(back), f32::from_bits(now));
        }
    }
    PUT.store(want, Relaxed);
}

pub(super) fn install(base: usize, hooks: &Hooks) -> Result<(), String> {
    AT.store(base + super::known(hooks.lod_scale, "the scale of its distances")?, Release);
    Ok(())
}

/// The scale held down while the camera zooms (binoculars, scopes): there the engine asks at once for the finest models and textures of the far world
/// (amertune's classic version, `larp-hle` `settings.rs`, `zoom_lod`). `LARP_ZOOM_LOD=1` turns it on, `LARP_ZOOM_LOD=degrees,scale` with other numbers
/// than `30,0.35`: while the view is narrower than that, the scale is this at most. Off until it is known whether this renderer needs it.
mod zoom {
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

    /// Lower than [`super::by_rate`]'s, during a zoom only.
    const FLOOR: f32 = 0.35;
    const USUAL: (f32, f32) = (30.0, 0.35);

    fn read(text: &str) -> Option<(f32, f32)> {
        let text = text.trim();
        if matches!(text, "" | "0" | "off" | "false" | "no") {
            return None;
        }
        let v: Vec<f32> = text.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        Some(match v.as_slice() {
            [degrees, scale] if *degrees > 1.0 && *degrees < 90.0 && *scale > 0.0 => (*degrees, scale.max(FLOOR)),
            _ => USUAL,
        })
    }

    /// `asked`: the scale without a zoom (nought: the engine's own, which is one).
    fn held(asked: u32, fov: Option<f32>, (degrees, scale): (f32, f32)) -> Option<u32> {
        let own = if asked == 0 { 1.0 } else { f32::from_bits(asked) };
        fov.is_some_and(|f| f < degrees).then(|| own.min(scale).to_bits())
    }

    pub(super) fn hold(asked: u32) -> u32 {
        static CONFIG: OnceLock<Option<(f32, f32)>> = OnceLock::new();
        let Some(config) = *CONFIG.get_or_init(|| read(&std::env::var("LARP_ZOOM_LOD").unwrap_or_default())) else { return asked };
        let fov = crate::render::view_fov_degrees().filter(|_| !crate::panels::f1::menu_open());
        let held = held(asked, fov, config);
        static ZOOMED: AtomicBool = AtomicBool::new(false);
        if ZOOMED.swap(held.is_some(), Relaxed) != held.is_some() {
            tracing::info!("the engine: the scale of its distances: zoomed {} ({:.0} degrees)", held.is_some(), fov.unwrap_or(0.0));
        }
        held.unwrap_or(asked)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_narrow_view_holds_the_scale_down_and_no_other_does() {
            assert_eq!([read(""), read("0"), read("1"), read("25,0.1")], [None, None, Some(USUAL), Some((25.0, FLOOR))]);
            let of = |asked: f32, fov| held(asked.to_bits(), fov, USUAL).map(f32::from_bits);
            assert_eq!([of(0.0, Some(12.0)), of(1.0, Some(12.0)), of(0.3, Some(12.0))], [Some(0.35), Some(0.35), Some(0.3)]);
            assert_eq!([of(1.0, Some(30.0)), of(1.0, None)], [None, None]);
        }
    }
}

/// From AURA (github.com/nogueiraaaabb/aura, GPL-3.0-or-later), as amertune runs it (`crates/larp-hle/src/settings.rs`, `dyn_lod`): the scale follows the
/// frame rate, by [`USUAL`] while the player has chosen no distance of his own. `LARP_DYN_LOD=low,high,min,max[,soft,deep]` has other numbers, and then
/// always counts; `LARP_DYN_LOD=0` turns it off. Smaller while the frames run under `low` a second, larger, slowly, while they run over `high`,
/// between `min` and `max`; under `soft` only while they run under `deep`.
///
/// [`frame`] runs once for each frame of the engine's that is shown once the world is there, not for generated ones.
mod by_rate {
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    /// What amertune has for everybody.
    const USUAL: &str = "23,27,0.5,1,0.6,21";
    /// Frames counted over this long before each decision.
    const WINDOW: Duration = Duration::from_secs(2);
    /// A frame longer than this (a load, a pause) starts a new window.
    const GAP: Duration = Duration::from_millis(400);
    /// The lowest scale, whatever `min` says: below it people fall to their coarsest models and the world thins out (AURA).
    const FLOOR: f32 = 0.5;
    /// So few draws a frame are a menu's or a loading screen's (some hundred against thousands).
    const NO_WORLD: f32 = 1000.0;

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Config {
        low: f32,
        high: f32,
        min: f32,
        max: f32,
        soft: f32,
        deep: f32,
    }

    struct Gov {
        scale: f32,
        last: Option<Instant>,
        start: Option<Instant>,
        frames: u32,
        changes: u32,
        /// The window's frame times in milliseconds: their median decides, so the long frames of a camera's cut do not.
        times: Vec<f32>,
    }

    impl Gov {
        fn new(scale: f32) -> Gov {
            Gov { scale, last: None, start: None, frames: 0, changes: 0, times: Vec::new() }
        }
    }

    /// What there is to say of a minute.
    struct Told {
        since: Instant,
        frames: u32,
        held: u32,
        sum: f64,
        lowest: f32,
    }

    /// Draws a frame, lately.
    struct Draws {
        before: Option<u64>,
        usual: f32,
    }

    impl Draws {
        /// With so many in all by now: whether what is shown is not the world.
        fn no_world(&mut self, all: u64) -> bool {
            if let Some(before) = self.before.replace(all) {
                self.usual += (all.saturating_sub(before) as f32 - self.usual) / 8.0;
            }
            self.usual < NO_WORLD
        }
    }

    static GOV: Mutex<Option<(Gov, Told, Draws)>> = Mutex::new(None);

    fn read(text: &str) -> Option<Config> {
        let v: Vec<f32> = text.split(',').map(|x| x.trim().parse().ok()).collect::<Option<_>>()?;
        let (low, high, min, max) = (*v.first()?, *v.get(1)?, v.get(2)?.max(FLOOR), v.get(3)?.max(FLOOR));
        let (soft, deep) = match v.len() {
            4 => (min, low),
            6 => (v[4].max(min), v[5]),
            _ => return None,
        };
        let fits = low > 1.0 && high > low && max >= min && soft <= max && deep > 1.0 && deep <= low;
        fits.then_some(Config { low, high, min, max, soft, deep })
    }

    /// What the variable makes of it: the numbers, and whether they are its own.
    fn by_variable(text: Option<&str>) -> Option<(Config, bool)> {
        let text = text.map(str::trim).filter(|text| !text.is_empty());
        match text {
            Some(text) if ["0", "off", "false"].contains(&text.to_ascii_lowercase().as_str()) => None,
            Some(text) => {
                let own = read(text);
                if own.is_none() {
                    tracing::warn!("LARP_DYN_LOD={text} is not low,high,min,max[,soft,deep] (such as {USUAL}): {USUAL} counts");
                }
                own.map(|c| (c, true)).or_else(|| Some((read(USUAL)?, false)))
            }
            None => Some((read(USUAL)?, false)),
        }
    }

    fn config() -> Option<(Config, bool)> {
        static CONFIG: OnceLock<Option<(Config, bool)>> = OnceLock::new();
        *CONFIG.get_or_init(|| {
            let config = by_variable(std::env::var("LARP_DYN_LOD").ok().as_deref());
            match config {
                Some((c, _)) => tracing::info!("the engine: the scale of its distances follows the frame rate: {c:?}"),
                None => tracing::info!("the engine: the scale of its distances does not follow the frame rate (LARP_DYN_LOD)"),
            }
            config
        })
    }

    /// Whether it moves while the player has chosen nothing.
    pub(super) fn on() -> bool {
        config().is_some()
    }

    /// The numbers that count where the player asked for `asked` (nought: nothing). A distance he chose stays, unless the variable says otherwise.
    fn counts(config: Option<(Config, bool)>, asked: u32) -> Option<Config> {
        config.filter(|(_, own)| *own || asked == 0).map(|(c, _)| c)
    }

    /// A frame was shown: the scale from here on, while this is on. `asked`: the player's (nought: none).
    pub(super) fn tick(asked: u32) -> Option<u32> {
        let Some(c) = counts(config(), asked) else {
            // (It starts anew when he takes his choice back.)
            *GOV.lock().unwrap_or_else(|e| e.into_inner()) = None;
            return None;
        };
        let now = Instant::now();
        let mut slot = GOV.lock().unwrap_or_else(|e| e.into_inner());
        let (g, told, draws) = slot.get_or_insert_with(|| {
            let from = if asked == 0 { c.max } else { f32::from_bits(asked) };
            (Gov::new(from.clamp(c.min, c.max)), Told { since: now, frames: 0, held: 0, sum: 0.0, lowest: f32::MAX }, Draws { before: None, usual: 0.0 })
        });
        let held = draws.no_world(crate::render::frames::drawn()) || crate::panels::f1::menu_open();
        let bits = step(g, &c, now, held);
        if held {
            told.held += 1;
        } else {
            (told.frames, told.sum, told.lowest) = (told.frames + 1, told.sum + f64::from(g.scale), told.lowest.min(g.scale));
        }
        if now.duration_since(told.since) >= Duration::from_secs(60) {
            if told.frames > 0 {
                tracing::info!(
                    "distance by frame rate: average {:.2}, lowest {:.2}, now {:.2}; {} frames of the world, {} of menus or loads; {} changes",
                    told.sum / f64::from(told.frames), told.lowest, g.scale, told.frames, told.held, g.changes
                );
            }
            (g.changes, *told) = (0, Told { since: now, frames: 0, held: 0, sum: 0.0, lowest: f32::MAX });
        }
        Some(bits)
    }

    /// One frame at `now`: the scale's bits. `held`: a menu keeps it as it is, and a new window starts after it.
    fn step(g: &mut Gov, c: &Config, now: Instant, held: bool) -> u32 {
        let since = g.last.map(|last| now.duration_since(last));
        g.last = Some(now);
        let Some(took) = since.filter(|took| *took <= GAP && !held) else {
            (g.start, g.frames) = (Some(now), 0);
            g.times.clear();
            return g.scale.to_bits();
        };
        g.frames += 1;
        g.times.push(took.as_secs_f32() * 1000.0);
        let elapsed = now.duration_since(*g.start.get_or_insert(now));
        if elapsed < WINDOW {
            return g.scale.to_bits();
        }
        g.times.sort_by(f32::total_cmp);
        let median = g.times[g.times.len() / 2];
        let fps = if median > 0.0 { 1000.0 / median } else { g.frames as f32 / elapsed.as_secs_f32() };
        g.times.clear();
        (g.start, g.frames) = (Some(now), 0);
        let was = g.scale;
        let next = if fps < c.low {
            // Far under it a bigger step.
            let step = if fps < c.low - 3.0 { 0.87 } else { 0.93 };
            let floor = if fps < c.deep { c.min } else { c.soft };
            if was <= floor { was } else { (was * step).max(floor) }
        } else if fps > c.high {
            (was * 1.08).min(c.max)
        } else {
            was
        };
        if (next - was).abs() > 1e-4 {
            g.scale = next;
            g.changes += 1;
        }
        g.scale.to_bits()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Frames of `ms` for so many seconds; the scale after them.
        fn run(g: &mut Gov, c: &Config, now: &mut Instant, ms: u64, seconds: u64, held: bool) -> f32 {
            for _ in 0..seconds * 1000 / ms {
                *now += Duration::from_millis(ms);
                step(g, c, *now, held);
            }
            g.scale
        }

        #[test]
        fn it_is_there_for_everybody_until_a_distance_is_chosen() {
            let usual = Config { low: 23.0, high: 27.0, min: 0.5, max: 1.0, soft: 0.6, deep: 21.0 };
            for nothing in [None, Some(""), Some(" "), Some("nonsense")] {
                assert_eq!(by_variable(nothing), Some((usual, false)), "{nothing:?}");
            }
            for off in ["0", " off ", "FALSE"] {
                assert_eq!(by_variable(Some(off)), None);
            }
            let own = by_variable(Some("30,40,0.7,1.5")).unwrap();
            assert_eq!((own.0.low, own.0.max, own.1), (30.0, 1.5, true));
            let chosen = 0.75f32.to_bits();
            assert_eq!([0, chosen].map(|asked| counts(Some((usual, false)), asked).is_some()), [true, false]);
            assert_eq!([0, chosen].map(|asked| counts(Some(own), asked).is_some()), [true, true]);
            assert_eq!(counts(None, 0), None);
        }

        #[test]
        fn a_menu_leaves_the_scale_as_it_was() {
            let c = Config { low: 25.0, high: 29.0, min: FLOOR, max: 1.0, soft: FLOOR, deep: 25.0 };
            let (mut g, mut now) = (Gov::new(0.8), Instant::now());
            // Slow or fast, a menu changes nothing, nor do its frames count after it.
            assert_eq!(run(&mut g, &c, &mut now, 100, 10, true), 0.8);
            assert_eq!(run(&mut g, &c, &mut now, 10, 10, true), 0.8);
            assert_eq!(run(&mut g, &c, &mut now, 50, 1, false), 0.8);
            // Then the frame rate decides again, never under the floor.
            assert!(run(&mut g, &c, &mut now, 50, 3, false) < 0.8);
            assert_eq!(run(&mut g, &c, &mut now, 50, 60, false), FLOOR);
            assert_eq!(run(&mut g, &c, &mut now, 20, 60, false), 1.0);
        }

        #[test]
        fn under_the_soft_floor_only_where_it_is_very_slow() {
            let c = read("23,27,0.5,1,0.6,21").unwrap();
            let (mut g, mut now) = (Gov::new(1.0), Instant::now());
            assert_eq!(run(&mut g, &c, &mut now, 45, 60, false), 0.6);
            assert_eq!(run(&mut g, &c, &mut now, 50, 60, false), 0.5);
            // Between the two rates it stays.
            assert_eq!(run(&mut g, &c, &mut now, 40, 60, false), 0.5);
        }

        #[test]
        fn a_long_frame_or_a_few_decide_nothing() {
            let c = read("23,27,0.5,1,0.6,21").unwrap();
            let (mut g, mut now) = (Gov::new(1.0), Instant::now());
            for _ in 0..20 {
                run(&mut g, &c, &mut now, 40, 1, false);
                run(&mut g, &c, &mut now, 300, 1, false);
            }
            assert_eq!(run(&mut g, &c, &mut now, 900, 30, false), 1.0);
        }

        #[test]
        fn the_variable() {
            assert_eq!(read("23,27,0.5,1,0.6,21"), Some(Config { low: 23.0, high: 27.0, min: 0.5, max: 1.0, soft: 0.6, deep: 21.0 }));
            // Never under the floor, whatever it says.
            assert_eq!(read("25, 29, 0.25, 1"), Some(Config { low: 25.0, high: 29.0, min: 0.5, max: 1.0, soft: 0.5, deep: 25.0 }));
            for wrong in ["", "0", "23,27,0.5", "27,23,0.5,1", "23,27,0.5,1,0.6", "23,27,0.5,1,0.6,25", "23,27,x,1"] {
                assert_eq!(read(wrong), None, "{wrong}");
            }
        }

        #[test]
        fn a_menu_is_told_by_its_draws() {
            let (mut draws, mut all) = (Draws { before: None, usual: 0.0 }, 0);
            let mut frames = |each: u64, n: u32| (0..n).map(|_| { all += each; draws.no_world(all) }).last().unwrap();
            assert!(frames(20, 30));
            assert!(!frames(3000, 30));
            // One frame without any is not a menu.
            assert!(!frames(0, 1));
            assert!(frames(95, 30));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ours_stays_and_the_engines_comes_back() {
        let (one, two, half) = (1f32.to_bits(), 2f32.to_bits(), 0.5f32.to_bits());
        // The engine's stands there, ours goes over it, and again when it puts its own back.
        assert_eq!(step(two, one, 0, 0), (Some(two), one));
        assert_eq!(step(two, two, two, one), (None, one));
        assert_eq!(step(two, one, two, one), (Some(two), one));
        // Another one; then none: the engine's own.
        assert_eq!(step(half, two, two, one), (Some(half), one));
        assert_eq!(step(0, half, half, one), (Some(one), one));
        // Not made yet (nought): ours goes there, and nothing is taken for the engine's own.
        assert_eq!(step(two, 0, 0, 0), (Some(two), 0));
        assert_eq!(step(0, two, two, 0), (None, 0));
    }

    #[test]
    fn a_frame_puts_it_there() {
        let scale = Box::leak(Box::new(AtomicU32::new(1f32.to_bits())));
        AT.store(scale.as_ptr() as usize, Release);
        set(Some(1.5));
        frame();
        assert_eq!(f32::from_bits(scale.load(Relaxed)), 1.5);
        set(None);
        frame();
        assert_eq!(f32::from_bits(scale.load(Relaxed)), 1.0);
        AT.store(0, Release);
    }
}
