//! The question of the first start (`larp_hle::icons`): which button icons the title shows. Three
//! cards side by side, each with a sample of its icons, the marked one with the profiles' bright
//! border.

use std::sync::{Mutex, MutexGuard, PoisonError};

use super::canvas::{Align, Canvas};
use super::profiles::{border, centred_in, over, plate};
use super::small::scale;

/// How many kinds of icons there are to choose from: keys, Xbox, PlayStation.
pub const CARDS: usize = 3;

/// What the question shows.
#[derive(Clone, PartialEq, Eq)]
pub struct IconsAsk {
    pub title: String,
    /// The cards' names: keys, Xbox, PlayStation.
    pub names: [String; CARDS],
    /// What is written under the cards.
    pub note: String,
    pub marked: usize,
}

/// What follows the choice of the keyboard's icons: where its keys are changed, and one button.
#[derive(Clone, PartialEq, Eq)]
pub struct KeysInvite {
    pub title: String,
    pub text: String,
    pub button: String,
}

/// Sizes in reference units (`small::scale`).
const PAD: f32 = 34.0;
const CARD_W: f32 = 264.0;
const CARD_H: f32 = 148.0;
const GAP: f32 = 20.0;
const INSIDE: f32 = CARDS as f32 * CARD_W + (CARDS as f32 - 1.0) * GAP;
const WIDE: f32 = INSIDE + 2.0 * PAD;
const TITLE: f32 = 27.0;
const CARDS_AT: f32 = PAD + TITLE * 1.3 + 22.0;
const NAME: f32 = 17.0;
const NOTE: f32 = 14.5;
const NOTE_LINE: f32 = 23.0;
const NOTE_AT: f32 = CARDS_AT + CARD_H + 20.0;
/// A sample icon's half side and the space from one's middle to the next's.
const BADGE: f32 = 20.0;
const BADGES: f32 = 50.0;
const WHITE: [u8; 3] = [255, 255, 255];
const SOFT: [u8; 3] = [206, 200, 212];

/// The cards as last painted: left, top, right, bottom, 0 to 1 of the output.
static PLACES: Mutex<Option<[[f32; 4]; CARDS]>> = Mutex::new(None);

fn places() -> MutexGuard<'static, Option<[[f32; 4]; CARDS]>> {
    PLACES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the question was painted for the screen since [`gone`].
pub fn painted() -> bool {
    places().is_some()
}

/// The question was taken away.
pub fn gone() {
    *places() = None;
}

/// The card at `(x, y)` of the output (0 to 1).
pub fn hit((x, y): (f32, f32)) -> Option<usize> {
    places().as_ref()?.iter().position(|&[left, top, right, bottom]| (left..right).contains(&x) && (top..bottom).contains(&y))
}

/// `text` in lines no wider than `room` by `measure`: cut between words, inside one only where it
/// is wider than a line alone (Chinese has no spaces).
fn lines(text: &str, room: f32, mut measure: impl FnMut(&str) -> f32) -> Vec<String> {
    let mut out = vec![String::new()];
    for word in text.split(' ').filter(|w| !w.is_empty()) {
        let line = out.last_mut().expect("never empty");
        let longer = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if measure(&longer) <= room {
            *line = longer;
            continue;
        }
        if !line.is_empty() {
            out.push(String::new());
        }
        if measure(word) <= room {
            *out.last_mut().expect("never empty") = word.to_owned();
            continue;
        }
        for c in word.chars() {
            let line = out.last_mut().expect("never empty");
            line.push(c);
            // (A closing mark stays with what it closes.)
            if measure(line) > room && !"，。、".contains(c) {
                line.pop();
                out.push(c.to_string());
            }
        }
    }
    out
}

