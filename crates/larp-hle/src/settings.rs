//! The layer's settings for the title (`larp_game::settings`): the
//! settings file beside the saves, the values it gives put into the
//! title's settings blocks at the title's own points, and the menu over
//! the game that changes them (F10, [`input`]).
//!
//! How a value reaches the title: at the entry of every
//! `frame_settings_mgr_apply` ([`applying`]), the block the title is about
//! to make current gets every value of ours, so the boot apply has them
//! before anything reads them. What this run puts in is fixed at the start
//! for an option that takes effect at the next start. An option that takes
//! effect while the title runs is changed the way the title's menu pages
//! change a setting: at the entry of the condition of the settings
//! manager's update ([`asking`]), which the title asks every frame, a copy
//! of the current block with the new value goes to the manager's set. The set keeps it as
//! pending, which the update then commits through the apply, or, for a
//! field of the title's restart list, as restart-pending with a frame
//! reset asked for, which the render thread commits at its next frame
//! boundary before it makes the renderer's resources again
//! (`larp_game::settings::When::Reset`).

mod extra;
mod file;
mod look;
mod menu;
mod share;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicUsize, Ordering};

use larp_game::hooks::SettingsManager;
use larp_game::settings::{BLOCK_SIZE, Kind, SETTINGS, Setting, Target, When, size, size_of};

pub use menu::{
    BACK, CONFIRM, DOWN, FIRST_PERSON, LEFT, NEXT_PAGE, PREV_PAGE, RESET, RESET_ALL, RIGHT, TOGGLE, UP, from_pad,
    input_with_state, is_open,
};
#[cfg(test)]
pub(crate) use menu::{SWALLOW_MAX, Swallow};
pub use look::{NATIVE_TAB_ROWS, NativeRow, NativeSection, NativeTab};

/// An option's value: one of its choices, or `None`, the title's own (the
/// layer's, for one of the layer's options).
type Pick = Option<usize>;

struct Opt {
    def: &'static Setting,
    /// The file's value.
    wanted: Pick,
    /// What this run puts into the title: the file's value at the start for
    /// an option that takes effect at the next start, the last one given to
    /// the title for one that takes effect at once.
    running: Pick,
    /// A change of an option that takes effect at once, waiting for the
    /// manager's next update.
    queued: Option<Pick>,
    /// The title's own value as its blocks carry it where ours is not in
    /// them (read at its first apply for every option).
    title: Option<f64>,
    /// The environment's value, when a variable fixes the option: its text
    /// and the number.
    env: Option<(String, f64)>,
}

impl Opt {
    /// The number this run writes, if any.
    fn written(&self) -> Option<f64> {
        self.env
            .as_ref()
            .map(|e| e.1)
            .or_else(|| self.running.map(|i| self.def.choices[i].value))
            .or_else(|| self.def.layer_choice().map(|c| c.value))
    }

    /// When a change takes effect in this run. One of the layer's own
    /// options does not go through the title's settings manager.
    fn when(&self, live: bool) -> When {
        match self.def.when {
            _ if matches!(self.def.target, Target::HudPlacement | Target::HudScale)
                && larp_gpu::hud_layout::virtual_hud() =>
            {
                if larp_gpu::hud_layout::live() {
                    When::Reset
                } else {
                    When::Start("the experimental HUD frame reset is unavailable")
                }
            }
            When::Now | When::Reset if !live && self.def.target.in_block() => {
                When::Start("no hook of the condition of the settings manager's update")
            }
            When::Reset if matches!(self.def.target, Target::Upscaler | Target::UpscalerScale) && !larp_gpu::dlss::live() => {
                When::Start("none of DLSS, FSR, DittoSR and XeSS is there, or no hook of the title's frame reset")
            }
            w => w,
        }
    }

    fn text(&self, pick: Pick) -> String {
        match pick {
            Some(i) => self.def.choices[i].text.to_owned(),
            None if let Some(ours) = self.def.layer_default() => format!("default ({ours})"),
            None => match self.title {
                Some(v) => format!("title ({})", self.number(v)),
                None => "title".to_owned(),
            },
        }
    }

    /// Display text for the F10 overlay menu (localised, unlike [`Self::text`]).
    fn display_text(&self, pick: Pick) -> String {
        match pick {
            Some(i) => display_choice(self.def.target, self.def.choices[i].text),
            None if let Some(ours) = self.def.layer_default() => {
                let default_word = larp_core::i18n::text("menu.value.default");
                let ours_label = match self.def.target {
                    Target::Upscaler | Target::FrameGenerator => {
                        larp_core::i18n::text("menu.default.dlss_or_fsr").to_owned()
                    }
                    _ => display_choice(self.def.target, ours),
                };
                format!("{default_word} ({ours_label})")
            }
            None => {
                let title_word = larp_core::i18n::text("menu.value.title");
                match self.title {
                    Some(v) => format!("{title_word} ({})", self.number(v)),
                    None => title_word.to_owned(),
                }
            }
        }
    }

    /// A number as its choice's text if one has it.
    fn number(&self, v: f64) -> String {
        if let Some(c) = self.def.choices.iter().find(|c| (c.value - v).abs() < 1e-4) {
            return c.text.to_owned();
        }
        if let Target::OutputSize { .. } = self.def.target {
            let (w, h) = size_of(v);
            return format!("{w}x{h}");
        }
        let t = format!("{v:.3}");
        t.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

struct State {
    path: PathBuf,
    file: file::File,
    opts: Vec<Opt>,
    menu: menu::Menu,
    /// The title's settings manager as the hooks found it, and whether its
    /// update is hooked (changes at once).
    manager: Option<&'static SettingsManager>,
    live: bool,
    /// The title's first apply was seen.
    applied: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
/// A change waits for the manager's update: the one thing the update's
/// hook reads while none does.
static QUEUED: AtomicBool = AtomicBool::new(false);
/// The title's settings manager update's condition was hooked: a change
/// made while the title runs takes effect at once, and [`asking`] runs
/// every frame (the LOD scale's hold rides on it).
static LIVE: AtomicBool = AtomicBool::new(false);
/// The world LOD scale the `lod_scale` option asked for, as f32 bits (`0` =
/// nothing asked): the title's LOD start-up stores 1.0 over it and a
/// subsystem init 0.0, and its per-frame consumer divides by it, so
/// [`lod_scale_once`] puts the asked value back.
static LOD_WANT: AtomicU32 = AtomicU32::new(0);
/// Where the title keeps that scale in the image (the table's global; `0`
/// until `apps/larp` `hooks.rs` `lod_scale` installed it).
static LOD_SCALE_AT: AtomicUsize = AtomicUsize::new(0);
/// Corrections said so far, to the log's sixteen lines a run.
static LOD_SAID: AtomicU8 = AtomicU8::new(0);
/// Whether the F10 settings menu overlay is currently open (lock-free read).
static MENU_OPEN: AtomicBool = AtomicBool::new(false);

pub(crate) fn menu_open() -> bool {
    MENU_OPEN.load(Ordering::Relaxed)
}

pub(super) fn set_menu_open(open: bool) {
    MENU_OPEN.store(open, Ordering::Relaxed);
}

#[cfg(test)]
pub(crate) fn set_menu_open_for_test(open: bool) {
    set_menu_open(open);
}

fn state() -> std::sync::MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn output_size_alias(text: &str) -> &str {
    let t = text.trim();
    if t.eq_ignore_ascii_case("4k") || t.eq_ignore_ascii_case("2160p") {
        "3840x2160"
    } else if t.eq_ignore_ascii_case("1440p") {
        "2560x1440"
    } else if t.eq_ignore_ascii_case("1080p") {
        "1920x1080"
    } else if t.eq_ignore_ascii_case("936p") {
        "1664x936"
    } else if t.eq_ignore_ascii_case("720p") {
        "1280x720"
    } else {
        t
    }
}

/// The choice of `s` whose text is `value` (any case) or whose number it
/// is; `Some(None)` for `default`, `None` if it is neither.
fn parse(s: &Setting, value: &str) -> Option<Pick> {
    if value.eq_ignore_ascii_case("default") {
        return Some(None);
    }
    let lookup = if matches!(s.target, Target::OutputSize { .. }) {
        output_size_alias(value)
    } else {
        value
    };
    if let Some(i) = s
        .choices
        .iter()
        .position(|c| c.text.eq_ignore_ascii_case(lookup))
    {
        return Some(Some(i));
    }
    let n = value.parse::<f64>().ok()?;
    s.choices
        .iter()
        .position(|c| (c.value - n).abs() < 1e-4)
        .map(Some)
}

/// The environment's value for `s`, if a variable fixes it.
fn env(s: &Setting) -> Option<(String, f64)> {
    let var = s.env?;
    let text = if matches!(s.target, Target::OutputSize { .. }) {
        ["LARP_NATIVE_OUTPUT", "LARP_NATIVE_SIZE", var]
            .into_iter()
            .find_map(|name| std::env::var(name).ok())?
    } else {
        std::env::var(var).ok()?
    };
    let value = match s.target {
        // One of the option's own values, by its text (as `settings.ini`
        // takes it), or a part of the output's size.
        Target::UpscalerScale => {
            let t = text.trim();
            s.choices
                .iter()
                .find(|c| c.text.eq_ignore_ascii_case(t))
                .map(|c| c.value)
                .or_else(|| t.parse::<f64>().ok().filter(|v| (0.33..=1.0).contains(v)))
        }
        Target::Field { .. } => text
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|r| (1..=1000).contains(r))
            .map(f64::from),
        // One of the option's own values, by its text, or its number; off
        // (`off` or `0`) also leaves the title's upscaler unhooked
        // (`larp_gpu::dlss::wanted`).
        Target::Upscaler | Target::FrameGenerator => match text.trim() {
            "0" if s.target == Target::Upscaler => Some(0.0),
            "1" => Some(1.0),
            "2" => Some(2.0),
            "3" => Some(3.0),
            "4" => Some(4.0),
            "5" if s.target == Target::FrameGenerator => Some(5.0),
            t => s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(t)).map(|c| c.value),
        },
        // A strength from 0 to 1, or off.
        Target::Sharpening => match text.trim() {
            t if t.eq_ignore_ascii_case("off") => Some(0.0),
            t => t.parse::<f64>().ok().filter(|v| (0.0..=1.0).contains(v)),
        },
        Target::Exposure => match text.trim() {
            t if t.eq_ignore_ascii_case("off") => Some(0.0),
            t => t.parse::<f64>().ok().filter(|v| (-2.0..=2.0).contains(v)),
        },
        // One of the option's own values, by its text.
        Target::HudPlacement | Target::HudScale | Target::Reflex => s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(text.trim())).map(|c| c.value),
        // The same, or the variable's numbers: 0 none, 1 or 2 one picture
        // to each frame, 3 two, 4 three, 5 four, 6 five.
        Target::FrameGeneration => match text.trim() {
            "0" => Some(0.0),
            "1" | "2" => Some(1.0),
            "3" => Some(2.0),
            "4" => Some(3.0),
            "5" => Some(4.0),
            "6" => Some(5.0),
            t => s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(t)).map(|c| c.value),
        },
        // One of the title's sizes, by its text (`2560x1440`) or shorthand (`1440p`).
        Target::OutputSize { .. } => {
            let key = output_size_alias(&text);
            s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(key)).map(|c| c.value)
        }
        // The levels down, 0 to 2 (0 or 1 for a switch), or one of the
        // option's own values.
        Target::TextureDetail | Target::FirstPerson | Target::FirstPersonCycle | Target::VehicleDriveCam | Target::PhoneFocus => match text.trim() {
            "0" => Some(0.0),
            "1" => Some(1.0),
            "2" if s.target == Target::TextureDetail => Some(2.0),
            t => s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(t)).map(|c| c.value),
        },
        // Whole degrees (a trailing ° or "deg" allowed), to the nearest step.
        Target::FirstPersonFov(_) => {
            let t = text.trim().trim_end_matches("deg").trim_end_matches('°').trim();
            // The nearest of the option's steps.
            t.parse::<f64>().ok().filter(|v| v.is_finite()).and_then(|v| {
                s.choices.iter().map(|c| c.value).min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs()))
            })
        }
        // EV (a trailing "EV" allowed), to the nearest step, or one of the texts.
        Target::VehicleExposure => {
            let t = text.trim();
            let n = t.trim_end_matches("EV").trim_end_matches("ev").trim();
            n.parse::<f64>().ok().filter(|v| v.is_finite()).and_then(|v| {
                s.choices.iter().map(|c| c.value).min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs()))
            })
            .or_else(|| s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(t)).map(|c| c.value))
        }
        Target::FirstPersonAim => match text.trim() {
            "0" => Some(0.0),
            "1" => Some(1.0),
            "2" => Some(2.0),
            t => s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(t)).map(|c| c.value),
        },
        Target::NvapiCvv => match text.trim().to_ascii_lowercase().as_str() {
            "0" | "off" | "false" | "no" => Some(0.0),
            "1" | "on" | "true" | "yes" => Some(1.0),
            _ => None,
        },
        Target::Language => {
            let trimmed = text.trim();
            if trimmed.eq_ignore_ascii_case("auto") || trimmed.eq_ignore_ascii_case("system") {
                Some(-1.0)
            } else {
                larp_core::i18n::language_tag(trimmed)
                    .and_then(|tag| s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(tag)))
                    .map(|c| c.value)
            }
        }
    };
    match value {
        Some(v) => Some((text.trim().to_owned(), v)),
        None => {
            tracing::warn!("settings: {var}={text} is not a value this option takes, not used");
            None
        }
    }
}

