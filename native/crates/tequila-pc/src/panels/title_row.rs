//! The save profiles on the title screen ([`crate::player::title`]): a row of portraits
//! with their names, the one in use with a bright border, and the letters a new name is
//! written with under them.

use super::Pane;
use super::title_canvas::{Align, Canvas};

/// How much larger than drawn everything is on an output of this height.
pub(super) fn scale(height: u32) -> f32 {
    (height as f32 / 941.0).max(0.5)
}

/// A portrait: RGB, [`SIDE`] x [`SIDE`], rows top to bottom.
pub const SIDE: usize = 320;

/// What the row shows.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct ProfileRow {
    pub names: Vec<String>,
    /// The line under each name.
    pub details: Vec<String>,
    pub portraits: Vec<&'static [u8]>,
    /// The one with the bright border.
    pub marked: usize,
    /// Whether the player is moving among them.
    pub choosing: bool,
    /// The one under the mouse.
    pub hover: Option<usize>,
    /// The letters, while a name is written.
    pub keyboard: Option<ProfileKeyboard>,
    /// The line under the marked one: how to play with it.
    pub hint: String,
    /// That the game loads, once play began. Nothing else shows then.
    pub loading: String,
}

/// The letters a pad writes a name with: rows filling the same width, and the marked place.
#[derive(Clone, PartialEq, Eq)]
pub struct ProfileKeyboard {
    pub rows: Vec<Vec<String>>,
    pub at: (usize, usize),
}

/// Sizes in reference units ([`scale`]).
const TILE: f32 = 132.0;
const GAP: f32 = 31.0;
const PAD: f32 = 26.0;
const NAME: f32 = 19.0;
const DETAIL: f32 = 14.0;
/// The letters: a row's height, all rows' width, the panel's margin and the space over it.
const LETTER: f32 = 19.0;
const KEY_ROW: f32 = 40.0;
const KEYS_WIDE: f32 = 440.0;
const KEYS_PAD: f32 = 14.0;
const KEYS_OVER: f32 = 6.0;
/// The lines' tops.
const NAME_AT: f32 = PAD + TILE + 14.0;
const DETAIL_AT: f32 = NAME_AT + NAME + 8.0;
const ROW_H: f32 = DETAIL_AT + DETAIL + 8.0 + PAD;
/// How to play, in the margin under the details.
const HINT: f32 = 13.5;
const HINT_AT: f32 = DETAIL_AT + DETAIL + 8.0;
/// The border's colours, left to right: the notices' pink and violet.
const BORDER_LEFT: [f32; 3] = [255.0, 92.0, 170.0];
const BORDER_RIGHT: [f32; 3] = [150.0, 84.0, 235.0];
const HINT_INK: [u8; 3] = [255, 176, 72];
const WHITE: [u8; 3] = [255, 255, 255];
const SOFT: [u8; 3] = [206, 200, 212];

/// A filled rounded rectangle, `colour` by the place across it (0 to 1).
fn plate(c: &mut Canvas, (x0, y0, x1, y1): (f32, f32, f32, f32), r: f32, alpha: f32, colour: impl Fn(f32) -> [f32; 3]) {
    let (cx, cy, hx, hy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5, (x1 - x0) * 0.5, (y1 - y0) * 0.5);
    for y in y0.floor() as i32..=y1.ceil() as i32 {
        for x in x0.floor() as i32..=x1.ceil() as i32 {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let (dx, dy) = ((fx - cx).abs() - (hx - r), (fy - cy).abs() - (hy - r));
            let d = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r;
            over(c, x, y, colour(((fx - x0) / (x1 - x0)).clamp(0.0, 1.0)), (0.5 - d).clamp(0.0, 1.0) * alpha);
        }
    }
}

fn border(t: f32) -> [f32; 3] {
    std::array::from_fn(|j| BORDER_LEFT[j] + (BORDER_RIGHT[j] - BORDER_LEFT[j]) * t)
}

