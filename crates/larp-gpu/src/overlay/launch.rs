//! What stands in the windows before the game: the converting of its shaders, the making of its pipelines. The two are of two programs, one after the
//! other; painted here for both, they are one window to the player, and it looks like the launcher: its evening sky, its striped sun, its grid.
use super::canvas::{Canvas, FontStyle, Rect, TextAlign, sdf_rounded_rect};
use super::tequila_perf::{draw_logo, text_top};
use super::theme::{blend, rgba};

/// All it says. (An empty text has no place kept free but its own line.)
#[derive(Clone, Copy, Debug, Default)]
pub struct Launch<'a> {
    pub title: &'a str,
    /// What is being done now.
    pub step: &'a str,
    /// How far it is, of one; nothing: nobody knows yet.
    pub part: Option<f32>,
    /// Under the bar: what is done, and at the right how long the rest takes.
    pub count: &'a str,
    pub left: &'a str,
    /// Something worth knowing about what is being done.
    pub note: &'a str,
    pub about: &'a str,
    /// The button that goes on without waiting, and what that means.
    pub play: Option<[&'a str; 2]>,
    pub quit: Option<&'a str>,
    pub over: Press,
}

/// What one can press.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Press {
    #[default]
    None = 0,
    Play = 1,
    Quit = 2,
    Close = 3,
}

/// Its size on a screen that shows everything as large as it is.
pub const SIZE: [f32; 2] = [620.0, 300.0];
const MARGIN: f32 = 28.0;
const RADIUS: f32 = 14.0;
const BUTTONS: [f32; 2] = [240.0, 36.0];
const LABEL: f32 = 14.0;

// The launcher's colours (`launcher-tune/Theme.cs`).
const INK: [u8; 3] = [0xf2, 0xe8, 0xff];
const DIM: [u8; 3] = [0xc4, 0xb0, 0xd8];
const PINK: [u8; 3] = [0xff, 0x3f, 0xa4];
const WARM: [u8; 3] = [0xff, 0xc4, 0x6b];
const FIELD: [u8; 3] = [0x0c, 0x06, 0x18];
const EDGE: [u8; 3] = [0x7b, 0x4e, 0xa6];
const SKY: [(f32, [u8; 4]); 3] = [(0.0, [0x1b, 0x0a, 0x33, 255]), (0.55, [0x3a, 0x0f, 0x55, 255]), (1.0, [0x7a, 0x16, 0x65, 255])];
const SUNSET: [(f32, [u8; 4]); 3] = [(0.0, [0xff, 0x3f, 0x7a, 255]), (0.6, [0xff, 0x7a, 0x2f, 255]), (1.0, [0xff, 0xb4, 0x3a, 255])];

/// Where the buttons and the cross are.
fn places(of: &Launch) -> [(Press, Rect); 3] {
    let wide = |text: &str| (Canvas::measure_text(FontStyle::UiSemi, LABEL, text).0 + 40.0).max(96.0);
    let [y, h] = BUTTONS;
    let mut right = SIZE[0] - MARGIN;
    let mut next = |text: Option<&str>| match text {
        Some(text) => {
            let w = wide(text);
            right -= w;
            let at = Rect::new(right, y, w, h);
            right -= 12.0;
            at
        }
        None => Rect::default(),
    };
    let play = next(of.play.map(|p| p[0]));
    [(Press::Play, play), (Press::Quit, next(of.quit)), (Press::Close, Rect::new(SIZE[0] - 48.0, 14.0, 34.0, 30.0))]
}

/// What a place in the window belongs to (pixels, of a window `scale` times as large).
pub fn press(of: &Launch, scale: f32, at: [f32; 2]) -> Press {
    let [x, y] = at.map(|n| n / scale);
    let on = |r: &Rect| r.w > 0.0 && x >= r.x && x < r.right() && y >= r.y && y < r.bottom();
    places(of).iter().find(|(_, r)| on(r)).map_or(Press::None, |p| p.0)
}

/// How large it is in pixels.
pub fn size(scale: f32) -> [u32; 2] {
    SIZE.map(|n| (n * scale).round().max(1.0) as u32)
}

