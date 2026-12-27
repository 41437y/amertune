//! amertune's settings in the game's own Settings screen: the rows of the F10 menu, changed as that menu changes them, and one tab more for the keys
//! ([`keys`]). Ported from amertune's classic version (`crates/larp-hle/src/native_settings`): the game's program is the same one, at the same places.
//! On the known build only, after its code is checked; with anything unexpected the screen stays the game's. `LARP_NATIVE_SETTINGS=0` leaves it out.

mod catalog;
pub(crate) mod keys;
mod toggles;
mod widgets;

pub(crate) use widgets::{changed_elsewhere, text};

/// A row as the screen shows it.
pub(crate) struct View {
    pub(crate) title: String,
    pub(crate) help: String,
    pub(crate) current: i32,
    pub(crate) max: i32,
    pub(crate) default: Option<i32>,
    pub(crate) kind: Kind,
    /// Shown, not changed here.
    pub(crate) locked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Choice,
    Slider,
    Toggle,
}

/// A titled part of a tab: its rows by slot.
pub(crate) type Section = (String, Vec<(usize, View)>);

fn wanted(value: Option<&str>) -> bool {
    !value.is_some_and(|v| v.trim() == "0")
}

/// Puts the tabs in the Settings screen of the program mapped at `base`, `size` bytes of it.
///
/// # Safety
/// The image is the known build's, mapped, and its threads have not started.
pub(crate) unsafe fn install(base: usize, size: usize) {
    if !wanted(std::env::var("LARP_NATIVE_SETTINGS").ok().as_deref()) {
        return tracing::info!("the game's settings screen: left as it is (LARP_NATIVE_SETTINGS=0)");
    }
    // SAFETY: by contract; the code is compared first.
    match unsafe { widgets::install(base, size) } {
        Ok(()) => tracing::info!("the game's settings screen: amertune's settings are in it"),
        Err(why) => tracing::warn!("the game's settings screen stays as it is: {why}"),
    }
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
    fn every_tab_has_a_place_once() {
        let mut ids: Vec<u32> = catalog::TABS.iter().map(|t| t.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), catalog::TABS.len());
        assert_eq!(catalog::TABS.iter().filter(|t| t.custom).count(), 5);
    }
}