/// amertune: the levels streamed textures are taken down: two unless the player chose.
fn texture_levels(value: Option<f64>) -> u32 {
    value.unwrap_or(2.0) as u32
}

/// amertune: whether the vehicle camera is on: unless set off.
fn vehicle_camera(value: Option<f64>) -> bool {
    value != Some(0.0)
}

/// Gives the layer the value of one of its own options that takes effect
/// while the title runs (`None`: its default); nothing for the others.
fn ours(target: Target, value: Option<f64>) {
    use larp_gpu::reflex::{self, Mode};
    match target {
        Target::Reflex => reflex::set(match value {
            Some(0.0) => Mode::Off,
            Some(2.0) => Mode::Boost,
            _ => Mode::On,
        }),
        Target::FrameGeneration => {
            larp_gpu::dlssfg::ask(value.unwrap_or(0.0) as u32);
        }
        Target::Upscaler => larp_gpu::dlss::ask_upscaler(value.map(|v| v as u32)),
        Target::UpscalerScale => larp_gpu::dlss::ask_scale(value.unwrap_or(0.5)),
        Target::Sharpening => larp_gpu::sharpen::ask(value.unwrap_or(0.0)),
        Target::Exposure => larp_gpu::planes::ask_exposure(value.unwrap_or(0.0)),
        Target::HudPlacement => larp_gpu::hud_layout::ask_placement(value.unwrap_or(0.0)),
        Target::HudScale => larp_gpu::hud_layout::ask_scale(value.unwrap_or(1.0)),
        Target::FrameGenerator => larp_gpu::dlssfg::ask_generator(value.map(|v| v as u32)),
        Target::TextureDetail => larp_gpu::cardmem::ask_texture_drop(texture_levels(value)),
        Target::NvapiCvv => larp_gpu::nvapi::ask(value.is_some_and(|v| v >= 0.5)),
        Target::FirstPerson => crate::firstperson::set(value == Some(1.0)),
        Target::FirstPersonAim => crate::firstperson::set_aim(value.map_or(0, |v| v as u8)),
        // On unless set off.
        Target::FirstPersonCycle => crate::firstperson::set_cycle(value != Some(0.0)),
        Target::VehicleDriveCam => fp_drivecam::set_enabled(vehicle_camera(value), drivecam_dir()),
        Target::PhoneFocus => crate::phone_focus::set_enabled(value == Some(1.0)),
        Target::VehicleExposure => crate::vehicle_exposure::set(value.unwrap_or(0.0) as f32),
        Target::FirstPersonFov(kind) => {
            FIRST_PERSON_FOV[fov_slot(kind)].store(value.map_or(0, |v| v.clamp(0.0, 255.0) as u8), Ordering::Relaxed)
        }
        Target::Language => {
            const LANG_TAGS: [&str; 11] =
                ["en", "de", "fr", "pl", "tr", "zh-CN", "zh-TW", "es", "pt-BR", "ru", "it"];
            let tag = match value {
                Some(v) if v >= 0.0 => LANG_TAGS.get(v as usize).copied(),
                _ => None,
            };
            larp_core::i18n::set_language(tag);
        }
        Target::Field { .. } | Target::OutputSize { .. } => {}
    }
}

/// First-person fields of view in whole degrees (0: none set), general,
/// ironsight and vehicle. Read on the camera's hot path (`apps/larp`
/// `first_person_fov`).
static FIRST_PERSON_FOV: [AtomicU8; 3] = [const { AtomicU8::new(0) }; 3];

fn fov_slot(kind: larp_game::settings::FovKind) -> usize {
    match kind {
        larp_game::settings::FovKind::General => 0,
        larp_game::settings::FovKind::Ironsight => 1,
        larp_game::settings::FovKind::Vehicle => 2,
    }
}

/// A first-person horizontal FOV at 16:9, or `None` where none is set.
pub fn first_person_fov(kind: larp_game::settings::FovKind) -> Option<f32> {
    let degrees = FIRST_PERSON_FOV[fov_slot(kind)].load(Ordering::Relaxed);
    (degrees != 0).then_some(f32::from(degrees))
}

fn display_choice(target: Target, text: &str) -> String {
    if matches!(target, Target::FirstPersonFov(_)) {
        return format!("{text}°");
    }
    if target == Target::Language {
        return larp_core::i18n::language_name(text).unwrap_or(text).to_owned();
    }
    let key = match text {
        "off" => Some("menu.choice.off"),
        "on" => Some("menu.choice.on"),
        "low" => Some("menu.choice.low"),
        "medium" => Some("menu.choice.medium"),
        "high" => Some("menu.choice.high"),
        "ultra" => Some("menu.choice.ultra"),
        "native" => Some("menu.choice.native"),
        "ultra quality" => Some("menu.choice.ultra_quality"),
        "quality" => Some("menu.choice.quality"),
        "balanced" => Some("menu.choice.balanced"),
        "performance" => Some("menu.choice.performance"),
        "ultra performance" => Some("menu.choice.ultra_performance"),
        "boost" => Some("menu.choice.boost"),
        "full" => Some("menu.choice.full"),
        "1 level down" => Some("menu.choice.1_level_down"),
        "2 levels down" => Some("menu.choice.2_levels_down"),
        "auto" => Some("menu.choice.auto"),
        _ => None,
    };
    key.map_or_else(|| text.to_owned(), |k| larp_core::i18n::text(k).to_owned())
}

