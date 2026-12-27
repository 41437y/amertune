//! The game's achievements, kept on this PC.
//!
//! The engine counts how far each of them is and keeps that in a table; what it then sends to the console's online library arrives nowhere here. The
//! one function that puts a new count into the table is looked at on its way in: the achievement's number and its percent. They are kept in the file
//! Tequila keeps them in ([`kept`]), so a player has one list whichever of its two ways the game runs in.
//!
//! What the engine reports in the first minute of all is what the save had already: it is written down and not announced.
//!
//! `LARP_ACHIEVEMENTS=0`: none of this. `LARP_ACHIEVEMENT_TOASTS=on|off`: say it when one is got, or never; without it another program's notices of them
//! come first. `LARP_ACHIEVEMENT_PROGRESS=1`: say a quarter, a half and three quarters too. `LARP_ACHIEVEMENT_VOLUME=0..100`: of the sound (50).
//! (List and rules from Darner, `darner-hle` `achievements.rs`; file, notices and sound from Tequila, `larp-hle` `achievements/`; GPL-3.0-or-later.)
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use larp_loader::callhook::{Regs, hook_entry};

use crate::panels;
use kept::{Entry, Progress};

mod json;
mod kept;
pub(crate) mod page;
pub(crate) mod pause;
mod pictures;
mod sound;

/// `(which, its place in the table, flags)`: the place holds the achievement's number and its percent. Eight registers are saved first.
const COUNTED: usize = 0x220_C530;
const ENTRY: [u8; 12] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53];
const NUMBER: u64 = 0x10;
const PERCENT: u64 = 0x14;

/// How many there are, by number from 1 on, and what each is worth.
const WORTH: [u32; 54] = [
    5, 20, 20, 20, 20, 50, 10, 25, 15, 15, 25, 25, 100, 40, 20, 40, 15, 20, 10, 10, 15, 15, 15, 30, 20, 15, 10, 15, 30, 30, 5, 20, 20, 20, 10, 10, 10,
    10, 40, 10, 20, 20, 5, 5, 5, 5, 5, 5, 5, 5, 20, 15, 15, 15,
];
/// The colour of a notice's disc: bronze, silver or gold, by what it is worth, as in the classic version; and for all of them.
const fn colour(worth: u32) -> [u8; 3] {
    match worth {
        100.. => [242, 201, 76],
        40.. => [200, 206, 214],
        _ => [205, 127, 50],
    }
}
const ALL_COLOUR: [u8; 3] = [178, 120, 255];
/// Of these the game does not say how they are come by.
const SECRET: std::ops::RangeInclusive<usize> = 46..=49;

/// Darner's own texts, by language.
static TEXTS: [(&str, &str); 9] = [
    ("en", include_str!("../../../locales/en.json")),
    ("cs", include_str!("../../../locales/cs.json")),
    ("de", include_str!("../../../locales/de.json")),
    ("es", include_str!("../../../locales/es.json")),
    ("fr", include_str!("../../../locales/fr.json")),
    ("it", include_str!("../../../locales/it.json")),
    ("pl", include_str!("../../../locales/pl.json")),
    ("pt", include_str!("../../../locales/pt-BR.json")),
    ("ru", include_str!("../../../locales/ru.json")),
];

/// Other programs that say it when one is got. (Tequila's list.)
const NOTIFIERS: [&std::ffi::CStr; 6] =
    [c"achievements.dll", c"achievements-with-graphics.dll", c"local_achievements.dll", c"vicetrack.dll", c"rage9_ach_notifier.dll", c"meritline.dll"];

/// What is said of them, and how loud.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Notices {
    /// `None`: unless another program does it.
    say: Option<bool>,
    steps: bool,
    volume: u8,
}

impl Notices {
    fn of(toasts: Option<&str>, progress: Option<&str>, volume: Option<&str>) -> Notices {
        Notices {
            say: match toasts {
                Some("off" | "0") => Some(false),
                Some("on" | "1") => Some(true),
                _ => None,
            },
            steps: progress == Some("1"),
            volume: volume.and_then(|v| v.parse().ok()).unwrap_or(50).min(100),
        }
    }

