//! The rows of amertune's F10 for the game's own Settings screen (`crate::native_settings`), by slot: tab × [`ROWS`] + place in the tab. From amertune's
//! classic version (`settings/look.rs`, `native_settings/keys.rs`).
use super::*;
use crate::native_settings::{Kind, Section as Shown, View as Row, keys};

/// The most rows a tab has in a slot.
const ROWS: usize = 512;

/// The tab for the keys, which the F10 menu has among its controls.
pub(in crate::panels::f1) const KEYS_TAB: &str = "keys";

fn say(fr: &'static str, en: &'static str) -> &'static str {
    if crate::panels::f1::base::core::i18n::language() == "fr" { fr } else { en }
}

pub(in crate::panels::f1) fn tab_name(key: &str) -> String {
    if key == KEYS_TAB { say("Clavier et souris", "Keyboard and mouse") } else { t(key) }.to_owned()
}

/// Where a control works.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Foot,
    Vehicle,
    Aircraft,
    Menus,
}

fn place(control: &str) -> Place {
    const VEHICLE: &[&str] = &["handbrake", "horn", "nitrous", "headlights", "headlight_mode", "auto_drive", "cinematic_camera", "exit_vehicle"];
    const MENUS: &[&str] = &["view", "look_behind", "right_stick_mouse", "menu", "map", "confirm", "cancel", "phone", "screenshot", "skip_cutscene"];
    let starts = |with: &[&str]| with.iter().any(|w| control.starts_with(w));
    if starts(&["flight_"]) {
        Place::Aircraft
    } else if VEHICLE.contains(&control) || starts(&["vehicle_", "radio_", "indicator_"]) {
        Place::Vehicle
    } else if MENUS.contains(&control) || starts(&["dpad_", "trigger_strength_", "lt_strength_", "rt_strength_"]) {
        Place::Menus
    } else {
        Place::Foot
    }
}

/// The tabs as the screen has them: the keys in one of their own, and nothing that asks for the F10 menu itself.
fn tabs(s: &State) -> Vec<Tab> {
    let mut tabs = ours::tabs(s);
    let mut binds = Vec::new();
    for tab in &mut tabs {
        for section in &mut tab.sections {
            if section.title == BINDINGS {
                binds.append(&mut section.items);
            }
            section.items.retain(|item| !matches!(item, Item::PadMap | Item::PadFind));
            if section.title == "look.section.menu" {
                section.items.extend([Item::Export, Item::Import, Item::Restart("look.restart")]);
            }
        }
        tab.sections.retain(|section| !section.items.is_empty());
    }
    let mut sections = vec![Section { title: say("DISPOSITION", "LAYOUT"), items: vec![Item::Profile, Item::ResetControls] }];
    for (at, title) in [
        (Place::Foot, say("À PIED", "ON FOOT")),
        (Place::Vehicle, say("VÉHICULE", "VEHICLE")),
        (Place::Aircraft, say("AVION ET HÉLICOPTÈRE", "PLANE AND HELICOPTER")),
        (Place::Menus, say("CAMÉRA ET MENUS", "CAMERA AND MENUS")),
    ] {
        let there = |item: &&Item| matches!(item, Item::Bind(i) if place(mouse::CONTROLS[*i].key) == at && not_ready(s, **item).is_none());
        sections.push(Section { title, items: binds.iter().filter(there).copied().collect() });
    }
    sections.retain(|section| !section.items.is_empty());
    tabs.push(Tab { name: KEYS_TAB, sections });
    tabs
}

/// A row whose second value does something, and which is back at the first afterwards.
fn acts(item: Item) -> bool {
    matches!(item, Item::Export | Item::Import | Item::ExportControls | Item::ImportControls | Item::Restart(_) | Item::ResetControls | Item::Bind(_))
}

/// [`values_of`], with the performance preset as off or on.
fn values(s: &State, item: Item) -> Option<(usize, usize)> {
    match item {
        Item::Start(i) if super::super::extra::STARTS[i].key == "graphics_preset" => Some((2, usize::from(super::super::extra::performance_backup_available(s)))),
        _ => values_of(s, &item),
    }
}

/// The other controls with a key of control `at`, where both work.
fn also_on(at: usize) -> Vec<String> {
    let names = |i: usize| binding_shown(i).split(", ").map(str::to_owned).collect::<Vec<_>>();
    let (mine, none) = (names(at), t("look.bind.none"));
    let here = place(mouse::CONTROLS[at].key);
    let meets = |other: Place| other == here || matches!((here, other), (Place::Foot, Place::Menus) | (Place::Menus, Place::Foot));
    (0..mouse::CONTROLS.len())
        .filter(|&i| i != at && meets(place(mouse::CONTROLS[i].key)) && names(i).iter().any(|key| key != none && mine.contains(key)))
        .map(|i| t(&format!("look.bind.{}", mouse::CONTROLS[i].key)).to_owned())
        .collect()
}