/// How one of the layer's own options stands, where it can say: a line
/// for the menu, empty with nothing to say.
fn ours_status(target: Target) -> String {
    match target {
        Target::Reflex => larp_gpu::reflex::status(),
        Target::FrameGeneration => larp_gpu::dlssfg::status(),
        Target::Upscaler | Target::UpscalerScale => larp_gpu::dlss::status(),
        Target::Sharpening => larp_gpu::sharpen::status(),
        Target::Exposure => larp_gpu::planes::exposure_status(),
        Target::HudPlacement | Target::HudScale => String::new(),
        Target::FrameGenerator => larp_gpu::dlssfg::status(),
        Target::TextureDetail => larp_gpu::cardmem::texture_drop_status(),
        Target::NvapiCvv => larp_gpu::nvapi::status(),
        Target::Language
        | Target::FirstPerson
        | Target::FirstPersonAim
        | Target::FirstPersonCycle
         | Target::FirstPersonFov(_)
        | Target::VehicleDriveCam
        | Target::PhoneFocus
        | Target::VehicleExposure
        | Target::Field { .. }
        | Target::OutputSize { .. } => String::new(),
    }
}

pub use extra::{set_by_menu, shader_heap_is};

/// The menu's own file beside the settings file (`menu::menu_file`).
fn menu_path(settings: &Path) -> PathBuf {
    settings.with_file_name("menu_style.ini")
}

/// A settings file's text, decoded as `controls.ini` is
/// (`mouse::decode_controls`): UTF-16 by its byte order mark, else UTF-8
/// with any byte that is not (a code page's accented letter in a comment)
/// replaced, and without a leading byte order mark. Read as strict UTF-8,
/// such a file was refused whole: none of its values was used, and the
/// menu's next change wrote it anew from what it had, nothing.
fn read_text(path: &Path) -> std::io::Result<String> {
    let text = crate::modules::gameinput::mouse::decode_controls(&std::fs::read(path)?);
    Ok(match text.strip_prefix('\u{FEFF}') {
        Some(rest) => rest.to_owned(),
        None => text,
    })
}

/// The menu's own file as key and value.
fn menu_values(settings: &Path) -> std::collections::BTreeMap<String, String> {
    let text = read_text(&menu_path(settings)).unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let (k, v) = l.split_once('=')?;
            Some((k.trim().to_owned(), v.trim().to_owned()))
        })
        .filter(|(k, v)| !k.is_empty() && !v.is_empty())
        .collect()
}

/// A value of the menu's own file beside `settings`.
pub fn menu_value(settings: &Path, key: &str) -> Option<String> {
    menu_values(settings).remove(key)
}

/// Keeps the button icons chosen on the title screen as the menu's row does; false when there is
/// no file to keep them in yet.
pub(crate) fn keep_icons(icons: crate::icons::Icons) -> bool {
    let mut state = state();
    let Some(s) = state.as_mut() else { return false };
    extra::keep_icons(s, icons);
    true
}

/// The settings file's keys that are the layer's own and no option of the
/// menu: `larp run` reads them before the title starts ([`layer_value`]).
pub const LAYER_KEYS: &[&str] = &["pipeline_cache_dir", "keep_graphics_pipelines"];

/// The value of one of the layer's own keys ([`LAYER_KEYS`]) in the
/// settings file at `settings`, as written (its last line); none without
/// the file or the key.
pub fn layer_value(settings: &Path, key: &str) -> Option<String> {
    let text = read_text(settings).ok()?;
    // A value with a replaced byte (a folder named in a code page) names
    // no folder that is there: as if the key were not written.
    let value = layer_value_in(&text, key)?;
    if value.contains('\u{FFFD}') {
        tracing::warn!(
            "settings: {} `{key}` has a byte that is not text in UTF-8 or UTF-16, so it is not used",
            settings.display()
        );
        return None;
    }
    Some(value)
}

fn layer_value_in(text: &str, key: &str) -> Option<String> {
    let file = file::File::parse(text);
    let mut value = None;
    for e in file.entries() {
        if e.key == key {
            value = Some(e.value.to_owned());
        }
    }
    value
}

#[cfg(test)]
mod layer_tests {
    use super::{LAYER_KEYS, SETTINGS, file, layer_value, layer_value_in, menu_value};

    #[test]
    fn a_layer_key_is_read_as_written_whatever_its_section() {
        let text = "[picture]\nresolution = default\n\n[layer]\npipeline_cache_dir = D:\\larp cache\\pipelines ; mine\n";
        assert_eq!(layer_value_in(text, "pipeline_cache_dir").as_deref(), Some(r"D:\larp cache\pipelines"));
    }

    #[test]
    fn the_last_line_of_a_layer_key_counts_and_a_missing_key_is_none() {
        let text = "pipeline_cache_dir = D:\\a\npipeline_cache_dir = default\n";
        assert_eq!(layer_value_in(text, "pipeline_cache_dir").as_deref(), Some("default"));
        assert_eq!(layer_value_in("[picture]\n", "pipeline_cache_dir"), None);
    }

