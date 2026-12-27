//! The counter of the frames shown, F12's, amertune's own (its classic version's `larp-gpu` `overlay/painted/screen.rs`), apart from F9's
//! panel: the generated frames count too. At each of the engine's pictures, the time since the one before divided by the pictures shown for
//! it is one sample; the rate and the frame time are the mean of the last 60 samples, the 1 % low that of the slowest hundredth of the last
//! 600 (at most six). A gap (a load, a pause) starts the count anew. A dot of the rate's colour ([`colour_of`]), the rate (60 at most),
//! the frame time, the 1 % low, and "Smooth" while the pace is even. The window's title says the rate the same way ([`title_text`]).
//! (First of larp-more-better's in-game HUD, GPL-3.0-or-later.)
//!
//! `LARP_SHOWN_COUNTER=1` or `LARP_PERF_OVERLAY=screen` show it from the start.
use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

use super::title_canvas::{Align, Canvas, FIGURES};
use super::title_row::scale;
use super::{Event, Pane, lock, tell};
use crate::settings;

/// The samples the rate and the frame time are the mean of.
const MEAN_OF: usize = 60;
/// The samples the 1 % low is taken from.
const LOW_WINDOW: usize = 600;
/// At most this many slowest samples make the 1 % low.
const WORST_MAX: usize = LOW_WINDOW / 100;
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

const O_WHITE: [u8; 3] = [244, 240, 242];
const O_LABEL: [u8; 3] = [180, 164, 170];
/// The shade under it, at its corners (top left, top right, bottom left, bottom right): amertune's dark wine.
const SHADE: [[f32; 3]; 4] = [[18.0, 9.0, 14.0], [32.0, 14.0, 22.0], [14.0, 7.0, 11.0], [22.0, 10.0, 16.0]];

static SHOWN: AtomicBool = AtomicBool::new(false);
/// The pictures the window was given, always kept (the window's title says them too); the generated ones since the engine's last one.
static GIVEN: Mutex<(Pace, u32)> = Mutex::new((Pace::new(), 0));

/// Whether it shows.
pub(super) fn shown() -> bool {
    SHOWN.load(Relaxed)
}

/// F12: shows or hides it.
pub(super) fn turn() {
    show(!shown());
}

pub(super) fn show(on: bool) {
    SHOWN.store(on, Relaxed);
    tell(Event::Changed);
}

/// From the start, where the environment says so; and the window's title follows from now on.
pub(super) fn begin() {
    let says = |name: &str, of: &[&str]| std::env::var(name).is_ok_and(|v| of.contains(&v.trim().to_ascii_lowercase().as_str()));
    if says("LARP_SHOWN_COUNTER", &["1", "on"]) || says("LARP_PERF_OVERLAY", &["screen", "shown"]) {
        show(true);
    }
    if let Err(e) = std::thread::Builder::new().name("pc-caption".into()).spawn(caption) {
        tracing::warn!("the window's title stays as it is: {e}");
    }
}

/// The window was given a picture: a generated one, or one of the engine's.
pub(crate) fn given(generated: bool) {
    let mut given = lock(&GIVEN);
    if generated {
        given.1 += 1;
        return;
    }
    let times = std::mem::take(&mut given.1) + 1;
    crate::bench::measure::frame(times);
    given.0.frame(Instant::now(), times);
}

/// The window's title: "Amertune - GTA VI - Smooth 60 fps"; no rate while no frame counts (a load).
fn title_text(shown: Option<(f64, bool)>) -> String {
    let rate = shown.map(|(fps, smooth)| format!(" - {}{fps:.0} fps", if smooth { "Smooth " } else { "" }));
    format!("Amertune - GTA VI{}", rate.unwrap_or_default())
}

/// Writes the window's title when it is another, on a thread of its own: Windows waits for the window's thread with it, and nobody waits for
/// this one. Behind another window it stays as it was.
fn caption() {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetWindowTextW};
    let mut before: Option<(usize, String)> = None;
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let Some(window) = crate::system::window::handle() else { continue };
        let first = before.as_ref().is_none_or(|(of, _)| *of != window);
        // SAFETY: a plain question.
        if !first && unsafe { GetForegroundWindow() } as usize != window {
            continue;
        }
        let text = title_text(lock(&GIVEN).0.shown());
        if !first && before.as_ref().is_some_and(|(_, was)| *was == text) {
            continue;
        }
        let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        // SAFETY: a window (Windows takes any number for one) and a text that ends with a nought.
        unsafe { SetWindowTextW(window as HWND, wide.as_ptr()) };
        before = Some((window, text));
    }
}

