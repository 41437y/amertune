//! The files of this version, beside the classic one's in the same folder of data. Both keep saves, profiles and achievements in common, but not these:
//! a choice for one is often not one for the other, and each writes its own names into them. What the player chose in the classic version is taken
//! over once, at the first start.
use std::path::{Path, PathBuf};

use super::file::{self, File};

/// What the player set, and the menu's own choices.
pub const SETTINGS_FILE: &str = "settings-native.ini";
pub const MENU_FILE: &str = "menu_style-native.ini";
/// The classic version's.
const CLASSIC: [&str; 2] = ["settings.ini", "menu_style.ini"];

/// The classic version's names of options (its `RENAMED_KEYS`), and what they are called here.
const NAMES: &[(&str, &str)] = &[
    ("object_detail_distance", "lod_scale"),
    ("texture_distance_all", "tex_lod_scale_global"),
    ("texture_distance_high_mat", "tex_lod_scale_mat_high"),
    ("texture_distance_medium_mat", "tex_lod_scale_mat_med"),
    ("texture_distance_low_mat", "tex_lod_scale_mat_low"),
    ("texture_distance_buildings", "tex_lod_scale_buildings"),
    ("texture_distance_objects", "tex_lod_scale_objects"),
    ("texture_distance_hd_models", "tex_lod_scale_hd"),
    ("texture_distance_lone_hd", "tex_lod_scale_orphan_hd"),
    ("texture_distance_distant", "tex_lod_scale_lod"),
    ("texture_distance_far_1", "tex_lod_scale_slod1"),
    ("texture_distance_far_2", "tex_lod_scale_slod2"),
    ("texture_distance_far_3", "tex_lod_scale_slod3"),
    ("texture_distance_far_4", "tex_lod_scale_slod4"),
    ("texture_upgrades_a_frame", "max_tex_upgrades_per_frame"),
    ("decoration_texture_shift", "decoration_resolution_shift"),
    ("texture_level_bias", "manual_mip_bias"),
    ("people_texture_limit", "ped_max_texture_quality"),
    ("people_props_texture_limit", "ped_prop_max_texture_quality"),
    ("vehicle_texture_limit", "vehicle_max_texture_quality"),
    ("weapon_texture_limit", "weapon_max_texture_quality"),
];

/// Its values that are no choice here, and the nearest that is one.
const VALUES: &[(&str, &str, &str)] = &[("grass_lod", "0.8", "0.75")];

pub fn settings_in(data: &Path) -> PathBuf {
    data.join(SETTINGS_FILE)
}
pub fn menu_in(data: &Path) -> PathBuf {
    data.join(MENU_FILE)
}

/// The classic version's settings in this one's names. A line that needs no other name stays as it is, comments too.
fn in_our_names(text: &str) -> String {
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = String::new();
    for line in text.strip_prefix('\u{feff}').unwrap_or(text).lines() {
        match file::entry(line) {
            Some((key, value)) => {
                let ours = NAMES.iter().find(|(theirs, _)| *theirs == key).map_or(key, |(_, ours)| ours);
                // (In the classic version the launcher lets the distance follow the frame rate over this value, so the usual 1 was never a choice.)
                if (ours, value) == ("lod_scale", "1") {
                    out.push_str("lod_scale = default");
                    out.push_str(newline);
                    continue;
                }
                let choice = VALUES.iter().find(|(of, theirs, _)| *of == ours && value.eq_ignore_ascii_case(theirs)).map_or(value, |(.., here)| here);
                if (ours, choice) == (key, value) { out.push_str(line) } else { out.push_str(&format!("{ours} = {choice}")) }
            }
            None => out.push_str(line),
        }
        out.push_str(newline);
    }
    out
}