/// The letters, their panel's top at `y` (reference units).
fn letters(c: &mut Canvas, keys: &ProfileKeyboard, middle: f32, y: f32) {
    let k = c.k;
    let half = (KEYS_WIDE * 0.5 + KEYS_PAD) * k;
    let bottom = y + keys.rows.len() as f32 * KEY_ROW + 2.0 * KEYS_PAD;
    plate(c, (middle - half, y * k, middle + half, bottom * k), 14.0 * k, 0.82, |_| [18.0, 14.0, 24.0]);
    for (i, row) in keys.rows.iter().enumerate() {
        let wide = KEYS_WIDE / row.len().max(1) as f32;
        for (j, label) in row.iter().enumerate() {
            let x = middle + (j as f32 * wide - KEYS_WIDE * 0.5) * k;
            let top = (y + KEYS_PAD + i as f32 * KEY_ROW) * k;
            let marked = (i, j) == keys.at;
            let place = (x + 3.0 * k, top + 3.0 * k, x + (wide - 3.0) * k, top + (KEY_ROW - 3.0) * k);
            if marked {
                plate(c, place, 7.0 * k, 1.0, border);
            } else {
                plate(c, place, 7.0 * k, 0.10, |_| [255.0; 3]);
            }
            let at = top + (KEY_ROW - LETTER * 1.25) * 0.5 * k;
            centred(c, x + wide * 0.5 * k, at, LETTER * k, 400, if marked { WHITE } else { SOFT }, 1.0, label);
        }
    }
}

/// Distance from a point to a rounded square of middle 0, half side `h`, corners `r`.
fn rounded(x: f32, y: f32, h: f32, r: f32) -> f32 {
    let (dx, dy) = (x.abs() - (h - r), y.abs() - (h - r));
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r
}

/// The portrait's colour over the square `[u, u + d) x [v, v + d)` of it (0 to 1).
fn sample(p: &[u8], u: f32, v: f32, d: f32) -> [f32; 3] {
    let side = SIDE as f32;
    let range = |a: f32| {
        let from = ((a * side) as usize).min(SIDE - 1);
        let to = (((a + d) * side).ceil() as usize).clamp(from + 1, SIDE);
        from..to
    };
    let (mut sum, mut n) = ([0.0; 3], 0.0);
    for y in range(v) {
        for x in range(u) {
            let i = (y * SIDE + x) * 3;
            if let Some(c) = p.get(i..i + 3) {
                for k in 0..3 {
                    sum[k] += f32::from(c[k]);
                }
                n += 1.0;
            }
        }
    }
    sum.map(|s| s / f32::max(n, 1.0))
}

/// `colour` at `cover` over the premultiplied pixel at `(x, y)`.
fn over(c: &mut Canvas, x: i32, y: i32, colour: [f32; 3], cover: f32) {
    if cover <= 0.0 || x < 0 || y < 0 || x >= c.w as i32 || y >= c.h as i32 {
        return;
    }
    let i = ((y as u32 * c.w + x as u32) * 4) as usize;
    let keep = 1.0 - cover.min(1.0);
    for k in 0..3 {
        c.px[i + k] = (colour[k] * cover.min(1.0) + f32::from(c.px[i + k]) * keep).round() as u8;
    }
    c.px[i + 3] = (255.0 * cover.min(1.0) + f32::from(c.px[i + 3]) * keep).round() as u8;
}

/// `text` with its middle at `cx`, between the neighbours.
fn centred(c: &mut Canvas, cx: f32, y: f32, size: f32, weight: i32, colour: [u8; 3], alpha: f32, text: &str) {
    within(c, TILE + GAP - 8.0, cx, y, size, weight, colour, alpha, text);
}

/// `text` with its middle at `cx`, `wide` at most (reference units).
#[allow(clippy::too_many_arguments)]
fn within(c: &mut Canvas, wide: f32, cx: f32, y: f32, size: f32, weight: i32, colour: [u8; 3], alpha: f32, text: &str) {
    let mut trial = Canvas::new(1, 1);
    trial.k = c.k;
    let measure = |trial: &mut Canvas, size| trial.text(0.0, 0.0, size, weight, colour, 0.0, Align::Left, text);
    let mut w = measure(&mut trial, size);
    // A long name gets smaller letters, never its neighbour's place.
    let room = wide * c.k;
    let (mut size, mut y) = (size, y);
    // (Twice at least: the canvas draws small bold letters larger than asked.)
    for _ in 0..4 {
        if w <= room {
            break;
        }
        let smaller = size * room / w * 0.99;
        y += (size - smaller) * 0.5;
        size = smaller;
        w = measure(&mut trial, size);
    }
    c.text(cx - w * 0.5, y, size, weight, colour, alpha, Align::Left, text);
}

