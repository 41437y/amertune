//! Save profiles (amertune): five local users, each with their own saves and
//! achievements, kept in `profiles.ini` beside the saves. The first is the user every
//! version before had, so existing saves are its own and nothing moves.
//!
//! The profile is read before the title runs. The title opens its
//! saves long before its title screen but lists and reads them only once play is asked for
//! (measured 2026-12-23), so [`switch`] can change the profile until then ([`settle`]), and
//! never after: one profile's progress must not land in another's folder. The title sees the
//! same user throughout; only the folder differs. A name is only what is shown: folders go by number.
//!
//! The title is still told the gamertag `Player` whatever the profile's name: one of its
//! save containers is called `Player`, and until it is known not to come from the gamertag,
//! another could hide a save.

mod backspace;
mod backup;
pub mod naming;
pub mod picker;
mod pictures;
pub mod screen;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

pub const COUNT: usize = 5;
/// The names before the player gives others.
const NAMES: [&str; COUNT] = ["Cal", "Vicky", "Mattia", "Andy", "Donnie"];
/// The longest name, in characters.
pub const NAME_MAX: usize = 20;
const FIRST_XUID: u64 = 0x0009_0000_0000_0001;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profiles {
    /// From 0.
    pub active: usize,
    pub names: [String; COUNT],
}

impl Default for Profiles {
    fn default() -> Self {
        Profiles { active: 0, names: NAMES.map(str::to_owned) }
    }
}

/// A name as it is kept: one line, no control characters, [`NAME_MAX`] at most; none if
/// nothing is left.
fn clean(name: &str) -> Option<String> {
    let one: String = name.chars().filter(|c| !c.is_control()).collect();
    let cut: String = one.trim().chars().take(NAME_MAX).collect();
    let cut = cut.trim_end();
    (!cut.is_empty()).then(|| cut.to_owned())
}

impl Profiles {
    /// Anything unreadable keeps its default, so a damaged file never hides the first
    /// profile's saves.
    pub fn parse(text: &str) -> Profiles {
        let mut p = Profiles::default();
        for line in text.trim_start_matches('\u{feff}').lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let key = key.trim();
            if key == "active" {
                if let Some(n) = value.trim().parse::<usize>().ok().filter(|n| (1..=COUNT).contains(n)) {
                    p.active = n - 1;
                }
            } else if let Some(n) = key.strip_prefix("name").and_then(|n| n.parse::<usize>().ok())
                && (1..=COUNT).contains(&n)
                && let Some(name) = clean(value)
            {
                p.names[n - 1] = name;
            }
        }
        p
    }

    pub fn text(&self) -> String {
        let mut out = format!("active={}\n", self.active + 1);
        for (i, name) in self.names.iter().enumerate() {
            out.push_str(&format!("name{}={name}\n", i + 1));
        }
        out
    }
}

fn read(file: &Path) -> Profiles {
    std::fs::read_to_string(file).map(|t| Profiles::parse(&t)).unwrap_or_default()
}

static FILE: OnceLock<PathBuf> = OnceLock::new();
/// The profile in use, from 0.
static RUNNING: AtomicUsize = AtomicUsize::new(0);
static WRITE: Mutex<()> = Mutex::new(());

/// Reads the profile of this run; before anything opens saves or achievements. Later calls
/// change nothing.
pub fn bind(file: PathBuf) {
    // `LARP_PROFILES=0`: no profiles, always the first one's saves.
    if std::env::var("LARP_PROFILES").is_ok_and(|v| v.trim() == "0") {
        *SETTLED.lock().unwrap_or_else(|e| e.into_inner()) = true;
        tracing::info!("save profiles: off (LARP_PROFILES=0), the first profile's saves");
        backup::keep(&file.with_file_name("saves"), 0);
        return;
    }
    let p = read(&file);
    let saves = file.with_file_name("saves");
    if FILE.set(file).is_ok() {
        RUNNING.store(p.active, Ordering::Release);
        backup::keep(&saves, p.active);
        tracing::info!(profile = p.active + 1, "save profile of this run");
    }
}

/// The profile in use, from 0; the first until [`bind`].
pub fn running() -> usize {
    RUNNING.load(Ordering::Acquire)
}

/// Whether the title has listed the saves: the profile stays then.
static SETTLED: Mutex<bool> = Mutex::new(false);

/// The title lists the saves of the profile in use.
pub(crate) fn settle() {
    let mut settled = SETTLED.lock().unwrap_or_else(|e| e.into_inner());
    if !*settled {
        *settled = true;
        tracing::info!(profile = running() + 1, "save profile: kept from here on");
    }
}

/// Whether another profile can still be picked in this run.
pub fn can_switch() -> bool {
    !*SETTLED.lock().unwrap_or_else(|e| e.into_inner())
}

/// Makes `profile` the one in use, now and at the next starts; false when it is too late.
pub fn switch(profile: usize) -> bool {
    let settled = SETTLED.lock().unwrap_or_else(|e| e.into_inner());
    if *settled || profile >= COUNT {
        return false;
    }
    // Before the title can write to them.
    if let Some(file) = FILE.get().filter(|_| running() != profile) {
        backup::keep(&file.with_file_name("saves"), profile);
    }
    let old = RUNNING.swap(profile, Ordering::AcqRel);
    if old != profile {
        crate::achievements::bind_title(&crate::runtime::title());
        tracing::info!(from = old + 1, to = profile + 1, "save profile changed");
    }
    drop(settled);
    if let Err(e) = choose(profile) {
        tracing::warn!(%e, "save profile: the choice is not kept for the next start");
    }
    true
}

fn xuid_of(profile: usize) -> u64 {
    FIRST_XUID + profile as u64
}

/// The folder in `saves` of the profile in use.
pub fn user_folder(saves: &Path) -> PathBuf {
    folder_of(saves, running())
}

