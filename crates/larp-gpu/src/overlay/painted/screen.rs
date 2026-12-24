//! The counter of the frames shown, F12's (`super::super::perf::counter_shown`), apart from F9's
//! panel: the frames counted as larp-more-better's in-game HUD counts them, the generated ones
//! included; a rough figure, not a measure. At each of the title's frames, the time
//! since the one before divided by the frames frame generation shows for it is one sample; the
//! rate and the frame time are the mean of the last 60 samples, the 1 % low that of the slowest
//! hundredth of the last 600 (at most six). A gap (a load, a pause) starts the count anew, as a
//! load does there. Painted as the small panel is (`super::small`), in the same corner: a dot of
//! the rate's colour ([`colour_of`]), the rate (60 at most) and the frame time, and the 1 % low.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use super::super::panels::{self, Part};
use super::canvas::{Align, Canvas};
use super::paint::{O_LABEL, O_WHITE};
use super::small::scale;

/// The samples the rate and the frame time are the mean of.
const MEAN_OF: usize = 60;
/// The samples the 1 % low is taken from.
const LOW_WINDOW: usize = 600;
/// At most this many slowest samples make the 1 % low.
const WORST_MAX: usize = LOW_WINDOW / 100;
/// How often the counter is painted anew.
const EVERY: Duration = Duration::from_millis(500);
/// A frame this long or longer (a load, a pause, the menu) starts the count anew.
const GAP_MS: f32 = 500.0;
/// After the counter shows or the count starts anew, frames are not counted for this long.
const WARM: Duration = Duration::from_secs(2);

/// The rate's colours: violet above 60, green from 51, yellow from 46, orange from 41, red under.
const OVER: [u8; 3] = [178, 120, 255];
const GOOD: [u8; 3] = [86, 214, 140];
const FAIR: [u8; 3] = [250, 226, 80];
const LOW: [u8; 3] = [255, 150, 56];
const POOR: [u8; 3] = [255, 92, 88];
/// "Smooth": a light green, lit by a halo of [`GOOD`].
const GLOW: [u8; 3] = [190, 255, 214];

/// The highest rate the counter shows.
const SHOWN_MAX: f64 = 60.0;

/// The times of the frames shown, as the counter counts them: the counter's record, and the
/// one the window's title is written from (`crate::host`'s meter), which is always kept.
#[derive(Default)]
pub(crate) struct Pace {
    last_frame: Option<Instant>,
    /// The last samples (ms each), the newest at the back.
    samples: VecDeque<f32>,
    /// Frames are counted from then on.
    counted_from: Option<Instant>,
}

impl Pace {
    /// One of the title's frames at `at`, for which `times` frames are shown.
    pub(crate) fn frame(&mut self, at: Instant, times: u32) {
        let from = *self.counted_from.get_or_insert(at + WARM);
        let Some(last) = self.last_frame.replace(at) else { return };
        let ms = at.saturating_duration_since(last).as_secs_f32() * 1000.0;
        if ms >= GAP_MS {
            self.samples.clear();
            self.counted_from = Some(at + WARM);
        } else if ms > 0.0 && at >= from {
            self.samples.push_back(ms / times.max(1) as f32);
            if self.samples.len() > LOW_WINDOW {
                self.samples.pop_front();
            }
        }
    }

    /// The mean of the last [`MEAN_OF`] samples (ms), once any counts.
    fn mean(&self) -> Option<f64> {
        let n = self.samples.len().min(MEAN_OF);
        (n > 0).then(|| self.samples.iter().rev().take(n).map(|&ms| f64::from(ms)).sum::<f64>() / n as f64)
    }

    /// The rate the counter shows (60 at most) and whether it says "Smooth"; none while no
    /// frame counts yet (a load, a pause, the seconds after).
    pub(crate) fn shown(&self) -> Option<(f64, bool)> {
        self.mean().map(|ms| (shown_rate(1000.0 / ms), is_smooth(&self.samples)))
    }
}