/// The picture's scale, width and height, and the units over the row, for `n` portraits and
/// `keys` rows of letters on an output `width` x `height`.
fn measures(n: usize, keys: Option<usize>, width: u32, height: u32) -> (f32, u32, u32, f32) {
    let n = n.max(1) as f32;
    let units = n * TILE + (n - 1.0) * GAP + 2.0 * PAD;
    // As much over the row as the letters take under it: the picture stands in the output's
    // middle, and the row must not move when they come.
    let below = keys.map_or(0.0, |rows| KEYS_OVER + rows as f32 * KEY_ROW + 2.0 * KEYS_PAD);
    // Narrow outputs get a smaller row, never a cut one.
    let k = scale(height).min(width as f32 * 0.96 / units);
    (k, (units * k).ceil() as u32, ((ROW_H + 2.0 * below) * k).ceil() as u32, below)
}

/// What the mouse is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileHit {
    Portrait(usize),
    /// A letter: its row and column.
    Letter(usize, usize),
}

/// What of a row of `n` portraits, with letters in rows of `keys` places, is at `(x, y)` of the
/// output (0 to 1).
pub(crate) fn hit(n: usize, keys: Option<&[usize]>, (width, height): (u32, u32), (x, y): (f32, f32)) -> Option<ProfileHit> {
    let (k, w, h, below) = measures(n, keys.map(<[usize]>::len), width, height);
    // (The overlay draws the picture in the middle.)
    let x = (x * width as f32 - (width.saturating_sub(w) / 2) as f32) / k;
    let y = (y * height as f32 - (height.saturating_sub(h) / 2) as f32) / k - below;
    let place = |v: f32, size: f32, count: usize| (v >= 0.0 && v < size * count as f32).then(|| (v / size) as usize);
    if (PAD..ROW_H - PAD).contains(&y) {
        let i = place(x - PAD, TILE + GAP, n)?;
        return (x - PAD - i as f32 * (TILE + GAP) < TILE).then_some(ProfileHit::Portrait(i));
    }
    let keys = keys?;
    let row = place(y - ROW_H - KEYS_OVER - KEYS_PAD, KEY_ROW, keys.len())?;
    let columns = keys[row].max(1);
    let column = place(x - (w as f32 / k - KEYS_WIDE) * 0.5, KEYS_WIDE / columns as f32, columns)?;
    Some(ProfileHit::Letter(row, column))
}

/// The row for an output `width` x `height`.
pub(super) fn paint(row: &ProfileRow, width: u32, height: u32) -> Canvas {
    let (k, w, h, below) = measures(row.portraits.len(), row.keyboard.as_ref().map(|b| b.rows.len()), width, height);
    let mut c = Canvas::new(w, h);
    c.k = k;
    let half = TILE * k * 0.5;
    let reach = (half + PAD * k).ceil() as i32;
    for (i, portrait) in row.portraits.iter().enumerate() {
        let marked = i == row.marked;
        let cx = (PAD + TILE * 0.5 + i as f32 * (TILE + GAP)) * k;
        let cy = (below + PAD + TILE * 0.5) * k;
        // Bright: all while choosing, else only the one in use.
        let hovered = !marked && row.hover == Some(i);
        let light = if marked || row.choosing { 1.0 } else if hovered { 0.85 } else { 0.5 };
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let (px, py) = (cx.floor() as i32 + dx, cy.floor() as i32 + dy);
                let (fx, fy) = (px as f32 + 0.5 - cx, py as f32 + 0.5 - cy);
                let d = rounded(fx, fy, half, 12.0 * k);
                if marked {
                    // The border lies outside the portrait, with a glow around it.
                    let t = ((fx / half) * 0.5 + 0.5).clamp(0.0, 1.0);
                    let colour = border(t);
                    let (gap, line) = (3.0 * k, if row.choosing { 5.0 * k } else { 3.5 * k });
                    let glow = (1.0 - (d - gap - line).max(0.0) / (14.0 * k)).clamp(0.0, 1.0);
                    if d > gap {
                        over(&mut c, px, py, colour, glow * glow * 0.45);
                    }
                    let ring = (d - gap - line * 0.5).abs() - line * 0.5;
                    over(&mut c, px, py, colour, (0.5 - ring).clamp(0.0, 1.0));
                }
                if hovered {
                    let ring = (d - 3.5 * k).abs() - 1.0 * k;
                    over(&mut c, px, py, [255.0; 3], (0.5 - ring).clamp(0.0, 1.0) * 0.7);
                }
                if d < 0.5 {
                    let at = |f: f32| ((f + half - 0.5) / (2.0 * half)).clamp(0.0, 1.0);
                    let colour = sample(portrait, at(fx), at(fy), 1.0 / (2.0 * half)).map(|v| v * light);
                    over(&mut c, px, py, colour, (0.5 - d).clamp(0.0, 1.0));
                }
            }
        }
        if let Some(name) = row.names.get(i) {
            let (weight, colour) = if marked { (700, WHITE) } else { (400, SOFT) };
            centred(&mut c, cx, (below + NAME_AT) * k, NAME * k * if marked { 1.0 } else { 0.8 }, weight, colour, 1.0, name);
        }
        if let Some(detail) = row.details.get(i) {
            centred(&mut c, cx, (below + DETAIL_AT) * k, DETAIL * k, 400, if marked { WHITE } else { SOFT }, 1.0, detail);
        }
    }
    if !row.hint.is_empty() && row.marked < row.portraits.len() {
        let cx = (PAD + TILE * 0.5 + row.marked as f32 * (TILE + GAP)) * k;
        // (Nobody else has such a line: it may reach under the neighbours, as far as the picture goes.)
        within(&mut c, TILE + 2.0 * PAD - 6.0, cx, (below + HINT_AT) * k, HINT * k, 700, HINT_INK, 1.0, &row.hint);
    }
    if let Some(keys) = &row.keyboard {
        let middle = c.w as f32 * 0.5;
        letters(&mut c, keys, middle, below + ROW_H + KEYS_OVER);
    }
    c
}

