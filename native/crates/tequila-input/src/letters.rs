//! The usual keys, by their place on the player's keyboard: on AZERTY one walks with Z Q S D and takes cover with A, on QWERTZ Y and Z change places.
//!
//! Only for keys nobody chose: a new `bindings.ini`, the reset, and a layout taken on the settings' page. A file that is there keeps every key it has.
//! A letter goes by its place if it is one of [`larp_core::pad::LETTER_POSITIONS`]; the others (M, V, G, the digits) are read as printed.
use larp_core::pad::{LETTER_POSITIONS, letter_in_layout};
use windows_sys::Win32::UI::Input::KeyboardAndMouse as kb;

use crate::mnk::CONTROLS;

/// What the player's keyboard prints where the US one has A to Z.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Letters([u8; 26]);

impl Letters {
    pub(crate) const US: Self = Self(*b"ABCDEFGHIJKLMNOPQRSTUVWXYZ");

    /// By a layout's scan codes to virtual keys. As on a US keyboard where the letters read by place do not just change places among themselves (Dvorak,
    /// BEPO): two things would be on one key.
    fn of(scan_to_vk: impl Fn(u32) -> u32) -> Self {
        let mut all = Self::US;
        let mut had = [false; 26];
        for (_, letter) in LETTER_POSITIONS {
            let vk = letter_in_layout(letter, &scan_to_vk);
            let at = usize::from(vk - b'A');
            if !LETTER_POSITIONS.iter().any(|&(_, one)| one == vk) || std::mem::replace(&mut had[at], true) {
                return Self::US;
            }
            all.0[usize::from(letter - b'A')] = vk;
        }
        all
    }

    /// The keyboard's in use now.
    pub(crate) fn now() -> Self {
        // (The game reads the keys of an English one then.)
        if crate::ways::on("english_keyboard") {
            return Self::US;
        }
        // SAFETY: plain questions, about the layout of the window in front if it is ours, of this thread otherwise.
        unsafe {
            let thread = crate::keys::window().map_or(0, |window| {
                windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(window, std::ptr::null_mut())
            });
            let layout = kb::GetKeyboardLayout(thread);
            Self::of(|scan| kb::MapVirtualKeyExW(scan, kb::MAPVK_VSC_TO_VK, layout))
        }
    }

    /// The keys of a line (`Q, Mouse5`), its letters by their place.
    pub(crate) fn keys(self, value: &str) -> String {
        let one = |name: &str| match name.as_bytes() {
            [letter @ b'A'..=b'Z'] => char::from(self.0[usize::from(letter - b'A')]).to_string(),
            _ => name.to_owned(),
        };
        value.split(", ").map(one).collect::<Vec<_>>().join(", ")
    }

    /// A whole `bindings.ini` of usual keys, the same way. Only the lines of keys.
    pub(crate) fn file(self, text: &str) -> String {
        if self == Self::US {
            return text.to_owned();
        }
        let line = |line: &str| match line.split_once(" = ") {
            Some((name, value)) if CONTROLS.iter().any(|m| m.key == name) => format!("{name} = {}", self.keys(value)),
            _ => line.to_owned(),
        };
        text.lines().map(|l| line(l) + "\n").collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::mnk::DEFAULT_BINDINGS_INI as USUAL;

    /// A layout that has `there` where the US one has `us`.
    fn with(us: &'static [u8], there: &'static [u8]) -> Letters {
        Letters::of(move |scan| {
            let letter = LETTER_POSITIONS.iter().find(|(s, _)| *s == scan).unwrap().1;
            u32::from(us.iter().position(|&l| l == letter).map_or(letter, |i| there[i]))
        })
    }

    pub(crate) fn azerty() -> Letters {
        with(b"AQWZ", b"QAZW")
    }

    fn line<'a>(text: &'a str, name: &str) -> &'a str {
        text.lines().find_map(|l| l.split_once(" = ").filter(|(n, _)| *n == name)).unwrap().1
    }

    #[test]
    fn on_azerty_one_walks_with_zqsd() {
        let text = azerty().file(USUAL);
        let is = ["MoveUp", "MoveLeft", "MoveDown", "MoveRight", "RB", "AircraftYawLeft"].map(|n| line(&text, n));
        assert_eq!(is, ["Z", "Q", "S", "D", "A, Mouse5", "A"]);
        assert_eq!(["Map", "View", "Weapon1", "SprintMode", "A", "DpadRight"].map(|n| line(&text, n)), ["M", "V", "1", "tap", "Shift, Enter", "E, Right"]);
        assert_eq!(text.lines().count(), USUAL.lines().count());
        assert!(text.starts_with("# Save"), "what is no key stays");
    }

    #[test]
    fn a_layout_keeps_its_keys_apart() {
        // QWERTZ has nothing here on Y or Z.
        assert_eq!(with(b"YZ", b"ZY").file(USUAL), USUAL);
        assert_eq!(with(b"YZ", b"ZY").keys("Mouse2, Z"), "Mouse2, Y");
        assert_eq!(Letters::of(|_| 0), Letters::US);
        // Dvorak: O, which is not read by place, where S is; and two places with one letter.
        assert_eq!(with(b"SD", b"OE"), Letters::US);
        assert_eq!(with(b"W", b"E"), Letters::US);
        assert_eq!(Letters::US.file(USUAL), USUAL);
    }
}