    fn from_env() -> Notices {
        let of = |name| std::env::var(name).ok();
        Notices::of(of("LARP_ACHIEVEMENT_TOASTS").as_deref(), of("LARP_ACHIEVEMENT_PROGRESS").as_deref(), of("LARP_ACHIEVEMENT_VOLUME").as_deref())
    }

    fn says(self) -> bool {
        self.say.unwrap_or_else(|| {
            // SAFETY: names with their ends; nothing of theirs is kept.
            !NOTIFIERS.iter().any(|name| unsafe { !windows_sys::Win32::System::LibraryLoader::GetModuleHandleA(name.as_ptr().cast()).is_null() })
        })
    }
}

/// Something the menu keeps of its own about them: the pinned ones, pictures.
fn beside(name: &str) -> Option<PathBuf> {
    Some(crate::settings::home()?.join("Achievements").join(name))
}

/// The value of `key` in one of the files of texts, which have one text a line.
fn text_in(all: &str, key: &str) -> Option<String> {
    let name = format!("\"{key}\":");
    let value = all.lines().find_map(|line| line.trim_start().strip_prefix(&name))?;
    let value = value.trim().trim_end_matches(',').strip_prefix('"')?.strip_suffix('"')?;
    let (mut text, mut letters) = (String::new(), value.chars());
    while let Some(c) = letters.next() {
        text.push(match c {
            '\\' => match letters.next()? {
                'n' => '\n',
                't' => '\t',
                'u' => char::from_u32(u32::from_str_radix(&letters.by_ref().take(4).collect::<String>(), 16).ok()?)?,
                other => other,
            },
            c => c,
        });
    }
    Some(text)
}

/// The texts in the player's language: the one named, else that of Windows.
fn texts() -> &'static str {
    static TEXT: OnceLock<&str> = OnceLock::new();
    TEXT.get_or_init(|| {
        let named = std::env::var("LARP_LANGUAGE").ok().filter(|tag| !matches!(tag.trim(), "" | "auto" | "system"));
        let tag = named.unwrap_or_else(|| {
            let mut name = [0; 85];
            // SAFETY: room for a name as long as they get.
            let n = unsafe { windows_sys::Win32::Globalization::GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
            String::from_utf16_lossy(&name[..(n.max(1) - 1) as usize])
        });
        language(&tag)
    })
}

fn language(tag: &str) -> &'static str {
    let first = tag.trim().split(['-', '_']).next().unwrap_or_default();
    TEXTS.iter().find(|(name, _)| name.eq_ignore_ascii_case(first)).unwrap_or(&TEXTS[0]).1
}

fn text(key: &str) -> String {
    text_in(texts(), key).or_else(|| text_in(TEXTS[0].1, key)).unwrap_or_else(|| key.to_owned())
}

/// Says on the picture how hard keys press the triggers when one of the player's keys has changed that.
pub(crate) fn tell_of_steps() {
    use tequila_input::strength;
    strength::on_step(|lt, rt| {
        let line = text("look.strength.note").replace("{0}", &strength::shown(lt)).replace("{1}", &strength::shown(rt));
        panels::notice(text("look.section.key_strength"), line);
    });
}

/// One as a player reads of it.
pub(crate) struct Shown {
    pub(crate) name: String,
    pub(crate) about: String,
    pub(crate) state: String,
}

/// What the listener is told.
#[derive(Debug, PartialEq)]
enum Say {
    /// A number and its percent.
    Count(u32, u32),
    /// Another profile plays: its file beside the one before.
    File(String),
}

static ON: OnceLock<Sender<Say>> = OnceLock::new();
static NOW: Mutex<Option<Progress>> = Mutex::new(None);

/// Whether they are kept in this run.
fn kept() -> bool {
    ON.get().is_some()
}

fn progress() -> Progress {
    NOW.lock().unwrap_or_else(PoisonError::into_inner).clone().unwrap_or_default()
}

