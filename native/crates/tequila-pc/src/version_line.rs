//! The version in the game's pause menu, on the page with Save, Load and Exit Game: amertune's name and version in the place of the game's own, which
//! never changes ("Amertune 1.5.2 native"). On the known build only, after its code is checked. `LARP_VERSION_LINE=0` leaves the game's.
//!
//! The game keeps the version its interface shows ("930.048.020") as a text of an object of the interface's, set once as it starts ([`SET`], called at
//! [`CALL`]). Right after, that text is replaced by the game's own way to set one ([`ASSIGN`]: it copies the text and frees the last). The version itself,
//! which other code compares, stays as it is. The page shows it after a word, in one text ("Version Amertune 1.5.2 native"): the word is left out where a
//! line of the interface's takes its text ([`SET_LINE`]). (All of it as in amertune's classic version, where it was found and seen.)
use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::*};

use larp_loader::callhook::{self, Regs};

const CALL: usize = 0x0584_26B0;
const SET: usize = 0x0584_26E0;
const SET_CODE: [u8; 16] = [0x48, 0x83, 0xC1, 0x10, 0x48, 0x8D, 0x15, 0x45, 0xAE, 0xFF, 0x03, 0xE9, 0x80, 0x92, 0x3D, 0xFB];
const ASSIGN: usize = 0x00C1_B970;
const ASSIGN_CODE: [u8; 17] = [0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89, 0xCE, 0x48, 0x89, 0xD1, 0xBA, 0xFF, 0xFF, 0xFF, 0xFF];
/// Where the object keeps the text's pointer.
const TEXT_AT: u64 = 0x10;
/// Gives a line of text (`rcx`) its own copy of a text (`rdx`).
const SET_LINE: usize = 0x00B8_5050;
/// How it begins: whole instructions, which make room for the jump.
const SET_LINE_CODE: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20];

static AFTER: AtomicUsize = AtomicUsize::new(0);
static ASSIGN_AT: AtomicUsize = AtomicUsize::new(0);
/// The interface's version is ours.
static REPLACED: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Of each call under way, where it returns to and its object.
    static CALLS: RefCell<Vec<(u64, u64)>> = const { RefCell::new(Vec::new()) };
}

fn wanted(value: Option<&str>) -> bool {
    !value.is_some_and(|v| v.trim() == "0")
}

/// "1.5.2" of the build "1.5.2-alderlake"; a build without a number is called what it is called.
fn number(build: &str) -> &str {
    if build.starts_with(|c: char| c.is_ascii_digit()) { build.split('-').next().unwrap_or(build) } else { build }
}

fn line(build: &str, french: bool) -> String {
    format!("Amertune {} {}", number(build), if french { "natif" } else { "native" })
}

fn ours() -> &'static CStr {
    static LINE: OnceLock<CString> = OnceLock::new();
    LINE.get_or_init(|| CString::new(line(option_env!("TEQUILA_BUILD_ID").unwrap_or("dev"), crate::system::speaks("fr"))).unwrap_or_default())
}

/// "930.048.020": the game's whole version, three numbers of three figures, blanks around them or not.
fn is_the_games(text: &[u8]) -> bool {
    let text = text.trim_ascii();
    text.len() == 11 && text.iter().enumerate().all(|(i, b)| if i % 4 == 3 { *b == b'.' } else { b.is_ascii_digit() })
}

/// Where our line starts in `text`, if a word, and only that, is before it.
///
/// # Safety
/// A text with its end.
unsafe fn after_word(text: *const u8) -> Option<usize> {
    let ours = ours().to_bytes();
    // (Every line of the interface comes here: read up to its end, or no further than such a text can go.)
    // SAFETY: by contract.
    let len = (0..ours.len() + 32).find(|&i| unsafe { *text.add(i) } == 0)?;
    // SAFETY: just read.
    let text = unsafe { std::slice::from_raw_parts(text, len) };
    let word = std::str::from_utf8(text.strip_suffix(ours)?).ok()?;
    let alone = word.trim_end_matches([' ', '\u{a0}', ':', '：']);
    (!alone.is_empty() && alone.chars().all(char::is_alphabetic)).then_some(word.len())
}

/// A line is given a text: without the word before our version.
unsafe extern "C" fn given(regs: *mut Regs) {
    if !REPLACED.load(Relaxed) {
        return;
    }
    // SAFETY: `callhook`'s saved registers.
    let regs = unsafe { &mut *regs };
    if regs.rdx == 0 {
        return;
    }
    // SAFETY: the game copies this text next.
    let Some(at) = (unsafe { after_word(regs.rdx as *const u8) }) else { return };
    regs.rdx += at as u64;
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| tracing::info!("pause menu: the word before the version is left out"));
}

unsafe extern "C" fn setting(regs: *mut Regs) {
    // SAFETY: `callhook`'s saved registers and stack return slot.
    let regs = unsafe { &mut *regs };
    CALLS.with(|c| c.borrow_mut().push((regs.ret, regs.rcx)));
    regs.ret = AFTER.load(Relaxed) as u64;
}

