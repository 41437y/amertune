//! amertune's own F10: the menu of `look`, with amertune's tabs, colours and name. What amertune does not have is out of reach in it (the tools,
//! their automatic tuning, the trainer, the simple view, DLSS 5), and a row that does nothing in this program is left out instead of dim.
//!
//! `LARP_F1_MENU=1` still has the imported menu as it came, for comparison.
use super::*;
use crate::panels::f1::extra;

/// Whether the menu is amertune's.
pub(in crate::panels::f1) fn on() -> bool {
    !crate::panels::tequila::others()
}

pub(super) const TITLE: &str = "AMERTUNE TUNING";

/// The tabs and their order are those of amertune's classic F10 (`crates/larp-hle/src/settings/look.rs`), with what this program adds and players look
/// for. Everything else keeps its default and is read from the settings' files alone. `+` a row of the start options, `*` a row of the menu's own.
const LAYOUT: &[(&str, &[(&str, &[&str])])] = &[
    (
        "look.tab.display",
        &[
            ("look.section.output", &["*console", "+display_mode", "resolution", "+aspect_ratio", "frame_rate", "sync_interval", "+tearing", "+stretch", "+pause_idle", "+pause_away"]),
            ("look.section.image", &["gamma", "exposure", "+hdr", "+hdr_paper_white", "+hdr_max_nits", "+pause_bars", "+cutscene_bars"]),
            ("look.section.start", &["+skip_intro", "+skip_start"]),
            ("look.section.language", &["language"]),
            ("look.section.menu", &["*see", "*text"]),
        ],
    ),
    (
        "look.tab.controls",
        &[
            ("look.section.mouse", &["+sensitivity", "+native_mouse", "+mouse_linear_look", "+invert_y", "+wheel_invert"]),
            ("look.section.camera", &["+vehicle_auto_center"]),
            ("look.section.vehicle", &["*keyboard_driving"]),
            (
                "look.section.pad",
                &[
                    "+controls", "+prompts", "+dualsense", "+ds_triggers", "+ds_trigger_strength", "+ds_trigger_strength_left", "+ds_trigger_strength_right",
                    "+ds_lightbar", "+ds_haptics", "+haptics_gain", "+generic_pads", "*pad_map",
                ],
            ),
            ("look.section.vibration", &["+vibration_strength", "+trigger_vibration_strength", "+vibration_game"]),
            (SHARE_CONTROLS, &[]),
            (BINDINGS, &[]),
            (PAD_BINDINGS, &[]),
        ],
    ),
    (
        "look.tab.first_person",
        &[
            ("look.section.fp_camera", &["first_person", "first_person_cycle", "first_person_fov", "first_person_fov_ironsight", "first_person_fov_vehicle"]),
            ("look.section.fp_gameplay", &["first_person_aim", "vehicle_drivecam"]),
            ("look.section.fp_picture", &["phone_focus", "vehicle_exposure"]),
        ],
    ),
    (
        "look.tab.hud",
        &[
            ("look.section.hud", &["hud_placement", "hud_scale"]),
            ("look.section.indicators", &["+advisor", "+ram_warning"]),
            ("look.section.panels", &["+perf_overlay", "+panel_scale", "+panel_opacity"]),
        ],
    ),
    ("look.tab.memory", &[("look.section.memory", &["+stream_budget", "+card_budget", "*heap", "nvapi_cvv"])]),
    (
        "look.tab.upscaling",
        &[
            ("look.section.upscaler", &["upscaler", "scaling_mode", "upscaler_mode", "+dlss_preset", "upscaler_sharpening"]),
            ("look.section.detail", &["taa", "texture_detail", "tex_lod_scale_global", "max_tex_upgrades_per_frame", "lod_scale", "grass_lod", "+graphics_preset"]),
            ("look.section.ray_tracing", &["+ray_tracing", "reflection_quality"]),
            ("look.section.world", &["crowd_density", "traffic_density"]),
        ],
    ),
    (
        "look.tab.frames",
        &[
            ("look.section.generation", &["frame_generation", "frame_generator"]),
            ("look.section.latency", &["reflex"]),
            ("look.section.blur", &["motion_blur", "motion_blur_limit", "motion_blur_scale"]),
        ],
    ),
];

/// The row `key` of a layout stands for; none where there is none, or where it does nothing here.
fn item(s: &State, key: &str) -> Option<Item> {
    let item = match key {
        "*console" => Item::Console,
        "*see" => Item::See,
        "*text" => Item::Text,
        "*heap" => Item::Heap,
        "*keyboard_driving" => Item::KeyboardDriving,
        "*pad_map" => Item::PadMap,
        _ if key.starts_with('*') => return None,
        _ => match key.strip_prefix('+') {
            Some(key) => Item::Start(extra::start(key)?),
            None => Item::Opt(s.opts.iter().position(|o| o.def.key == key)?),
        },
    };
    not_ready(s, item).is_none().then_some(item)
}

/// The tabs, without the search's.
pub(super) fn tabs(s: &State) -> Vec<Tab> {
    let section = |title: &'static str, keys: &[&str]| Section { title, items: keys.iter().filter_map(|key| item(s, key)).collect() };
    let mut tabs: Vec<Tab> = LAYOUT.iter().map(|(name, all)| Tab { name, sections: all.iter().map(|(title, keys)| section(title, keys)).collect() }).collect();
    fill_bindings(&mut tabs, mouse::profile());
    fill_pad_bindings(&mut tabs);
    fill_share_controls(&mut tabs);
    for tab in &mut tabs {
        tab.sections.retain(|section| !section.items.is_empty());
    }
    tabs.retain(|tab| !tab.sections.is_empty());
    tabs
}

/// Whether a bar's menu leaves this entry out: the automatic tuning is one of the tools.
pub(super) fn no_entry(entry: &Option<Entry>) -> bool {
    on() && matches!(entry, Some(Entry::Run(Item::AutoDetect)))
}
