//! A profile's new name being written on the title screen (amertune), without its drawing: from
//! a real keyboard, or with a pad on the letters shown under the profiles.

use super::picker::Key;
use crate::player::profiles::NAME_MAX;

/// The letters' rows; the row of [`KEYS`] comes under them.
const LETTERS: [&str; 4] = ["ABCDEFGHIJ", "KLMNOPQRST", "UVWXYZ-'.&", "0123456789"];
const WIDE: usize = 10;
/// Case, space, erase, done.
const KEYS: [&str; 4] = ["Aa", "___", "\u{2190}", "OK"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Going,
    /// Keep the name written.
    Done,
    /// Leave the old one.
    Dropped,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Naming {
    pub text: String,
    /// Row and column of the marked letter.
    pub at: (usize, usize),
    /// The case asked for the next letter; none: a word's first one is a capital.
    capital: Option<bool>,
}

impl Naming {
    pub fn new(text: &str) -> Naming {
        Naming { text: text.to_owned(), at: (0, 0), capital: None }
    }

    fn capital(&self) -> bool {
        self.capital.unwrap_or_else(|| self.text.is_empty() || self.text.ends_with([' ', '-', '.']))
    }

    pub fn rows(&self) -> Vec<Vec<String>> {
        let shown = |c: char| if self.capital() { c } else { c.to_ascii_lowercase() };
        let mut rows: Vec<Vec<String>> =
            LETTERS.iter().map(|r| r.chars().map(|c| shown(c).to_string()).collect()).collect();
        rows.push(KEYS.map(str::to_owned).to_vec());
        rows
    }

    /// The letters' places, as the mouse sees them.
    pub fn places(&self) -> [usize; 5] {
        [WIDE, WIDE, WIDE, WIDE, KEYS.len()]
    }

    /// A character from the keyboard or the letters.
    pub fn write(&mut self, c: char) {
        if !c.is_control() && self.text.chars().count() < NAME_MAX {
            self.text.push(c);
            self.capital = None;
        }
    }

    pub fn press(&mut self, key: Key) -> Step {
        let (row, col) = self.at;
        let last = LETTERS.len();
        let wide = if row == last { KEYS.len() } else { WIDE };
        match key {
            Key::Left => self.at.1 = (col + wide - 1) % wide,
            Key::Right => self.at.1 = (col + 1) % wide,
            Key::Up | Key::Down => {
                let to = if key == Key::Up { (row + last) % (last + 1) } else { (row + 1) % (last + 1) };
                // The keys' row has fewer, wider places.
                let col = match (row == last, to == last) {
                    (false, true) => col * KEYS.len() / WIDE,
                    (true, false) => (col * WIDE + WIDE / 2) / KEYS.len(),
                    _ => col,
                };
                self.at = (to, col);
            }
            Key::Profile => self.capital = Some(!self.capital()),
            Key::Erase => {
                self.text.pop();
                self.capital = None;
            }
            Key::Enter => return Step::Done,
            Key::Cancel => return Step::Dropped,
            Key::Confirm if row < last => {
                if let Some(c) = LETTERS[row].chars().nth(col) {
                    self.write(if self.capital() { c } else { c.to_ascii_lowercase() });
                }
            }
            Key::Confirm => match col {
                0 => return self.press(Key::Profile),
                1 => self.write(' '),
                2 => return self.press(Key::Erase),
                _ => return Step::Done,
            },
            Key::Rename => {}
        }
        Step::Going
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pad_writes_a_name() {
        let mut n = Naming::new("");
        n.press(Key::Confirm);
        n.press(Key::Right);
        n.press(Key::Confirm);
        assert_eq!(n.text, "Ab");
        n.press(Key::Profile);
        n.press(Key::Confirm);
        assert_eq!(n.text, "AbB");
        n.press(Key::Erase);
        assert_eq!(n.text, "Ab");
        // Up from the first row: the keys' one, then its last place.
        n.press(Key::Up);
        n.press(Key::Left);
        assert_eq!(n.at, (4, 3));
        assert_eq!(n.press(Key::Confirm), Step::Done);
    }

    #[test]
    fn every_place_has_its_letter() {
        let mut n = Naming::new("");
        for start in 0..WIDE {
            n.at = (0, start);
            for _ in 0..12 {
                assert!(n.rows()[n.at.0].len() > n.at.1, "{:?}", n.at);
                n.press(Key::Down);
            }
        }
        assert!(LETTERS.iter().all(|r| r.chars().count() == WIDE));
    }

    #[test]
    fn a_name_stops_at_the_longest() {
        let mut n = Naming::new("");
        for _ in 0..NAME_MAX + 5 {
            n.write('\u{e9}');
        }
        n.write('\n');
        assert_eq!(n.text.chars().count(), NAME_MAX);
        assert_eq!(n.press(Key::Cancel), Step::Dropped);
    }
}
