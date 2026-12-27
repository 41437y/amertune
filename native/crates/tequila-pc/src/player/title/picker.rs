//! The choice of a save profile on the title screen (amertune), without its drawing: the
//! five profiles are always shown there, the running one marked. The profile button (Y,
//! Triangle) starts moving among them; until then every key is the title's.

use crate::player::profiles::COUNT;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Y, Triangle, F, Tab.
    Profile,
    Left,
    Right,
    /// A, Cross, Space.
    Confirm,
    /// B, Circle, Esc.
    Cancel,
    Up,
    Down,
    /// X, Square, F2: another name for the marked profile.
    Rename,
    /// Enter, the menu button.
    Enter,
    /// X, Square, Backspace: takes a letter away.
    Erase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Not ours: the title gets the key.
    Title,
    /// Ours; the title must not see it.
    Kept,
    /// Another profile than the running one was confirmed.
    Chosen(usize),
    /// Another name is asked for this one.
    Rename(usize),
}

/// Where the choice stands: the marked profile while it is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Picker {
    open: Option<usize>,
}

impl Picker {
    pub const fn closed() -> Picker {
        Picker { open: None }
    }

    /// Open, with `profile` marked.
    pub fn at(profile: usize) -> Picker {
        Picker { open: Some(profile) }
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// The profile with the bright border.
    pub fn marked(&self, running: usize) -> usize {
        self.open.unwrap_or(running)
    }

    /// One key going down on the title screen.
    pub fn press(&mut self, key: Key, running: usize) -> Outcome {
        let Some(at) = self.open else {
            if key != Key::Profile {
                return Outcome::Title;
            }
            self.open = Some(running);
            return Outcome::Kept;
        };
        match key {
            Key::Left => self.open = Some((at + COUNT - 1) % COUNT),
            Key::Right => self.open = Some((at + 1) % COUNT),
            Key::Cancel | Key::Profile => self.open = None,
            Key::Up | Key::Down | Key::Erase => {}
            Key::Rename => return Outcome::Rename(at),
            Key::Confirm | Key::Enter => {
                self.open = None;
                if at != running {
                    return Outcome::Chosen(at);
                }
            }
        }
        Outcome::Kept
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_only_the_profile_button_is_ours() {
        let mut p = Picker::default();
        for key in [Key::Left, Key::Right, Key::Confirm, Key::Cancel, Key::Up, Key::Down, Key::Rename, Key::Enter, Key::Erase] {
            assert_eq!(p.press(key, 0), Outcome::Title);
            assert!(!p.is_open());
        }
        assert_eq!(p.press(Key::Profile, 2), Outcome::Kept);
        assert_eq!((p.is_open(), p.marked(2)), (true, 2));
    }

    #[test]
    fn moving_wraps_and_confirming_another_chooses_it() {
        let mut p = Picker::default();
        p.press(Key::Profile, 0);
        assert_eq!(p.press(Key::Left, 0), Outcome::Kept);
        assert_eq!(p.marked(0), COUNT - 1);
        p.press(Key::Right, 0);
        p.press(Key::Right, 0);
        assert_eq!(p.press(Key::Confirm, 0), Outcome::Chosen(1));
        assert!(!p.is_open());
    }

    #[test]
    fn cancelling_or_confirming_the_running_one_changes_nothing() {
        let mut p = Picker::default();
        p.press(Key::Profile, 1);
        p.press(Key::Right, 1);
        assert_eq!(p.press(Key::Cancel, 1), Outcome::Kept);
        assert_eq!((p.is_open(), p.marked(1)), (false, 1));
        p.press(Key::Profile, 1);
        assert_eq!(p.press(Key::Confirm, 1), Outcome::Kept);
    }
}