/// All of them as they are; none if they are not kept.
pub(crate) fn shown() -> Vec<Shown> {
    let now = NOW.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(progress) = &*now else { return Vec::new() };
    let of = |(i, e): (usize, &Entry)| {
        let about = text(&format!("achievements.{:02}.desc", i + 1));
        Shown {
            name: text(&format!("achievements.{:02}.name", i + 1)),
            about: if SECRET.contains(&(i + 1)) { text("achievements.secret").replace("{0}", &about) } else { about },
            state: match e {
                e if e.is_got() => format!("{}, {} G", text("achievements.hub.unlocked_one"), WORTH[i]),
                Entry { percent, .. } => format!("{percent} %, {} G", WORTH[i]),
            },
        }
    };
    progress.all.iter().enumerate().map(of).collect()
}

/// # Safety
/// `regs` are the registers the engine's function was called with.
unsafe extern "C" fn counted(regs: *mut Regs) {
    // SAFETY: by contract; the second argument is the achievement's place, whose percent the function itself reads first of all.
    let (number, percent) = unsafe {
        let place = (*regs).rdx;
        (((place + NUMBER) as *const u32).read(), ((place + PERCENT) as *const u32).read())
    };
    // (Files and panels are not for the engine's thread to wait for.)
    if let Some(on) = ON.get() {
        let _ = on.send(Say::Count(number, percent));
    }
}

/// What a thread of ours keeps between one report and the next.
struct Listener {
    file: PathBuf,
    notices: Notices,
    /// The player's own sounds for it, in place of ours.
    sounds: [PathBuf; 2],
    /// When the first report came, if what the save had already is still being told.
    first: Option<Instant>,
}

/// So long it is told.
const QUIET: Duration = Duration::from_secs(60);

/// What a report changed.
#[derive(Debug, PartialEq)]
enum News {
    Nothing,
    /// Another percent, which is no news to the player.
    Kept,
    /// It passed a quarter, a half or three quarters.
    Step,
    Got { all: bool },
}

impl Listener {
    fn listen(mut self, says: std::sync::mpsc::Receiver<Say>) {
        loop {
            // (The minute ends without a report, too: that is written down, or the next start would have another one.)
            let ends = self.first.map(|first| (first + QUIET).saturating_duration_since(Instant::now()));
            let report = match ends {
                Some(left) => match says.recv_timeout(left) {
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                    report => report.ok(),
                },
                None => match says.recv() {
                    Ok(report) => Some(report),
                    Err(_) => return,
                },
            };
            self.quiet_ends();
            match report {
                Some(Say::Count(number, percent)) => self.heard(number, percent),
                Some(Say::File(name)) => self.changes_to(&name),
                None => {}
            }
        }
    }

    /// The player picked another profile: what it has got so far stands in its own file.
    fn changes_to(&mut self, name: &str) {
        let file = self.file.with_file_name(name);
        let progress = Progress::read(&file);
        if let Err(why) = &progress {
            tracing::warn!("achievements: none are kept from here on: {why}");
        }
        (self.file, self.first) = (file, None);
        // (Without one nothing is counted, and a file that cannot be read is not written over.)
        *NOW.lock().unwrap_or_else(PoisonError::into_inner) = progress.ok();
        panels::page_changed();
    }

    fn quiet_ends(&mut self) {
        if self.first.is_none_or(|first| first.elapsed() < QUIET) {
            return;
        }
        self.first = None;
        if let Some(progress) = &mut *NOW.lock().unwrap_or_else(PoisonError::into_inner) {
            progress.seeded = true;
            self.write(progress);
        }
    }

    fn write(&self, progress: &Progress) {
        if let Err(e) = progress.write(&self.file) {
            tracing::warn!("achievements: not kept in {}: {e}", self.file.display());
        }
    }