struct Recorder {
    pace: Pace,
    last_paint: Option<Instant>,
    to_paint: Sender<Shot>,
}

static RECORDER: Mutex<Option<Recorder>> = Mutex::new(None);

/// What the counter is painted from.
#[derive(Clone)]
struct Shot {
    fps: f64,
    frame_ms: f64,
    low1_fps: f64,
    /// Whether any sample counts yet (until then the figures show "--").
    counted: bool,
    /// Whether the frames came at an even pace: [`is_smooth`].
    smooth: bool,
    height: u32,
}

/// One of the title's frames reached the host's present, while the counter shows.
pub(in crate::overlay) fn frame() {
    let mut held = RECORDER.lock().unwrap_or_else(|e| e.into_inner());
    // (Read again under the lock that hiding the counter takes, as the small panel does.)
    if !super::super::perf::counter_shown() {
        return;
    }
    let r = held.get_or_insert_with(|| Recorder {
        pace: Pace::default(),
        last_paint: None,
        to_paint: painter(),
    });
    let at = Instant::now();
    r.pace.frame(at, super::super::perf::generation().0);
    if r.last_paint.is_some_and(|last| at.duration_since(last) < EVERY) {
        return;
    }
    r.last_paint = Some(at);
    let shot = r.shot();
    let _ = r.to_paint.send(shot);
}

/// F12 showed or hid the counter: hidden, the record goes with it.
pub(super) fn shown(on: bool) {
    if !on {
        *RECORDER.lock().unwrap_or_else(|e| e.into_inner()) = None;
        super::super::hide_corner();
    }
}

impl Recorder {
    fn shot(&self) -> Shot {
        let (_, height) = super::output();
        let Some(mean) = self.pace.mean() else {
            return Shot { fps: 0.0, frame_ms: 0.0, low1_fps: 0.0, counted: false, smooth: false, height };
        };
        Shot {
            fps: 1000.0 / mean,
            frame_ms: mean,
            low1_fps: 1000.0 / worst_mean(&self.pace.samples),
            counted: true,
            smooth: is_smooth(&self.pace.samples),
            height,
        }
    }
}

/// Under this mean gap between two successive frame times (ms), the pace is even.
const SMOOTH_MS: f64 = 1.0;

/// Whether the last [`MEAN_OF`] samples came at an even pace, as larp-more-better's HUD says
/// "Smooth": the mean of how much each frame time differs from the one before is under
/// [`SMOOTH_MS`]. (The title's frames, each shared out over the frames generated for it: the
/// generated frames themselves are not seen.)
fn is_smooth(samples: &VecDeque<f32>) -> bool {
    let n = samples.len().min(MEAN_OF);
    if n < 2 {
        return false;
    }
    let last: Vec<f32> = samples.iter().rev().take(n).copied().collect();
    let jitter = last.windows(2).map(|w| f64::from((w[0] - w[1]).abs())).sum::<f64>() / (n - 1) as f64;
    jitter < SMOOTH_MS
}

/// The mean of the slowest hundredth of `samples` (one at least, [`WORST_MAX`] at most).
fn worst_mean(samples: &VecDeque<f32>) -> f64 {
    let k = samples.len().div_ceil(100).clamp(1, WORST_MAX);
    let mut worst = [0.0f32; WORST_MAX];
    for &ms in samples {
        if ms > worst[k - 1] {
            let mut i = k - 1;
            while i > 0 && worst[i - 1] < ms {
                worst[i] = worst[i - 1];
                i -= 1;
            }
            worst[i] = ms;
        }
    }
    worst[..k].iter().map(|&v| f64::from(v)).sum::<f64>() / k as f64
}

/// The dot's colour for a rate, as rounded for showing: violet above 60 (the counter shows 60),
/// green from 51 to 60, yellow from 46, orange from 41, red under 41.
fn colour_of(fps: f64) -> [u8; 3] {
    let n = fps.round();
    if n > SHOWN_MAX {
        OVER
    } else if n >= 51.0 {
        GOOD
    } else if n >= 46.0 {
        FAIR
    } else if n >= 41.0 {
        LOW
    } else {
        POOR
    }
}

