//! Backup copies of the saves, from amertune's classic version (`crates/larp-hle/src/profiles/backup.rs`): at each start, before the title runs, the
//! saves of the profile in use are copied whole to `save-backups/<the profile's folder>/<date>` beside `saves`, if the game was saved since the last
//! copy; the [`KEPT`] latest are kept. Another profile picked before play is copied when it is picked. Both versions have the same folder.
//!
//! The saves are only read here. A copy is written under another name and renamed once whole; a failure is said in the log and nothing waits for it.
//! Nothing is ever put back by itself: a player copies a dated folder's content back over `saves/<the profile's folder>`. `LARP_SAVE_BACKUPS=0`: none.

use std::collections::BTreeMap;
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};

/// Copies kept per profile; the saves of a profile with every slot in use are about 5 MB.
const KEPT: usize = 10;
/// A copy being written.
const PARTIAL: &str = ".new";
/// Containers the title writes at every start, played or not: they alone make no copy.
const EVERY_START: [&str; 2] = ["Player~", "SettingsProfileSettings~"];

/// Copies `profile`'s saves in `saves` if they are to be. Before the title can write them.
pub(super) fn keep(saves: &Path, profile: usize) {
    // Not the tests'.
    if cfg!(test) || crate::bench::locks_input() || std::env::var("LARP_SAVE_BACKUPS").is_ok_and(|v| v.trim() == "0") {
        return;
    }
    let Some((from, to)) = places(saves, profile) else { return };
    let began = std::time::Instant::now();
    match copy(&from, &to, &now()) {
        Ok(Some(files)) => tracing::info!("saves: a backup copy of {files} files made in {} ms", began.elapsed().as_millis()),
        Ok(None) => tracing::info!("saves: no backup copy needed"),
        Err(e) => tracing::warn!("saves: no backup copy this time ({})", e.kind()),
    }
}

/// Where a profile's saves are, and where their copies go.
fn places(saves: &Path, profile: usize) -> Option<(PathBuf, PathBuf)> {
    let from = super::profiles::folder_of(saves, profile);
    let to = saves.with_file_name("save-backups").join(from.file_name()?);
    Some((from, to))
}

/// The local date and time, as a folder's name; the later, the greater.
fn now() -> String {
    // SAFETY: a plain structure to write.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        t
    };
    format!("{:04}-{:02}-{:02}_{:02}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

/// Whether `name` is one [`now`] gives: nothing else in the folder is looked at or removed.
fn is_ours(name: &str) -> bool {
    name.len() == 19 && name.bytes().zip("dddd-dd-dd_dd-dd-dd".bytes()).all(|(b, p)| if p == b'd' { b.is_ascii_digit() } else { b == p })
}

/// One of the saves' own files that is no leftover, by its path from the profile's folder:
/// where it is and its size.
type Files = BTreeMap<PathBuf, (PathBuf, u64)>;

/// Links are not followed: what they lead to is not a save. A version half written or half
/// deleted (`.new`, `.gone`) is not one either.
fn files(root: &Path, under: &Path, out: &mut Files) -> Result<()> {
    for entry in std::fs::read_dir(root.join(under))? {
        let entry = entry?;
        let (kind, name) = (entry.file_type()?, entry.file_name());
        let path = under.join(&name);
        if kind.is_dir() {
            let name = name.to_string_lossy();
            if !name.ends_with(".new") && !name.ends_with(".gone") {
                files(root, &path, out)?;
            }
        } else if kind.is_file() {
            out.insert(path, (entry.path(), entry.metadata()?.len()));
        }
    }
    Ok(())
}

/// Whether the file is of the game itself, not of what every start writes.
fn is_progress(path: &Path) -> bool {
    !path.components().any(|c| {
        let c = c.as_os_str().to_string_lossy();
        EVERY_START.iter().any(|name| c.starts_with(name))
    })
}

fn same(a: &Files, b: &Files) -> bool {
    let (a, b): (Vec<_>, Vec<_>) = (a.iter().filter(|f| is_progress(f.0)).collect(), b.iter().filter(|f| is_progress(f.0)).collect());
    a.len() == b.len()
        && a.iter().zip(&b).all(|(a, b)| a.0 == b.0 && a.1.1 == b.1.1)
        && a.iter().zip(&b).all(|(a, b)| matches!((std::fs::read(&a.1.0), std::fs::read(&b.1.0)), (Ok(a), Ok(b)) if a == b))
}

/// The copies in `to`, oldest first.
fn copies(to: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(to)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() && is_ours(&entry.file_name().to_string_lossy()) {
            out.push(entry.path());
        }
    }
    out.sort();
    Ok(out)
}