    /// The game said something of one of them.
    fn heard(&mut self, number: u32, percent: u32) {
        let mut now = NOW.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(progress) = &mut *now else { return };
        if !progress.seeded {
            self.first.get_or_insert_with(Instant::now);
        }
        let news = progress.apply(number, percent, seconds());
        if news == News::Nothing {
            return;
        }
        tracing::info!("achievements: {number} is at {percent} %");
        self.write(progress);
        let quiet = !progress.seeded;
        drop(now);
        panels::page_changed();
        if quiet || !self.notices.says() {
            return;
        }
        let name = || text(&format!("achievements.{number:02}.name"));
        match news {
            News::Got { all } => {
                let worth = WORTH[number as usize - 1];
                panels::toast::show(format!("{} · {worth} G", text("achievements.unlocked")), name(), colour(worth));
                if all {
                    panels::toast::show(format!("{} · {}/{}", text("achievements.unlocked"), WORTH.len(), WORTH.len()), "King of Leonida", ALL_COLOUR);
                }
                if self.notices.volume > 0 {
                    // (The two worth most have another sound.)
                    let own: Vec<_> = self.sounds.iter().map(PathBuf::as_path).collect();
                    sound::play_chime(all || WORTH[number as usize - 1] == 100, self.notices.volume, &own);
                }
            }
            News::Step if self.notices.steps => {
                let name = if SECRET.contains(&(number as usize)) { "Secret achievement".to_owned() } else { name() };
                panels::toast::show(format!("{percent} %"), name, colour(WORTH[number as usize - 1]));
            }
            _ => {}
        }
    }
}

fn seconds() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The profile that plays is another one, whose file has this name.
pub(crate) fn of_another_profile(name: &str) {
    if let Some(on) = ON.get() {
        let _ = on.send(Say::File(name.to_owned()));
    }
}

/// The player wants them kept.
pub(crate) fn wanted() -> bool {
    on(std::env::var("LARP_ACHIEVEMENTS").ok().as_deref())
}

/// They are, as in the classic version, unless it is said otherwise.
fn on(value: Option<&str>) -> bool {
    !matches!(value.map(str::trim), Some("0" | "off" | "false"))
}

/// Only in an instrumented build, and only with `LARP_TEST_ACHIEVEMENT=1`: two minutes into the world one that is still to get is told as got, on the
/// way the game's own reports take, so that the notice, the sound and the page can be seen. It stays in the profile's file: for copies only.
#[allow(unexpected_cfgs)]
#[cfg(larp_pgo_gen)]
fn tried() {
    if std::env::var("LARP_TEST_ACHIEVEMENT").as_deref() != Ok("1") {
        return;
    }
    let one = || {
        let waits = |seconds| std::thread::sleep(Duration::from_secs(seconds));
        while !crate::render::frames::world_drawn() {
            waits(5);
        }
        waits(120);
        // (By now the profile is the one that plays. Of the common ones, one nobody has begun.)
        let free = |i: &usize| progress().all[*i].percent == 0 && !SECRET.contains(&(i + 1)) && WORTH[*i] < 40;
        let (Some(i), Some(on)) = ((0..WORTH.len()).find(free), ON.get()) else {
            return tracing::warn!("achievements: a try, and none is left for it");
        };
        let number = i as u32 + 1;
        if !progress().seeded {
            // (A new profile is told nothing for a minute from its first report on.)
            let _ = on.send(Say::Count(number, 1));
            waits(QUIET.as_secs() + 5);
        }
        tracing::info!("achievements: a try with {number}, which the game did not give");
        let _ = on.send(Say::Count(number, 100));
    };
    let _ = std::thread::Builder::new().name("pc-try".into()).spawn(one);
}

