//! The Settings screen's tabs: the F10 menu's, by
//! `crate::settings::native_tabs`, each in a tab of the game's (Display,
//! Controller, UI) or one added (Graphics and four more).

use crate::settings::{NativeTab, native_tabs};

/// The game's own tabs and the ones added, by their hash in the title.
pub(crate) const DISPLAY: u32 = 0x8CB1_18F1;
pub(crate) const CONTROLLER: u32 = 0x8555_6C49;
pub(crate) const UI: u32 = 0xE1FA_E40B;
pub(crate) const GRAPHICS: u32 = 0x7A62_CA2D;
const CUSTOM_FIRST: u32 = 0xBD0E_1480;
/// The keyboard and mouse tab, not the F10 menu's (`super::keys`).
const KEYS: u32 = CUSTOM_FIRST + 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Choice,
    Slider,
    Toggle,
}

pub(crate) struct Tab {
    pub(crate) id: u32,
    /// The F10 menu's tab (its message key).
    pub(crate) key: &'static str,
    /// Added to the screen (not one of the game's tabs).
    pub(crate) custom: bool,
}

/// Where each F10 tab goes.
pub(crate) const TABS: [Tab; 9] = [
    Tab { id: DISPLAY, key: "look.tab.display", custom: false },
    Tab { id: CONTROLLER, key: "look.tab.controls", custom: false },
    Tab { id: UI, key: "look.tab.hud", custom: false },
    Tab { id: GRAPHICS, key: "look.tab.upscaling", custom: true },
    Tab { id: CUSTOM_FIRST, key: "look.tab.first_person", custom: true },
    Tab { id: CUSTOM_FIRST + 1, key: "look.tab.memory", custom: true },
    Tab { id: CUSTOM_FIRST + 2, key: "look.tab.frames", custom: true },
    Tab { id: CUSTOM_FIRST + 3, key: "EXPERIMENTAL", custom: true },
    Tab { id: KEYS, key: "", custom: true },
];

pub(crate) fn tab(category: u32) -> Option<&'static Tab> {
    TABS.iter().find(|t| t.id == category)
}

/// A tab's name as the F10 menu shows it.
pub(crate) fn tab_name(tab: &Tab) -> String {
    if tab.id == KEYS {
        return super::keys::name().to_owned();
    }
    if tab.key.starts_with("look.") { larp_core::i18n::text(tab.key).to_owned() } else { tab.key.to_owned() }
}

/// A row as the screen shows it.
pub(crate) struct View {
    pub(crate) title: String,
    pub(crate) help: String,
    pub(crate) current: i32,
    pub(crate) max: i32,
    pub(crate) default: Option<i32>,
    pub(crate) kind: Kind,
    pub(crate) locked: bool,
}

/// The sections of the tab `category`, titled, with their rows by slot.
pub(crate) fn sections(category: u32) -> Vec<(String, Vec<(usize, View)>)> {
    if category == KEYS {
        return super::keys::sections();
    }
    let Some(at) = tab(category) else { return Vec::new() };
    let Some(tabs) = native_tabs() else { return Vec::new() };
    let Some(NativeTab { sections, .. }) = tabs.into_iter().find(|t| t.key == at.key) else { return Vec::new() };
    sections
        .into_iter()
        .map(|section| {
            // In one of the game's tabs, ours under their own name.
            let title = if at.custom { section.title } else { format!("AMERTUNE · {}", section.title) };
            let rows = section
                .rows
                .into_iter()
                .map(|r| {
                    let kind = if r.toggle {
                        Kind::Toggle
                    } else if r.slider {
                        Kind::Slider
                    } else {
                        Kind::Choice
                    };
                    let view = View {
                        title: r.label,
                        help: r.help,
                        current: r.current as i32,
                        max: r.count.saturating_sub(1) as i32,
                        default: r.default.map(|d| d as i32),
                        kind,
                        locked: r.locked,
                    };
                    (r.slot, view)
                })
                .collect();
            (title, rows)
        })
        .collect()
}