/// The window, its corners clear: rows of blue, green, red and how much is covered, the colours by that already.
pub fn paint(of: &Launch, scale: f32) -> ([u32; 2], Vec<u32>) {
    let size @ [w, h] = size(scale);
    let s = |n: f32| n * scale;
    let mut c = Canvas::new(w, h);
    let all = Rect::new(0.0, 0.0, w as f32, h as f32);
    ground(&mut c, all, scale);

    let right = SIZE[0] - MARGIN;
    let room = s(right - MARGIN);
    draw_logo(&mut c, s(MARGIN), s(32.0), s(24.0));
    let line = |c: &mut Canvas, x: f32, y: f32, style, size: f32, colour: [u8; 3], text: &str| {
        c.draw_text_ellipsis(s(x), text_top(s(y), style, s(size), text), s(right - x), style, s(size), rgba(colour, 255), text);
    };
    line(&mut c, MARGIN, 76.0, FontStyle::Display, 23.0, INK, of.title);
    line(&mut c, MARGIN, 108.0, FontStyle::Ui, 14.5, INK, of.step);

    let bar = Rect::new(s(MARGIN), s(126.0), room, s(10.0));
    c.fill_rounded_rect(bar, bar.h * 0.5, rgba(FIELD, 190));
    let full = (bar.w * of.part.unwrap_or(0.0).clamp(0.0, 1.0)).round();
    if full >= 1.0 {
        c.push_clip(Rect::new(bar.x, bar.y, full.max(bar.h).min(bar.w), bar.h));
        c.fill_rounded_rect_stops_h(bar, bar.h * 0.5, &SUNSET);
        c.pop_clip();
    }
    line(&mut c, MARGIN, 152.0, FontStyle::UiSemi, 14.5, INK, of.count);
    let top = text_top(s(152.0), FontStyle::Ui, s(13.5), of.left);
    c.draw_text(s(right), top, FontStyle::Ui, s(13.5), rgba(DIM, 255), TextAlign::Right, of.left);
    line(&mut c, MARGIN, 172.0, FontStyle::Ui, 13.0, WARM, of.note);
    let lines = |c: &mut Canvas, text: &str, wide: f32, middle: f32, size: f32, most: usize| {
        let lines = Canvas::wrap_text(FontStyle::Ui, s(size), text, s(wide), most);
        let first = middle - (lines.len() as f32 - 1.0) * 8.5;
        for (i, text) in lines.iter().enumerate() {
            line(c, MARGIN, first + i as f32 * 17.0, FontStyle::Ui, size, DIM, text);
        }
    };
    lines(&mut c, of.about, right - MARGIN, 204.0, 13.0, 2);

    let places = places(of);
    let scaled = |r: Rect| Rect::new(s(r.x), s(r.y), s(r.w), s(r.h));
    let edge = places[..2].iter().map(|p| p.1).filter(|r| r.w > 0.0).fold(right, |x, r| x.min(r.x));
    let [play, quit, close] = places.map(|p| (p.1, of.over == p.0));
    if let Some([label, means]) = of.play {
        lines(&mut c, means, edge - MARGIN - 20.0, BUTTONS[0] + BUTTONS[1] / 2.0, 12.5, 3);
        let r = scaled(play.0);
        c.fill_rounded_rect_stops_h(r, s(9.0), &SUNSET.map(|(t, colour)| (t, if play.1 { rgba(blend([colour[0], colour[1], colour[2]], [255; 3], 0.18), 255) } else { colour })));
        middle(&mut c, r, s(LABEL), FIELD, label);
    }
    if let Some(label) = of.quit {
        let r = scaled(quit.0);
        c.fill_rounded_rect(r, s(9.0), rgba(FIELD, if quit.1 { 235 } else { 170 }));
        c.stroke_rounded_rect(r, s(9.0), s(1.0).max(1.0), rgba(if quit.1 { PINK } else { EDGE }, 220));
        middle(&mut c, r, s(LABEL), INK, label);
    }
    let r = scaled(close.0);
    if close.1 {
        c.fill_rounded_rect(r, s(7.0), rgba(PINK, 200));
    }
    let (x, y, arm) = (r.x + r.w * 0.5, r.center_y(), s(5.0));
    let colour = rgba(if close.1 { [255; 3] } else { DIM }, 255);
    c.fill_line_aa(x - arm, y - arm, x + arm, y + arm, s(1.5), colour);
    c.fill_line_aa(x - arm, y + arm, x + arm, y - arm, s(1.5), colour);

    // The corners are round, and what is under the window is seen there.
    let texels = c.pixels.iter().enumerate().map(|(i, p)| {
        let at = [(i as u32 % w) as f32 + 0.5, (i as u32 / w) as f32 + 0.5];
        let covers = (0.5 - sdf_rounded_rect(at[0], at[1], all, s(RADIUS))).clamp(0.0, 1.0);
        let [r, g, b, a] = p.map(|n| (f32::from(n) * covers).round() as u32);
        a << 24 | r << 16 | g << 8 | b
    });
    (size, texels.collect())
}

fn middle(c: &mut Canvas, r: Rect, size: f32, colour: [u8; 3], text: &str) {
    let y = text_top(r.center_y(), FontStyle::UiSemi, size, text);
    c.draw_text(r.x + r.w * 0.5, y, FontStyle::UiSemi, size, rgba(colour, 255), TextAlign::Center, text);
}

/// The launcher's ground: the sky, the striped sun at the top right, the grid at the bottom.
fn ground(c: &mut Canvas, all: Rect, scale: f32) {
    let s = |n: f32| n * scale;
    c.fill_rounded_rect_stops_angle(all, 0.0, 180.0, &SKY);
    let (x, y, r) = (all.w - s(90.0), s(64.0), s(104.0));
    const SUN: [[u8; 3]; 3] = [[0xff, 0xd2, 0x4a], [0xff, 0x7a, 0x2f], [0xff, 0x3f, 0x7a]];
    let mut top = 0.0;
    while top < 2.0 * r {
        let t = top / r;
        let colour = if t < 1.0 { blend(SUN[0], SUN[1], t) } else { blend(SUN[1], SUN[2], t - 1.0) };
        c.push_clip(Rect::new(0.0, (y - r + top).round(), all.w, s(12.0).round()));
        c.fill_circle(x, y, r, rgba(colour, 42));
        c.pop_clip();
        top += s(16.0).round().max(1.0);
    }
    let horizon = all.h - s(92.0);
    c.push_clip(Rect::new(0.0, horizon, all.w, all.h - horizon));
    for i in 0..=8 {
        let t = (i as f32 / 8.0).powi(2);
        c.fill_line_aa(0.0, horizon + t * s(92.0), all.w, horizon + t * s(92.0), s(1.1).max(1.0), rgba(PINK, 16 + (t * 44.0) as u8));
    }
    for i in -16..=16 {
        let far = all.w * 0.5 + i as f32 * all.w / 9.0;
        c.fill_line_aa(all.w * 0.5, horizon - s(32.0), far, all.h, s(1.1).max(1.0), rgba(PINK, 34));
    }
    c.pop_clip();
}
