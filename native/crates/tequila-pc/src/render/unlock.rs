//! What a player has to make NVIDIA's libraries do more on a card than they offer for it, as Tequila loads it (`crates/larp-gpu/src/streamline.rs`,
//! GPL-3.0-or-later). None of it comes with this program.
//!
//! - `LARP_MFG_UNLOCKER`, the path of a library (the launcher's option): loaded before anything of NVIDIA's. DLSS then makes up to three pictures to a
//!   frame whatever it says of the card, unless `LARP_MFG_STREAMLINE_MOST=1`.
//! - `LARP_DLSS_INT8`, `LARP_DLSS_INT8_DIR`, `LARP_DLSS_INT8_FG`: the package with models in whole numbers for an RTX 20 or 30.
//!
//! Tequila also passes over a check in the loaded `nvngx_dlssg.dll` on an RTX 40 by itself (`framewarp/mfg.rs`), after which Streamline still offers
//! such a card one picture to a frame. Tried here on an RTX 4080, the library then makes the same picture, the one half way, three times: that is left out.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::*};

use super::generate::MOST;

/// The player's own library is there.
static UNLOCKER: AtomicBool = AtomicBool::new(false);
/// The package with models in whole numbers is there, and makes pictures too.
static INT8_MAKES: AtomicBool = AtomicBool::new(false);

pub(super) fn loaded() -> bool {
    UNLOCKER.load(Relaxed)
}

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
}

/// The library `LARP_MFG_UNLOCKER` names. (A switch's word is none: there is nothing of ours to switch.)
fn unlocker(value: Option<String>) -> Option<PathBuf> {
    value.filter(|v| !["auto", "0", "1", "false", "true", "off", "on"].contains(&v.to_ascii_lowercase().as_str())).map(PathBuf::from)
}

/// The two modes of the package (DLSS's and Ray Reconstruction's) for one of the option's.
fn int8_modes(value: &str) -> Option<[&'static str; 2]> {
    Some(match value.to_ascii_lowercase().as_str() {
        "auto-precision" | "auto-int8" => ["Auto-INT8", "Mixed"],
        "auto-performance" | "auto-perf" => ["Auto-PERF", "Performance"],
        "m-int8" | "preset-m-precision" => ["M-INT8", "Mixed"],
        "m-perf" | "preset-m-performance" => ["M-PERF", "Performance"],
        "l-int8" | "preset-l-precision" => ["L-INT8", "Mixed"],
        "l-perf" | "preset-l-performance" => ["L-PERF", "Performance"],
        _ => return None,
    })
}

/// Whether the package makes the pictures between two as well. It and an unlocker do not bear each other, so it does where both are asked for;
/// `LARP_DLSS_INT8_FG` says otherwise.
fn int8_makes() -> bool {
    match var("LARP_DLSS_INT8_FG").as_deref() {
        Some("1") => true,
        Some("0") => false,
        _ => unlocker(var("LARP_MFG_UNLOCKER")).is_some(),
    }
}

/// The package reads this when it is loaded.
fn int8_ini([dlss, rays]: [&str; 2], makes: bool) -> String {
    format!(
        "; Written by amertune from LARP_DLSS_INT8\n[General]\nEnabled={}\n\n[SuperResolution]\nMode={dlss}\n\n[RayReconstruction]\nMode={rays}\n\n\
         [Logging]\nLevel=2\nDirectory=dlssg_sm86\\logs\n",
        u8::from(makes)
    )
}