/// A rate as shown: rounded, 60 at most.
fn shown_rate(fps: f64) -> f64 {
    fps.round().min(SHOWN_MAX)
}

/// Starts the painting thread; it ends when the recorder (the sender) goes.
fn painter() -> Sender<Shot> {
    let (to, from) = std::sync::mpsc::channel::<Shot>();
    let _ = std::thread::Builder::new()
        .name("larp-shown-counter".into())
        .spawn(move || paint_loop(from));
    to
}

fn paint_loop(from: Receiver<Shot>) {
    while let Ok(mut s) = from.recv() {
        // Only the newest.
        while let Ok(newer) = from.try_recv() {
            s = newer;
        }
        if RECORDER.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
            continue;
        }
        let mut canvas = paint(&s);
        super::shade(&mut canvas.px, canvas.w, |_| 0.9 * panels::opacity());
        let strip = std::sync::Arc::new((canvas.w, canvas.h, super::straight(&canvas.px)));
        // Under the record's lock, which a change of size takes: a picture made as the counter is
        // hidden is not shown after.
        let held = RECORDER.lock().unwrap_or_else(|e| e.into_inner());
        if held.is_some() && super::super::perf::counter_shown() {
            super::super::show_painted_in_corner(super::shows(strip));
        }
    }
}