    /// A settings file saved as UTF-16 (PowerShell 5's `>` and `Out-File`,
    /// Notepad's "Unicode") or with one code-page byte (an accented comment
    /// saved as ANSI) is read, as `controls.ini` is; a value with a byte
    /// that is not UTF-8 is taken as not written.
    #[test]
    fn a_settings_file_that_is_not_utf8_is_read() {
        let dir = std::env::temp_dir().join(format!("larp-settings-text-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        let settings = dir.join("settings.ini");
        let utf16 = |text: &str| {
            let mut bytes = vec![0xFF, 0xFE];
            bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
            bytes
        };

        let text = "keep_graphics_pipelines = 0\r\npipeline_cache_dir = D:\\cache\r\n";
        std::fs::write(&settings, utf16(text)).unwrap();
        let from_utf16 = (
            layer_value(&settings, "keep_graphics_pipelines"),
            layer_value(&settings, "pipeline_cache_dir"),
        );

        std::fs::write(&settings, b"; r\xE9glages\npipeline_cache_dir = D:\\cache\n").unwrap();
        let beside_a_code_page_comment = layer_value(&settings, "pipeline_cache_dir");

        std::fs::write(&settings, b"pipeline_cache_dir = D:\\cach\xE9\n").unwrap();
        let a_code_page_path = layer_value(&settings, "pipeline_cache_dir");

        std::fs::write(dir.join("menu_style.ini"), utf16("console = series-s\n")).unwrap();
        let menu = menu_value(&settings, "console");

        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(from_utf16, (Some("0".to_owned()), Some(r"D:\cache".to_owned())));
        assert_eq!(beside_a_code_page_comment.as_deref(), Some(r"D:\cache"));
        assert_eq!(a_code_page_path, None);
        assert_eq!(menu.as_deref(), Some("series-s"));
    }

    #[test]
    fn layer_keys_are_no_menu_options_and_the_default_file_has_each() {
        let text = file::default_text();
        for key in LAYER_KEYS {
            assert!(SETTINGS.iter().all(|s| s.key != *key), "{key} is also an option");
            assert_eq!(layer_value_in(&text, key).as_deref(), Some("default"), "{key}");
        }
    }
}

/// The console chosen in the settings menu for the next start: true for
/// Series S, false for Series X, none if not chosen.
pub fn chosen_console(settings: &Path) -> Option<bool> {
    match menu_value(settings, "console")?.as_str() {
        "series-s" => Some(true),
        "series-x" => Some(false),
        _ => None,
    }
}

static CONSOLE_FROM_COMMAND_LINE: AtomicBool = AtomicBool::new(false);

/// Whether the command line chose the console (the menu's choice is then
/// not used).
pub fn console_from_command_line(given: bool) {
    CONSOLE_FROM_COMMAND_LINE.store(given, Ordering::Relaxed);
}

/// Writes the file's text, through a new file put in its place.
fn save(path: &Path, text: &str) -> std::io::Result<()> {
    let new = path.with_extension("ini.new");
    std::fs::write(&new, text)?;
    std::fs::rename(&new, path)
}

/// Reads the settings file at `path`, writing it with its defaults first
/// if there is none, and says in the log what it changes. Call before the
/// title runs.
/// Returns the explicitly requested output resolution `(width, height)` from
/// `LARP_RESOLUTION` or `settings.ini`, or `None` when left at default.
pub fn requested_resolution() -> Option<(u32, u32)> {
    let guard = state();
    let s = guard.as_ref()?;
    for o in &s.opts {
        if matches!(o.def.target, Target::OutputSize { .. }) {
            let val = o
                .env
                .as_ref()
                .map(|(_, v)| *v)
                .or_else(|| o.running.map(|i| o.def.choices[i].value));
            if let Some(v) = val {
                return Some(size_of(v));
            }
        }
    }
    None
}

pub fn load(path: PathBuf) {
    let text = match read_text(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let text = file::default_text();
            match save(&path, &text) {
                Ok(()) => println!(
                    "settings       {} written with its defaults",
                    path.display()
                ),
                Err(e) => tracing::warn!(
                    "settings: {} not written ({e}), the defaults are used",
                    path.display()
                ),
            }
            text
        }
        Err(e) => {
            tracing::warn!(
                "settings: {} not read ({e}), the defaults are used",
                path.display()
            );
            String::new()
        }
    };
    // Read lossily: a menu change saves the file as UTF-8, and such a byte
    // stays U+FFFD from then on, so say where it is while it can be fixed.
    for (i, line) in text.lines().enumerate() {
        if line.contains('\u{FFFD}') {
            tracing::warn!(
                "settings: {} line {}: a byte that is not text in UTF-8 or UTF-16, read as U+FFFD (a change in the menu saves it that way)",
                path.display(),
                i + 1
            );
        }
    }
    let file = file::File::parse(&text);
    let mut opts: Vec<Opt> = SETTINGS
        .iter()
        .map(|def| Opt {
            def,
            wanted: None,
            running: None,
            queued: None,
            title: None,
            env: env(def),
        })
        .collect();
    for line in file.strays() {
        tracing::warn!(
            "settings: {} line {line}: not a `key = value` line, ignored",
            path.display()
        );
    }
    for e in file.entries() {
        // Read by `larp run` before the title starts.
        if LAYER_KEYS.contains(&e.key) {
            continue;
        }
        let Some(o) = opts.iter_mut().find(|o| o.def.key == e.key) else {
            tracing::warn!(
                "settings: {} line {}: unknown key `{}`, ignored",
                path.display(),
                e.line,
                e.key
            );
            continue;
        };
        match parse(o.def, e.value) {
            Some(pick) => o.wanted = pick,
            None => tracing::warn!(
                "settings: {} line {}: `{}` is not a value of {} ({}), ignored",
                path.display(),
                e.line,
                e.value,
                e.key,
                file::values(o.def)
            ),
        }
    }
    for o in &mut opts {
        o.running = o.wanted;
        if o.def.target != Target::Language || o.written().is_some() {
            ours(o.def.target, o.written());
        }
    }
    let set: Vec<String> = opts
        .iter()
        .filter(|o| o.wanted.is_some())
        .map(|o| format!("{}={}", o.def.key, o.text(o.wanted)))
        .collect();
    let fixed: Vec<String> = opts
        .iter()
        .filter_map(|o| {
            o.env
                .as_ref()
                .map(|(t, _)| format!("{}={t} ({})", o.def.key, o.def.env.unwrap_or_default()))
        })
        .collect();
    println!(
        "settings       {}: {}{}",
        path.display(),
        if set.is_empty() {
            "every option at default".to_owned()
        } else {
            format!(
                "{} of {} options set: {}",
                set.len(),
                opts.len(),
                set.join(", ")
            )
        },
        if fixed.is_empty() {
            String::new()
        } else {
            format!("; fixed by the environment: {}", fixed.join(", "))
        }
    );
    for o in opts.iter().filter(|o| matches!(o.def.target, Target::OutputSize { .. })) {
        if let Some(value) = o.written() {
            let (width, height) = size_of(value);
            larp_gpu::set_present_size(width, height);
        }
        let given = match (&o.env, o.running) {
            (Some((_, v)), _) => format!("{} from {}", o.number(*v), o.def.env.unwrap_or_default()),
            (None, Some(i)) => format!("{} from {}", o.def.choices[i].text, path.display()),
            (None, None) => "the title's own, its saved setting".to_owned(),
        };
        println!("resolution     the title's output size this run: {given}");
    }
    *state() = Some(State {
        path,
        file,
        opts,
        menu: menu::Menu::default(),
        manager: None,
        live: false,
        applied: false,
    });
    larp_gpu::on_alt_enter(alt_enter_switched);
    #[cfg(windows)]
    {
        larp_gpu::on_presenter_message(Some(
            crate::modules::gameinput::mouse::handle_window_message,
        ));
    }
}

/// Alt+Enter switched the window, on the window's thread (`larp_gpu::on_alt_enter`).
fn alt_enter_switched(borderless: bool) {
    if let Some(s) = state().as_mut() {
        extra::alt_enter_switched(s, borderless);
    }
}

/// The title's settings manager is hooked: its apply always, its update's
/// condition if `live` (else every change waits for the next start).
pub fn hooked(manager: &'static SettingsManager, live: bool) {
    LIVE.store(live, Ordering::Relaxed);
    if let Some(s) = state().as_mut() {
        s.manager = Some(manager);
        s.live = live;
    }
    #[cfg(feature = "diagnostics")]
    if live {
        let _ = count::TABLE.set(manager);
        larp_gpu::on_report(count::report);
    }
}

/// Whether the title's update's condition is hooked: a change made while
/// the title runs takes effect at once, and [`asking`] (with the LOD
/// scale's hold in it) runs every frame.
pub fn live() -> bool {
    LIVE.load(Ordering::Relaxed)
}

/// The F10 menu's tabs and rows for the game's own Settings screen
/// (`crate::native_settings`); none before the settings are read.
pub fn native_tabs() -> Option<Vec<NativeTab>> {
    state().as_ref().map(look::native_tabs)
}

/// A row of [`native_tabs`] given its value `to`, as the F10 menu gives it
/// (at once where the F10 menu changes it at once). False before the
/// settings are read.
pub fn native_set(slot: usize, to: usize) -> bool {
    let mut guard = state();
    let Some(s) = guard.as_mut() else { return false };
    look::native_set(s, slot, to);
    if let Some(note) = s.menu.note.take() {
        println!("settings       game menu: {note}");
    }
    true
}

/// Where the title keeps its world LOD scale, in the image
/// (`larp_game::hooks::LodScale`).
pub fn lod_scale_at(at: usize) {
    LOD_SCALE_AT.store(at, Ordering::Relaxed);
}

/// The value the `lod_scale` option asks this run for, `None` for the
/// title's own: as much of it as the hold needs (`0` = nothing asked).
fn lod_want(want: Option<f64>) {
    LOD_WANT.store(want.map_or(0, |v| (v as f32).to_bits()), Ordering::Relaxed);
}

/// One look at the title's world LOD scale and its correction: the value
/// found before the write, when it wrote. Nothing is touched while nothing
/// is asked for, and an equal value is not written again.
fn lod_hold(want: u32, at: usize) -> Option<u32> {
    if want == 0 || at == 0 {
        return None;
    }
    // SAFETY: the global the table names, in the image at `at` (the caller
    // stored the table's RVA plus the base, before the title ran): a f32,
    // read and written here as the u32 the title's own store makes it.
    let was = unsafe { (at as *const u32).read_volatile() };
    if was == want {
        return None;
    }
    // SAFETY: as above; the same width and alignment the title stores it
    // with.
    unsafe { (at as *mut u32).write_volatile(want) };
    Some(was)
}

/// Whether a correction may be said: sixteen lines a run, then silence.
fn lod_say(said: &AtomicU8) -> bool {
    let n = said.load(Ordering::Relaxed);
    if n >= 16 {
        return false;
    }
    said.store(n + 1, Ordering::Relaxed);
    true
}

/// One hold of the title's world LOD scale: what the `lod_scale` option
/// asked for is put back whenever the title has replaced it (its LOD
/// start-up stores 1.0 at +0x1df504d, a subsystem init 0.0 at +0x5c7c855,
/// and the per-frame consumer divides by it, so 0.0 is worse than 1.0).
///
/// Called at the entry of the settings manager update's condition, which
/// the title asks every frame in the world, so the correction lands before
/// the next frame; from a thread's loop when that condition is not watched
/// (no hook of it in this build).
pub fn lod_scale_once() {
    if let Some(bits) = dyn_lod::tick(LOD_WANT.load(Ordering::Relaxed)) {
        LOD_WANT.store(bits, Ordering::Relaxed);
    }
    let want = zoom_lod::hold(LOD_WANT.load(Ordering::Relaxed));
    let Some(was) = lod_hold(want, LOD_SCALE_AT.load(Ordering::Relaxed)) else {
        return;
    };
    if lod_say(&LOD_SAID) {
        tracing::info!(
            "settings: object detail distance put back to {} (the title's LOD start-up stored {})",
            f32::from_bits(want),
            f32::from_bits(was)
        );
    }
}

/// amertune (2026-12-23): the object detail distance held down while the
/// camera zooms (binoculars, scopes). The title stretches its detail
/// distances with a narrow field of view, so a zoom asks at once for the far
/// world's finest models and textures: the frame rate fell sharply at each
/// look through the binoculars (6 GB card, 1.3.0). While the field of view
/// is under `LARP_ZOOM_LOD`'s degrees, the world LOD scale is held at its
/// scale at most (never under 0.35, a zoom's exception to `dyn_lod`'s 0.5): far things look a
/// little coarser through the binoculars, without the drop.
/// `LARP_ZOOM_LOD=degrees,scale` (default `30,0.35`), `0` turns it off.
mod zoom_lod {
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Lower than dyn_lod's 0.5, during a zoom only (2026-12-23).
    const FLOOR: f32 = 0.35;

    fn config() -> Option<(f32, f32)> {
        static C: OnceLock<Option<(f32, f32)>> = OnceLock::new();
        *C.get_or_init(|| {
            let text = std::env::var("LARP_ZOOM_LOD").unwrap_or_default();
            let text = text.trim();
            if matches!(text, "0" | "off" | "false" | "no") {
                return None;
            }
            let v: Vec<f32> = text.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            let (deg, scale) = match v.as_slice() {
                [deg, scale] if *deg > 1.0 && *deg < 90.0 && *scale > 0.0 => (*deg, scale.max(FLOOR)),
                _ => (30.0, 0.35),
            };
            tracing::info!(degrees = deg, scale, "object detail distance held down while zoomed (LARP_ZOOM_LOD)");
            Some((deg, scale))
        })
    }

    fn narrow(fov: Option<f32>, degrees: f32) -> bool {
        fov.is_some_and(|f| f < degrees)
    }

    /// Whether the camera zooms, as [`hold`] takes it; never when it is off.
    pub(super) fn zoomed() -> bool {
        config().is_some_and(|(deg, _)| narrow(larp_gpu::dlssfg::view_fov_degrees(), deg)) && !super::menu_open()
    }

    #[test]
    fn a_zoom_is_a_field_of_view_under_the_limit() {
        assert!(narrow(Some(12.0), 30.0));
        assert!(!narrow(Some(30.0), 30.0) && !narrow(Some(50.0), 30.0) && !narrow(None, 30.0));
    }