/// The times of the frames shown, as the counter counts them.
struct Pace {
    last_frame: Option<Instant>,
    /// The last samples (ms each), the newest at the back.
    samples: VecDeque<f32>,
    /// Frames are counted from then on.
    counted_from: Option<Instant>,
}

impl Pace {
    const fn new() -> Pace {
        Pace { last_frame: None, samples: VecDeque::new(), counted_from: None }
    }

    /// One of the title's frames at `at`, for which `times` frames are shown.
    fn frame(&mut self, at: Instant, times: u32) {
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
    fn shown(&self) -> Option<(f64, bool)> {
        self.mean().map(|ms| (shown_rate(1000.0 / ms), is_smooth(&self.samples)))
    }
}

/// What the counter is painted from.
#[derive(Clone, Debug, PartialEq)]
struct Shot {
    fps: f64,
    frame_ms: f64,
    low1_fps: f64,
    /// Whether any sample counts yet (until then the figures show "--").
    counted: bool,
    smooth: bool,
}

impl Pace {
    fn shot(&self) -> Shot {
        match self.mean() {
            None => Shot { fps: 0.0, frame_ms: 0.0, low1_fps: 0.0, counted: false, smooth: false },
            Some(mean) => Shot { fps: 1000.0 / mean, frame_ms: mean, low1_fps: 1000.0 / worst_mean(&self.samples), counted: true, smooth: is_smooth(&self.samples) },
        }
    }
}

/// The counter as it lies over such a picture now.
pub(super) fn pane(picture: [u32; 2]) -> Pane {
    let shot = lock(&GIVEN).0.shot();
    let canvas = paint(&shot, scale(picture[1]) * settings::panel_scale(), 0.9 * settings::panel_opacity());
    let edge = (14 * picture[1]).div_ceil(941);
    let free = [picture[0].saturating_sub(canvas.w), picture[1].saturating_sub(canvas.h)];
    let at = [if settings::panel_left() { edge.min(free[0]) } else { free[0].saturating_sub(edge) }, edge.min(free[1])];
    let texels = canvas.px.chunks_exact(4).map(|p| u32::from_be_bytes([p[3], p[0], p[1], p[2]])).collect();
    Pane { at, size: [canvas.w, canvas.h], texels }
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

/// A small disc of middle `(cx, cy)`.
fn disc(c: &mut Canvas, cx: f32, cy: f32, r: f32, colour: [u8; 3]) {
    for y in (cy - r - 1.0).floor() as i32..=(cy + r + 1.0).ceil() as i32 {
        for x in (cx - r - 1.0).floor() as i32..=(cx + r + 1.0).ceil() as i32 {
            let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
            c.put(x, y, colour, (r + 0.5 - d).clamp(0.0, 1.0));
        }
    }
}

/// Lays the shade under the premultiplied picture.
fn shade(c: &mut Canvas, strength: f32) {
    let (w, h) = (c.w, c.h);
    let part = |at: u32, of: u32| at as f32 / (of.max(2) - 1) as f32;
    for (i, p) in c.px.chunks_exact_mut(4).enumerate() {
        let (fx, fy) = (part(i as u32 % w, w), part(i as u32 / w, h));
        let a = f32::from(p[3]) / 255.0;
        let under = strength.clamp(0.0, 1.0) * (1.0 - a);
        for i in 0..3 {
            let top = SHADE[0][i] + (SHADE[1][i] - SHADE[0][i]) * fx;
            let bottom = SHADE[2][i] + (SHADE[3][i] - SHADE[2][i]) * fx;
            p[i] = (f32::from(p[i]) + under * (top + (bottom - top) * fy)).round().min(255.0) as u8;
        }
        p[3] = ((a + under) * 255.0).round() as u8;
    }
}

/// The counter: the dot, "60 FPS · 16.7 ms", "1% 48" and "Smooth". `k`: pixels for one of its units.
fn paint(s: &Shot, k: f32, strength: f32) -> Canvas {
    let dash = |v: String| if s.counted { v } else { "--".into() };
    // (Text, weight, colour, room before it.)
    let mut parts: Vec<(String, i32, [u8; 3], f32)> = vec![
        (dash(format!("{:.0}", shown_rate(s.fps))), 600, O_WHITE, 0.0),
        ("FPS".into(), 400, O_LABEL, 6.0),
        ("·".into(), 400, O_LABEL, 8.0),
        (dash(format!("{:.1}", s.frame_ms)), 600, O_WHITE, 8.0),
        ("ms".into(), 400, O_LABEL, 6.0),
    ];
    if s.counted {
        parts.push(("1%".into(), 400, O_LABEL, 14.0));
        parts.push((format!("{:.0}", shown_rate(s.low1_fps)), 600, O_WHITE, 6.0));
    }
    let size = 18.0;
    let pad = 14.0;
    let dot_r = 4.5;
    let h = (34.0 * k).ceil() as u32;
    let mut c = Canvas::new((1400.0 * k).ceil() as u32, h);
    c.k = k;
    let mid = 8.0 + 9.0;
    let dot = if s.counted { colour_of(s.fps) } else { O_LABEL };
    disc(&mut c, (pad + dot_r) * k, mid * k, dot_r * k, dot);
    let mut x = pad + 2.0 * dot_r + 10.0;
    for (t, weight, colour, gap) in &parts {
        x += *gap;
        // (As the small panel: the figures are drawn larger, and Bahnschrift sits lower.)
        let (drawn, lift) = if *weight >= 600 { (size * FIGURES, 1.5) } else { (size, 0.0) };
        let top = mid - lift - drawn * 0.62;
        x += c.text(x * k, top * k, size * k, *weight, *colour, 1.0, Align::Left, t) / k;
    }
    if s.counted && s.smooth {
        // "Smooth", softly lit: a faint green halo around the word, then the word in a light green.
        let word = "Smooth";
        x += 14.0;
        let top = mid - 1.5 - size * FIGURES * 0.62;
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
    for row in 0..h {
        let from = (row * c.w * 4) as usize;
        let to = (row * w * 4) as usize;
        out.px[to..to + (w * 4) as usize].copy_from_slice(&c.px[from..from + (w * 4) as usize]);
    }
    shade(&mut out, strength);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_says_the_rate_once_there_is_one() {
        assert_eq!(title_text(None), "Amertune - GTA VI");
        assert_eq!(title_text(Some((60.0, true))), "Amertune - GTA VI - Smooth 60 fps");
        assert_eq!(title_text(Some((45.0, false))), "Amertune - GTA VI - 45 fps");
    }

    /// Written to the folder `LARP_TEST_PICTURES`, to be looked at.
    #[test]
    fn it_is_painted_in_one_line_and_wider_once_it_counts() {
        let none = Shot { fps: 0.0, frame_ms: 0.0, low1_fps: 0.0, counted: false, smooth: false };
        let some = Shot { fps: 60.2, frame_ms: 16.6, low1_fps: 52.0, counted: true, smooth: true };
        let of = |s: &Shot| paint(s, scale(1080), 0.72);
        let (few, all) = (of(&none), of(&some));
        assert!(few.h == all.h && all.w > few.w && all.w < 700, "{} {}", few.w, all.w);
        assert!(all.px.chunks_exact(4).all(|p| p[..3].iter().all(|&c| c <= p[3].saturating_add(2))), "multiplied");
        if let Some(to) = std::env::var_os("LARP_TEST_PICTURES") {
            let mut out = format!("P6 {} {} 255\n", all.w, all.h).into_bytes();
            out.extend(all.px.chunks_exact(4).flat_map(|p| [0, 1, 2].map(|c| (u32::from(p[c]) + 90 * (255 - u32::from(p[3])) / 255).min(255) as u8)));
            std::fs::write(std::path::Path::new(&to).join("compteur-f12.ppm"), out).unwrap();
        }
    }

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
        let mut pace = Pace::new();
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