/// The counter: the dot, "60 FPS · 16.7 ms", and unless hidden "1% 48".
fn paint(s: &Shot) -> Canvas {
    let k = scale(s.height) * panels::scale();
    let dash = |v: String| if s.counted { v } else { "--".into() };
    // (Text, weight, colour, room before it.)
    let mut parts: Vec<(String, i32, [u8; 3], f32)> = vec![
        (dash(format!("{:.0}", shown_rate(s.fps))), 600, O_WHITE, 0.0),
        ("FPS".into(), 400, O_LABEL, 6.0),
        ("·".into(), 400, O_LABEL, 8.0),
        (dash(format!("{:.1}", s.frame_ms)), 600, O_WHITE, 8.0),
        ("ms".into(), 400, O_LABEL, 6.0),
    ];
    if panels::shows(Part::SmallDetail) && s.counted {
        parts.push(("1%".into(), 400, O_LABEL, 14.0));
        parts.push((format!("{:.0}", shown_rate(s.low1_fps)), 600, O_WHITE, 6.0));
    }
    let size = 18.0;
    let pad = 14.0;
    let dot_r = 4.5;
    let h = ((16.0 + 18.0) * k).ceil() as u32;
    let mut c = Canvas::new((1400.0 * k).ceil() as u32, h);
    c.k = k;
    let mid = 8.0 + 9.0;
    let dot = if s.counted { colour_of(s.fps) } else { O_LABEL };
    c.disc((pad + dot_r) * k, mid * k, dot_r * k, dot);
    let mut x = pad + 2.0 * dot_r + 10.0;
    for (t, weight, colour, gap) in &parts {
        x += *gap;
        // (As the small panel: the figures are drawn larger, and Bahnschrift sits lower.)
        let (drawn, lift) = if *weight >= 600 { (size * super::canvas::FIGURES, 1.5) } else { (size, 0.0) };
        let top = mid - lift - drawn * 0.62;
        x += c.text(x * k, top * k, size * k, *weight, *colour, 1.0, Align::Left, t) / k;
    }
    if s.counted && s.smooth {
        // "Smooth", softly lit: a faint green halo around the word, then the word in a light green.
        let word = "Smooth";
        x += 14.0;
        let top = mid - size * 0.62;
        c.halo = false;
        for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (-0.7, -0.7), (0.7, 0.7), (-0.7, 0.7), (0.7, -0.7)] {
            c.text((x + dx * 1.6) * k, (top + dy * 1.6) * k, size * k, 600, GOOD, 0.22, Align::Left, word);
        }
        c.halo = true;
        x += c.text(x * k, top * k, size * k, 600, GLOW, 1.0, Align::Left, word) / k;
    }
    // Cut to what it took: the same room at both ends.
    let w = (((x + pad) * k).ceil() as u32).min(c.w);
    let mut out = Canvas::new(w, h);
    out.k = k;
    for row in 0..h {
        let from = (row * c.w * 4) as usize;
        let to = (row * w * 4) as usize;
        out.px[to..to + (w * 4) as usize].copy_from_slice(&c.px[from..from + (w * 4) as usize]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(values: &[f32]) -> VecDeque<f32> {
        values.iter().copied().collect()
    }

    /// As larp-more-better's: the slowest hundredth, one at least, six at most.
    #[test]
    fn the_low_is_the_slowest_hundredth() {
        assert_eq!(worst_mean(&of(&[10.0, 20.0])), 20.0);
        let mut v: Vec<f32> = vec![10.0; 600];
        for i in 0..6 {
            v[i * 100 + 7] = 50.0;
        }
        assert_eq!(worst_mean(&of(&v)), 50.0);
        v[3] = 100.0;
        assert!((worst_mean(&of(&v)) - (100.0 + 5.0 * 50.0) / 6.0).abs() < 1e-9);
    }

    #[test]
    fn colours_follow_the_rate() {
        assert_eq!(colour_of(66.0), OVER);
        assert_eq!(colour_of(60.4), GOOD);
        assert_eq!(colour_of(51.0), GOOD);
        assert_eq!(colour_of(50.0), FAIR);
        assert_eq!(colour_of(46.0), FAIR);
        assert_eq!(colour_of(45.0), LOW);
        assert_eq!(colour_of(41.0), LOW);
        assert_eq!(colour_of(40.0), POOR);
    }

    #[test]
    fn smooth_is_an_even_pace() {
        assert!(!is_smooth(&of(&[16.7])));
        assert!(is_smooth(&of(&[16.7, 16.9, 16.6, 17.0, 16.8])));
        assert!(!is_smooth(&of(&[16.7, 33.4, 16.7, 33.4, 16.7])));
    }

    /// `frames` frames of `ms` each from `at` on; the time after them.
    fn play(pace: &mut Pace, mut at: Instant, frames: u32, ms: u64, times: u32) -> Instant {
        for _ in 0..frames {
            at += Duration::from_millis(ms);
            pace.frame(at, times);
        }
        at
    }

    #[test]
    fn the_pace_counts_the_generated_frames_and_starts_anew_after_a_gap() {
        let mut pace = Pace::default();
        // The first two seconds are not counted.
        let at = play(&mut pace, Instant::now(), 40, 50, 3);
        assert_eq!(pace.shown(), None);
        // 20 real frames a second, two generated for each: 60 shown, evenly.
        let at = play(&mut pace, at, 60, 50, 3);
        assert_eq!(pace.shown(), Some((60.0, true)));
        // Without them, 20.
        let at = play(&mut pace, at, 60, 50, 1);
        assert_eq!(pace.shown(), Some((20.0, true)));
        // Uneven frames are not smooth.
        let mut at = at;
        for _ in 0..30 {
            at = play(&mut pace, at, 1, 20, 1);
            at = play(&mut pace, at, 1, 30, 1);
        }
        assert_eq!(pace.shown(), Some((40.0, false)));
        // A load: nothing until two seconds after it.
        let at = play(&mut pace, at, 1, 800, 1);
        assert_eq!(pace.shown(), None);
        play(&mut pace, at, 120, 20, 1);
        assert_eq!(pace.shown(), Some((50.0, true)));
    }

    #[test]
    fn the_rate_shown_is_60_at_most() {
        assert_eq!(shown_rate(66.4), 60.0);
        assert_eq!(shown_rate(47.6), 48.0);
    }
}
