//! The words of the panels and of the windows before the game, in English and in French: here and not in a file of texts, for both ways to run the
//! game are built from these very sources and only one of them has such files. Whoever draws first says which it is ([`set_french`]).
use std::fmt::Display;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static FRENCH: AtomicBool = AtomicBool::new(false);

pub fn set_french(on: bool) {
    FRENCH.store(on, Relaxed);
}

pub fn french() -> bool {
    FRENCH.load(Relaxed)
}

/// The language of the player's choice (`LARP_LANGUAGE`), else of Windows.
pub fn follow_windows() {
    let chosen = std::env::var("LARP_LANGUAGE").ok().map(|l| l.trim().to_ascii_lowercase());
    set_french(match chosen.as_deref() {
        None | Some("" | "auto" | "system") => windows_french(),
        Some(tag) => tag == "fr" || tag.starts_with("fr-") || tag.starts_with("fr_"),
    });
}

#[cfg(windows)]
fn windows_french() -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // (The low ten bits are the language, the rest the country.)
    // SAFETY: a plain question.
    let language = unsafe { GetUserDefaultUILanguage() };
    language & 0x3ff == 0x0c
}

#[cfg(not(windows))]
fn windows_french() -> bool {
    false
}

pub fn say(english: &'static str, french_: &'static str) -> &'static str {
    if french() { french_ } else { english }
}

/// A figure with its decimals: French has a comma there.
pub(crate) fn figure(of: impl Display) -> String {
    let text = of.to_string();
    if french() { text.replace('.', ",") } else { text }
}

/// Gigabytes, as `6.8 GB` or `6,8 Go`.
pub(crate) fn gigabytes(gb: f64) -> String {
    format!("{}{}", figure(format_args!("{gb:.1}")), say(" GB", "\u{a0}Go"))
}

/// What stands between every three digits.
pub fn thousands() -> char {
    if french() { '\u{a0}' } else { ',' }
}