/// Loads a library the player names, for good.
fn load(path: &Path) -> Result<PathBuf, String> {
    use std::os::windows::ffi::OsStrExt;
    let path = std::path::absolute(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: a whole path with an end, of a library the player asked for by name.
    let library = unsafe { windows_sys::Win32::System::LibraryLoader::LoadLibraryW(name.as_ptr()) };
    if library.is_null() { Err(format!("{}: {}", path.display(), std::io::Error::last_os_error())) } else { Ok(path) }
}

fn load_int8(modes: [&str; 2]) -> Result<PathBuf, String> {
    let beside = || crate::mods::beside("dlss-int8").ok_or("the program's folder is not known".to_owned());
    let folder = var("LARP_DLSS_INT8_DIR").map_or_else(beside, |f| Ok(f.into()))?;
    let library = folder.join("dlssg_sm86.dll");
    if let Some(missing) = [library.clone(), folder.join(r"dlssg_sm86\backend\sm86_backend.dll")].iter().find(|f| !f.is_file()) {
        return Err(format!("there is no {} (LARP_DLSS_INT8_DIR names the package's folder)", missing.display()));
    }
    let ini = folder.join("dlssg_sm86.ini");
    std::fs::write(&ini, int8_ini(modes, int8_makes())).map_err(|e| format!("{}: {e}", ini.display()))?;
    load(&library)
}

/// The unlocker's own settings, beside the program that runs.
const UNLOCKER_SETTINGS: &str = "RTX40MFG-UI.ini";

/// What is said there in a new file. At its first start in a folder the panel opens by itself over the profiles and keeps the keyboard, so Enter does
/// nothing; it writes here that it did.
const GREETED: &str = "[Overlay]\r\nToggleKey=45\r\nFirstLaunchMenuShown=1\r\n";
/// Insert, by its virtual key. The unlocker's own is Backspace, which goes back in the game's menus.
const TOGGLE: &str = "ToggleKey=45";

/// `text` with a key for the panel, where it says none. None: it says one, or cannot be told.
fn with_a_key(text: &str) -> Option<String> {
    let says = |line: &str| line.split_once('=').is_some_and(|(name, _)| name.trim().eq_ignore_ascii_case("ToggleKey"));
    if text.lines().any(says) {
        return None;
    }
    let eol = if text.contains("\r\n") || !text.contains('\n') { "\r\n" } else { "\n" };
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        at += line.len();
        if line.trim_start_matches('\u{FEFF}').trim().eq_ignore_ascii_case("[Overlay]") {
            let before = if line.ends_with('\n') { "" } else { eol };
            return Some(format!("{}{before}{TOGGLE}{eol}{}", &text[..at], &text[at..]));
        }
    }
    let before = if text.is_empty() || text.ends_with('\n') { "" } else { eol };
    Some(format!("{text}{before}[Overlay]{eol}{TOGGLE}{eol}"))
}

/// Says before the unlocker looks that its panel stays closed until it is asked for, and that Insert opens it. Every line that is there stays, a key
/// the player chose above all. True: something was written. (As amertune's classic version, `apps/larp/src/mods.rs`.)
fn greeted(dir: &Path) -> std::io::Result<bool> {
    use std::io::Write;
    let path = dir.join(UNLOCKER_SETTINGS);
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(mut file) => return file.write_all(GREETED.as_bytes()).map(|()| true),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    // (One that is no text of ours to read is an error, and stays.)
    let Some(text) = with_a_key(&std::fs::read_to_string(&path)?) else { return Ok(false) };
    let new = path.with_extension("ini.new");
    std::fs::write(&new, text)?;
    std::fs::rename(&new, &path).map(|()| true)
}

/// Loads what the player asks for. To be called before there is a device on a card of NVIDIA's, once.
pub(super) fn before_the_device() {
    let int8 = var("LARP_DLSS_INT8").filter(|v| !v.eq_ignore_ascii_case("off"));
    let modes = int8.as_deref().and_then(int8_modes);
    if let Some(path) = unlocker(var("LARP_MFG_UNLOCKER")) {
        if modes.is_some() && int8_makes() {
            tracing::info!("MFG Unlocker: not loaded: the DLSS INT8 package makes the pictures (LARP_DLSS_INT8_FG)");
        } else {
            let folder = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.to_owned()));
            match folder.map(|folder| greeted(&folder)) {
                Some(Ok(true)) => tracing::info!("MFG Unlocker: its panel stays closed until Insert is pressed ({UNLOCKER_SETTINGS})"),
                Some(Err(why)) => tracing::warn!("MFG Unlocker: its panel may open by itself, and with Backspace: {UNLOCKER_SETTINGS}: {why}"),
                _ => {}
            }
            match load(&path) {
                Ok(path) => {
                    UNLOCKER.store(true, Relaxed);
                    tracing::info!("MFG Unlocker: loaded ({})", path.display());
                }
                Err(why) => tracing::warn!("MFG Unlocker: not loaded: {why}"),
            }
        }
    }
    match (int8, modes) {
        (None, _) => {}
        (Some(value), None) => tracing::warn!("DLSS INT8: LARP_DLSS_INT8 has no mode {value:?}"),
        (Some(value), Some(modes)) => match load_int8(modes) {
            Ok(path) => {
                INT8_MAKES.store(int8_makes(), Relaxed);
                tracing::info!("DLSS INT8: loaded ({}), {value}: {modes:?}, frame generation {}", path.display(), if int8_makes() { "too" } else { "not" });
            }
            Err(why) => tracing::warn!("DLSS INT8: not loaded: {why}"),
        },
    }
}