fn help(s: &State, item: Item) -> String {
    if let Item::Bind(i) = item {
        if !mouse::live_enabled() {
            return t("look.bind.needs_mnk").to_owned();
        }
        let mut text = say(
            "Flèche droite, puis la nouvelle touche ou un bouton de souris. Échap annule, Suppr retire la touche.",
            "Right, then the new key or a mouse button. Esc cancels, Delete removes the key.",
        )
        .to_owned();
        if mouse::CONTROLS[i].key == "menu" {
            text.push_str(say(" Échap reste toujours actif.", " Esc always stays."));
        }
        let others = also_on(i);
        if !others.is_empty() {
            text.push_str(&format!(" {} {}.", say("Touche aussi utilisée pour :", "Key also used for:"), others.join(", ")));
        }
        return text;
    }
    let (_, about, _, notes) = help_of(s, Some(item));
    std::iter::once(about).chain(notes).map(|part| part.replace('\t', " ").trim().to_owned()).filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ")
}

fn row(s: &State, item: Item) -> Option<Row> {
    let Line::Row { label, value, values: all, control, .. } = line_of(s, item, &mut false) else { return None };
    let help = help(s, item);
    if acts(item) {
        let title = match item {
            Item::Bind(i) if keys::waits() == Some(i) => format!("{label}: {}", t("look.bind.press")),
            Item::Bind(_) => format!("{label}: {value}"),
            _ => label,
        };
        let locked = matches!(item, Item::Bind(_)) && !mouse::live_enabled();
        return Some(Row { title, help, current: 0, max: 1, default: None, kind: Kind::Choice, locked });
    }
    let (count, current, locked) = match values(s, item) {
        Some((count, current)) => (count, current, false),
        None => (all.len().max(1), all.iter().position(|v| *v == value).unwrap_or(0), true),
    };
    let kind = match item {
        Item::Opt(o) if s.opts[o].def.key.starts_with("first_person_fov") => Kind::Slider,
        _ if count == 2 && matches!(control, Control::Switch(_)) => Kind::Toggle,
        _ => Kind::Choice,
    };
    Some(Row {
        title: format!("{label}: {value}"),
        help,
        current: current.min(count.saturating_sub(1)) as i32,
        max: count.saturating_sub(1) as i32,
        default: matches!(item, Item::Opt(_)).then_some(0),
        kind,
        locked,
    })
}

/// The sections of the tab `key` with their rows.
pub(in crate::panels::f1) fn sections(s: &State, key: &str) -> Vec<Shown> {
    let tabs = tabs(s);
    let Some((at, tab)) = tabs.iter().enumerate().find(|(_, tab)| tab.name == key) else { return Vec::new() };
    let mut slot = at * ROWS;
    let mut shown = Vec::new();
    for section in &tab.sections {
        let mut rows = Vec::new();
        for &item in &section.items {
            rows.extend(row(s, item).map(|row| (slot, row)));
            slot += 1;
        }
        shown.push((t(section.title).to_owned(), rows));
    }
    shown
}

/// The row at `slot` is given its value `to`, as the F10 menu gives it; an action's row acts when that is 1.
pub(in crate::panels::f1) fn set(s: &mut State, slot: usize, to: usize) {
    let tabs = tabs(s);
    let Some(item) = tabs.get(slot / ROWS).and_then(|tab| rows(tab).get(slot % ROWS).copied()) else { return };
    match item {
        _ if acts(item) && to != 1 => {}
        Item::Bind(i) => {
            if mouse::live_enabled() {
                keys::start(i);
            }
        }
        Item::ResetControls => {
            s.menu.note = Some(match mouse::reset_defaults() {
                Ok(_) => t("look.reset_controls.done").to_owned(),
                Err(e) => crate::panels::f1::base::core::i18n::format("look.mnk.not_saved", &[&e]),
            });
        }
        _ if acts(item) => run_action(s, item, true),
        Item::Start(i) if super::super::extra::STARTS[i].key == "graphics_preset" => match (to, super::super::extra::performance_backup_available(s)) {
            (1, false) => super::super::extra::apply_performance_preset(s),
            (0, true) => super::super::extra::restore_performance_preset(s),
            _ => {}
        },
        _ => {
            if let Some((count, now)) = values(s, item)
                && to < count
                && to != now
            {
                set_to(s, item, to);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_control_is_where_it_works() {
        let of = |key| place(key);
        assert_eq!([of("sprint"), of("cover"), of("aim_key"), of("weapon_1"), of("weapon_wheel")], [Place::Foot; 5]);
        assert_eq!([of("horn"), of("vehicle_aim"), of("radio_next"), of("indicator_left")], [Place::Vehicle; 4]);
        assert_eq!([of("flight_gear"), of("flight_fire")], [Place::Aircraft; 2]);
        assert_eq!([of("menu"), of("dpad_up"), of("screenshot")], [Place::Menus; 3]);
    }
}