    /// The world LOD scale to hold (f32 bits, `0` = the title's own), from
    /// the one asked without a zoom.
    pub(super) fn hold(asked: u32) -> u32 {
        static ZOOMED: AtomicBool = AtomicBool::new(false);
        let Some((_, scale)) = config() else { return asked };
        let fov = larp_gpu::dlssfg::view_fov_degrees();
        let zoomed = zoomed();
        if ZOOMED.swap(zoomed, Ordering::Relaxed) != zoomed {
            tracing::info!(zoomed, fov = fov.unwrap_or(0.0), "object detail distance: zoom (LARP_ZOOM_LOD)");
        }
        // The title's own scale is 1.0 (its LOD start-up stores it).
        let base = if asked == 0 { 1.0 } else { f32::from_bits(asked) };
        // A zoom held the title's own scale: 1.0 is put back once after it.
        static HELD_OWN: AtomicBool = AtomicBool::new(false);
        if zoomed {
            if asked == 0 {
                HELD_OWN.store(true, Ordering::Relaxed);
            }
            base.min(scale).to_bits()
        } else if asked == 0 {
            if HELD_OWN.swap(false, Ordering::Relaxed) { 1.0f32.to_bits() } else { 0 }
        } else {
            asked
        }
    }
}

/// From AURA (github.com/nogueiraaaabb/aura, GPL-3.0-or-later), as amertune runs it.
/// Dynamic object detail distance (`LARP_DYN_LOD=low,high,min,max`, e.g.
/// `15,19,0.5,0.75`): the world LOD scale [`lod_scale_once`] holds is made
/// smaller while the title's frames run under `low` a second and larger,
/// slowly, while they run over `high`, between `min` and `max`. The frames
/// are counted here: [`asking`] runs once a frame of the world. Draws follow
/// the scale (0.5 drew about a quarter fewer than 1.0 on a GTX 1660), so a
/// heavy street costs distance of detail instead of frame rate.
mod dyn_lod {
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    /// Frames counted over this long before each decision.
    const WINDOW: Duration = Duration::from_secs(2);
    /// A frame longer than this (a load, a pause, a menu) starts a new window.
    const GAP: Duration = Duration::from_millis(400);

    #[derive(Clone, Copy)]
    struct Config {
        low: f32,
        high: f32,
        min: f32,
        max: f32,
        /// amertune: under `soft` (but never under `min`) only while the frames run under
        /// `deep` a second (`LARP_DYN_LOD=low,high,min,max,soft,deep`); without them, `min`.
        soft: f32,
        deep: f32,
    }

    struct Gov {
        scale: f32,
        last: Option<Instant>,
        start: Option<Instant>,
        frames: u32,
        changes: u32,
        /// The window's frame times (ms): its median decides, so the long
        /// frames of a camera cut or a load inside the window do not.
        times: Vec<f32>,
    }

    /// The lowest scale the governor holds, whatever `min` says: under 0.5
    /// the title's characters fall to their coarsest models (and vanish in
    /// cutscenes), the world around the camera thins out and streamed
    /// models arrive late (AURA 1.0.1 and 1.0.2 at 0.25, 11/12).
    /// (amertune keeps AURA's 0.5: never under it, whatever `min` says.)
    const FLOOR: f32 = 0.5;

    static GOV: Mutex<Option<Gov>> = Mutex::new(None);

    fn config() -> Option<Config> {
        static CONFIG: OnceLock<Option<Config>> = OnceLock::new();
        *CONFIG.get_or_init(|| {
            let text = std::env::var("LARP_DYN_LOD").ok()?;
            let v: Vec<f32> = text.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            let c = match v.as_slice() {
                [low, high, min, max] => {
                    let min = min.max(FLOOR);
                    Config { low: *low, high: *high, min, max: max.max(FLOOR), soft: min, deep: *low }
                }
                [low, high, min, max, soft, deep] => {
                    let min = min.max(FLOOR);
                    Config { low: *low, high: *high, min, max: max.max(FLOOR), soft: soft.max(min), deep: *deep }
                }
                _ => {
                    tracing::warn!(value = %text, "LARP_DYN_LOD: expected low,high,min,max[,soft,deep] (e.g. 23,27,0.5,1,0.6,21); off");
                    return None;
                }
            };
            let ok = c.low > 1.0 && c.high > c.low && c.min > 0.05 && c.max >= c.min && c.soft <= c.max && c.deep > 1.0 && c.deep <= c.low;
            if !ok {
                tracing::warn!(value = %text, "LARP_DYN_LOD: out of range; off");
                return None;
            }
            tracing::info!(
                low = c.low, high = c.high, min = c.min, max = c.max, soft = c.soft, deep = c.deep,
                "dynamic object detail distance: on (the world LOD scale follows the frame rate)"
            );
            Some(c)
        })
    }

    /// One frame of the world: the scale to hold from now on, as f32 bits,
    /// when the governor is on (`None` when it is off).
    pub(super) fn tick(asked: u32) -> Option<u32> {
        // Frames are counted only where the hold runs once a frame (the
        // update's condition hooked), not from the half-second thread.
        if !super::live() {
            return None;
        }
        let c = config()?;
        let now = Instant::now();
        let mut slot = GOV.lock().unwrap_or_else(|e| e.into_inner());
        let g = slot.get_or_insert_with(|| {
            let from = if asked == 0 { c.max } else { f32::from_bits(asked) };
            Gov { scale: from.clamp(c.min, c.max), last: None, start: None, frames: 0, changes: 0, times: Vec::new() }
        });
        // The frames of a zoom say nothing of the scale outside it, which waits as it was.
        Some(step(g, &c, now, super::menu_open() || super::zoom_lod::zoomed()))
    }

    /// One frame at `now`: the scale's bits. `held`: a menu or a zoom keeps the scale as it is,
    /// and a new window starts after it.
    fn step(g: &mut Gov, c: &Config, now: Instant, held: bool) -> u32 {
        let since = g.last.map(|last| now.duration_since(last));
        let gap = since.is_none_or(|d| d > GAP) || held;
        g.last = Some(now);
        if gap {
            g.start = Some(now);
            g.frames = 0;
            g.times.clear();
            return g.scale.to_bits();
        }
        g.frames += 1;
        if let Some(d) = since {
            g.times.push(d.as_secs_f32() * 1000.0);
        }
        let start = *g.start.get_or_insert(now);
        let elapsed = now.duration_since(start);
        if elapsed < WINDOW {
            return g.scale.to_bits();
        }
        let mean_fps = g.frames as f32 / elapsed.as_secs_f32();
        g.times.sort_by(f32::total_cmp);
        let median_ms = g.times.get(g.times.len() / 2).copied().unwrap_or(0.0);
        let fps = if median_ms > 0.0 { 1000.0 / median_ms } else { mean_fps };
        g.times.clear();
        g.start = Some(now);
        g.frames = 0;
        let was = g.scale;
        let next = if fps < c.low {
            // Far under: a bigger step down, never past the floor. Under `soft` only while
            // the frames run under `deep` (amertune).
            let step = if fps < c.low - 3.0 { 0.87 } else { 0.93 };
            let floor = if fps < c.deep { c.min } else { c.soft };
            if was <= floor { was } else { (was * step).max(floor) }
        } else if fps > c.high {
            (was * 1.08).min(c.max)
        } else {
            was
        };
        if (next - was).abs() > 1e-4 {
            // (Not written to the log: the change is silent, amertune.)
            g.scale = next;
            g.changes += 1;
        }
        g.scale.to_bits()
    }

    #[test]
    fn a_zoom_leaves_the_scale_as_it_was() {
        let c = Config { low: 25.0, high: 29.0, min: FLOOR, max: 1.0, soft: FLOOR, deep: 25.0 };
        let mut g = Gov { scale: 0.8, last: None, start: None, frames: 0, changes: 0, times: Vec::new() };
        let mut now = Instant::now();
        let mut run = |g: &mut Gov, ms: u64, seconds: u64, held: bool| {
            for _ in 0..seconds * 1000 / ms {
                now += Duration::from_millis(ms);
                step(g, &c, now, held);
            }
            g.scale
        };
        // Slow or fast, a zoom changes nothing, nor do its frames count after it.
        assert_eq!(run(&mut g, 100, 10, true), 0.8);
        assert_eq!(run(&mut g, 10, 10, true), 0.8);
        assert_eq!(run(&mut g, 50, 1, false), 0.8);
        // Then the frame rate decides again, never under the floor.
        assert!(run(&mut g, 50, 3, false) < 0.8);
        assert_eq!(run(&mut g, 50, 60, false), FLOOR);
        assert_eq!(run(&mut g, 20, 60, false), 1.0);
    }
}

/// Diagnostics: what the hooks of the manager's update and of its condition
/// saw since the last report, so a run's log says whether a change made in
/// the menu was given, held by a flag of the manager ([`asking`] gives
/// nothing while either is set), and committed by an update.
#[cfg(feature = "diagnostics")]
mod count {
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

    use larp_game::hooks::SettingsManager;

    /// The manager's offsets, read at every entry without the state's lock.
    pub(super) static TABLE: OnceLock<&'static SettingsManager> = OnceLock::new();
    /// Updates entered, and times the update's condition was asked.
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static ASKED: AtomicU64 = AtomicU64::new(0);
    /// Of them, with the pending flag set and with the restart flag set at
    /// entry, whether or not a change of ours waited.
    static PENDING: AtomicU64 = AtomicU64::new(0);
    static RESTART: AtomicU64 = AtomicU64::new(0);
    /// Of them, with a change of ours waiting, and of those held by a flag.
    static WAITING: AtomicU64 = AtomicU64::new(0);
    static HELD: AtomicU64 = AtomicU64::new(0);
    /// Sets of ours given, and of those the title took as no change.
    static GIVEN: AtomicU64 = AtomicU64::new(0);
    static UNCHANGED: AtomicU64 = AtomicU64::new(0);