/// How many pictures there are to a frame at the most, where the library says `most`.
pub(super) fn most(most: u32) -> u32 {
    let held = var("LARP_MFG_STREAMLINE_MOST").as_deref() == Some("1");
    if UNLOCKER.load(Relaxed) && !held { MOST } else { most }
}

/// Whether pictures beyond what the card is offered, or all of them, are somebody else's work: `each` to a frame.
pub(super) fn at_work(each: u32, offered: u32) -> bool {
    INT8_MAKES.load(Relaxed) || UNLOCKER.load(Relaxed) && each > offered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unlockers_panel_gets_a_key_only_where_it_has_none() {
        let dir = std::env::temp_dir().join(format!("amertune-unlocker-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(UNLOCKER_SETTINGS);
        assert!(greeted(&dir).unwrap());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), GREETED);
        assert!(!greeted(&dir).unwrap(), "once");
        std::fs::write(&file, "[Overlay]\r\nFirstLaunchMenuShown=1\r\n").unwrap();
        assert!(greeted(&dir).unwrap());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), GREETED, "a file from before");
        let own = "[Overlay]\r\nToggleKey=135\r\nFirstLaunchMenuShown=0\r\n";
        std::fs::write(&file, own).unwrap();
        assert!(!greeted(&dir).unwrap());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), own, "the player's own is never touched");
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(greeted(&dir).is_err(), "no folder: said, not fatal");
    }

    #[test]
    fn a_key_is_added_and_nothing_else_changes() {
        assert_eq!(with_a_key("[Overlay]\nTogglekey = 8\n"), None, "one the player chose, whatever it is");
        assert_eq!(with_a_key("; mine\n[Other]\nA=1\n[overlay]\nScale=2\n").unwrap(), "; mine\n[Other]\nA=1\n[overlay]\nToggleKey=45\nScale=2\n");
        assert_eq!(with_a_key("[Other]\r\nA=1").unwrap(), "[Other]\r\nA=1\r\n[Overlay]\r\nToggleKey=45\r\n");
        assert_eq!(with_a_key("[Overlay]").unwrap(), "[Overlay]\r\nToggleKey=45\r\n");
        assert_eq!(with_a_key("").unwrap(), "[Overlay]\r\nToggleKey=45\r\n");
    }

    /// Alone in its process, with `LARP_STREAMLINE_DIR` for the folder with NVIDIA's file, and any of the options above.
    #[test]
    #[ignore = "needs a card and a driver that have it, and NVIDIA's files"]
    fn as_many_pictures_as_are_offered_come_at_even_steps() {
        use super::super::{dlss, nvidia_files, testgpu::Gpu};
        before_the_device();
        let gpu = Gpu::get().expect("a card");
        println!("{:?}", dlss::prepare(&gpu.device, &nvidia_files::folders()));
        let offers = super::super::generate::offers();
        println!("unlocker {UNLOCKER:?}, package {INT8_MAKES:?}; {offers:?}");
        bars(&gpu, offers.0.expect("frame generation") as usize);
    }

    /// A white bar goes eighty points to the right each frame: where it is in the pictures between two.
    fn bars(gpu: &super::super::testgpu::Gpu, each: usize) {
        use super::super::dlssg::{Feature, For, Work};
        use super::super::fsrfg::tests::{fill, half, middle_row};
        use super::super::generate::{Copies, Inputs, Lie, tests::*, turn};
        use windows::Win32::Graphics::Dxgi::Common::*;
        let (size, format) = ([1280, 720], DXGI_FORMAT_R8G8B8A8_UNORM);
        let of = |format| super::super::passes::texture(&gpu.device, size, format).unwrap();
        let copies = std::sync::Arc::new(Copies::for_tests(of(DXGI_FORMAT_R32_FLOAT), of(DXGI_FORMAT_R16G16_FLOAT)));
        let mut feature = Err(String::new());
        gpu.run(|l| feature = Feature::new(l, For { size, format, render: size }));
        let feature = feature.expect("a feature");
        let (picture, into) = (of(format), (0..each).map(|_| of(format)).collect::<Vec<_>>());
        for n in 0..6u32 {
            let x = 200 + 80 * n;
            let inside = move |px: u32| (x..x + 80).contains(&px);
            fill(gpu, &picture, format, |px, _| if inside(px) { 0xffff_ffff } else { 0xff00_0000 });
            fill(gpu, &copies.vectors, DXGI_FORMAT_R16G16_FLOAT, |px, _| if inside(px) { half(-80.0) } else { 0 });
            fill(gpu, &copies.depth, DXGI_FORMAT_R32_FLOAT, |px, _| if inside(px) { 0.5f32.to_bits() } else { 0.1f32.to_bits() });
            let (inputs, view) = (Inputs { copies: copies.clone(), said: SAID_LARGE, moves: true, view: None, consumed: Default::default() }, view_at(0.0));
            let work = Work { picture: &picture, into: &into, inputs: &inputs, view: &view, earlier: &view, reset: n == 0, bright: false, field: None };
            let (reads, writes) = ([&picture, &copies.depth, &copies.vectors], into.iter().collect::<Vec<_>>());
            let mut done = Err(String::new());
            // SAFETY: an open list; all live until it has run.
            gpu.run(|l| unsafe {
                turn(l, &reads, Lie::Home, Lie::Read);
                turn(l, &writes, Lie::Home, Lie::Written);
                done = feature.record(l, &work);
                turn(l, &writes, Lie::Written, Lie::Home);
                turn(l, &reads, Lie::Read, Lie::Home);
            });
            done.expect("pictures");
            let at: Vec<Option<usize>> = into.iter().map(|t| { let row = middle_row(gpu, t, format); (0..1280).find(|&px| row[4 * px] > 128) }).collect();
            println!("{n}: the bar is at {x}; in the pictures before that at {at:?}");
            for (i, at) in at.iter().enumerate().filter(|_| n > 1) {
                let meant = (x - 80) as usize + 80 * (i + 1) / (each + 1);
                assert!(at.expect("a bar").abs_diff(meant) <= 6, "picture {i}: {at:?} for {meant}");
            }
        }
    }

    #[test]
    fn the_options_say_what_they_say_in_tequila() {
        assert!([None, Some("auto"), Some("0"), Some("On")].into_iter().all(|v| unlocker(v.map(str::to_owned)).is_none()));
        assert_eq!(unlocker(Some(r"C:\t\mfg\MFGUnlocker.dll".into())), Some(r"C:\t\mfg\MFGUnlocker.dll".into()));
        assert_eq!((int8_modes("Auto-Precision"), int8_modes("preset-l-performance")), (Some(["Auto-INT8", "Mixed"]), Some(["L-PERF", "Performance"])));
        assert_eq!((int8_modes("off"), int8_modes("yes")), (None, None));
        let ini = int8_ini(["M-INT8", "Mixed"], true);
        assert!(ini.contains("[General]\nEnabled=1\n") && ini.contains("[SuperResolution]\nMode=M-INT8\n") && ini.contains("[RayReconstruction]\nMode=Mixed\n"));
    }
}