/// Distance from `(x, y)` to the line from `a` to `b`.
fn to_line((x, y): (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (x - a.0 - t * dx).hypot(y - a.1 - t * dy)
}

/// A PlayStation pad's symbol number `i` (triangle, circle, cross, square) around `(cx, cy)`.
fn symbol(c: &mut Canvas, i: usize, cx: f32, cy: f32, r: f32) {
    const COLOURS: [[f32; 3]; 4] = [[92.0, 214.0, 180.0], [255.0, 116.0, 116.0], [140.0, 178.0, 255.0], [240.0, 150.0, 220.0]];
    let line = 0.10 * r;
    let shape: &[((f32, f32), (f32, f32))] = match i {
        0 => &[((0.0, -0.52), (0.50, 0.34)), ((0.50, 0.34), (-0.50, 0.34)), ((-0.50, 0.34), (0.0, -0.52))],
        1 => &[],
        2 => &[((-0.38, -0.38), (0.38, 0.38)), ((-0.38, 0.38), (0.38, -0.38))],
        _ => &[((-0.40, -0.40), (0.40, -0.40)), ((0.40, -0.40), (0.40, 0.40)), ((0.40, 0.40), (-0.40, 0.40)), ((-0.40, 0.40), (-0.40, -0.40))],
    };
    let reach = r.ceil() as i32;
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            let (x, y) = (cx.floor() as i32 + dx, cy.floor() as i32 + dy);
            let at = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let d = if shape.is_empty() {
                (at.0.hypot(at.1) - 0.46 * r).abs()
            } else {
                let scaled = |p: (f32, f32)| (p.0 * r, p.1 * r);
                shape.iter().map(|&(a, b)| to_line(at, scaled(a), scaled(b))).fold(f32::MAX, f32::min)
            };
            over(c, x, y, COLOURS[i], (line + 0.5 - d).clamp(0.0, 1.0));
        }
    }
}

/// Four icons of card `card`, their row's middle at `(cx, cy)`.
fn sample(c: &mut Canvas, card: usize, cx: f32, cy: f32) {
    const KEYS: [&str; 4] = ["E", "R", "F", "C"];
    const XBOX: [(&str, [u8; 3]); 4] =
        [("Y", [255, 214, 84]), ("B", [255, 104, 96]), ("A", [120, 220, 110]), ("X", [104, 176, 255])];
    let k = c.k;
    let r = BADGE * k;
    for i in 0..4 {
        let x = cx + (i as f32 - 1.5) * BADGES * k;
        let place = (x - r, cy - r, x + r, cy + r);
        let letter = |c: &mut Canvas, colour, text| centred_in(c, x, cy - 12.5 * k, 20.0 * k, 400, colour, 1.0, text, 2.0 * r);
        if card == 0 {
            plate(c, place, 7.0 * k, 1.0, |_| [244.0, 242.0, 248.0]);
            c.halo = false;
            letter(c, [24, 20, 30], KEYS[i]);
            c.halo = true;
        } else {
            plate(c, place, r, 1.0, |_| [44.0, 40.0, 54.0]);
            if card == 1 { letter(c, XBOX[i].1, XBOX[i].0) } else { symbol(c, i, x, cy, r) }
        }
    }
}

/// The question for an output `width` x `height`.
pub(super) fn paint(ask: &IconsAsk, width: u32, height: u32) -> Canvas {
    // Narrow outputs get a smaller question, never a cut one.
    let k = scale(height).min(width as f32 * 0.96 / WIDE);
    let mut trial = Canvas::new(1, 1);
    trial.k = k;
    let note = lines(&ask.note, INSIDE * k, |t| trial.text(0.0, 0.0, NOTE * k, 400, SOFT, 0.0, Align::Left, t));
    let tall = NOTE_AT + note.len() as f32 * NOTE_LINE + PAD * 0.7;
    let mut c = Canvas::new((WIDE * k).ceil() as u32, (tall * k).ceil() as u32);
    c.k = k;
    let middle = c.w as f32 * 0.5;
    plate(&mut c, (1.0, 1.0, WIDE * k - 1.0, tall * k - 1.0), 18.0 * k, 0.92, |_| [18.0, 14.0, 24.0]);
    centred_in(&mut c, middle, PAD * k, TITLE * k, 400, WHITE, 1.0, &ask.title, INSIDE * k);
    let (left, top) = ((width.saturating_sub(c.w) / 2) as f32, (height.saturating_sub(c.h) / 2) as f32);
    let mut drawn = [[0.0; 4]; CARDS];
    for (i, name) in ask.names.iter().enumerate() {
        let marked = i == ask.marked;
        let (x0, y0) = ((PAD + i as f32 * (CARD_W + GAP)) * k, CARDS_AT * k);
        let (x1, y1) = (x0 + CARD_W * k, y0 + CARD_H * k);
        if marked {
            let line = 3.5 * k;
            plate(&mut c, (x0, y0, x1, y1), 14.0 * k, 1.0, border);
            plate(&mut c, (x0 + line, y0 + line, x1 - line, y1 - line), 11.0 * k, 1.0, |_| [40.0, 32.0, 52.0]);
        } else {
            plate(&mut c, (x0, y0, x1, y1), 14.0 * k, 0.09, |_| [255.0; 3]);
        }
        let cx = (x0 + x1) * 0.5;
        sample(&mut c, i, cx, y0 + 56.0 * k);
        centred_in(&mut c, cx, y0 + 100.0 * k, NAME * k, 400, if marked { WHITE } else { SOFT }, 1.0, name, (CARD_W - 24.0) * k);
        let (w, h) = (width as f32, height as f32);
        drawn[i] = [(left + x0) / w, (top + y0) / h, (left + x1) / w, (top + y1) / h];
    }
    for (i, line) in note.iter().enumerate() {
        centred_in(&mut c, middle, (NOTE_AT + i as f32 * NOTE_LINE) * k, NOTE * k, 400, SOFT, 1.0, line, INSIDE * k);
    }
    *places() = Some(drawn);
    c
}