    /// At the update's entry.
    ///
    /// # Safety
    /// As [`super::updating`].
    pub(super) unsafe fn entered(manager: usize) {
        CALLS.fetch_add(1, Relaxed);
        let Some(m) = TABLE.get() else { return };
        // SAFETY: the manager's flag bytes (the caller; offsets of the table).
        let (pending, restart) = unsafe {
            (
                ((manager + m.pending_flag_at) as *const u8).read() != 0,
                ((manager + m.restart_flag_at) as *const u8).read() != 0,
            )
        };
        PENDING.fetch_add(u64::from(pending), Relaxed);
        RESTART.fetch_add(u64::from(restart), Relaxed);
    }

    pub(super) fn asked() {
        ASKED.fetch_add(1, Relaxed);
    }

    pub(super) fn waiting() {
        WAITING.fetch_add(1, Relaxed);
    }

    pub(super) fn held() {
        HELD.fetch_add(1, Relaxed);
    }

    pub(super) fn given(changed: bool) {
        GIVEN.fetch_add(1, Relaxed);
        UNCHANGED.fetch_add(u64::from(!changed), Relaxed);
    }

    /// The report's line: when the update ran or a change of ours waits.
    pub(super) fn report() {
        let take = |c: &AtomicU64| c.swap(0, Relaxed);
        let (calls, asked) = (take(&CALLS), take(&ASKED));
        let (pending, restart) = (take(&PENDING), take(&RESTART));
        let (waiting, held) = (take(&WAITING), take(&HELD));
        let (given, unchanged) = (take(&GIVEN), take(&UNCHANGED));
        let queued = super::QUEUED.load(Relaxed);
        if calls == 0 && given == 0 && !queued {
            return;
        }
        tracing::debug!(
            "settings manager's update since the last report: {calls} calls, at entry the pending flag set in \
             {pending} and the restart flag in {restart}; its condition asked {asked} times, {waiting} with a \
             change of ours waiting, {held} of them held by a flag; {given} sets given ({unchanged} taken as no \
             change); a change of ours waiting now: {}",
            if queued { "yes" } else { "no" }
        );
    }
}

/// Reads a field of a settings block.
///
/// # Safety
/// `block` must be a settings block of [`BLOCK_SIZE`] bytes.
unsafe fn read(block: *const u8, at: usize, kind: Kind) -> f64 {
    // SAFETY: inside the block, by the caller and the table.
    unsafe {
        let p = block.add(at);
        match kind {
            Kind::Bool => f64::from(p.read()),
            Kind::U32 => f64::from(p.cast::<u32>().read_unaligned()),
            Kind::I32 => f64::from(p.cast::<i32>().read_unaligned()),
            Kind::F32 => f64::from(p.cast::<f32>().read_unaligned()),
        }
    }
}

/// Writes a field of a settings block.
///
/// # Safety
/// As [`read`], and the block writable.
unsafe fn write(block: *mut u8, at: usize, kind: Kind, v: f64) {
    // SAFETY: inside the block, by the caller and the table.
    unsafe {
        let p = block.add(at);
        match kind {
            Kind::Bool => p.write(u8::from(v != 0.0)),
            Kind::U32 => p.cast::<u32>().write_unaligned(v as u32),
            Kind::I32 => p.cast::<i32>().write_unaligned(v as i32),
            Kind::F32 => p.cast::<f32>().write_unaligned(v as f32),
        }
    }
}

/// The value an option has in a settings block; `None` for one of the
/// layer's own options.
///
/// # Safety
/// As [`read`].
unsafe fn get(block: *const u8, target: Target) -> Option<f64> {
    // SAFETY: the caller's block; the offsets lie inside it (the table).
    unsafe {
        match target {
            Target::Field { at, kind } => Some(read(block, at, kind)),
            Target::OutputSize { width_at, height_at } => Some(size(
                read(block, width_at, Kind::U32) as u32,
                read(block, height_at, Kind::U32) as u32,
            )),
            Target::UpscalerScale
            | Target::Reflex
            | Target::Upscaler
            | Target::Sharpening
            | Target::HudPlacement
            | Target::HudScale
            | Target::Exposure
            | Target::FrameGeneration
            | Target::FrameGenerator
            | Target::TextureDetail
            | Target::NvapiCvv
            | Target::FirstPerson
            | Target::FirstPersonAim
            | Target::FirstPersonCycle
             | Target::FirstPersonFov(_)
            | Target::VehicleDriveCam
            | Target::PhoneFocus
            | Target::VehicleExposure
            | Target::Language => None,
        }
    }
}

/// Puts an option's value into a settings block; nothing for one of the
/// layer's own options.
///
/// # Safety
/// As [`write`].
unsafe fn put(block: *mut u8, target: Target, v: f64) {
    // SAFETY: the caller's block; the offsets lie inside it (the table).
    unsafe {
        match target {
            Target::Field { at, kind } => write(block, at, kind, v),
            Target::OutputSize { width_at, height_at } => {
                let (w, h) = size_of(v);
                write(block, width_at, Kind::U32, f64::from(w));
                write(block, height_at, Kind::U32, f64::from(h));
                // When rendering below 4K (e.g. 2560x1440 or 1920x1080 on Series X), enable
                // the title's legacy 4K UI layout flag (+0x638) and size (+0x63C/+0x640) so
                // HUD/menus scale properly and match the patched UI memory pool (Issues #7, #14).
                if (w, h) != (3840, 2160) {
                    write(block, 0x638, Kind::Bool, 1.0);
                    let active = if larp_gpu::hud_layout::virtual_hud() {
                        larp_gpu::hud_layout::active_virtual_size()
                    } else {
                        None
                    };
                    let legacy = legacy_ui_size(active);
                    write(block, 0x63C, Kind::U32, f64::from(legacy.0));
                    write(block, 0x640, Kind::U32, f64::from(legacy.1));
                }
            }
            Target::UpscalerScale
            | Target::Reflex
            | Target::Upscaler
            | Target::Sharpening
            | Target::HudPlacement
            | Target::HudScale
            | Target::Exposure
            | Target::FrameGeneration
            | Target::FrameGenerator
            | Target::TextureDetail
            | Target::NvapiCvv
            | Target::FirstPerson
            | Target::FirstPersonAim
            | Target::FirstPersonCycle
             | Target::FirstPersonFov(_)
            | Target::VehicleDriveCam
            | Target::PhoneFocus
            | Target::VehicleExposure
            | Target::Language => {}
        }
    }
}

/// The render scale's choice of value `value` as a fraction (its text,
/// `2/3`), if one is set: `None` leaves the title's own two thirds.
fn render_scale(def: &Setting, value: Option<f64>) -> Option<(u32, u32)> {
    let v = value?;
    let text = def.choices.iter().find(|c| (c.value - v).abs() < 1e-4)?.text;
    let (n, d) = text.split_once('/')?;
    Some((n.trim().parse().ok()?, d.trim().parse().ok()?))
}

/// `LARP_RENDER_SCALE`, the title's own upscaler's render size as a part
/// of the output: `1/1`, `2/3`, or a decimal (`0.5`). Unset leaves the
/// title's own two thirds.
fn env_render_scale() -> Option<(u32, u32)> {
    let text = std::env::var("LARP_RENDER_SCALE").ok()?;
    let t = text.trim();
    if let Some((n, d)) = t.split_once('/') {
        let n: u32 = n.trim().parse().ok()?;
        let d: u32 = d.trim().parse().ok()?;
        return (n > 0 && d > 0 && n <= d).then_some((n, d));
    }
    let v: f64 = t.parse().ok()?;
    if !(v > 0.0 && v <= 1.0) {
        return None;
    }
    let den = 1000u32;
    let num = (v * f64::from(den)).round() as u32;
    let g = gcd(num, den);
    Some((num / g, den / g))
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    a.max(1)
}

/// Asks the title's own upscaler for the render scale the environment or
/// the settings set, or its own two thirds when neither does.
fn ask_render_scale(o: &Opt) {
    larp_gpu::dlss::ask_own_scale(env_render_scale().or_else(|| render_scale(o.def, o.written())));
}

/// At the entry of `frame_settings_mgr_apply(manager, block, flag)`: our
/// values into `block`, which the title is about to make current; the
/// title's own values read from it first where ours are not in it.
///
/// # Safety
/// `block` must be the title's settings block, [`BLOCK_SIZE`] bytes,
/// writable, and not read by another thread meanwhile.
pub unsafe fn applying(block: *mut u8) {
    let mut guard = state();
    let Some(s) = guard.as_mut() else { return };
    let first = !s.applied;
    s.applied = true;
    let extreme_tune = matches!(
        std::env::var("LARP_EXTREME_TUNE").as_deref(),
        Ok("1" | "on" | "true" | "yes")
    );
    let alpha_trans_low = matches!(
        std::env::var("LARP_ALPHA_TRANS_LOW").as_deref(),
        Ok("1" | "on" | "true" | "yes")
    );
    let vol_raymarch_low = matches!(
        std::env::var("LARP_VOL_RAYMARCH_LOW").as_deref(),
        Ok("1" | "on" | "true" | "yes")
    );
    let mut ours = Vec::new();
    for o in &mut s.opts {
        let eff_written = if extreme_tune && o.def.key == "object_detail_distance" {
            Some(0.60)
        } else if alpha_trans_low && o.def.key == "alpha_transmission" {
            Some(0.0)
        } else {
            o.written()
        };
        if o.def.key == "object_detail_distance" {
            lod_want(eff_written);
        }
        if o.def.key == "scaling_mode" {
            ask_render_scale(o);
        }
        // SAFETY: the caller's block.
        let Some(was) = (unsafe { get(block, o.def.target) }) else {
            continue;
        };
        match eff_written {
            None => o.title = Some(was),
            Some(v) => {
                if first {
                    o.title = Some(was);
                }
                // SAFETY: as above, and writable (the caller).
                unsafe { put(block, o.def.target, v) };
                if first {
                    ours.push(format!(
                        "{} {} (the title's {})",
                        o.def.key,
                        o.number(v),
                        o.number(was)
                    ));
                }
                if o.def.env == Some("LARP_FRAME_RATE") && o.env.is_some() && was != v {
                    println!(
                        "frame rate     the title's settings held a cap of {was} frames a second: made {v} (LARP_FRAME_RATE)"
                    );
                }
            }
        }
    }
    // Read unexposed `+0x5E4` (volumetrics raymarch tier) before any opt-in override.
    // SAFETY: `block` is `BLOCK_SIZE` (`0x6F8`) bytes valid and readable.
    let v_5e4_orig = unsafe { (block.add(0x5E4) as *const u32).read_unaligned() };
    if vol_raymarch_low && (1..=3).contains(&v_5e4_orig) {
        // Opt-in `LARP_VOL_RAYMARCH_LOW=1` (default OFF): lower unexposed `+0x5E4` from Series S
        // Tier 1 (`step=0.01`) to Tier 0 (`step=0.02`, 2x coarser raymarch while keeping all
        // volumetric enable flags ON; separate from banned `volumetrics_quality` `+0x4D8`).
        // SAFETY: `block` is `BLOCK_SIZE` (`0x6F8`) bytes valid and writable.
        unsafe { (block.add(0x5E4) as *mut u32).write_unaligned(0u32) };
        tracing::info!(
            was = v_5e4_orig,
            now = 0u32,
            "settings: vol_raymarch_5e4 lowered to 0 (LARP_VOL_RAYMARCH_LOW=1)"
        );
    }
    if first {
        // Diagnostic probe of unexposed Series S runtime defaults (`+0x5E4` volumetrics raymarch,
        // `+0x5BC` tiled atlas, `+0x4B0`) for future zero-visual-loss tuning.
        // SAFETY: `block` is `BLOCK_SIZE` (`0x6F8`) bytes valid and readable.
        let (v_5bc, v_4b0) = unsafe {
            (
                (block.add(0x5BC) as *const u32).read_unaligned(),
                (block.add(0x4B0) as *const u32).read_unaligned(),
            )
        };
        tracing::info!(
            vol_raymarch_5e4 = v_5e4_orig,
            tiled_atlas_5bc = v_5bc,
            unexposed_4b0 = v_4b0,
            extreme_tune,
            alpha_trans_low,
            vol_raymarch_low,
            "settings: unexposed Series S runtime defaults"
        );
        println!(
            "settings       the title's first settings apply: {}",
            if ours.is_empty() {
                "nothing of ours in it".to_owned()
            } else {
                format!("ours put in: {}", ours.join(", "))
            }
        );
    }
}

/// At the entry of `frame_settings_mgr_update(manager)`, in a diagnostics
/// build: counted.
///
/// # Safety
/// `manager` must be the title's settings manager.
#[cfg(feature = "diagnostics")]
pub unsafe fn updating(manager: usize) {
    // SAFETY: the caller's.
    unsafe { count::entered(manager) };
}

/// At the entry of `frame_settings_mgr_needs_update(manager)`: a change
/// waiting to take effect in this run goes to the manager's set in a copy
/// of its current block, unless the manager holds a pending or a
/// restart-pending block of its own (then at a later frame).
///
/// The place is the title's: the manager's update is a node of a job
/// graph the title begins every frame, and this function is the node's
/// condition. With the settings file idle and nothing pending it answers
/// no and the update is not entered, which is every frame of the world;
/// the update itself is no place to hand a change over. The condition is
/// asked every frame, after the frame before's run of the graph was waited
/// for and before this one's update can be queued, so the set races with
/// no update, and its answer then has the pending flag the set raised:
/// the update commits the change in the same frame. A change of the
/// restart list needs no update (`larp_game::settings::When::Reset`).
///
/// The frame's ask is also where the world LOD scale is held
/// ([`lod_scale_once`]): before any return, so a frame that hands nothing
/// over still corrects the scale the title's LOD start-up or its
/// subsystem init has replaced.
///
/// # Safety
/// `manager` must be the title's settings manager, at the entry of its
/// update's condition.
pub unsafe fn asking(manager: usize) {
    lod_scale_once();
    #[cfg(feature = "diagnostics")]
    count::asked();
    if !QUEUED.load(Ordering::Acquire) {
        return;
    }
    #[cfg(feature = "diagnostics")]
    count::waiting();
    let mut guard = state();
    let Some(s) = guard.as_mut() else { return };
    let Some(m) = s.manager else { return };
    // SAFETY: the manager's flag bytes (the caller; offsets of the table).
    let busy = unsafe {
        ((manager + m.pending_flag_at) as *const u8).read() != 0
            || ((manager + m.restart_flag_at) as *const u8).read() != 0
    };
    if busy {
        #[cfg(feature = "diagnostics")]
        count::held();
        return;
    }
    // Aligned as the title's own blocks; a copy the title only reads.
    let mut copy = vec![0u128; BLOCK_SIZE.div_ceil(16)];
    let block = copy.as_mut_ptr().cast::<u8>();
    // SAFETY: the manager's current block, BLOCK_SIZE bytes; written only
    // on this thread (by the apply).
    unsafe {
        std::ptr::copy_nonoverlapping((manager + m.current_at) as *const u8, block, BLOCK_SIZE)
    };
    let mut given = Vec::new();
    for o in &mut s.opts {
        let Some(pick) = o.queued.take() else {
            continue;
        };
        o.running = pick;
        if o.def.key == "scaling_mode" {
            ask_render_scale(o);
        }
        if o.def.target.in_block()
            && let Some(v) = pick.map(|i| o.def.choices[i].value).or_else(|| o.def.layer_choice().map(|c| c.value)).or(o.title)
        {
            // SAFETY: our copy, BLOCK_SIZE bytes.
            unsafe { put(block, o.def.target, v) };
            given.push(format!("{}={}", o.def.key, o.number(v)));
        }
    }
    QUEUED.store(false, Ordering::Release);
    drop(guard);
    if given.is_empty() {
        return;
    }
    // SAFETY: the manager's vtable and its set slot (the table); the set
    // reads the copy (frame_settings_copy into its pending block) and does
    // not keep it.
    let changed = unsafe {
        let vtable = *(manager as *const usize);
        let set: extern "system" fn(usize, usize) -> u8 =
            std::mem::transmute(*((vtable + m.set_slot) as *const usize));
        set(manager, block as usize)
    };
    #[cfg(feature = "diagnostics")]
    count::given(changed & 1 != 0);
    println!(
        "settings       given at once to the title's settings manager ({}): {}{}",
        thread(),
        given.join(", "),
        if changed & 1 != 0 {
            ""
        } else {
            "; it took no change"
        }
    );
    drop(copy);
}

/// Resolves the legacy UI surface size (`+0x63C/+0x640`) for sub-4K outputs.
/// Only uses a virtual HUD layout when `ultrawide_output` actually installed one;
/// standard sub-4K Series X/S outputs (`2560x1440`, `1920x1080`, `1664x936`, `1280x720`)
/// use `(3840, 2160)` to match the patched UI memory pool.
fn legacy_ui_size(active_virtual: Option<(u32, u32)>) -> (u32, u32) {
    active_virtual.unwrap_or((3840, 2160))
}

/// The calling thread, for the log.
fn thread() -> String {
    // SAFETY: a plain query.
    let id = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
    format!("thread {id}")
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::Ordering;

    use larp_game::settings::{BLOCK_SIZE, SETTINGS, Setting, Target, size_of};

    use super::{
        Opt, Pick, State, applying, env, file, get, legacy_ui_size, lod_hold, lod_say, menu,
        parse, put, state,
    };

    #[test]
    fn output_size_parses_exact_and_shorthand_presets() {
        let res = SETTINGS
            .iter()
            .find(|s| matches!(s.target, Target::OutputSize { .. }))
            .expect("resolution setting exists");
        let parsed_dims = |raw: &str| {
            parse(res, raw)
                .flatten()
                .map(|idx| size_of(res.choices[idx].value))
        };
        assert_eq!(parsed_dims("2560x1440"), Some((2560, 1440)));
        assert_eq!(parsed_dims("1440p"), Some((2560, 1440)));
        assert_eq!(parsed_dims("1080P"), Some((1920, 1080)));
        assert_eq!(parsed_dims("936p"), Some((1664, 936)));
        assert_eq!(parsed_dims("720p"), Some((1280, 720)));
        assert_eq!(parsed_dims("4k"), Some((3840, 2160)));
        assert_eq!(parsed_dims("2160p"), Some((3840, 2160)));
        assert_eq!(parse(res, "default"), Some(None));
        assert_eq!(parse(res, "800x600"), None);
    }

    #[test]
    fn legacy_ui_size_only_uses_active_virtual_hud() {
        assert_eq!(legacy_ui_size(None), (3840, 2160));
        assert_eq!(legacy_ui_size(Some((5160, 2160))), (5160, 2160));
    }

    /// The hold writes only when the title's value differs from what was
    /// asked for: a correction says its line once, an equal value and a run
    /// with nothing asked for are silent, and the log stops at sixteen.
    #[test]
    fn the_lod_hold_corrects_only_a_differing_value_and_says_it_sixteen_times() {
        let mut cell = 1.0f32.to_bits();
        let at = std::ptr::addr_of_mut!(cell) as usize;
        let read = || unsafe { (at as *const u32).read_volatile() };
        // The title's LOD start-up stored 1.0: the asked 2.0 goes back, once.
        assert_eq!(lod_hold(2.0f32.to_bits(), at), Some(1.0f32.to_bits()));
        assert_eq!(f32::from_bits(read()), 2.0);
        // Already the asked value: nothing written, nothing said.
        assert_eq!(lod_hold(2.0f32.to_bits(), at), None);
        // Nothing asked for: the title's own value stays as it is.
        assert_eq!(lod_hold(0, at), None);
        assert_eq!(f32::from_bits(read()), 2.0);
        // No global installed yet: nothing.
        assert_eq!(lod_hold(2.0f32.to_bits(), 0), None);
        let said = std::sync::atomic::AtomicU8::new(0);
        for i in 0..16 {
            assert!(lod_say(&said), "line {i}");
        }
        assert_eq!(said.load(Ordering::Relaxed), 16);
        assert!(!lod_say(&said), "sixteen lines a run");
        assert_eq!(said.load(Ordering::Relaxed), 16);
    }

    /// The title's first [`applying`] of a block holding its own `taa`:
    /// with `taa` at default the block keeps the title's value (nothing of
    /// ours goes in); an explicit 0, 1 or 2 is written over it. Either way
    /// the title's value is read first. The only test of this module that
    /// sets [`super::STATE`].
    #[test]
    fn taa_at_default_leaves_the_titles_value_untouched() {
        let taa = SETTINGS
            .iter()
            .find(|s| s.key == "taa")
            .expect("setting exists");
        let values: Vec<f64> = taa.choices.iter().map(|c| c.value).collect();
        assert_eq!(values, [0.0, 1.0, 2.0]);
        // Non-zero title value (`1` or `2` depending on profile).
        const TITLE: f64 = 2.0;
        // With `taa` at `pick`: the block's `taa` after the apply, and the
        // title's value as read.
        let apply = |pick: Pick| {
            *state() = Some(State {
                path: PathBuf::new(),
                file: file::File::parse(""),
                opts: vec![Opt {
                    def: taa,
                    wanted: pick,
                    running: pick,
                    queued: None,
                    title: None,
                    env: None,
                }],
                menu: menu::Menu::default(),
                manager: None,
                live: false,
                applied: false,
            });
            let mut copy = vec![0u128; BLOCK_SIZE.div_ceil(16)];
            let block = copy.as_mut_ptr().cast::<u8>();
            // SAFETY: our copy, BLOCK_SIZE bytes, on this thread only.
            let after = unsafe {
                put(block, taa.target, TITLE);
                applying(block);
                get(block, taa.target)
            };
            let title = state().take().and_then(|s| s.opts[0].title);
            (after, title)
        };
        assert_eq!(apply(None), (Some(TITLE), Some(TITLE)));
        for (i, c) in taa.choices.iter().enumerate() {
            assert_eq!(apply(Some(i)), (Some(c.value), Some(TITLE)), "taa {}", c.text);
        }
    }

    #[test]
    fn grass_left_at_default_is_the_layers_and_a_chosen_value_stays() {
        let def = SETTINGS.iter().find(|s| s.key == "grass_lod").expect("setting exists");
        let opt = |pick: Pick| Opt { def, wanted: pick, running: pick, queued: None, title: Some(0.8), env: None };
        assert_eq!(opt(parse(def, "default").unwrap()).written(), Some(0.25));
        for (i, c) in def.choices.iter().enumerate() {
            assert_eq!(opt(parse(def, c.text).unwrap()).written(), Some(c.value), "{i}");
        }
        assert!(parse(def, "0.8").flatten().is_some() && parse(def, "1").flatten().is_some(), "the title's own values");
        assert_eq!(SETTINGS.iter().filter(|s| s.layer_choice().is_some()).count(), 2);
    }

    #[test]
    fn texture_distance_left_at_default_is_the_layers_and_a_chosen_value_stays() {
        let def = SETTINGS.iter().find(|s| s.key == "texture_distance_all").expect("setting exists");
        // As read from a file, under the key's old name too.
        let read = |text: &str| -> Opt {
            let file = file::File::parse(text);
            let pick = file.entries().find(|e| e.key == def.key).map_or(None, |e| parse(def, e.value).expect("a value it takes"));
            Opt { def, wanted: pick, running: pick, queued: None, title: Some(1.0), env: None }
        };
        for text in ["[untested]\n", "[untested]\ntexture_distance_all = default\n", "[untested]\ntex_lod_scale_global = default\n"] {
            let opt = read(text);
            assert_eq!((opt.written(), opt.text(opt.wanted)), (Some(0.25), "default (0.25)".to_owned()), "{text}");
        }
        for c in def.choices {
            for key in ["texture_distance_all", "tex_lod_scale_global"] {
                let opt = read(&format!("[untested]\n{key} = {}\n", c.text));
                assert_eq!((opt.written(), opt.text(opt.wanted)), (Some(c.value), c.text.to_owned()), "{key}");
            }
        }
        assert!(parse(def, "1").flatten().is_some(), "the title's own value");
    }

    /// Texture detail and the vehicle camera, left alone: what this layer does, what the menus
    /// call the default and what a reset goes back to are one; a choice is kept, the old
    /// default chosen by name included.
    #[test]
    fn the_new_defaults_are_the_ones_shown_and_a_choice_stays() {
        use super::{ours, texture_levels, vehicle_camera};
        let run = |key: &str, line: Option<&str>| -> (f64, String, bool) {
            let def = SETTINGS.iter().find(|s| s.key == key).expect("setting exists");
            // A file without the option, as an older version left it, or with its line.
            let file = file::File::parse(&line.map_or("[picture]\n".to_owned(), |v| format!("[picture]\n{key} = {v}\n")));
            let pick = file.entries().find(|e| e.key == key).map_or(None, |e| parse(def, e.value).expect("a value it takes"));
            let opt = Opt { def, wanted: pick, running: pick, queued: None, title: None, env: None };
            let does = match def.target {
                Target::TextureDetail => f64::from(texture_levels(opt.written())),
                Target::VehicleDriveCam => f64::from(u8::from(vehicle_camera(opt.written()))),
                _ => unreachable!(),
            };
            (does, opt.text(pick), pick.is_none())
        };
        for (key, default, others) in [
            ("texture_detail", (2.0, "2 levels down"), &[("full", 0.0), ("1 level down", 1.0), ("2 levels down", 2.0)][..]),
            ("vehicle_drivecam", (1.0, "on"), &[("off", 0.0), ("on", 1.0)][..]),
        ] {
            let left = (default.0, format!("default ({})", default.1), true);
            assert_eq!(run(key, None), left, "{key}: no line");
            assert_eq!(run(key, Some("default")), left, "{key}: a line as the file is first written");
            for &(text, does) in others {
                assert_eq!(run(key, Some(text)), (does, text.to_owned(), false), "{key} = {text}");
            }
            let def = SETTINGS.iter().find(|s| s.key == key).unwrap();
            let named = def.choices.iter().find(|c| Some(c.text) == def.layer_default()).expect("the default is one of the choices");
            assert_eq!(named.value, default.0, "{key}: the default named is the one used");
        }
        // Up to the renderer.
        ours(Target::TextureDetail, None);
        assert_eq!(larp_gpu::cardmem::texture_drop(), 2);
        ours(Target::TextureDetail, Some(0.0));
        assert_eq!(larp_gpu::cardmem::texture_drop(), 0);
    }

    /// `upscaler_mode` read from a variable of its own, so no other test
    /// or the user's environment can race it.
    fn scale_from_env(value: &str) -> Option<(String, f64)> {
        const VAR: &str = "LARP_TEST_663_UPSCALER_SCALE";
        let def = SETTINGS
            .iter()
            .find(|s| s.target == Target::UpscalerScale)
            .unwrap();
        let s = Setting {
            env: Some(VAR),
            ..*def
        };
        // SAFETY: only this test reads or writes this variable.
        unsafe { std::env::set_var(VAR, value) };
        let got = env(&s);
        // SAFETY: as above.
        unsafe { std::env::remove_var(VAR) };
        got
    }

    #[test]
    fn upscaler_scale_env_takes_the_choice_names() {
        assert_eq!(
            scale_from_env("quality"),
            Some(("quality".to_owned(), 2.0 / 3.0))
        );
        assert_eq!(
            scale_from_env(" Ultra Performance "),
            Some(("Ultra Performance".to_owned(), 1.0 / 3.0))
        );
        assert_eq!(scale_from_env("NATIVE"), Some(("NATIVE".to_owned(), 1.0)));
        // A number still works, in range only.
        assert_eq!(scale_from_env("0.75"), Some(("0.75".to_owned(), 0.75)));
        assert_eq!(scale_from_env("0.2"), None);
        assert_eq!(scale_from_env("junk"), None);
    }
}

/// Where the vehicle camera keeps `fp-drivecam.ini` and its log: the data folder
/// (`LARP_DATA_DIR`), else beside the exe.
fn drivecam_dir() -> std::path::PathBuf {
    std::env::var_os("LARP_DATA_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::current_exe().ok().and_then(|p| p.parent().map(std::path::Path::to_path_buf)))
        .unwrap_or_else(|| std::path::PathBuf::from("."))
}
