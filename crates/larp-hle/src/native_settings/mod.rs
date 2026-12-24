//! The F10 menu's settings in the game's own Settings screen (amertune):
//! every tab and row of the F10 menu, changed as the F10 menu changes them,
//! and one tab more for the keys ([`keys`]). On the known build only, after its code is checked; with
//! anything unexpected the screen stays the game's.
//! `LARP_NATIVE_SETTINGS=0` leaves it out.

mod catalog;
pub(crate) mod keys;
mod toggles;
mod widgets;

pub use widgets::changed_elsewhere;

use larp_loader::LoadedImage;

/// The mapped image's size, from its PE header (0 if it is not one).
///
/// # Safety
/// `base` is a mapped image.
unsafe fn image_size(base: usize) -> usize {
    // SAFETY: the DOS and PE headers of a mapped image.
    unsafe {
        if *(base as *const [u8; 2]) != *b"MZ" {
            return 0;
        }
        let nt = base + *((base + 0x3C) as *const u32) as usize;
        if *(nt as *const [u8; 4]) != *b"PE\0\0" {
            return 0;
        }
        // OptionalHeader (at +0x18).SizeOfImage (at +0x38).
        *((nt + 0x18 + 0x38) as *const u32) as usize
    }
}

fn wanted(value: Option<&str>) -> bool {
    !value.is_some_and(|v| v.trim() == "0")
}

/// Puts the F10 menu's tabs in the Settings screen.
///
/// # Safety
/// The image is the known build's, mapped, and its threads have not started.
pub unsafe fn install(image: &LoadedImage) -> Result<(), String> {
    if !wanted(std::env::var("LARP_NATIVE_SETTINGS").ok().as_deref()) {
        return Err("left out (LARP_NATIVE_SETTINGS=0)".to_owned());
    }
    // SAFETY: as this function's contract.
    unsafe { widgets::install(image.base(), image_size(image.base())) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn larp_native_settings_0_leaves_it_out() {
        assert!(!wanted(Some("0")));
        assert!(wanted(None));
        assert!(wanted(Some("1")));
    }

    #[test]
    fn every_f10_tab_has_a_place_once() {
        let mut ids: Vec<u32> = catalog::TABS.iter().map(|t| t.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), catalog::TABS.len());
        assert_eq!(catalog::TABS.iter().filter(|t| t.custom).count(), 6);
    }
}
