//! The Settings screen's tabs: the F10 menu's, each in a tab of the game's (Display, Controller, UI) or one added.
use super::Section;
use crate::panels::f1::{self, KEYS_TAB};

/// The game's own tabs and the ones added, by their hash in the title.
const DISPLAY: u32 = 0x8CB1_18F1;
const CONTROLLER: u32 = 0x8555_6C49;
const UI: u32 = 0xE1FA_E40B;
pub(super) const GRAPHICS: u32 = 0x7A62_CA2D;
const CUSTOM_FIRST: u32 = 0xBD0E_1480;

pub(super) struct Tab {
    pub(super) id: u32,
    /// The F10 menu's tab (its message key), or [`KEYS_TAB`].
    pub(super) key: &'static str,
    /// Added to the screen (not one of the game's tabs).
    pub(super) custom: bool,
}

/// Where each tab goes.
pub(super) const TABS: [Tab; 8] = [
    Tab { id: DISPLAY, key: "look.tab.display", custom: false },
    Tab { id: CONTROLLER, key: "look.tab.controls", custom: false },
    Tab { id: UI, key: "look.tab.hud", custom: false },
    Tab { id: GRAPHICS, key: "look.tab.upscaling", custom: true },
    Tab { id: CUSTOM_FIRST, key: "look.tab.first_person", custom: true },
    Tab { id: CUSTOM_FIRST + 1, key: "look.tab.memory", custom: true },
    Tab { id: CUSTOM_FIRST + 2, key: "look.tab.frames", custom: true },
    Tab { id: CUSTOM_FIRST + 4, key: KEYS_TAB, custom: true },
];

pub(super) fn tab(category: u32) -> Option<&'static Tab> {
    TABS.iter().find(|t| t.id == category)
}

/// A tab's name as the F10 menu shows it.
pub(super) fn tab_name(tab: &Tab) -> String {
    f1::screen_tab_name(tab.key)
}

/// The sections of the tab `category`, titled, with their rows by slot.
pub(super) fn sections(category: u32) -> Vec<Section> {
    let Some(at) = tab(category) else { return Vec::new() };
    let mut sections = f1::on_screen(at.key).unwrap_or_default();
    if !at.custom {
        // (In one of the game's tabs, ours under their own name.)
        sections.iter_mut().for_each(|(title, _)| *title = format!("AMERTUNE · {title}"));
    }
    sections
}
