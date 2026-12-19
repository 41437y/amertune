//! Two looks of the title's picture, after PengVIn (rad:z2K8fticzSEZb5PF9YDFk2GHY3V3b,
//! GPL-3.0-or-later): its vignette and screen colour gradient left out, and its depth of
//! field left out. Build 1.0.2.1 (Xbox Series master) only; every write checks the title's
//! own bytes first and changes nothing when they differ.
//!
//! - Vignette (`LARP_VIGNETTE=1` keeps it): the call at `0x162DDA4` to the function that builds
//!   the post-process values from the effect's settings goes through [`build`], which swaps in a
//!   zero vignette intensity, neutral gradient colours and factors and no pending vignette
//!   requests, lets the title build from them, then puts the title's own values back. Nothing
//!   else reads those settings, so the title's state is as it was.
//! - Depth of field (`LARP_DEPTH_OF_FIELD=1` keeps it): the store of the depth-of-field mode at
//!   `0x5745131` (`mov [rsi+0x1B8], eax`) becomes a 6-byte nop, so the mode stays off and the
//!   blur passes are not drawn (a little of the card's time saved).

use std::sync::OnceLock;

/// The retail build the addresses below are for.
const MASTER_HASH: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// The call to the post-process values builder (`call +7`).
const VIGNETTE_CALL: usize = 0x162_DDA4;
const VIGNETTE_CALL_BYTES: [u8; 5] = [0xE8, 0x07, 0x00, 0x00, 0x00];
/// The effect's values (f32 slots from there).
const VALUES: usize = 0xAB4_8D40;
const INTENSITY: usize = 0x2E5;
const GRADIENT_COLOURS: [usize; 2] = [0x2AF, 0x2C5];
const GRADIENT_FACTORS: [usize; 2] = [0x2BB, 0x2D1];
/// The two tables of vignette requests.
const REQUESTED: [usize; 2] = [0x765_9A80, 0x765_9B90];
const REQUESTS: usize = 4;
const FIRST_REQUEST: usize = 0x10;
const REQUEST: usize = 0x40;
const ENABLED: usize = 0x18;
const STRENGTH: usize = 0x30;

/// `mov [rsi+0x1B8], eax`, the store of the depth-of-field mode.
const DOF_STORE: usize = 0x574_5131;
const DOF_STORE_BYTES: [u8; 6] = [0x89, 0x86, 0xB8, 0x01, 0x00, 0x00];
const NOP6: [u8; 6] = [0x66, 0x0F, 0x1F, 0x44, 0x00, 0x00];

static BASE: OnceLock<usize> = OnceLock::new();

fn kept(var: &str) -> bool {
    std::env::var(var).is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
}

/// Places both. Call before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    if !blake3_hex.eq_ignore_ascii_case(MASTER_HASH) {
        return;
    }
    let _ = BASE.set(base);
    if kept("LARP_VIGNETTE") {
        tracing::info!("look: vignette kept (LARP_VIGNETTE=1)");
    } else {
        // SAFETY: the mapped retail image, checked by hash and by the call's own bytes; no title
        // thread runs yet; `build` lives as long as the process.
        match unsafe { larp_loader::call_site(base + VIGNETTE_CALL, &VIGNETTE_CALL_BYTES, build as *const () as usize) } {
            Ok(()) => tracing::info!("look: vignette and screen colour gradient left out (LARP_VIGNETTE=1 keeps them)"),
            Err(e) => tracing::warn!("look: vignette call at title+{VIGNETTE_CALL:#x} not placed: {e}; the vignette stays"),
        }
    }
    if kept("LARP_DEPTH_OF_FIELD") {
        tracing::info!("look: depth of field kept (LARP_DEPTH_OF_FIELD=1)");
    } else {
        // SAFETY: as above, the store's own bytes checked.
        match unsafe { larp_loader::patch(base + DOF_STORE, &DOF_STORE_BYTES, &NOP6) } {
            Ok(()) => tracing::info!("look: depth of field left out (LARP_DEPTH_OF_FIELD=1 keeps it)"),
            Err(e) => tracing::warn!("look: depth of field store at title+{DOF_STORE:#x} not patched: {e}; it stays"),
        }
    }
}

/// The values swapped around the build.
struct Values {
    intensity: f32,
    colours: [[f32; 9]; 2],
    factors: [[f32; 6]; 2],
    requests: [[(u64, f32); REQUESTS]; 2],
}

impl Values {
    /// Swaps these with the title's.
    ///
    /// # Safety
    /// `base` is the mapped retail image.
    unsafe fn swap(&mut self, base: usize) {
        let values = (base + VALUES) as *mut f32;
        unsafe {
            std::ptr::swap(values.add(INTENSITY), &mut self.intensity);
            for (first, block) in GRADIENT_COLOURS.into_iter().zip(&mut self.colours) {
                std::ptr::swap(values.add(first).cast::<[f32; 9]>(), block);
            }
            for (first, block) in GRADIENT_FACTORS.into_iter().zip(&mut self.factors) {
                std::ptr::swap(values.add(first).cast::<[f32; 6]>(), block);
            }
            for (rva, requests) in REQUESTED.into_iter().zip(&mut self.requests) {
                swap_requests((base + rva) as *mut u8, requests);
            }
        }
    }
}

/// # Safety
/// `table` is one of the title's vignette request tables.
unsafe fn swap_requests(table: *mut u8, with: &mut [(u64, f32); REQUESTS]) {
    for (at, (enabled, strength)) in with.iter_mut().enumerate() {
        unsafe {
            let request = table.add(FIRST_REQUEST + at * REQUEST);
            let was = (
                request.add(ENABLED).cast::<u64>().read_unaligned(),
                request.add(STRENGTH).cast::<f32>().read_unaligned(),
            );
            request.add(ENABLED).cast::<u64>().write_unaligned(*enabled);
            request.add(STRENGTH).cast::<f32>().write_unaligned(*strength);
            (*enabled, *strength) = was;
        }
    }
}

/// In place of the call to the post-process values builder (no arguments, none returned).
extern "system" fn build() {
    let Some(&base) = BASE.get() else { return };
    // The call's target: after the 5-byte call, its displacement 7.
    let target = base + VIGNETTE_CALL + 5 + 7;
    // SAFETY: the title's function the call went to, as it was called.
    let original = unsafe { std::mem::transmute::<usize, extern "system" fn()>(target) };
    let mut neutral = Values {
        intensity: 0.0,
        colours: [[1.0; 9]; 2],
        factors: [[1.0; 6]; 2],
        requests: [[(0, 0.0); REQUESTS]; 2],
    };
    // SAFETY: the mapped retail image; the title's values go back after the build.
    unsafe { neutral.swap(base) };
    original();
    // SAFETY: as above.
    unsafe { neutral.swap(base) };
}