/// Begins to listen. Without it the game runs as well.
///
/// # Safety
/// The program of this build ([`crate::title::BUILD`]) is mapped at `base` and nothing of it runs yet.
/// `storage`: the folder of the game's own files, beside which Tequila has the file.
pub(crate) unsafe fn install(base: usize, storage: &Path) {
    if !wanted() {
        return tracing::info!("achievements: none are kept (LARP_ACHIEVEMENTS=0)");
    }
    let begin = || -> Result<PathBuf, String> {
        let file = storage.with_file_name(crate::player::profiles::achievements_name());
        let progress = Progress::read(&file)?;
        let (say, says) = channel();
        let folder = storage.parent().unwrap_or(storage);
        let sounds = [folder, folder.parent().unwrap_or(folder)].map(|folder| folder.join("achievement-sound.wav"));
        let listener = Listener { file: file.clone(), notices: Notices::from_env(), sounds, first: None };
        std::thread::Builder::new().name("pc-achievements".into()).spawn(|| listener.listen(says)).map_err(|e| e.to_string())?;
        // SAFETY: by contract; the bytes are compared, and are whole instructions that name no place.
        unsafe { hook_entry(base + COUNTED, &ENTRY, counted) }.map_err(|e| e.to_string())?;
        let _ = ON.set(say);
        *NOW.lock().unwrap_or_else(PoisonError::into_inner) = Some(progress);
        Ok(file)
    };
    match begin() {
        Ok(file) => {
            tracing::info!("achievements: kept in {}", file.display());
            #[allow(unexpected_cfgs)]
            #[cfg(larp_pgo_gen)]
            tried();
        }
        Err(why) => tracing::warn!("achievements: none are kept: {why}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_are_as_they_are_asked_for() {
        assert_eq!(Notices::of(None, None, None), Notices { say: None, steps: false, volume: 50 });
        assert_eq!(Notices::of(Some("off"), Some("1"), Some("200")), Notices { say: Some(false), steps: true, volume: 100 });
        assert_eq!(Notices::of(Some("1"), Some("0"), Some("0")), Notices { say: Some(true), steps: false, volume: 0 });
        assert!(Notices::of(None, None, None).says(), "none of the others is here");
        assert!(!Notices::of(Some("0"), None, None).says());
    }

    #[test]
    fn they_are_kept_unless_it_is_said_otherwise() {
        assert!(on(None) && on(Some("1")) && on(Some("")));
        assert!(!on(Some("0")) && !on(Some(" off ")));
    }

    #[test]
    fn every_one_has_its_texts_in_every_language() {
        assert_eq!(WORTH.iter().sum::<u32>(), 1000);
        for (tag, all) in TEXTS {
            for key in (1..=WORTH.len()).flat_map(|n| [format!("achievements.{n:02}.name"), format!("achievements.{n:02}.desc")]) {
                assert!(text_in(all, &key).is_some_and(|t| !t.is_empty()), "{tag}: {key}");
            }
            for key in ["achievements.unlocked", "achievements.unlocked.line", "achievements.title", "achievements.hub.unlocked_one", "achievements.secret"] {
                assert!(text_in(all, key).is_some(), "{tag}: {key}");
            }
        }
        assert!(std::ptr::eq(language("pt-BR"), TEXTS[7].1) && std::ptr::eq(language("xx"), TEXTS[0].1));
        assert_eq!(text_in(r#"  "a": "x \"y\" \u00e9\\","#, "a").as_deref(), Some(r#"x "y" é\"#));
    }

    /// What is counted after another profile was picked is that one's.
    #[test]
    fn each_profile_has_a_file_of_its_own() {
        let at = std::env::temp_dir().join(format!("amertune-achievements-{}", std::process::id()));
        std::fs::create_dir_all(&at).unwrap();
        let [first, second] = ["achievements.json", "achievements-2.json"].map(|name| at.join(name));
        let mut fresh = Progress::default();
        fresh.seeded = true;
        let mut there = fresh.clone();
        there.apply(3, 50, 1);
        there.write(&second).unwrap();
        *NOW.lock().unwrap() = Some(fresh);
        let (say, says) = channel();
        let listener = Listener { file: first.clone(), notices: Notices::of(Some("off"), None, None), sounds: Default::default(), first: None };
        for said in [Say::Count(1, 10), Say::File("achievements-2.json".into()), Say::Count(2, 20)] {
            say.send(said).unwrap();
        }
        drop(say);
        listener.listen(says);
        let of = |file| Progress::read(file).unwrap().all.map(|e| e.percent);
        assert_eq!(of(&first)[..3], [10, 0, 0]);
        assert_eq!(of(&second)[..3], [0, 20, 50]);
        *NOW.lock().unwrap() = None;
        std::fs::remove_dir_all(&at).unwrap();
    }

    #[test]
    fn number_and_percent_are_read_from_the_place() {
        let place: [u32; 10] = [0, 0, 0, 0, 12, 40, 0, 0, 0, 0];
        let (say, says) = channel();
        ON.set(say).unwrap();
        // SAFETY: plain numbers.
        let mut regs: Regs = unsafe { std::mem::zeroed() };
        regs.rdx = place.as_ptr() as u64;
        // SAFETY: a place as the engine has them.
        unsafe { counted(&mut regs) };
        assert_eq!(says.try_recv(), Ok(Say::Count(12, 40)));
    }
}