/// At the first start of this version in a folder: its files, from the classic version's if there are some. Those are only read.
pub fn first_start(data: &Path) {
    let read = |name: &str| larp_core::text::read(&data.join(name)).ok().filter(|text| !text.contains('\0'));
    let put = |path: PathBuf, text: &str| match super::write(&path, None, text) {
        Ok(()) => tracing::info!("settings: {} begins with what the classic version's says", path.display()),
        Err(e) => tracing::warn!("settings: {} is not written: {e}", path.display()),
    };
    let classic = read(CLASSIC[0]);
    if let Some(text) = classic.as_deref().filter(|_| !settings_in(data).exists()) {
        put(settings_in(data), &in_our_names(text));
    }
    if menu_in(data).exists() {
        return;
    }
    let mut menu = read(CLASSIC[1]).map(|text| text.strip_prefix('\u{feff}').map_or(text.clone(), str::to_owned)).unwrap_or_default();
    // (The language stands with the settings there, and with the menu here.)
    let language = classic.as_deref().and_then(|text| File::parse(text).entries().filter(|e| e.key == "language").last().map(|e| e.value.to_owned()));
    if let Some(language) = language.filter(|to| !to.eq_ignore_ascii_case("default") && !File::parse(&menu).entries().any(|e| e.key == "language")) {
        if !menu.is_empty() && !menu.ends_with('\n') {
            menu.push('\n');
        }
        menu.push_str(&format!("language = {language}\n"));
    }
    if !menu.is_empty() {
        put(menu_in(data), &menu);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use larp_game::settings::SETTINGS;

    #[test]
    fn every_name_and_value_given_is_one_here() {
        for (theirs, ours) in NAMES {
            assert!(SETTINGS.iter().any(|s| s.key == *ours), "{ours}");
            assert!(!SETTINGS.iter().any(|s| s.key == *theirs), "{theirs} is a name of both");
        }
        for (of, theirs, ours) in VALUES {
            let of = SETTINGS.iter().find(|s| s.key == *of).unwrap();
            assert!(of.choices.iter().any(|c| c.text == *ours) && !of.choices.iter().any(|c| c.text == *theirs), "{}: {ours}", of.key);
        }
    }

    #[test]
    fn the_first_start_takes_the_classic_choices_over_and_leaves_its_files_alone() {
        let data = std::env::temp_dir().join(format!("amertune-own-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).unwrap();
        // Nothing there: nothing is made up.
        first_start(&data);
        assert_eq!(std::fs::read_dir(&data).unwrap().count(), 0);
        let settings = "; mine\r\n[picture]\r\nlanguage = fr\r\nfirst_person = off\r\nframe_generation = 6x\r\n[untested]\r\ngrass_lod = 0.8\r\ntexture_distance_all = 0.25 ; near\r\nobject_detail_distance = 1\r\n";
        let menu = "advisor = 0\nstyle = classic";
        std::fs::write(data.join(CLASSIC[0]), settings).unwrap();
        std::fs::write(data.join(CLASSIC[1]), menu).unwrap();
        first_start(&data);
        let text = std::fs::read_to_string(settings_in(&data)).unwrap();
        assert_eq!(text, "; mine\r\n[picture]\r\nlanguage = fr\r\nfirst_person = off\r\nframe_generation = 6x\r\n[untested]\r\ngrass_lod = 0.75\r\ntex_lod_scale_global = 0.25\r\nlod_scale = default\r\n");
        assert_eq!(std::fs::read_to_string(menu_in(&data)).unwrap(), "advisor = 0\nstyle = classic\nlanguage = fr\n");
        // From then on each has its own.
        std::fs::write(settings_in(&data), "[picture]\n").unwrap();
        std::fs::write(data.join(CLASSIC[0]), "[picture]\ntaa = 1\n").unwrap();
        first_start(&data);
        assert_eq!(std::fs::read_to_string(settings_in(&data)).unwrap(), "[picture]\n");
        assert_eq!(std::fs::read_to_string(data.join(CLASSIC[1])).unwrap(), menu);
        std::fs::remove_dir_all(&data).unwrap();
    }
}
