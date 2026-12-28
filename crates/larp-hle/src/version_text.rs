//! amertune's name and version where the title shows its own, below the pause menu's page to save,
//! load and quit.
//!
//! The title keeps the version its interface shows (`930.048.020`) as a text of an object of the
//! interface's, set once as it starts (`SET`, called at `CALL`). Right after, that text is replaced
//! by the title's own way to set one (`ASSIGN`: it copies the text and frees the last); the title's
//! version itself, which other code compares, stays as it is.
//!
//! The page shows it after a word, in one text (`Version Amertune 1.5.2`): that word is left out of the
//! text where a line of the interface's takes it (`SET_LINE`, the one place that gives a line its text).

use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use larp_loader::LoadedImage;
use larp_loader::callhook::{self, Regs};

/// The version this source is published as (`tools/make-release.ps1` refuses another).
pub const VERSION: &str = "1.5.2";

const CALL: u32 = 0x0584_26B0;
const SET: u32 = 0x0584_26E0;
const SET_BYTES: [u8; 16] = [0x48, 0x83, 0xC1, 0x10, 0x48, 0x8D, 0x15, 0x45, 0xAE, 0xFF, 0x03, 0xE9, 0x80, 0x92, 0x3D, 0xFB];
const ASSIGN: u32 = 0x00C1_B970;
const ASSIGN_BYTES: [u8; 17] =
    [0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89, 0xCE, 0x48, 0x89, 0xD1, 0xBA, 0xFF, 0xFF, 0xFF, 0xFF];
/// Where the object keeps the text's pointer.
const TEXT_AT: u64 = 0x10;
/// Gives a line of text (`rcx`) its own copy of a text (`rdx`).
const SET_LINE: u32 = 0x00B8_5050;
const SET_LINE_PROLOGUE: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20];

static AFTER: AtomicUsize = AtomicUsize::new(0);
static ASSIGN_AT: AtomicUsize = AtomicUsize::new(0);
/// The interface's version is amertune's.
static REPLACED: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Of each call under way, where it returns to and its object.
    static CALLS: RefCell<Vec<(u64, u64)>> = const { RefCell::new(Vec::new()) };
}

fn ours() -> &'static CStr {
    static TEXT: OnceLock<CString> = OnceLock::new();
    TEXT.get_or_init(|| CString::new(format!("Amertune {VERSION}")).unwrap_or_default())
}

/// Whether `text` is the title's version: three groups of three digits, blanks around them or not.
fn is_titles(text: &[u8]) -> bool {
    let text = text.trim_ascii();
    text.len() == 11 && text.iter().enumerate().all(|(i, c)| if i % 4 == 3 { *c == b'.' } else { c.is_ascii_digit() })
}

/// Where amertune's version starts in the text at `text`, if a word, and only that, is before it.
///
/// # Safety
/// A terminated text.
unsafe fn after_word(text: *const u8) -> Option<usize> {
    let ours = ours().to_bytes();
    // SAFETY: read up to its end, or no further than such a text can go.
    let len = (0..ours.len() + 32).find(|&i| unsafe { *text.add(i) } == 0)?;
    // SAFETY: just read.
    let text = unsafe { std::slice::from_raw_parts(text, len) };
    let word = std::str::from_utf8(text.strip_suffix(ours)?).ok()?;
    let alone = word.trim_end_matches([' ', '\u{a0}', ':', '：']);
    (!alone.is_empty() && alone.chars().all(char::is_alphabetic)).then_some(word.len())
}

/// A line is given a text: without the word before the version.
unsafe extern "C" fn line(regs: *mut Regs) {
    if !REPLACED.load(Ordering::Relaxed) {
        return;
    }
    // SAFETY: `callhook`'s saved registers.
    let regs = unsafe { &mut *regs };
    if regs.rdx == 0 {
        return;
    }
    // SAFETY: the title copies this terminated text next.
    let Some(at) = (unsafe { after_word(regs.rdx as *const u8) }) else { return };
    regs.rdx += at as u64;
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| tracing::info!("version text: the word before the version is left out"));
}

unsafe extern "C" fn before(regs: *mut Regs) {
    // SAFETY: `callhook`'s saved registers and stack return slot.
    let regs = unsafe { &mut *regs };
    CALLS.with(|c| c.borrow_mut().push((regs.ret, regs.rcx)));
    regs.ret = AFTER.load(Ordering::Relaxed) as u64;
}