pub(crate) fn folder_of(saves: &Path, profile: usize) -> PathBuf {
    saves.join(format!("{:016X}", xuid_of(profile)))
}

/// The achievements' file: the first profile's is the one of every version before.
pub fn achievements_name() -> String {
    achievements_name_of(running())
}

fn achievements_name_of(profile: usize) -> String {
    if profile == 0 { "achievements.json".to_owned() } else { format!("achievements-{}.json", profile + 1) }
}

/// The profiles as the file has them now.
pub fn load() -> Profiles {
    FILE.get().map(|f| read(f)).unwrap_or_default()
}

fn change(edit: impl FnOnce(&mut Profiles)) -> std::io::Result<()> {
    let Some(file) = FILE.get() else { return Err(std::io::ErrorKind::NotFound.into()) };
    let _one = WRITE.lock().unwrap_or_else(|e| e.into_inner());
    change_in(file, edit)
}

/// The only file the profiles ever write or replace; saves are never moved, renamed or deleted.
fn change_in(file: &Path, edit: impl FnOnce(&mut Profiles)) -> std::io::Result<()> {
    let mut p = read(file);
    edit(&mut p);
    let new = file.with_extension("ini.new");
    std::fs::write(&new, p.text())?;
    std::fs::rename(&new, file)
}

/// The profile of the next start.
pub fn choose(profile: usize) -> std::io::Result<()> {
    if profile >= COUNT {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    change(|p| p.active = profile)
}

/// Another name for a profile, the first included; an empty one gives its default back.
pub fn rename(profile: usize, name: &str) -> std::io::Result<()> {
    if profile >= COUNT {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let name = clean(name).unwrap_or_else(|| NAMES[profile].to_owned());
    change(|p| p.names[profile] = name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_profile_is_the_user_of_every_version_before() {
        assert_eq!(xuid_of(0), 0x0009_0000_0000_0001);
        assert_eq!(achievements_name_of(0), "achievements.json");
        assert_eq!(xuid_of(4), 0x0009_0000_0000_0005);
        assert_eq!(achievements_name_of(4), "achievements-5.json");
    }

    #[test]
    fn each_profile_has_its_own_folder_and_achievements() {
        let saves = Path::new("saves");
        assert_eq!(folder_of(saves, 0), saves.join("0009000000000001"));
        let folders: std::collections::HashSet<_> = (0..COUNT).map(|p| folder_of(saves, p)).collect();
        let files: std::collections::HashSet<_> = (0..COUNT).map(achievements_name_of).collect();
        assert_eq!((folders.len(), files.len()), (COUNT, COUNT));
        // The older text list beside each follows its own file.
        assert_eq!(Path::new(&achievements_name_of(1)).with_extension("txt"), Path::new("achievements-2.txt"));
    }

    #[test]
    fn a_damaged_file_keeps_the_first_profile_and_default_names() {
        for text in ["", "active=0", "active=6", "active=x\nname9=A\nname1=  \n\u{0}\u{1}"] {
            assert_eq!(Profiles::parse(text), Profiles::default(), "{text:?}");
        }
    }

    /// An empty folder of its own under the temporary one.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("larp-profiles-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_missing_or_unreadable_file_means_the_first_profile() {
        let dir = folder("unreadable");
        let file = dir.join("profiles.ini");
        assert_eq!(read(&file), Profiles::default(), "missing: the first start");
        std::fs::write(&file, [0xff, 0xfe, 0x00, 0xc3]).unwrap();
        assert_eq!(read(&file), Profiles::default(), "not text");
        std::fs::write(&file, "active=42\n").unwrap();
        assert_eq!(read(&file).active, 0, "an unknown profile");
        std::fs::write(&file, "active=-1\n").unwrap();
        assert_eq!(read(&file).active, 0, "no profile at all");
        assert_eq!(read(&dir), Profiles::default(), "a folder in its place");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn choosing_and_renaming_leave_every_save_as_it_was() {
        fn all(dir: &Path, out: &mut std::collections::BTreeMap<PathBuf, Vec<u8>>) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    out.insert(p.clone(), Vec::new());
                    all(&p, out);
                } else {
                    out.insert(p.clone(), std::fs::read(&p).unwrap());
                }
            }
        }
        let dir = folder("untouched");
        let (saves, file) = (dir.join("saves"), dir.join("profiles.ini"));
        // Both layouts the versions before left, and another profile's.
        for save in ["0009000000000001/config/SARC0015~1/v7", "0009000000000001/SARC0000~2/v1", "0009000000000002/config/SARC0015~1/v1"] {
            std::fs::create_dir_all(saves.join(save)).unwrap();
            std::fs::write(saves.join(save).join("0"), save).unwrap();
        }
        let mut before = Default::default();
        all(&saves, &mut before);
        for p in 0..COUNT {
            change_in(&file, |all| all.active = p).unwrap();
            change_in(&file, |all| all.names[p] = format!("New name {p}")).unwrap();
        }
        change_in(&file, |all| all.active = 0).unwrap();
        let mut after = Default::default();
        all(&saves, &mut after);
        assert_eq!(before, after);
        assert_eq!(read(&file).active, 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn names_and_choice_come_back_as_written() {
        let mut p = Profiles::default();
        p.active = 2;
        p.names[0] = "Mon = profil é".to_owned();
        assert_eq!(Profiles::parse(&p.text()), p);
    }

    #[test]
    fn a_name_is_one_short_line() {
        assert_eq!(clean(" a\r\nactive=3 ").as_deref(), Some("aactive=3"));
        assert_eq!(clean(&"é".repeat(50)).map(|n| n.chars().count()), Some(NAME_MAX));
        assert_eq!(clean(" \t\n"), None);
    }
}