/// That the game loads: a small plate with the sunset under its words.
fn loads(text: &str, width: u32, height: u32) -> Canvas {
    const LETTERS: f32 = 17.0;
    const TALL: f32 = 50.0;
    let k = scale(height);
    let mut trial = Canvas::new(1, 1);
    trial.k = k;
    let words = trial.text(0.0, 0.0, LETTERS * k, 700, WHITE, 0.0, Align::Left, text);
    let wide = (words + 44.0 * k).min(width as f32 * 0.9);
    let mut c = Canvas::new(wide.ceil() as u32, (TALL * k).ceil() as u32);
    c.k = k;
    let (w, h) = (c.w as f32, c.h as f32);
    plate(&mut c, (0.0, 0.0, w, h), 12.0 * k, 0.86, |_| [27.0, 10.0, 51.0]);
    plate(&mut c, (22.0 * k, h - 11.0 * k, w - 22.0 * k, h - 8.0 * k), 1.5 * k, 1.0, border);
    within(&mut c, (w - 44.0 * k) / k + 1.0, w * 0.5, 9.0 * k, LETTERS * k, 700, WHITE, 1.0, text);
    c
}

/// [`paint`]ed, in the middle of the picture; that the game loads, near its lower edge.
pub(super) fn pane(row: &ProfileRow, [width, height]: [u32; 2]) -> Pane {
    let loading = !row.loading.is_empty();
    let c = if loading { loads(&row.loading, width, height) } else { paint(row, width, height) };
    // (Red first there, blue first here; both multiplied by how much it covers.)
    let texels = c.px.chunks_exact(4).map(|p| u32::from_be_bytes([p[3], p[0], p[1], p[2]])).collect();
    let top = height.saturating_sub(c.h);
    Pane { at: [width.saturating_sub(c.w) / 2, if loading { (top as f32 * 0.93) as u32 } else { top / 2 }], size: [c.w, c.h], texels }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(marked: usize) -> ProfileRow {
        let grey: &'static [u8] = Box::leak(vec![200u8; SIDE * SIDE * 3].into_boxed_slice());
        ProfileRow {
            names: vec!["A".into(); 5],
            details: vec!["6,9 %".into(); 5],
            portraits: vec![grey; 5],
            marked,
            choosing: false,
            hover: None,
            keyboard: None,
            hint: String::new(),
            loading: String::new(),
        }
    }

    fn keyboard() -> ProfileKeyboard {
        let mut rows: Vec<Vec<String>> = ["abcdefghij", "klmnopqrst", "uvwxyz-'.&", "0123456789"]
            .map(|r| r.chars().map(String::from).collect())
            .to_vec();
        rows.push(["Aa", "___", "\u{2190}", "OK"].map(String::from).to_vec());
        ProfileKeyboard { rows, at: (1, 4) }
    }

    #[test]
    fn the_row_fits_every_output() {
        for (w, h) in [(1280, 720), (1920, 1080), (3840, 2160), (3440, 1440), (1024, 1366)] {
            let mut r = row(0);
            for keyboard in [None, Some(keyboard())] {
                r.keyboard = keyboard;
                let c = paint(&r, w, h);
                assert!(c.w <= w && c.h <= h, "{w}x{h}: {}x{}", c.w, c.h);
                assert_eq!(c.px.len(), (c.w * c.h * 4) as usize);
            }
        }
    }

    /// Written to the folder `LARP_TEST_PICTURES`, to be looked at.
    #[test]
    fn the_row_is_painted_as_it_lies_over_the_picture() {
        let mut r = row(0);
        r.portraits = crate::player::title::PORTRAITS.to_vec();
        r.names = ["Cal", "Vicky", "Mattia", "Andy", "Donnie"].map(String::from).to_vec();
        r.details = ["6,9 %", "0,0 %", "Nouvelle partie", "Nouvelle partie", "Nouvelle partie"].map(String::from).to_vec();
        r.hint = "Clique encore pour jouer".into();
        for name in ["profils", "profils-manette", "profils-manette-ps", "profils-clavier", "profils-chargement", "profils-nom"] {
            r.loading.clear();
            match name {
                "profils-manette" => (r.marked, r.hint) = (1, "Appuie sur A pour jouer".into()),
                "profils-manette-ps" => r.hint = "Appuie sur \u{2715} pour jouer".into(),
                "profils-clavier" => (r.marked, r.hint) = (4, "Entrée pour jouer".into()),
                "profils-chargement" => r.loading = "Chargement de Vicky…".into(),
                "profils-nom" => (r.marked, r.hint) = (0, String::new()),
                _ => {}
            }
            if name == "profils-nom" {
                r.choosing = true;
                r.names[0] = "WWWWWWWWWWWWWWWWWWWW|".into();
                r.keyboard = Some(keyboard());
            }
            let pane = pane(&r, [1920, 1080]);
            assert!(pane.texels.len() == (pane.size[0] * pane.size[1]) as usize && pane.at[0] > 0 && pane.at[1] > 0);
            assert!(pane.texels.iter().all(|t| t.to_be_bytes()[1..].iter().all(|c| *c <= t.to_be_bytes()[0].saturating_add(1))), "multiplied");
            let Some(to) = std::env::var_os("LARP_TEST_PICTURES") else { continue };
            // Over a grey like the title screen's.
            let over = |t: &u32| {
                let [a, r, g, b] = t.to_be_bytes();
                let on = |c: u8| (u32::from(c) + 60 * (255 - u32::from(a)) / 255).min(255) as u8;
                [on(r), on(g), on(b)]
            };
            let points: Vec<u8> = pane.texels.iter().flat_map(over).collect();
            std::fs::write(std::path::Path::new(&to).join(format!("{name}.png")), crate::render::pictures::png(pane.size, &points)).unwrap();
        }
    }

    #[test]
    fn the_mouse_finds_what_is_drawn() {
        for out in [(1920, 1080), (1280, 720), (3440, 1440)] {
            for keys in [None, Some(&[10, 10, 10, 10, 4][..])] {
                let (k, w, h, below) = measures(5, keys.map(<[usize]>::len), out.0, out.1);
                let at = |ux: f32, uy: f32| {
                    let x = (out.0 - w) as f32 * 0.5 + ux * k;
                    let y = (out.1 - h) as f32 * 0.5 + (uy + below) * k;
                    hit(5, keys, out, (x / out.0 as f32, y / out.1 as f32))
                };
                for i in 0..5 {
                    let left = PAD + i as f32 * (TILE + GAP);
                    assert_eq!(at(left + 4.0, PAD + 4.0), Some(ProfileHit::Portrait(i)));
                    assert_eq!(at(left + TILE - 4.0, NAME_AT + 6.0), Some(ProfileHit::Portrait(i)));
                    assert_eq!(at(left + TILE + GAP * 0.5, PAD + 4.0), None, "between two");
                }
                let first = (w as f32 / k - KEYS_WIDE) * 0.5;
                let top = ROW_H + KEYS_OVER + KEYS_PAD;
                let written = keys.is_some();
                assert_eq!(at(first + 5.0, top + 5.0), written.then_some(ProfileHit::Letter(0, 0)));
                assert_eq!(at(first + KEYS_WIDE - 5.0, top + 4.0 * KEY_ROW + 5.0), written.then_some(ProfileHit::Letter(4, 3)));
                assert_eq!(hit(5, keys, out, (0.01, 0.01)), None);
            }
        }
    }

    #[test]
    fn only_the_marked_portrait_is_bright_and_bordered() {
        let c = paint(&row(1), 1920, 1080);
        let middle = |i: usize| {
            let x = ((PAD + TILE * 0.5 + i as f32 * (TILE + GAP)) * c.k) as u32;
            let y = ((PAD + TILE * 0.5) * c.k) as u32;
            c.px[((y * c.w + x) * 4) as usize]
        };
        assert_eq!((middle(0), middle(1)), (100, 200));
    }
}
