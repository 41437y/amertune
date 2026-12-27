//! An achievement's notice, amertune's own (its classic version's `larp-gpu` `overlay/painted/toast.rs`), at the middle of the picture's lower edge,
//! one after the other, in the manner of a console's: a pill whose round end holds a trophy on a disc of the achievement's colour. It opens out to the
//! right from the disc ([`OPEN`]), shows the heading over the name for [`HOLD`], and closes back into the disc ([`CLOSE`]) before it goes.
//! (First of larp-more-better v0.7.0's offline achievements, GPL-3.0-or-later.)
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::title_canvas::{Align, Canvas};
use super::{Event, Pane, lock, tell};
use crate::settings;

const HOLD: Duration = Duration::from_millis(4500);
const OPEN: Duration = Duration::from_millis(380);
const CLOSE: Duration = Duration::from_millis(260);
/// Between two pictures while it opens or closes.
const STEP: Duration = Duration::from_millis(16);
/// The pill's colours, from its left end (a sunset pink) to its right (a violet), its text's,
/// and the trophy's (cut out of the disc in a deep violet).
const PILL_LEFT: [f32; 3] = [236.0, 64.0, 150.0];
const PILL_RIGHT: [f32; 3] = [112.0, 46.0, 184.0];
const HEAD_COLOUR: [u8; 3] = [255, 222, 240];
const TITLE_COLOUR: [u8; 3] = [255, 255, 255];
const TROPHY: [f32; 3] = [44.0, 16.0, 66.0];
/// How much the pill covers.
const ALPHA: f32 = 0.73;
/// So many wait at most; the oldest goes past this.
const MOST: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Notice {
    heading: String,
    title: String,
    colour: [u8; 3],
}

static WAITING: Mutex<VecDeque<Notice>> = Mutex::new(VecDeque::new());

/// Shows `heading` over `title` once those before it have been seen, its disc in `colour`. From any thread; it does not wait.
pub(crate) fn show(heading: impl Into<String>, title: impl Into<String>, colour: [u8; 3]) {
    let notice = Notice { heading: heading.into(), title: title.into(), colour };
    tracing::info!("notice: {}: {}", notice.heading, notice.title);
    let mut waiting = lock(&WAITING);
    if waiting.len() >= MOST {
        waiting.pop_front();
    }
    waiting.push_back(notice);
    drop(waiting);
    tell(Event::Changed);
}

/// The one that is seen, since when, and when it is painted anew.
#[derive(Default)]
pub(super) struct Toasts {
    now: Option<(Notice, Instant, Instant)>,
    /// What it is made of, for a picture of this height.
    art: Option<(u32, Art)>,
}

/// How far it is open (0 the disc alone, 1 all of it) `since` it came, and for how long that stays; `None`: it is over.
fn open_at(since: Duration) -> Option<(f32, Duration)> {
    let part = |t: Duration, of: Duration| t.as_secs_f32() / of.as_secs_f32();
    if since < OPEN {
        return Some((1.0 - (1.0 - part(since, OPEN)).powi(3), STEP));
    }
    let left = OPEN + HOLD;
    if since < left {
        return Some((1.0, left - since));
    }
    (since < left + CLOSE).then(|| (1.0 - part(since - left, CLOSE).powi(2), STEP))
}

impl Toasts {
    /// When it is to be looked at again.
    pub(super) fn until(&self) -> Option<Instant> {
        self.now.as_ref().map(|&(_, _, next)| next)
    }

    /// The notice as it lies over the picture now; `None`: it is as it was. `above`: this much of the lower edge is taken.
    pub(super) fn turn(&mut self, picture: [u32; 2], another: bool, above: u32, now: Instant) -> Option<Option<Pane>> {
        self.turn_with(&mut lock(&WAITING), picture, another, above, now)
    }

