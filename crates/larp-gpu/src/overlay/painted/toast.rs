//! Achievement notices (`larp_hle::achievements`), painted as the F12 counter is and shown at
//! the middle of the output's bottom for [`HOLD`] each, one after the other, in the manner of a
//! console's: a dark pill whose round end holds a trophy on a disc of the tier's colour; it opens
//! out to the right from the disc ([`OPEN`]), shows the heading ("Achievement Unlocked · 40G")
//! over the achievement's name, and closes back into the disc ([`CLOSE`]) before it goes.
//! Ported for amertune from larp-more-better v0.7.0's offline achievements (GPL-3.0-or-later),
//! drawn with this overlay's own canvas instead of its in-game UI crate.

use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::canvas::{Align, Canvas};
use super::small::scale;

/// How long each notice shows, opened.
const HOLD: Duration = Duration::from_millis(4500);
/// How long it takes to open out from the disc, and to close back into it.
const OPEN: Duration = Duration::from_millis(380);
const CLOSE: Duration = Duration::from_millis(260);
/// Time between two pictures while it opens or closes.
const STEP: Duration = Duration::from_millis(16);
/// The pill's colours, from its left end (a sunset pink) to its right (a violet), its text's,
/// and the trophy's (cut out of the disc in a deep violet).
const PILL_LEFT: [f32; 3] = [236.0, 64.0, 150.0];
const PILL_RIGHT: [f32; 3] = [112.0, 46.0, 184.0];
const HEAD_COLOUR: [u8; 3] = [255, 222, 240];
const TITLE_COLOUR: [u8; 3] = [255, 255, 255];
const TROPHY: [f32; 3] = [44.0, 16.0, 66.0];
/// Notices waiting at most; the oldest goes past this.
const QUEUE_CAP: usize = 16;

struct Notice {
    heading: String,
    title: String,
    colour: [u8; 3],
}

struct Queue {
    waiting: Mutex<VecDeque<Notice>>,
    wake: Condvar,
}

fn queue() -> &'static Queue {
    static Q: OnceLock<Queue> = OnceLock::new();
    Q.get_or_init(|| {
        let _ = std::thread::Builder::new()
            .name("larp-achievement-toast".into())
            .spawn(show_loop);
        Queue { waiting: Mutex::new(VecDeque::new()), wake: Condvar::new() }
    })
}

/// Queues a notice: `heading` over `title`, its dot in `colour`.
pub(crate) fn push(heading: &str, title: &str, colour: [u8; 3]) {
    let q = queue();
    let mut waiting = q.waiting.lock().unwrap_or_else(|e| e.into_inner());
    if waiting.len() >= QUEUE_CAP {
        waiting.pop_front();
    }
    waiting.push_back(Notice { heading: heading.to_owned(), title: title.to_owned(), colour });
    q.wake.notify_one();
}

fn show_loop() {
    let q = queue();
    loop {
        let next = {
            let mut waiting = q.waiting.lock().unwrap_or_else(|e| e.into_inner());
            while waiting.is_empty() {
                waiting = q.wake.wait(waiting).unwrap_or_else(|e| e.into_inner());
            }
            waiting.pop_front()
        };
        let Some(n) = next else { continue };
        let (_, height) = super::output();
        let art = Art::new(&n, height);
        animate(&art, OPEN, |t| 1.0 - (1.0 - t).powi(3));
        std::thread::sleep(HOLD);
        animate(&art, CLOSE, |t| 1.0 - t * t);
        super::super::hide_bottom();
    }
}

/// Shows the notice opened `open(t)` (0 the disc alone, 1 all of it) as `t` goes from 0 to 1
/// over `over`.
fn animate(art: &Art, over: Duration, open: impl Fn(f32) -> f32) {
    let began = Instant::now();
    loop {
        let t = (began.elapsed().as_secs_f32() / over.as_secs_f32().max(0.001)).min(1.0);
        let px = art.frame(open(t).clamp(0.0, 1.0));
        let strip = std::sync::Arc::new((art.w, art.h, super::straight(&px)));
        super::super::show_painted_at_bottom(super::shows(strip));
        if t >= 1.0 {
            return;
        }
        std::thread::sleep(STEP);
    }
}

/// What every picture of a notice is made of.
struct Art {
    w: u32,
    h: u32,
    /// The heading and name (premultiplied RGBA), where they stand once it is open.
    text: Vec<u8>,
    /// The disc and its trophy (premultiplied RGBA).
    badge: Vec<u8>,
    /// The pill's opacity.
    alpha: f32,
}

/// Distance from `(x, y)` to a box of middle `(cx, cy)` and half sizes `(hx, hy)` (negative inside).
fn sd_box(x: f32, y: f32, cx: f32, cy: f32, hx: f32, hy: f32) -> f32 {
    let (dx, dy) = ((x - cx).abs() - hx, (y - cy).abs() - hy);
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0)
}

fn sd_circle(x: f32, y: f32, cx: f32, cy: f32, r: f32) -> f32 {
    (x - cx).hypot(y - cy) - r
}

