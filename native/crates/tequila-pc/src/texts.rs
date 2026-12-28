//! The engine's lookup of a text by its number, which three parts of ours answer for their own: the pause menu's entries
//! ([`crate::achievements::pause`]), our settings in the game's Settings screen ([`crate::native_settings`]) and the music station's name and songs
//! ([`crate::radio`]). A function can be taken once, so
//! this is the one place that takes it, whoever of them comes first.
use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicUsize, Ordering::*};
use std::sync::{Mutex, PoisonError};

const AT: usize = 0x375_D280;
/// How it begins; the first three instructions make room for the jump.
const CODE: [u8; 12] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x40, 0x45, 0x31, 0xC9, 0x31, 0xF6];
const TAKEN: usize = 7;

type Lookup = unsafe extern "system" fn(*mut c_void, u32, u32) -> *const c_char;
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// The program it is taken in.
static BASE: Mutex<usize> = Mutex::new(0);

unsafe extern "system" fn lookup(ctx: *mut c_void, key: u32, flag: u32) -> *const c_char {
    let ours = crate::achievements::pause::label(key).or_else(|| crate::radio::name(key)).or_else(|| crate::native_settings::text(key));
    if let Some(text) = ours {
        return text;
    }
    // SAFETY: the function whose place this took, with its caller's arguments.
    unsafe {
        let engines: Lookup = std::mem::transmute(ORIGINAL.load(Acquire));
        engines(ctx, key, flag)
    }
}

/// Takes the lookup, unless it is taken already.
///
/// # Safety
/// The program of this build, `size` bytes of it, is mapped at `base` and nothing of it runs yet.
pub(crate) unsafe fn install(base: usize, size: usize) -> Result<(), String> {
    let mut taken = BASE.lock().unwrap_or_else(PoisonError::into_inner);
    if *taken == base {
        return Ok(());
    }
    if AT + CODE.len() > size {
        return Err(format!("the text lookup is outside the program (+{AT:#x})"));
    }
    // SAFETY: inside the program; its bytes are compared before anything is changed.
    unsafe {
        if std::slice::from_raw_parts((base + AT) as *const u8, CODE.len()) != CODE {
            return Err(format!("the text lookup at +{AT:#x} is another here, as a mod's changes would make it"));
        }
        larp_loader::detour(base + AT, &CODE[..TAKEN], &[], lookup as Lookup as usize, &ORIGINAL).map_err(|e| format!("the text lookup: {e}"))?;
    }
    *taken = base;
    Ok(())
}