    fn turn_with(&mut self, waiting: &mut VecDeque<Notice>, picture: [u32; 2], another: bool, above: u32, now: Instant) -> Option<Option<Pane>> {
        if self.until().is_some_and(|next| now < next) && !another {
            return None;
        }
        let was = self.now.is_some();
        if self.now.as_ref().is_some_and(|&(_, began, _)| open_at(now - began).is_none()) {
            (self.now, self.art) = (None, None);
        }
        if self.now.is_none() {
            self.now = waiting.pop_front().map(|notice| (notice, now, now));
        }
        let Some((notice, began, next)) = &mut self.now else { return was.then_some(None) };
        let (open, stays) = open_at(now - *began)?;
        *next = now + stays;
        if self.art.as_ref().is_none_or(|(height, _)| *height != picture[1]) {
            self.art = Some((picture[1], Art::new(notice, picture[1])));
        }
        let (_, art) = self.art.as_ref()?;
        let texels = art.frame(open).chunks_exact(4).map(|p| u32::from_be_bytes([p[3], p[0], p[1], p[2]])).collect();
        // (As far from the edge as the classic version has it.)
        let edge = (14 * picture[1]).div_ceil(941) + above;
        let at = [picture[0].saturating_sub(art.w) / 2, picture[1].saturating_sub(art.h + edge)];
        Some(Some(Pane { at, size: [art.w, art.h], texels }))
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
        let k = super::title_row::scale(height) * settings::panel_scale();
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
        Art { w, h: hu, text, badge }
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
                over(p, colour, pill * ALPHA);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn of(title: &str) -> Notice {
        Notice { heading: "Succès déverrouillé · 40 G".into(), title: title.into(), colour: [200, 206, 214] }
    }

    #[test]
    fn one_opens_stays_closes_and_the_next_one_comes() {
        let mut waiting = VecDeque::from([of("first"), of("second")]);
        let (mut toasts, t) = (Toasts::default(), Instant::now());
        let mut turn = |waiting: &mut _, at| toasts.turn_with(waiting, [1920, 1080], false, 0, t + at);
        assert!(matches!(turn(&mut waiting, Duration::ZERO), Some(Some(_))));
        assert!(turn(&mut waiting, STEP / 2).is_none(), "it was painted just now");
        assert!(matches!(turn(&mut waiting, OPEN), Some(Some(_))));
        assert!(turn(&mut waiting, OPEN + HOLD / 2).is_none(), "it does not change");
        assert!(matches!(turn(&mut waiting, OPEN + HOLD + STEP), Some(Some(_))));
        let over = OPEN + HOLD + CLOSE;
        assert!(waiting.len() == 1 && matches!(turn(&mut waiting, over), Some(Some(_))) && waiting.is_empty());
        assert!(matches!(turn(&mut waiting, over + over), Some(None)), "it goes");
        assert!(turn(&mut waiting, over + over).is_none());
    }

    #[test]
    fn it_opens_and_closes_all_the_way() {
        assert_eq!(open_at(Duration::ZERO).unwrap().0, 0.0);
        assert_eq!(open_at(OPEN).unwrap(), (1.0, HOLD));
        assert!(open_at(OPEN + HOLD + CLOSE - Duration::from_millis(1)).unwrap().0 < 0.02);
        assert!(open_at(OPEN + HOLD + CLOSE).is_none());
    }

    /// Written to the folder `LARP_TEST_PICTURES`, to be looked at.
    #[test]
    fn it_is_painted_within_every_picture() {
        for picture in [[1280, 720], [1920, 1080], [3840, 2160]] {
            let art = Art::new(&of("Tour de l'État en cinquante étapes"), picture[1]);
            assert!(art.w < picture[0] && art.w > 3 * art.h);
            for open in [0.0, 0.5, 1.0] {
                let px = art.frame(open);
                assert!(px.chunks_exact(4).all(|p| p[..3].iter().all(|&c| c <= p[3].saturating_add(2))), "multiplied");
                let Some(to) = std::env::var_os("LARP_TEST_PICTURES").filter(|_| picture[1] == 1080) else { continue };
                // Over a grey, as a PPM picture.
                let mut out = format!("P6 {} {} 255\n", art.w, art.h).into_bytes();
                out.extend(px.chunks_exact(4).flat_map(|p| [0, 1, 2].map(|c| (u32::from(p[c]) + 60 * (255 - u32::from(p[3])) / 255).min(255) as u8)));
                std::fs::write(std::path::Path::new(&to).join(format!("succes-{}.ppm", (open * 100.0) as u32)), out).unwrap();
            }
        }
    }
}