unsafe extern "C" fn returned(_rax: u64, slot: *mut u64) {
    let Some((ret, object)) = CALLS.with(|c| c.borrow_mut().pop()) else {
        crate::hook_return_lost("the version text hook (version_text)");
    };
    // SAFETY: the return-address slot on the stack; the object whose text the title has just set, on
    // the thread that set it; `ASSIGN_AT` is the title's function, its first bytes checked.
    unsafe {
        *slot = ret;
        let place = (object + TEXT_AT) as *mut *const c_char;
        let text = place.read_unaligned();
        if text.is_null() {
            tracing::warn!("version text: the interface has none");
            return;
        }
        if !is_titles(CStr::from_ptr(text).to_bytes()) {
            tracing::warn!(text = %CStr::from_ptr(text).to_bytes().escape_ascii(), "version text: not the version known, left as it is");
            return;
        }
        let assign: unsafe extern "C" fn(*mut *const c_char, *const c_char) = std::mem::transmute(ASSIGN_AT.load(Ordering::Relaxed));
        assign(place, ours().as_ptr());
    }
    REPLACED.store(true, Ordering::Release);
    tracing::info!(version = VERSION, "version text: the interface's is amertune's");
}

/// Places the hooks.
///
/// # Safety
/// `image` is the recognized title image, mapped, and no title thread runs yet.
pub unsafe fn install(image: &LoadedImage) -> Result<(), &'static str> {
    let at = |rva| image.code_address(rva).map_err(|_| "invalid version text address");
    let (call, set, assign, set_line) = (at(CALL)?, at(SET)?, at(ASSIGN)?, at(SET_LINE)?);
    // SAFETY: inside the mapped image.
    if unsafe { *(set as *const [u8; SET_BYTES.len()]) != SET_BYTES || *(assign as *const [u8; ASSIGN_BYTES.len()]) != ASSIGN_BYTES } {
        return Err("unexpected version text functions");
    }
    ASSIGN_AT.store(assign, Ordering::Relaxed);
    AFTER.store(callhook::after_stub(returned).map_err(|_| "no stub")?, Ordering::Relaxed);
    // SAFETY: the caller's promise; `redirect_call` checks that the call is this one.
    unsafe { callhook::redirect_call(call, set, before) }.map_err(|_| "unexpected version text call")?;
    // SAFETY: as above; `hook_entry` checks the first bytes.
    if let Err(why) = unsafe { callhook::hook_entry(set_line, &SET_LINE_PROLOGUE, line) } {
        tracing::warn!(%why, "version text: the word before the version stays");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_titles_version_is_replaced() {
        assert!(is_titles(b"930.048.020") && is_titles(b" 930.048.020 "));
        for text in ["", "930.048", "930.048.02", "930.048.020-dev", "1.0.2.1", "930-048-020", "Nov 12 2026"] {
            assert!(!is_titles(text.as_bytes()), "{text}");
        }
        assert_eq!(ours().to_bytes(), format!("Amertune {VERSION}").as_bytes());
    }

    #[test]
    fn only_the_word_before_the_version_is_left_out() {
        let after = |text: &str| {
            let text = CString::new(text.replace("OURS", ours().to_str().unwrap())).unwrap();
            // SAFETY: a terminated text.
            unsafe { after_word(text.as_ptr() as *const u8) }.map(|at| text.to_bytes()[at..].to_vec())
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
    fn a_line_keeps_its_text_until_the_version_is_replaced() {
        let text = CString::new(format!("Version {}", ours().to_str().unwrap())).unwrap();
        // SAFETY: plain numbers.
        let mut regs: Regs = unsafe { std::mem::zeroed() };
        // SAFETY: registers as `callhook` gives them, with no text, then a terminated one.
        unsafe {
            line(&mut regs);
            assert_eq!(regs.rdx, 0);
            regs.rdx = text.as_ptr() as u64;
            line(&mut regs);
            assert_eq!(regs.rdx, text.as_ptr() as u64);
            REPLACED.store(true, Ordering::Release);
            line(&mut regs);
            assert_eq!(CStr::from_ptr(regs.rdx as *const c_char), ours());
        }
    }

    #[test]
    fn the_call_leads_to_the_function() {
        assert_eq!(CALL + 5 + 0x2B, SET);
    }
}