/// The trophy, in units of the disc's radius about its middle (y down): a cup, its two handles,
/// a stem and a base.
fn sd_trophy(x: f32, y: f32) -> f32 {
    let cup = sd_box(x, y, 0.0, -0.29, 0.40, 0.19).min(sd_circle(x, y, 0.0, -0.10, 0.40)).max(-0.48 - y);
    let handle = |side: f32| sd_circle(x, y, side * 0.40, -0.24, 0.15).abs() - 0.055;
    let stem = sd_box(x, y, 0.0, 0.36, 0.07, 0.09);
    let base = sd_box(x, y, 0.0, 0.50, 0.25, 0.06);
    cup.min(handle(-1.0)).min(handle(1.0)).min(stem).min(base)
}

/// `colour` at `cover` (0 to 1) over the premultiplied pixel `p`.
fn over(p: &mut [u8], colour: [f32; 3], cover: f32) {
    if cover <= 0.0 {
        return;
    }
    let keep = 1.0 - cover;
    for i in 0..3 {
        p[i] = (colour[i] * cover + f32::from(p[i]) * keep).round().min(255.0) as u8;
    }
    p[3] = (255.0 * cover + f32::from(p[3]) * keep).round().min(255.0) as u8;
}

impl Art {
    fn new(n: &Notice, height: u32) -> Art {
        let k = scale(height) * super::super::panels::scale();
        let h = (72.0 * k).round().max(8.0);
        let r = h * 0.5;
        let head_size = 15.0 * k;
        let title_size = 21.0 * k;
        let x0 = h + 6.0 * k;
        // The texts first, on a canvas wide enough, to learn how wide the notice is.
        let mut c = Canvas::new((1600.0 * k).ceil() as u32, h as u32);
        c.k = k;
        c.halo = false;
        let gap = 5.0 * k;
        let top = (h - head_size - gap - title_size * 1.1) * 0.5;
        let w1 = c.text(x0, top, head_size, 400, HEAD_COLOUR, 1.0, Align::Left, &n.heading);
        let w2 = c.text(x0, top + head_size + gap, title_size, 700, TITLE_COLOUR, 1.0, Align::Left, &n.title);
        let w = ((x0 + w1.max(w2) + r).ceil() as u32).clamp(h as u32, c.w);
        let hu = h as u32;
        let mut text = vec![0u8; (w * hu * 4) as usize];
        for row in 0..hu {
            let from = (row * c.w * 4) as usize;
            let to = (row * w * 4) as usize;
            text[to..to + (w * 4) as usize].copy_from_slice(&c.px[from..from + (w * 4) as usize]);
        }
        // The disc of the tier's colour, a hair inside the pill's end, and the trophy on it.
        let mut badge = vec![0u8; (w * hu * 4) as usize];
        let disc_r = r - 6.0 * k;
        let tier = n.colour.map(f32::from);
        for y in 0..hu {
            for x in 0..(hu.min(w)) {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let p = &mut badge[((y * w + x) * 4) as usize..][..4];
                over(p, tier, (0.5 - sd_circle(fx, fy, r, r, disc_r)).clamp(0.0, 1.0));
                let d = sd_trophy((fx - r) / disc_r, (fy - r) / disc_r) * disc_r;
                over(p, TROPHY, (0.5 - d).clamp(0.0, 1.0));
            }
        }
        let alpha = (0.94 * super::super::panels::opacity()).clamp(0.5, 1.0);
        Art { w, h: hu, text, badge, alpha }
    }

    /// The notice opened `open` (0 the disc alone, 1 all of it), premultiplied RGBA.
    fn frame(&self, open: f32) -> Vec<u8> {
        let (w, h) = (self.w as f32, self.h as f32);
        let r = h * 0.5;
        let reach = r + (w - h) * open; // the right end's middle
        // It fades in over the first fifth of the opening, and out over the closing's last.
        let fade = (open * 5.0).min(1.0);
        let mut out = vec![0u8; self.text.len()];
        for y in 0..self.h {
            for x in 0..self.w {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let i = ((y * self.w + x) * 4) as usize;
                let d = sd_box(fx, fy, (r + reach) * 0.5, r, (reach - r) * 0.5, 0.0) - r;
                let pill = (0.5 - d).clamp(0.0, 1.0);
                if pill <= 0.0 {
                    continue;
                }
                let p = &mut out[i..i + 4];
                let along = fx / w;
                let colour: [f32; 3] = std::array::from_fn(|c| PILL_LEFT[c] + (PILL_RIGHT[c] - PILL_LEFT[c]) * along);
                over(p, colour, pill * self.alpha);
                // The texts within the pill, and come in as it opens past them.
                let t = &self.text[i..i + 4];
                let show = pill * ((open - 0.35) / 0.4).clamp(0.0, 1.0);
                if t[3] > 0 && show > 0.0 {
                    let a = f32::from(t[3]) / 255.0 * show;
                    let keep = 1.0 - a;
                    for c in 0..3 {
                        p[c] = (f32::from(t[c]) * show + f32::from(p[c]) * keep).round().min(255.0) as u8;
                    }
                    p[3] = (a * 255.0 + f32::from(p[3]) * keep).round().min(255.0) as u8;
                }
                let b = &self.badge[i..i + 4];
                if b[3] > 0 {
                    let a = f32::from(b[3]) / 255.0;
                    let keep = 1.0 - a;
                    for c in 0..4 {
                        p[c] = (f32::from(b[c]) + f32::from(p[c]) * keep).round().min(255.0) as u8;
                    }
                }
                if fade < 1.0 {
                    for c in p.iter_mut() {
                        *c = (f32::from(*c) * fade).round() as u8;
                    }
                }
            }
        }
        out
    }
}