/// Copies the saves in `from` to `to/<name>`: how many files, or `None` if there is no game
/// to copy or the last copy has it already.
fn copy(from: &Path, to: &Path, name: &str) -> Result<Option<usize>> {
    let mut all = Files::new();
    match files(from, Path::new(""), &mut all) {
        Err(e) if e.kind() == ErrorKind::NotFound && !from.exists() => return Ok(None),
        done => done?,
    }
    // No game saved, or none left: the copies there stay as they are.
    if !all.keys().any(|f| is_progress(f)) {
        return Ok(None);
    }
    std::fs::create_dir_all(to)?;
    // A copy cut short by the last run.
    for entry in std::fs::read_dir(to)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.strip_suffix(PARTIAL).is_some_and(is_ours) && entry.file_type().is_ok_and(|k| k.is_dir()) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
    if let Some(last) = copies(to)?.last() {
        let mut had = Files::new();
        // One that cannot be read is no reason to go without a new one.
        if files(last, Path::new(""), &mut had).is_ok() && same(&all, &had) {
            return Ok(None);
        }
    }
    let (partial, whole) = (to.join(format!("{name}{PARTIAL}")), to.join(name));
    if whole.exists() {
        return Err(Error::from(ErrorKind::AlreadyExists));
    }
    let write = || -> Result<()> {
        for (path, (file, size)) in &all {
            let target = partial.join(path);
            std::fs::create_dir_all(target.parent().unwrap_or(&partial))?;
            if std::fs::copy(file, &target)? != *size {
                return Err(Error::from(ErrorKind::UnexpectedEof));
            }
        }
        std::fs::rename(&partial, &whole)
    };
    if let Err(e) = write() {
        let _ = std::fs::remove_dir_all(&partial);
        return Err(e);
    }
    // The oldest go only once the new one is there, which never goes itself, even if the
    // PC's clock went back.
    let there = copies(to)?;
    for old in there.iter().filter(|c| **c != whole).take(there.len().saturating_sub(KEPT)) {
        if let Err(e) = std::fs::remove_dir_all(old) {
            tracing::warn!("saves: an old backup copy stays ({})", e.kind());
        }
    }
    Ok(Some(all.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let dir = std::env::temp_dir().join(format!("tequila-backup-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("from")).unwrap();
            Folder(dir)
        }
        fn from(&self) -> PathBuf {
            self.0.join("from")
        }
        fn to(&self) -> PathBuf {
            self.0.join("to")
        }
        fn put(&self, path: &str, text: &str) {
            let path = self.from().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        fn copy(&self, name: &str) -> Result<Option<usize>> {
            copy(&self.from(), &self.to(), name)
        }
        fn names(&self) -> Vec<String> {
            let mut names: Vec<_> = std::fs::read_dir(self.to()).map_or(Vec::new(), |d| d.map(|e| e.unwrap().file_name().into_string().unwrap()).collect());
            names.sort();
            names
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn day(n: usize) -> String {
        format!("2026-12-{n:02}_10-00-00")
    }

    const SLOT: &str = "config/SARC0015~f3ad35e1a05a7da0";

    fn text(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut all = Files::new();
        files(root, Path::new(""), &mut all).unwrap();
        all.into_iter().map(|(p, (f, _))| (p, std::fs::read(f).unwrap())).collect()
    }

    #[test]
    fn a_copy_is_whole_and_the_saves_stay_as_they_were() {
        let f = Folder::new("whole");
        f.put(&format!("{SLOT}/v7/0"), "story");
        f.put(&format!("{SLOT}/v7/manifest"), "m");
        f.put("config/Player~333dc56ddffd8ea0/v2/0", "player");
        // Leftovers of a crash are not saves.
        f.put(&format!("{SLOT}/v8.new/0"), "half");
        f.put("config/SARC0001~f3a9b5e1a0576e49.gone/v1/0", "deleted");
        let before = text(&f.from());
        assert_eq!(f.copy(&day(1)).unwrap(), Some(3));
        assert_eq!(text(&f.from()), before);
        assert_eq!(text(&f.to().join(day(1))), before);
        assert!(f.from().join(SLOT).join("v8.new/0").exists());
    }

    #[test]
    fn only_a_game_saved_since_makes_another() {
        let f = Folder::new("since");
        assert_eq!(copy(&f.0.join("nothing"), &f.to(), &day(1)).unwrap(), None, "a first start");
        f.put("config/Player~333dc56ddffd8ea0/v2/0", "player");
        assert_eq!(f.copy(&day(1)).unwrap(), None, "no game yet");
        assert!(!f.to().exists());
        f.put(&format!("{SLOT}/v7/0"), "story");
        assert!(f.copy(&day(1)).unwrap().is_some());
        // The title opened and closed.
        f.put("config/Player~333dc56ddffd8ea0/v3/0", "player again");
        assert_eq!(f.copy(&day(2)).unwrap(), None);
        // Same names and sizes, another content.
        f.put(&format!("{SLOT}/v7/0"), "STORY");
        assert!(f.copy(&day(3)).unwrap().is_some());
        // The saves lost: the copies stay, however often it starts.
        std::fs::remove_dir_all(f.from().join(SLOT)).unwrap();
        for n in 4..30 {
            assert_eq!(f.copy(&day(n)).unwrap(), None);
        }
        assert_eq!(f.names(), [day(1), day(3)]);
    }

    #[test]
    fn the_ten_latest_stay_and_nothing_else_is_touched() {
        let f = Folder::new("ten");
        std::fs::create_dir_all(f.to().join("my own copy")).unwrap();
        std::fs::write(f.to().join("2020-01-01_00-00-00"), "a file").unwrap();
        for n in 1..=13 {
            f.put(&format!("{SLOT}/v{n}/0"), "story");
            assert!(f.copy(&day(n)).unwrap().is_some());
        }
        let mut expected: Vec<_> = (4..=13).map(day).collect();
        expected.insert(0, "2020-01-01_00-00-00".to_owned());
        expected.push("my own copy".to_owned());
        assert_eq!(f.names(), expected);
        // The PC's clock went back: the new copy stays all the same.
        f.put(&format!("{SLOT}/v14/0"), "story");
        f.copy("2019-01-01_00-00-00").unwrap();
        assert!(f.names().contains(&"2019-01-01_00-00-00".to_owned()));
        assert_eq!(copies(&f.to()).unwrap().len(), KEPT);
    }

    #[test]
    fn a_copy_that_fails_leaves_the_others_and_no_half() {
        let f = Folder::new("fails");
        f.put(&format!("{SLOT}/v1/0"), "story");
        f.copy(&day(1)).unwrap();
        // Cut short by a crash.
        std::fs::create_dir_all(f.to().join(format!("{}{PARTIAL}", day(2)))).unwrap();
        f.put(&format!("{SLOT}/v2/0"), "more");
        // Held by another program, unreadable for us.
        use std::os::windows::fs::OpenOptionsExt;
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(f.from().join(SLOT).join("v2/0")).unwrap();
        assert!(f.copy(&day(3)).is_err());
        assert_eq!(f.names(), [day(1)]);
        drop(held);
        assert!(f.copy(&day(3)).unwrap().is_some());
        assert_eq!(f.names(), [day(1), day(3)]);
        // Never over a copy that is there.
        f.put(&format!("{SLOT}/v3/0"), "again");
        assert!(f.copy(&day(3)).is_err());
        assert_eq!(f.names(), [day(1), day(3)]);
        // No folder can be made there: a file has its place.
        assert!(copy(&f.from(), &f.from().join(SLOT).join("v1/0"), &day(4)).is_err());
    }

    #[test]
    fn copies_lie_beside_the_saves_of_their_profile() {
        let (from, to) = places(Path::new("data/saves"), 1).unwrap();
        assert_eq!(from, Path::new("data/saves/0009000000000002"));
        assert_eq!(to, Path::new("data/save-backups/0009000000000002"));
    }

    #[test]
    fn names_of_copies() {
        assert!(is_ours(&now()) && is_ours(&day(1)));
        assert!(!is_ours("2026-12-01") && !is_ours("2026-12-01_10-00-00.new") && !is_ours("2026-12-01 10-00-00"));
    }

    /// `LARP_BACKUP_TRY=<a copy of a real `saves/<user>` folder>`: how long the copies take.
    #[test]
    #[ignore = "needs a copy of real saves in LARP_BACKUP_TRY"]
    fn real_saves() {
        let from = PathBuf::from(std::env::var("LARP_BACKUP_TRY").unwrap());
        let f = Folder::new("real");
        let before = text(&from);
        for (n, wanted) in [(1, true), (2, false)] {
            let began = std::time::Instant::now();
            let made = copy(&from, &f.to(), &day(n)).unwrap();
            println!("{made:?} in {:?}, {} bytes", began.elapsed(), before.values().map(Vec::len).sum::<usize>());
            assert_eq!(made.is_some(), wanted);
        }
        assert_eq!(text(&f.to().join(day(1))), before);
        assert_eq!(text(&from), before);
    }
}
