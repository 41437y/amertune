//! One game at a time with the same saves. amertune's classic and native modes share them, and two games would each
//! write what they know over what the other wrote: whichever begins second gives way. Both hold the file `playing`
//! beside `saves`, opened the same way (the native side: `system/alone.rs`, from Tequila, GPL-3.0-or-later).
//!
//! Windows closes the file with its process, crash included, and it goes away with it: nothing stays to clean up.
//! Versions up to 1.4.4 do not hold it.

use std::fs::File;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};

/// The game before this one may just be about to end. (A program that only looks at the file, an antivirus for one,
/// is long done by then.)
const ENDS: Duration = Duration::from_secs(16);

/// What the player is told, in English and in French. The launcher looks for the English line in the log.
const IN_USE: [&str; 2] = [
    "A game is already open with these saves, in classic or native mode. Close it before starting the game again.",
    "Une partie est déjà ouverte avec ces sauvegardes, en mode classique ou natif. Il faut la fermer avant de relancer le jeu.",
];

/// Waits until nobody else plays with the saves in `folder` (`<data>\<title id>`). From then on nobody else can, for as
/// long as this process lives. An error: somebody does, and the player was told.
pub fn alone(folder: &Path) -> Result<()> {
    static HELD: OnceLock<File> = OnceLock::new();
    match held(folder, ENDS) {
        Ok(Some(file)) => {
            let _ = HELD.set(file);
            Ok(())
        }
        Ok(None) => Ok(()),
        Err(why) => {
            tracing::error!("saves: {why:#}");
            tell(IN_USE[usize::from(larp_core::i18n::language() == "fr")]);
            Err(why)
        }
    }
}

/// `None`: nobody can say, which has nothing to do with another game and is no reason not to play.
fn held(folder: &Path, ends: Duration) -> Result<Option<File>> {
    const ACCESS_DENIED: i32 = 5;
    const SHARING_VIOLATION: i32 = 32;
    const DELETE_ON_CLOSE: u32 = 0x0400_0000;
    let began = Instant::now();
    let _ = std::fs::create_dir_all(folder);
    loop {
        let taken = File::options().write(true).create(true).truncate(true).share_mode(0).custom_flags(DELETE_ON_CLOSE).open(folder.join("playing"));
        let why = match taken {
            Ok(file) => return Ok(Some(file)),
            Err(why) => why,
        };
        // (Access is denied to one that is just going away.)
        let over = began.elapsed() >= ends;
        match why.raw_os_error() {
            Some(SHARING_VIOLATION) if over => bail!("{} ({})", IN_USE[0], folder.display()),
            Some(SHARING_VIOLATION) => {}
            Some(ACCESS_DENIED) if !over => {}
            _ => {
                tracing::warn!("saves: nobody can say whether a game is open already: {}: {why}", folder.display());
                return Ok(None);
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

// Declared here, not taken from `windows-sys`: a feature more there renames its functions, and the release profile
// (PGO) no longer knows them (as in `larp_hle::memwatch`).
#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    fn MessageBoxW(owner: *mut std::ffi::c_void, text: *const u16, title: *const u16, kind: u32) -> i32;
}

fn tell(text: &str) {
    const INFORMATION: u32 = 0x40;
    const TO_FRONT: u32 = 0x1_0000;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    let (text, title) = (wide(text), wide("Amertune"));
    // SAFETY: two texts with their ends, alive through the call; no owner window.
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), INFORMATION | TO_FRONT) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Names the folder a second process of this test holds.
    const HOLDER: &str = "LARP_TEST_SAVES_HOLDER";

    struct Scratch(PathBuf);
    impl Scratch {
        fn new(name: &str) -> Scratch {
            let at = std::env::temp_dir().join(format!("larp-saves-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&at);
            std::fs::create_dir_all(&at).unwrap();
            Scratch(at)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_one_at_a_time_and_nothing_stays_behind() {
        let at = Scratch::new("one");
        let folder = at.0.join("7952987A");
        let first = held(&folder, Duration::ZERO).unwrap().unwrap();
        assert!(held(&folder, Duration::from_millis(250)).unwrap_err().to_string().contains("already open with these saves"));
        // One that is about to end is waited for.
        let ends = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(first);
        });
        drop(held(&folder, Duration::from_secs(20)).unwrap().unwrap());
        ends.join().unwrap();
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        // A file left on the disk that nobody holds is no game.
        std::fs::write(folder.join("playing"), b"").unwrap();
        assert!(held(&folder, Duration::ZERO).unwrap().is_some());
        // A folder that cannot be is no reason not to play.
        std::fs::write(at.0.join("file"), b"").unwrap();
        assert!(held(&at.0.join("file"), Duration::ZERO).unwrap().is_none());
    }

    /// Something that only reads the file for a moment, as an antivirus does, does not keep the game from starting.
    #[test]
    fn a_reader_that_passes_by_is_waited_for() {
        let at = Scratch::new("reader");
        std::fs::write(at.0.join("playing"), b"").unwrap();
        let reads = File::options().read(true).share_mode(1).open(at.0.join("playing")).unwrap();
        assert!(held(&at.0, Duration::ZERO).is_err());
        let ends = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            drop(reads);
        });
        assert!(held(&at.0, Duration::from_secs(16)).unwrap().is_some());
        ends.join().unwrap();
    }

    /// The other process of [`a_game_that_crashes_leaves_the_saves_free`]; alone, it does nothing.
    #[test]
    fn holds_for_the_other_test() {
        let Some(folder) = std::env::var_os(HOLDER).map(PathBuf::from) else { return };
        let _held = held(&folder, Duration::ZERO).unwrap().unwrap();
        std::fs::write(folder.join("held"), b"").unwrap();
        std::thread::sleep(Duration::from_secs(60));
    }

    #[test]
    fn a_game_that_crashes_leaves_the_saves_free() {
        let at = Scratch::new("crash");
        let mut other = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "saves::tests::holds_for_the_other_test"])
            .env(HOLDER, &at.0)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let began = Instant::now();
        while !at.0.join("held").is_file() {
            assert!(began.elapsed() < Duration::from_secs(30), "the other process never held it");
            std::thread::sleep(Duration::from_millis(20));
        }
        let refused = held(&at.0, Duration::from_millis(200)).is_err();
        // Ended from outside, with no chance to tidy up: as a crash.
        other.kill().unwrap();
        other.wait().unwrap();
        assert!(refused, "two processes with the same saves");
        assert!(held(&at.0, Duration::from_secs(5)).unwrap().is_some());
        assert!(!at.0.join("playing").exists());
    }
}