unsafe extern "C" fn set(_rax: u64, slot: *mut u64) {
    let Some((ret, object)) = CALLS.with(|c| c.borrow_mut().pop()) else {
        larp_loader::log_crash("the hook on the pause menu's version returned with no call of it pending (its return address is lost); ending");
        std::process::abort();
    };
    // SAFETY: the after stub's return-address slot; the object whose text the game has just set, on the thread that set it; `ASSIGN_AT` is the game's
    // function, its first bytes compared.
    unsafe {
        *slot = ret;
        let place = (object + TEXT_AT) as *mut *const c_char;
        let text = place.read_unaligned();
        if text.is_null() {
            return tracing::warn!("pause menu: the interface has no version; it stays so");
        }
        let was = CStr::from_ptr(text).to_bytes();
        if !is_the_games(was) {
            return tracing::warn!(text = %was.escape_ascii(), "pause menu: not the version known, which stays");
        }
        let assign: unsafe extern "C" fn(*mut *const c_char, *const c_char) = std::mem::transmute(ASSIGN_AT.load(Relaxed));
        assign(place, ours().as_ptr());
    }
    REPLACED.store(true, Release);
    tracing::info!("pause menu: the version shown is {}", ours().to_string_lossy());
}

/// Puts our line in the menu of the program mapped at `base`, `size` bytes of it; with anything unexpected the game's version stays.
///
/// # Safety
/// The program of this build is mapped at `base` and nothing of it runs yet.
pub(crate) unsafe fn install(base: usize, size: usize) {
    if !wanted(std::env::var("LARP_VERSION_LINE").ok().as_deref()) {
        return tracing::info!("pause menu: the game's own version is shown (LARP_VERSION_LINE=0)");
    }
    // SAFETY: by contract.
    if let Err(why) = unsafe { put(base, size) } {
        tracing::warn!("pause menu: the game's own version is shown: {why}");
    }
}

/// # Safety
/// As [`install`].
unsafe fn put(base: usize, size: usize) -> Result<(), String> {
    // SAFETY: inside the mapped program.
    let there = |at: usize, code: &[u8]| at + code.len() <= size && unsafe { std::slice::from_raw_parts((base + at) as *const u8, code.len()) } == code;
    if CALL + 5 > size || !there(SET, &SET_CODE) || !there(ASSIGN, &ASSIGN_CODE) || !there(SET_LINE, &SET_LINE_CODE) {
        return Err("it is made in another way here".into());
    }
    ASSIGN_AT.store(base + ASSIGN, Relaxed);
    AFTER.store(callhook::after_stub(set).map_err(|e| e.to_string())?, Relaxed);
    // (First the word before it: "Version Amertune" would be wrong. Alone this changes nothing.)
    // SAFETY: by contract; both look at the code they change.
    unsafe {
        callhook::hook_entry(base + SET_LINE, &SET_LINE_CODE, given).map_err(|e| e.to_string())?;
        callhook::redirect_call(base + CALL, base + SET, setting).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_has_the_name_the_number_and_the_mode() {
        assert_eq!(line("1.5.2-alderlake", true), "Amertune 1.5.2 natif");
        assert_eq!(line("1.5.2-x86-64-v3", false), "Amertune 1.5.2 native");
        assert_eq!(line("dev", false), "Amertune dev native");
    }

    #[test]
    fn only_the_whole_version_is_replaced() {
        assert!(is_the_games(b"930.048.020") && is_the_games(b" 930.048.020 "));
        for other in [&b""[..], b"930.048", b"930", b"Master", b"930.048.020-x", b"930x048.020", b"93a.048.020"] {
            assert!(!is_the_games(other));
        }
    }

    #[test]
    fn the_call_is_to_the_function() {
        assert_eq!(CALL + 5 + 0x2B, SET);
    }

    #[test]
    fn only_the_word_before_our_version_is_left_out() {
        let after = |text: &str| {
            let text = CString::new(text.replace("OURS", ours().to_str().unwrap())).unwrap();
            // SAFETY: a text with its end.
            unsafe { after_word(text.as_ptr().cast()) }.map(|at| text.to_bytes()[at..].to_vec())
        };
        for text in ["Version OURS", "Versión: OURS", "Version\u{a0}: OURS", "バージョン OURS", "版本：OURS"] {
            assert_eq!(after(text).as_deref(), Some(ours().to_bytes()), "{text}");
        }
        let long = "a".repeat(200);
        for text in ["", "OURS", " OURS", "Version", "Version OURS.", "Version 930.048.020", "The new version OURS", "1.5 OURS", &long] {
            assert_eq!(after(text), None, "{text}");
        }
    }

    #[test]
    fn a_line_keeps_its_text_until_the_version_is_ours() {
        let text = CString::new(format!("Version {}", ours().to_str().unwrap())).unwrap();
        // SAFETY: plain numbers.
        let mut regs: Regs = unsafe { std::mem::zeroed() };
        // SAFETY: registers as `callhook` gives them, with no text, then one with its end.
        unsafe {
            given(&mut regs);
            regs.rdx = text.as_ptr() as u64;
            given(&mut regs);
            assert_eq!(regs.rdx, text.as_ptr() as u64);
            REPLACED.store(true, Release);
            given(&mut regs);
            assert_eq!(CStr::from_ptr(regs.rdx as *const c_char), ours());
        }
    }

    #[test]
    fn larp_version_line_0_leaves_the_games() {
        assert!(!wanted(Some(" 0 ")) && wanted(None) && wanted(Some("1")));
    }
}