/// The invitation to change the keys, for an output `width` x `height`; its button is card 0.
pub(super) fn paint_invite(invite: &KeysInvite, width: u32, height: u32) -> Canvas {
    const SAMPLE_AT: f32 = CARDS_AT + BADGE;
    const TEXT_AT: f32 = SAMPLE_AT + BADGE + 22.0;
    const TEXT: f32 = 17.0;
    const TEXT_LINE: f32 = 27.0;
    const BUTTON_W: f32 = 220.0;
    const BUTTON_H: f32 = 48.0;
    let k = scale(height).min(width as f32 * 0.96 / WIDE);
    let mut trial = Canvas::new(1, 1);
    trial.k = k;
    let text = lines(&invite.text, INSIDE * 0.92 * k, |t| trial.text(0.0, 0.0, TEXT * k, 400, SOFT, 0.0, Align::Left, t));
    let button_at = TEXT_AT + text.len() as f32 * TEXT_LINE + 18.0;
    let tall = button_at + BUTTON_H + PAD;
    let mut c = Canvas::new((WIDE * k).ceil() as u32, (tall * k).ceil() as u32);
    c.k = k;
    let middle = c.w as f32 * 0.5;
    plate(&mut c, (1.0, 1.0, WIDE * k - 1.0, tall * k - 1.0), 18.0 * k, 0.92, |_| [18.0, 14.0, 24.0]);
    centred_in(&mut c, middle, PAD * k, TITLE * k, 400, WHITE, 1.0, &invite.title, INSIDE * k);
    sample(&mut c, 0, middle, SAMPLE_AT * k);
    for (i, line) in text.iter().enumerate() {
        centred_in(&mut c, middle, (TEXT_AT + i as f32 * TEXT_LINE) * k, TEXT * k, 400, SOFT, 1.0, line, INSIDE * k);
    }
    let (x0, y0) = (middle - BUTTON_W * 0.5 * k, button_at * k);
    let (x1, y1) = (x0 + BUTTON_W * k, y0 + BUTTON_H * k);
    let line = 3.0 * k;
    plate(&mut c, (x0, y0, x1, y1), 14.0 * k, 1.0, border);
    plate(&mut c, (x0 + line, y0 + line, x1 - line, y1 - line), 11.0 * k, 1.0, |_| [40.0, 32.0, 52.0]);
    centred_in(&mut c, middle, y0 + 13.0 * k, NAME * k, 400, WHITE, 1.0, &invite.button, (BUTTON_W - 24.0) * k);
    let (left, top) = ((width.saturating_sub(c.w) / 2) as f32, (height.saturating_sub(c.h) / 2) as f32);
    let (w, h) = (width as f32, height as f32);
    let mut drawn = [[0.0; 4]; CARDS];
    drawn[0] = [(left + x0) / w, (top + y0) / h, (left + x1) / w, (top + y1) / h];
    *places() = Some(drawn);
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The places painted are the program's one: one test at a time.
    static ONE: Mutex<()> = Mutex::new(());

    fn texts(tag: &str) -> impl Fn(&str) -> String {
        let file = format!("{}/../../locales/{tag}.json", env!("CARGO_MANIFEST_DIR"));
        let file = std::fs::read_to_string(file).unwrap();
        let tag = tag.to_owned();
        move |key| {
            let line = file.lines().find(|l| l.contains(&format!("\"{key}\":"))).unwrap_or_else(|| panic!("{tag}: {key}"));
            line.split_once(": \"").unwrap().1.rsplit_once('"').unwrap().0.replace("\\\"", "\"")
        }
    }

    fn invite(tag: &str) -> KeysInvite {
        let text = texts(tag);
        KeysInvite { title: text("icons.keys.title"), text: text("icons.keys.text"), button: text("icons.keys.done") }
    }

    /// The question with the texts of `tag`'s catalogue file, as the title's window shows it.
    fn ask(tag: &str, marked: usize) -> IconsAsk {
        let text = texts(tag);
        IconsAsk {
            title: text("icons.ask.title"),
            names: ["icons.ask.keys", "icons.ask.xbox", "icons.ask.playstation"].map(&text),
            note: format!("{} {}", text("icons.ask.change"), text("icons.ask.work")),
            marked,
        }
    }

    const TAGS: [&str; 11] = ["de", "en", "es", "fr", "it", "pl", "pt-BR", "ru", "tr", "zh-CN", "zh-TW"];

    #[test]
    fn the_question_fits_every_output_in_every_language() {
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        for tag in TAGS {
            for (w, h) in [(1280, 720), (1920, 1080), (3440, 1440), (1024, 1366)] {
                let c = paint(&ask(tag, 0), w, h);
                assert!(c.w <= w && c.h <= h, "{tag} {w}x{h}: {}x{}", c.w, c.h);
                let c = paint_invite(&invite(tag), w, h);
                assert!(c.w <= w && c.h <= h, "{tag} {w}x{h}, keys: {}x{}", c.w, c.h);
                assert_eq!(hit((0.5, 0.5)), None, "the button is under the text");
            }
        }
    }

    #[test]
    fn the_mouse_finds_the_cards_where_they_are_painted() {
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        gone();
        assert!(!painted());
        assert_eq!(hit((0.5, 0.5)), None, "nothing painted yet");
        let (w, h) = (1920, 1080);
        let c = paint(&ask("en", 1), w, h);
        assert!(painted());
        let at = |x: f32, y: f32| hit((((w - c.w) / 2) as f32 / w as f32 + x * c.k / w as f32, ((h - c.h) / 2) as f32 / h as f32 + y * c.k / h as f32));
        for i in 0..CARDS {
            let left = PAD + i as f32 * (CARD_W + GAP);
            assert_eq!(at(left + 5.0, CARDS_AT + 5.0), Some(i));
            assert_eq!(at(left + CARD_W - 5.0, CARDS_AT + CARD_H - 5.0), Some(i));
            assert_eq!(at(left + CARD_W + GAP * 0.5, CARDS_AT + 5.0), None, "between two");
        }
        assert_eq!(at(PAD + 5.0, PAD), None, "the title");
        gone();
        assert_eq!(hit((0.5, 0.5)), None);
        paint_invite(&invite("en"), w, h);
        let found: Vec<_> = (0..100).filter_map(|y| hit((0.5, y as f32 / 100.0))).collect();
        assert!(!found.is_empty() && found.iter().all(|&card| card == 0), "one button");
        gone();
    }

    #[test]
    fn a_note_is_cut_between_words_and_chinese_anywhere() {
        let measure = |t: &str| t.chars().count() as f32;
        assert_eq!(lines("one two three", 7.0, measure), ["one two", "three"]);
        assert_eq!(lines("甲乙丙丁。戊", 4.0, measure), ["甲乙丙丁。", "戊"]);
        assert_eq!(lines("a 甲乙丙丁戊", 4.0, measure), ["a", "甲乙丙丁", "戊"]);
    }

    /// Writes the question over a grey screen as raw RGB, 1920 x 1080, to
    /// `LARP_ICONS_PREVIEW`-<language>.rgb, to be looked at.
    #[test]
    #[ignore]
    fn preview() {
        let Ok(to) = std::env::var("LARP_ICONS_PREVIEW") else { return };
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let (w, h) = (1920usize, 1080usize);
        for (tag, keys) in TAGS.into_iter().flat_map(|t| [(t, false), (t, true)]) {
            let c = if keys { paint_invite(&invite(tag), w as u32, h as u32) } else { paint(&ask(tag, 0), w as u32, h as u32) };
            let mut px = vec![96u8; w * h * 3];
            let (left, top) = ((w - c.w as usize) / 2, (h - c.h as usize) / 2);
            for y in 0..c.h as usize {
                for x in 0..c.w as usize {
                    let from = (y * c.w as usize + x) * 4;
                    let at = ((top + y) * w + left + x) * 3;
                    let keep = 1.0 - f32::from(c.px[from + 3]) / 255.0;
                    for i in 0..3 {
                        px[at + i] = (f32::from(c.px[from + i]) + f32::from(px[at + i]) * keep).round() as u8;
                    }
                }
            }
            std::fs::write(format!("{to}-{tag}{}.rgb", if keys { "-touches" } else { "" }), &px).unwrap();
        }
    }
}
