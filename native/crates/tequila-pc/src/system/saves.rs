//! The game's saves on disk ("Saves" in docs/PC_SYSTEM.md): slots of named parts, each change a new folder that is there whole or not at all.
//!
//! `<saves>/<player>/<configuration>/<slot>~<hash of its name>/v<n>/` holds `manifest` (the names), `blobs` (how many) and the parts as `0`,
//! `1`, … What an update leaves alone is linked, not written again. Reading never removes anything.
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{CString, c_char, c_void};
use std::io::{Error, ErrorKind, Read as _, Result as Io, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

use windows::Win32::Foundation::{E_INVALIDARG, S_OK};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::core::{HRESULT, HSTRING};

use larp_core::patience::{Patience, of_windows};

use super::tasks::{self, Block, Outcome, answered, lock, outcome};
use super::{game, put, text};
use crate::player::profiles;

const fn answer(number: u32) -> HRESULT {
    HRESULT(0x8083_0000_u32.wrapping_add(number) as i32)
}
const BAD_NAME: HRESULT = answer(1);
const NO_ACCESS: HRESULT = answer(2);
const DISK_FULL: HRESULT = answer(3);
const TOO_MUCH_AT_ONCE: HRESULT = answer(5);
const OVER_THE_LIMIT: HRESULT = answer(6);
const NO_ROOM_GIVEN: HRESULT = answer(7);
const NO_SUCH_PART: HRESULT = answer(8);

/// What all slots may hold together, and what one update may write.
const LIMIT: u64 = 256 << 20;
const AT_ONCE: usize = 16 << 20;

/// How long one thing the game asks for waits until others let go of a file.
const PATIENCE: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 5 });

const MANIFEST: &str = "manifest";
const COUNT: &str = "blobs";

// ---- In turn -----------------------------------------------------------------------------------------------------------------------------

/// Whoever touches the saves does so in the order it was asked for: a slot read after an update was handed in is read as updated.
struct Line {
    /// Numbers given out, and the one whose turn it is.
    turns: Mutex<(u64, u64)>,
    moved: Condvar,
}
static LINE: Line = Line { turns: Mutex::new((0, 0)), moved: Condvar::new() };

struct Ticket(u64);
struct Turn;

fn ticket() -> Ticket {
    let mut turns = lock(&LINE.turns);
    turns.0 += 1;
    Ticket(turns.0 - 1)
}

fn turn() -> Turn {
    ticket().come()
}

impl Ticket {
    fn come(self) -> Turn {
        let _turns = LINE.moved.wait_while(lock(&LINE.turns), |turns| turns.1 != self.0).unwrap_or_else(|e| e.into_inner());
        Turn
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        lock(&LINE.turns).1 += 1;
        LINE.moved.notify_all();
    }
}

/// Before the process ends: what was handed in goes to disk, for as long as that may take. Says whether all of it did.
pub fn settle(at_most: Duration) -> bool {
    let turns = lock(&LINE.turns);
    let last = turns.0;
    let until = Instant::now() + at_most;
    let (turns, _) = LINE
        .moved
        .wait_timeout_while(turns, until - Instant::now(), |turns| turns.1 < last)
        .unwrap_or_else(|e| e.into_inner());
    turns.1 >= last
}

// ---- On disk -----------------------------------------------------------------------------------------------------------------------------

/// Letters, digits, `-` and `_` stay; every other byte becomes `%XX`. (Never a dot, never a separator.)
fn safe(name: &str) -> String {
    name.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' => char::from(b).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// A slot's folder: what can be read of its name, and FNV-1a of all of it.
fn slot_folder(root: &Path, name: &str) -> PathBuf {
    let hash = name.bytes().fold(0xCBF2_9CE4_8422_2325_u64, |hash, b| (hash ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
    let mut readable = safe(name);
    readable.truncate(100);
    root.join(format!("{readable}~{hash:016x}"))
}

fn is_slot_folder(file: &str) -> bool {
    file.rsplit_once('~').is_some_and(|(_, hash)| hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The number of a version's folder.
fn version(file: &str) -> Option<u64> {
    let digits = file.strip_prefix('v')?;
    (!digits.starts_with('0') && digits.bytes().all(|b| b.is_ascii_digit())).then(|| digits.parse().ok())?
}

/// The slot's name, the one to show, then those of its parts, each behind its length.
fn manifest<'a>(name: &'a str, shown: &'a str, parts: impl Iterator<Item = &'a str>) -> Vec<u8> {
    let mut out = Vec::new();
    for name in [name, shown].into_iter().chain(parts) {
        out.extend_from_slice(&(name.len() as u32).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
    }
    out
}

fn names_in(mut manifest: &[u8]) -> Option<Vec<String>> {
    let mut names = Vec::new();
    while !manifest.is_empty() {
        let (len, rest) = manifest.split_first_chunk::<4>()?;
        let (name, rest) = rest.split_at_checked(u32::from_le_bytes(*len) as usize)?;
        names.push(String::from_utf8(name.to_vec()).ok()?);
        manifest = rest;
    }
    (names.len() >= 2).then_some(names)
}

/// A slot as it was last written whole.
#[derive(Debug)]
struct Saved {
    folder: PathBuf,
    number: u64,
    /// The highest number a version of it bears, whole or not.
    highest: u64,
    name: String,
    shown: String,
    /// The parts' names and sizes.
    parts: Vec<(String, u64)>,
}

impl Saved {
    fn bytes(&self) -> u64 {
        self.parts.iter().map(|(_, size)| size).sum()
    }
}

/// Whether Windows has a mark on it by which it may lead elsewhere (a reparse point): a link, or a file OneDrive looks after. The classic version
/// refuses both (its `linked`), and what one version reads the other must read too.
fn linked(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & 0x400 != 0 || meta.is_symlink()
}

/// A file or folder itself, unless it is [`linked`]: that is an error, so that no older version is taken for the newest.
fn itself(path: &Path) -> Io<Option<std::fs::Metadata>> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if linked(&meta) => Err(Error::other(format!("linked save record: {}", path.display()))),
        Ok(meta) => Ok(Some(meta)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn record(path: &Path) -> Io<Option<Vec<u8>>> {
    Ok(match itself(path)? {
        Some(meta) if meta.is_file() => Some(std::fs::read(path)?),
        _ => None,
    })
}

/// A version's names and sizes, if all of it is there.
fn whole(folder: &Path) -> Io<Option<Saved>> {
    if !itself(folder)?.is_some_and(|meta| meta.is_dir()) {
        return Ok(None);
    }
    let Some(mut names) = record(&folder.join(MANIFEST))?.as_deref().and_then(names_in) else { return Ok(None) };
    let parts = names.split_off(2);
    // (A manifest cut off between two names reads well; the oldest saves have no count.)
    if record(&folder.join(COUNT))?.is_some_and(|count| count != (parts.len() as u32).to_le_bytes()) {
        return Ok(None);
    }
    let (Some(shown), Some(name)) = (names.pop(), names.pop()) else { return Ok(None) };
    let of = slot_folder(Path::new(""), &name);
    if folder.parent().and_then(Path::file_name).zip(of.file_name()).is_none_or(|(is, should)| !is.eq_ignore_ascii_case(should)) {
        return Ok(None);
    }
    let mut sized = Vec::with_capacity(parts.len());
    for (n, part) in parts.into_iter().enumerate() {
        match itself(&folder.join(n.to_string()))? {
            Some(meta) if meta.is_file() => sized.push((part, meta.len())),
            _ => return Ok(None),
        }
    }
    Ok(Some(Saved { folder: folder.to_owned(), number: 0, highest: 0, name, shown, parts: sized }))
}

/// The versions in a slot's folder, the newest first.
fn versions(slot: &Path) -> Io<Vec<u64>> {
    let mut found = Vec::new();
    match std::fs::read_dir(slot) {
        Ok(entries) => {
            for entry in entries {
                found.extend(version(&entry?.file_name().to_string_lossy()));
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    found.sort_unstable_by(|a, b| b.cmp(a));
    Ok(found)
}

/// The newest version that is whole. An error if there are versions and none is (`InvalidData`): nobody may take the slot for empty then.
fn latest(slot: &Path) -> Io<Option<Saved>> {
    let versions = versions(slot)?;
    for &number in &versions {
        if let Some(saved) = whole(&slot.join(format!("v{number}")))? {
            return Ok(Some(Saved { number, highest: versions[0], ..saved }));
        }
    }
    if versions.is_empty() { Ok(None) } else { Err(Error::new(ErrorKind::InvalidData, "none of its versions is whole")) }
}

/// The folders of all slots.
fn folders(root: &Path) -> Io<Vec<PathBuf>> {
    match std::fs::read_dir(root) {
        Ok(entries) => {
            let mut all = Vec::new();
            for entry in entries {
                let entry = entry?;
                // (Nor does the classic version list a slot whose folder is linked.)
                if is_slot_folder(&entry.file_name().to_string_lossy()) && !entry.metadata().is_ok_and(|meta| linked(&meta)) {
                    all.push(entry.path());
                }
            }
            Ok(all)
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

/// Every slot that has something in it, by name.
///
/// Whoever gets a list without a slot takes it for empty, and the game offers to save there. So it is an error at first when Windows keeps a slot from
/// being looked at. But the game asks for this list before all it does with saves, and one slot on a bad place of the disk must not take the others
/// along: `known` has those there was an error for already, and they are left out until all of them can be read. ([`write`] does not write to one it
/// cannot look at all the same.)
fn slots(root: &Path, patience: &Patience, known: &Mutex<BTreeSet<PathBuf>>) -> Io<Vec<Saved>> {
    let (mut found, mut first) = (Vec::new(), None);
    for slot in patience.with(|| folders(root))? {
        let left_out = lock(known).contains(&slot);
        let look = || latest(&slot);
        match if left_out { look().and_then(readable) } else { patience.with(look) } {
            Ok(saved) => {
                if left_out {
                    lock(known).remove(&slot);
                }
                found.extend(saved);
            }
            Err(e) => {
                tracing::warn!("saves: {}: {e}", slot.display());
                if of_windows(&e) && !left_out {
                    lock(known).insert(slot);
                    first = first.or(Some(e));
                }
            }
        }
    }
    // (Behind all of them: ten with the same trouble are one error.)
    if let Some(e) = first {
        return Err(e);
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

/// (A look at a slot reads its names, and only asks how large its parts are.)
fn readable(saved: Option<Saved>) -> Io<Option<Saved>> {
    let parts = saved.iter().flat_map(|saved| (0..saved.parts.len()).map(|n| saved.folder.join(n.to_string())));
    parts.map(|part| std::fs::read(part).map(drop)).collect::<Io<()>>()?;
    Ok(saved)
}

/// Those that could not be looked at, or of which the game could not have a part.
static OUT_OF_REACH: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

/// How many bytes all slots have together that can be looked at now.
fn used(root: &Path) -> u64 {
    let all = folders(root).unwrap_or_default();
    all.iter().filter_map(|slot| latest(slot).ok()?).map(|saved| saved.bytes()).sum()
}

fn failed(what: &str, e: &Error) -> HRESULT {
    tracing::warn!("saves: {what}: {e}");
    if e.kind() == ErrorKind::StorageFull { DISK_FULL } else { NO_ACCESS }
}

pub(super) fn free_on_disk(folder: &Path) -> u64 {
    let mut free = u64::MAX;
    // SAFETY: a path and a place of our own.
    if let Err(e) = unsafe { GetDiskFreeSpaceExW(&HSTRING::from(folder), Some(&mut free), None, None) } {
        tracing::warn!("the room left on {} is not known: {e}", folder.display());
        return u64::MAX;
    }
    free
}

/// How much of a disk stays free of what is kept only to save time, in bytes: what the player says (`LARP_KEEP_MIN_FREE_MB`, at least 2048 of them),
/// else `usual`. The last of it belongs to the saves, and to Windows.
pub(super) fn stays(usual: u64) -> u64 {
    static ASKED: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
    ASKED.get_or_init(|| asked_to_stay(std::env::var("LARP_KEEP_MIN_FREE_MB").ok().as_deref())).unwrap_or(usual)
}

fn asked_to_stay(asked: Option<&str>) -> Option<u64> {
    let asked = asked.and_then(|v| v.trim().parse::<u64>().ok()).and_then(|mb| mb.checked_mul(1 << 20));
    asked.filter(|&bytes| bytes >= 2 << 30)
}

/// Whether the disk of a folder has room for so many bytes of that, and `stays` are free then. (Not if nobody knows.)
pub(super) fn has_room(folder: &Path, bytes: u64, stays: u64) -> bool {
    enough(free_on_disk(folder), bytes, stays)
}

fn enough(free: u64, bytes: u64, stays: u64) -> bool {
    free != u64::MAX && free >= stays.saturating_add(bytes)
}

/// Whether it has any for the pipelines, which are small.
pub(crate) fn roomy(folder: &Path) -> bool {
    has_room(folder, 4 << 20, stays(4 << 30))
}

fn room_left(root: &Path) -> u64 {
    LIMIT.saturating_sub(used(root)).min(free_on_disk(root))
}

/// A change to a slot: parts with what they hold from now on, or that they go.
type Changes = Vec<(String, Option<Vec<u8>>)>;

enum Part<'a> {
    New(&'a [u8]),
    Kept(PathBuf),
}

/// Of each slot this process has written to: the version there was before that.
static AS_IT_BEGAN: Mutex<BTreeMap<PathBuf, u64>> = Mutex::new(BTreeMap::new());

/// Writes a slot's next version beside the one there is, then puts it in its place. What stays is linked.
fn write(root: &Path, name: &str, shown: Option<&str>, changes: &Changes) -> Result<(), HRESULT> {
    let (slot, patience) = (slot_folder(root, name), Patience::of(PATIENCE));
    let (before, highest) = match patience.with(|| latest(&slot)) {
        Ok(before) => {
            let highest = before.as_ref().map_or(0, |before| before.highest);
            (before, highest)
        }
        // (Or the slot could never be saved to again.)
        Err(e) if e.kind() == ErrorKind::InvalidData => (None, set_aside(&slot, &patience).map_err(|e| failed(name, &e))?),
        Err(e) => return Err(failed(name, &e)),
    };
    if before.as_ref().is_some_and(|before| before.name != name) {
        return Err(NO_ACCESS);
    }
    let mut parts: Vec<(&str, Part)> = Vec::new();
    let mut goes = 0;
    for (n, (part, size)) in before.iter().flat_map(|before| before.parts.iter().enumerate().map(move |(n, part)| (before.folder.join(n.to_string()), part))) {
        if changes.iter().any(|(changed, _)| changed == part) {
            goes += size;
        } else {
            parts.push((part, Part::Kept(n)));
        }
    }
    // (The last word on a part counts.)
    for (at, (part, now)) in changes.iter().enumerate() {
        if let Some(now) = now
            && !changes[at + 1..].iter().any(|(later, _)| later == part)
        {
            parts.push((part, Part::New(now)));
        }
    }
    parts.sort_by(|a, b| a.0.cmp(b.0));
    let written: usize = parts.iter().map(|(_, part)| if let Part::New(now) = part { now.len() } else { 0 }).sum();
    if written > AT_ONCE {
        return Err(TOO_MUCH_AT_ONCE);
    }
    if written as u64 > LIMIT.saturating_sub(used(root)) + goes {
        return Err(OVER_THE_LIMIT);
    }
    if written as u64 > free_on_disk(root) {
        return Err(DISK_FULL);
    }
    let number = highest.checked_add(1).ok_or(NO_ACCESS)?;
    let shown = shown.or(before.as_ref().map(|before| &*before.shown)).unwrap_or("");
    commit(&slot, number, name, shown, &parts, &patience).map_err(|e| failed(name, &e))?;
    // The versions before it have had their time, but for two: the last one, and the one there was when the game started. If one evening's saves turn out
    // to be of no use, whatever the reason, those of the evening before are still there. (One that cannot go yet goes with the next.)
    let last = before.map_or(0, |before| before.number);
    let began = *lock(&AS_IT_BEGAN).entry(slot.clone()).or_insert(last);
    for old in versions(&slot).unwrap_or_default().into_iter().filter(|&old| old < number && old != last && old != began) {
        let _ = std::fs::remove_dir_all(slot.join(format!("v{old}")));
    }
    Ok(())
}

/// Puts the versions of a slot out of the way when none of them is whole. Nobody deletes them: somebody may still make something of them. The highest
/// number among them.
fn set_aside(slot: &Path, patience: &Patience) -> Io<u64> {
    let all = versions(slot)?;
    for number in &all {
        let of = |more: &str| slot.join(format!("v{number}{more}"));
        patience.with(|| std::fs::rename(of(""), of(".broken")))?;
    }
    tracing::warn!("saves: {}: none of its {} versions is whole: they are set aside, and it begins anew", slot.display(), all.len());
    Ok(all.first().copied().unwrap_or(0))
}

fn commit(slot: &Path, number: u64, name: &str, shown: &str, parts: &[(&str, Part)], patience: &Patience) -> Io<()> {
    let made = slot.join(format!("v{number}.new"));
    patience.with(|| {
        if itself(&made)?.is_some() {
            std::fs::remove_dir_all(&made)?;
        }
        std::fs::create_dir_all(&made)
    })?;
    let write = |file: &str, bytes: &[u8]| {
        let mut file = std::fs::File::create(made.join(file))?;
        file.write_all(bytes)?;
        file.sync_all()
    };
    for (n, (_, part)) in parts.iter().enumerate() {
        let n = n.to_string();
        patience.with(|| match part {
            Part::New(bytes) => write(&n, bytes),
            // (Not every disk has links.)
            Part::Kept(from) => std::fs::hard_link(from, made.join(&n)).or_else(|_| write(&n, &std::fs::read(from)?)),
        })?;
    }
    patience.with(|| write(COUNT, &(parts.len() as u32).to_le_bytes()))?;
    patience.with(|| write(MANIFEST, &manifest(name, shown, parts.iter().map(|(part, _)| *part))))?;
    let version = slot.join(format!("v{number}"));
    patience.with(|| std::fs::rename(&made, &version))?;
    // (Before anything older goes.)
    let there = patience.with(|| whole(&version))?.is_some_and(|there| there.parts.len() == parts.len());
    if there { Ok(()) } else { Err(Error::other("what was written is not there as a whole")) }
}

/// A slot goes at once under another name, then for good.
fn remove(root: &Path, name: &str) -> Result<(), HRESULT> {
    let slot = slot_folder(root, name);
    let gone = slot.with_extension("gone");
    let moved = Patience::of(PATIENCE).with(|| {
        let _ = std::fs::remove_dir_all(&gone);
        std::fs::rename(&slot, &gone)
    });
    match moved {
        Ok(()) => {
            let _ = std::fs::remove_dir_all(&gone);
            Ok(())
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(failed(name, &e)),
    }
}

/// The name behind a file of the first layout, in which a slot was a folder and each of its parts a file, both named as [`safe`] names them.
fn unsafe_name(file: &str) -> Option<String> {
    let (mut out, mut bytes) = (Vec::new(), file.bytes());
    while let Some(b) = bytes.next() {
        out.push(if b == b'%' {
            let digits = [bytes.next()?, bytes.next()?];
            u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?
        } else {
            b
        });
    }
    let name = String::from_utf8(out).ok().filter(|name| !name.is_empty())?;
    // (Only what `safe` writes: "my notes" is a folder of the player's.)
    safe(&name).eq_ignore_ascii_case(file).then_some(name)
}

/// Saves of the first layout become slots like all others, as the classic version does it (its `migrate`): all of a slot or nothing, never over one
/// there is, and only what was taken over as it stands goes from the old place.
fn take_over(root: &Path) -> Io<usize> {
    let mut taken = 0;
    for entry in std::fs::read_dir(root)? {
        let old = entry?.path();
        let Some(name) = old.file_name().and_then(|f| f.to_str()).and_then(unsafe_name) else { continue };
        if !itself(&old).ok().flatten().is_some_and(|meta| meta.is_dir()) {
            continue;
        }
        match take_over_one(root, &name, &old) {
            Ok(true) => taken += 1,
            Ok(false) => {}
            Err(e) => tracing::warn!("saves: {} stays in its old place: {e}", old.display()),
        }
    }
    Ok(taken)
}

fn take_over_one(root: &Path, name: &str, old: &Path) -> Io<bool> {
    // (One of which no version is whole is an error here: the old one stays for whoever looks into it.)
    if latest(&slot_folder(root, name))?.is_some() {
        return Ok(false);
    }
    let mut parts: Vec<(String, PathBuf, Vec<u8>)> = Vec::new();
    let mut room = LIMIT;
    for entry in std::fs::read_dir(old)? {
        let path = entry?.path();
        let Some(part) = path.file_name().and_then(|f| f.to_str()).and_then(unsafe_name) else { continue };
        let size = itself(&path)?.filter(|meta| meta.is_file()).map(|meta| meta.len());
        room = size.and_then(|size| room.checked_sub(size)).ok_or_else(|| Error::new(ErrorKind::InvalidData, "a part that is none"))?;
        let bytes = std::fs::read(&path)?;
        if parts.iter().any(|(other, ..)| *other == part) || size != Some(bytes.len() as u64) {
            return Err(Error::new(ErrorKind::InvalidData, "a part twice, or changed while it was read"));
        }
        parts.push((part, path, bytes));
    }
    if parts.is_empty() {
        return Ok(false);
    }
    let display = old.join(".display");
    let shown = record(&display)?.map(String::from_utf8).transpose().map_err(|e| Error::new(ErrorKind::InvalidData, e))?;
    parts.sort_by(|a, b| a.0.cmp(&b.0));
    let new: Vec<_> = parts.iter().map(|(part, _, bytes)| (&**part, Part::New(bytes))).collect();
    commit(&slot_folder(root, name), 1, name, shown.as_deref().unwrap_or(""), &new, &Patience::of(PATIENCE))?;
    let shown = shown.map(|shown| (display, shown.into_bytes()));
    for (path, bytes) in parts.into_iter().map(|(_, path, bytes)| (path, bytes)).chain(shown) {
        if std::fs::read(&path).is_ok_and(|now| now == bytes) {
            let _ = std::fs::remove_file(path);
        }
    }
    let _ = std::fs::remove_dir(old);
    Ok(true)
}

/// Parts of a slot with what they hold: those asked for, in that order, or all.
fn read(root: &Path, name: &str, wanted: Option<Vec<String>>) -> Result<Vec<(String, Vec<u8>)>, HRESULT> {
    if name == SETTINGS && !cfg!(test) {
        crate::player::title::start("the title reads its settings");
    }
    let (slot, patience) = (slot_folder(root, name), Patience::of(PATIENCE));
    // (The game reads a part of every slot for its list, and gives the list up if it cannot.)
    let failed = |e: Error| {
        if of_windows(&e) {
            lock(&OUT_OF_REACH).insert(slot.clone());
        }
        failed(name, &e)
    };
    let saved = patience.with(|| latest(&slot)).map_err(&failed)?.ok_or(NO_SUCH_PART)?;
    let wanted: Vec<usize> = match wanted {
        None => (0..saved.parts.len()).collect(),
        Some(names) => {
            let place = |name: &String| saved.parts.iter().position(|(part, _)| part == name);
            names.iter().map(place).collect::<Option<_>>().ok_or(NO_SUCH_PART)?
        }
    };
    let read = |n: usize| {
        let (part, size) = &saved.parts[n];
        let mut bytes = Vec::with_capacity(*size as usize + 1);
        std::fs::File::open(saved.folder.join(n.to_string()))?.take(size + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 != *size {
            return Err(Error::new(ErrorKind::InvalidData, "a part changed while it was read"));
        }
        Ok((part.clone(), bytes))
    };
    wanted.into_iter().map(|n| patience.with(|| read(n))).collect::<Io<_>>().map_err(failed)
}

// ---- As the game asks for it -------------------------------------------------------------------------------------------------------------

/// The saves of a player and a configuration, one slot of them, and changes to it.
pub(super) struct Store(Place);
enum Place {
    /// The folder of the configuration in that of the profile in use, which can be another one until the game lists the saves (`player::profiles`).
    Profile { saves: PathBuf, configuration: String },
    /// Always this folder.
    #[cfg(test)]
    Fixed(PathBuf),
}

impl Store {
    fn root(&self) -> PathBuf {
        let (saves, configuration) = match &self.0 {
            Place::Profile { saves, configuration } => (saves, configuration),
            #[cfg(test)]
            Place::Fixed(root) => return root.clone(),
        };
        let root = saves.join(profiles::user()).join(configuration);
        if !root.is_dir()
            && let Err(e) = std::fs::create_dir_all(&root)
        {
            tracing::warn!("saves: {}: {e}", root.display());
        }
        root
    }
}

pub(super) struct Slot {
    root: PathBuf,
    name: String,
}
#[derive(Clone)]
pub(super) struct Update {
    root: PathBuf,
    name: String,
    shown: Option<String>,
    changes: Changes,
}

#[repr(C)]
pub(super) struct SlotInfo {
    name: *const c_char,
    shown: *const c_char,
    parts: u32,
    bytes: u64,
    /// Seconds since 1970.
    changed: i64,
    elsewhere_newer: bool,
}
#[repr(C)]
pub(super) struct PartInfo {
    name: *const c_char,
    bytes: u32,
}
/// A part as it is read: behind all of them stand their names and contents.
#[repr(C)]
struct PartRead {
    name: usize,
    bytes: u32,
    data: usize,
}

type OfSlot = extern "system" fn(*const SlotInfo, *mut c_void) -> bool;
type OfPart = extern "system" fn(*const PartInfo, *mut c_void) -> bool;

fn give<T>(value: T) -> usize {
    Box::into_raw(Box::new(value)) as usize
}

/// # Safety
/// `handle` is nothing or one of [`give`]'s that has not been closed.
unsafe fn held<'a, T>(handle: *const T) -> Result<&'a T, HRESULT> {
    // SAFETY: by contract.
    unsafe { handle.as_ref() }.ok_or(E_INVALIDARG)
}

/// # Safety
/// As for [`held`]; nobody uses it any more.
unsafe fn close<T>(handle: *mut T) {
    if !handle.is_null() {
        // SAFETY: by contract.
        drop(unsafe { Box::from_raw(handle) });
    }
}

fn c_string(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

/// `folder/folder/file` of letters, digits and a few signs.
fn slot_name(name: *const c_char) -> Result<String, HRESULT> {
    let name = text(name).ok_or(E_INVALIDARG)?;
    let (folders, file) = name.rsplit_once('/').unwrap_or(("", &name));
    let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let good = name.len() <= 256
        && folders.bytes().all(|b| plain(b) || b == b'/')
        && !file.is_empty()
        && !file.ends_with('.')
        && !file.contains("..")
        && file.bytes().all(|b| plain(b) || b == b'.' || b == b'-');
    if good { Ok(name) } else { Err(BAD_NAME) }
}

pub(super) extern "system" fn open_async(_user: usize, configuration: *const c_char, _on_demand: bool, block: *mut Block) -> HRESULT {
    let open = || {
        let configuration = text(configuration).filter(|name| !name.is_empty()).unwrap_or_else(|| "default".into());
        let (saves, configuration) = (game().saves.clone(), safe(&configuration));
        let root = saves.join(profiles::user()).join(&configuration);
        let patience = Patience::of(PATIENCE);
        patience.with(|| std::fs::create_dir_all(&root)).map_err(|e| failed(&configuration, &e))?;
        let _turn = turn();
        // (Of every profile: another one can be picked after this.)
        for there in (0..profiles::COUNT).map(|n| profiles::folder_of(&saves, n).join(&configuration)).filter(|there| there.is_dir()) {
            match take_over(&there) {
                Ok(0) => {}
                Ok(n) => tracing::info!("saves: {n} of the first layout taken over in {}", there.display()),
                Err(e) => tracing::warn!("saves: {}: {e}", there.display()),
            }
        }
        for entry in std::fs::read_dir(&root).into_iter().flatten().flatten() {
            let file = entry.file_name().to_string_lossy().into_owned();
            if file.strip_suffix(".gone").is_some_and(is_slot_folder) {
                // The rest of a slot that was removed.
                let _ = std::fs::remove_dir_all(entry.path());
            } else if !is_slot_folder(&file) {
                tracing::warn!("saves: {file} is no slot of ours and is left alone");
            }
        }
        if let Some(why) = settings_missing(&root, SETTINGS).filter(|_| !cfg!(test)) {
            crate::player::title::start_later(why);
        }
        let slots = folders(&root).map_or(0, |all| all.len());
        tracing::info!("saves: {slots} slots, {} bytes, in {}", used(&root), root.display());
        Ok(Outcome::of(give(Store(Place::Profile { saves, configuration }))))
    };
    answered(block, open())
}

/// What came out of a call that gives a handle.
pub(super) extern "system" fn opened(block: *mut Block, out: *mut usize) -> HRESULT {
    outcome(block).map_or_else(|e| e, |store: usize| put(out, store))
}

pub(super) extern "system" fn close_store(store: *mut Store) {
    // SAFETY: the game's handle, given back.
    unsafe { close(store) }
}
pub(super) extern "system" fn close_slot(slot: *mut Slot) {
    // SAFETY: as above.
    unsafe { close(slot) }
}
pub(super) extern "system" fn close_update(update: *mut Arc<Update>) {
    // SAFETY: as above.
    unsafe { close(update) }
}

pub(super) extern "system" fn room_async(store: *const Store, block: *mut Block) -> HRESULT {
    // SAFETY: the game's handle.
    let store = unsafe { held(store) };
    answered(
        block,
        store.map(|store| {
            let _turn = turn();
            Outcome::of(room_left(&store.root()) as i64)
        }),
    )
}
pub(super) extern "system" fn room(block: *mut Block, out: *mut i64) -> HRESULT {
    outcome(block).map_or_else(|e| e, |bytes: i64| put(out, bytes))
}

pub(super) extern "system" fn remove_async(store: *const Store, name: *const c_char, block: *mut Block) -> HRESULT {
    // SAFETY: the game's handle.
    let gone = unsafe { held(store) }.and_then(|store| {
        let name = slot_name(name)?;
        let _turn = turn();
        let gone = remove(&store.root(), &name);
        tracing::info!("saves: {name} removed: {gone:?}");
        gone
    });
    answered(block, gone.map(|()| Outcome::nothing()))
}
/// The answer of work that has no more to say.
pub(super) extern "system" fn plain_answer(block: *mut Block) -> HRESULT {
    tasks::status(block, false)
}

fn tell_of(root: &Path, which: Option<&str>, context: *mut c_void, tell: OfSlot) -> HRESULT {
    let about = |saved: Saved| {
        let changed = std::fs::metadata(saved.folder.join(MANIFEST)).and_then(|meta| meta.modified());
        let since = changed.ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok()).map_or(0, |since| since.as_secs());
        (c_string(&saved.name), c_string(&saved.shown), saved.parts.len(), saved.bytes(), since)
    };
    let found: Vec<_> = {
        let _turn = turn();
        let patience = Patience::of(PATIENCE);
        let slots = match which {
            Some(name) => {
                let slot = slot_folder(root, name);
                patience.with(|| latest(&slot)).map(|saved| saved.into_iter().filter(|saved| saved.name == name).collect::<Vec<_>>())
            }
            None => slots(root, &patience, &OUT_OF_REACH),
        };
        match slots {
            Ok(slots) => slots.into_iter().map(about).collect(),
            Err(e) => return failed(which.unwrap_or("which there are"), &e),
        }
    };
    for (name, shown, parts, bytes, since) in &found {
        let info = SlotInfo {
            name: name.as_ptr(),
            shown: shown.as_ptr(),
            parts: *parts as u32,
            bytes: *bytes,
            changed: *since as i64,
            elsewhere_newer: false,
        };
        if !tell(&info, context) {
            break;
        }
    }
    S_OK
}

pub(super) extern "system" fn slot_info(store: *const Store, name: *const c_char, context: *mut c_void, tell: Option<OfSlot>) -> HRESULT {
    // SAFETY: the game's handle.
    let (Ok(store), Some(tell)) = (unsafe { held(store) }, tell) else { return E_INVALIDARG };
    slot_name(name).map_or_else(|e| e, |name| {
        let root = store.root();
        queried(&root, &name);
        tell_of(&root, Some(&name), context, tell)
    })
}

pub(super) extern "system" fn each_slot(store: *const Store, context: *mut c_void, tell: Option<OfSlot>) -> HRESULT {
    // SAFETY: the game's handle.
    let (Ok(store), Some(tell)) = (unsafe { held(store) }, tell) else { return E_INVALIDARG };
    // From here the game keeps what it lists: the profile stays.
    profiles::settle();
    tell_of(&store.root(), None, context, tell)
}

pub(super) extern "system" fn slot(store: *const Store, name: *const c_char, out: *mut usize) -> HRESULT {
    // SAFETY: the game's handle.
    let slot = unsafe { held(store) }.and_then(|store| {
        let name = slot_name(name)?;
        // One of the player's saves in hand: the profile stays, listed or not.
        if name.starts_with("SARC") {
            profiles::settle();
        }
        Ok(Slot { root: store.root(), name })
    });
    slot.map_or_else(|e| e, |slot| put(out, give(slot)))
}

/// The game's own settings, asked for at its start: its title screen comes next.
const SETTINGS: &str = "SettingsProfileSettings";

/// Why the profiles' row starts at a query of `name`: the game's settings, which this profile does not have. The game then never reads them ([`read`]).
fn settings_missing(root: &Path, name: &str) -> Option<&'static str> {
    (name == SETTINGS && !matches!(latest(&slot_folder(root, name)), Ok(Some(_)))).then_some("this profile has no settings yet")
}

/// The game asks what `name` holds, without reading it.
fn queried(root: &Path, name: &str) {
    let missing = {
        let _turn = turn();
        settings_missing(root, name)
    };
    if let Some(why) = missing.filter(|_| !cfg!(test)) {
        crate::player::title::start(why);
    }
}

/// Every part of a slot whose name begins with `begins`.
pub(super) extern "system" fn each_part(slot: *const Slot, begins: *const c_char, context: *mut c_void, tell: Option<OfPart>) -> HRESULT {
    // SAFETY: the game's handle.
    let (Ok(slot), Some(tell)) = (unsafe { held(slot) }, tell) else { return E_INVALIDARG };
    let begins = text(begins).unwrap_or_default();
    queried(&slot.root, &slot.name);
    let saved = {
        let _turn = turn();
        let folder = slot_folder(&slot.root, &slot.name);
        Patience::of(PATIENCE).with(|| latest(&folder))
    };
    let parts = match saved {
        Ok(saved) => saved.map_or_else(Vec::new, |saved| saved.parts),
        Err(e) => {
            let _ = failed(&slot.name, &e);
            return S_OK;
        }
    };
    for (name, bytes) in parts.iter().filter(|(name, _)| name.starts_with(&begins)) {
        let Ok(bytes) = u32::try_from(*bytes) else { return NO_ACCESS };
        let name = c_string(name);
        if !tell(&PartInfo { name: name.as_ptr(), bytes }, context) {
            break;
        }
    }
    S_OK
}

/// # Safety
/// `names` is nothing (all parts) or that many texts.
unsafe fn wanted(names: *const *const c_char, count: u32) -> Option<Vec<String>> {
    if names.is_null() {
        return None;
    }
    // SAFETY: by contract.
    let names = unsafe { std::slice::from_raw_parts(names, count as usize) };
    Some(names.iter().map(|&name| text(name).unwrap_or_default()).collect())
}

type Parts = Vec<(String, Vec<u8>)>;

/// The records, then every name with its end and its contents, without gaps: the game reckons the room for them itself.
fn room_for(parts: &Parts) -> usize {
    parts.iter().map(|(name, bytes)| size_of::<PartRead>() + name.len() + 1 + bytes.len()).sum()
}

/// # Safety
/// `size` bytes at `out` are the caller's to give.
unsafe fn lay_out(parts: &Parts, out: *mut u8, size: usize) -> Result<u32, HRESULT> {
    if parts.is_empty() {
        return Ok(0);
    }
    if out.is_null() || size < room_for(parts) {
        return Err(NO_ROOM_GIVEN);
    }
    let mut at = parts.len() * size_of::<PartRead>();
    for (n, (name, bytes)) in parts.iter().enumerate() {
        // SAFETY: within the room reckoned above.
        unsafe {
            let (name_at, data_at) = (out.add(at), out.add(at + name.len() + 1));
            name_at.copy_from_nonoverlapping(name.as_ptr(), name.len());
            name_at.add(name.len()).write(0);
            data_at.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            let record = PartRead { name: name_at as usize, bytes: bytes.len() as u32, data: data_at as usize };
            out.cast::<PartRead>().add(n).write_unaligned(record);
        }
        at += name.len() + 1 + bytes.len();
    }
    Ok(parts.len() as u32)
}

/// # Safety
/// As for [`wanted`].
unsafe fn read_now(slot: *const Slot, names: *const *const c_char, count: u32) -> Result<Parts, HRESULT> {
    // SAFETY: the game's handle, and by contract.
    let (slot, names) = unsafe { (held(slot)?, wanted(names, count)) };
    let _turn = turn();
    read(&slot.root, &slot.name, names)
}

pub(super) extern "system" fn read_parts(slot: *const Slot, names: *const *const c_char, count: *mut u32, size: usize, out: *mut u8) -> HRESULT {
    // SAFETY: the caller's count (how many are asked for, then how many there are), names and room.
    let laid = unsafe {
        let asked = count.as_ref().copied().unwrap_or(0);
        read_now(slot, names, asked).and_then(|parts| lay_out(&parts, out, size))
    };
    laid.map_or_else(|e| e, |parts| put(count, parts))
}

pub(super) extern "system" fn read_async(slot: *const Slot, names: *const *const c_char, count: u32, block: *mut Block) -> HRESULT {
    // SAFETY: the caller's names.
    let parts = unsafe { read_now(slot, names, count) };
    answered(
        block,
        parts.map(|parts| {
            let room = room_for(&parts);
            Outcome::sized(parts, room)
        }),
    )
}

pub(super) extern "system" fn parts_read(block: *mut Block, size: usize, out: *mut u8, count: *mut u32) -> HRESULT {
    let mut needed = 0;
    let answer = tasks::size(block, &mut needed);
    if answer.is_err() {
        return answer;
    }
    // (Too little room leaves them there for the next try.)
    if size < needed || (out.is_null() && needed > 0) {
        return NO_ROOM_GIVEN;
    }
    // SAFETY: the caller's room.
    let laid = outcome::<Parts>(block).and_then(|parts| unsafe { lay_out(&parts, out, size) });
    laid.map_or_else(|e| e, |parts| put(count, parts))
}

pub(super) extern "system" fn update(slot: *const Slot, shown: *const c_char, out: *mut usize) -> HRESULT {
    // SAFETY: the game's handle.
    let Ok(slot) = (unsafe { held(slot) }) else { return E_INVALIDARG };
    let update = Update { root: slot.root.clone(), name: slot.name.clone(), shown: text(shown), changes: Vec::new() };
    put(out, give(Arc::new(update)))
}

pub(super) extern "system" fn write_part(update: *mut Arc<Update>, name: *const c_char, data: *const u8, size: usize) -> HRESULT {
    // SAFETY: the game's handle, which one thread uses at a time.
    let (Some(update), Some(name)) = (unsafe { update.as_mut() }, text(name)) else { return E_INVALIDARG };
    if name.is_empty() || (data.is_null() && size > 0) {
        return E_INVALIDARG;
    }
    if size > AT_ONCE {
        return TOO_MUCH_AT_ONCE;
    }
    // SAFETY: the caller's bytes.
    let bytes = if size == 0 { Vec::new() } else { unsafe { std::slice::from_raw_parts(data, size) }.to_vec() };
    Arc::make_mut(update).changes.push((name, Some(bytes)));
    S_OK
}

/// The update goes to disk behind the game's back, in the order it was handed in; from then on nothing can call it off.
pub(super) extern "system" fn write_async(update: *const Arc<Update>, block: *mut Block) -> HRESULT {
    // SAFETY: the game's handle; the update itself is shared, not copied.
    let update = match unsafe { held(update) } {
        Ok(update) => update.clone(),
        Err(e) => return e,
    };
    let call = match tasks::begin(block) {
        Ok(call) => call,
        Err(e) => return e,
    };
    call.take();
    let (asked, ticket) = (Instant::now(), ticket());
    tasks::on_the_pool(Box::new(move || {
        let done = {
            let _turn = ticket.come();
            write(&update.root, &update.name, update.shown.as_deref(), &update.changes)
        };
        let bytes: usize = update.changes.iter().filter_map(|(_, bytes)| bytes.as_ref().map(Vec::len)).sum();
        let after = asked.elapsed().as_millis();
        tracing::info!("saves: {}: {} parts, {bytes} bytes, after {after} ms: {done:?}", update.name, update.changes.len());
        call.finish(done.map(|()| Outcome::nothing()));
    }));
    S_OK
}

#[cfg(test)]
mod tests {
    use super::super::tasks::tests::block;
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

    #[test]
    fn the_last_of_a_disk_stays_free() {
        const GIB: u64 = 1 << 30;
        for (asked, stays) in [(None, None), (Some("2048"), Some(2 * GIB)), (Some(" 8192 "), Some(8 * GIB)), (Some("2047"), None), (Some("much"), None)] {
            assert_eq!(asked_to_stay(asked), stays, "{asked:?}");
        }
        assert!(enough(5 * GIB, GIB, 4 * GIB) && !enough(5 * GIB, GIB + 1, 4 * GIB) && !enough(3 * GIB, 0, 4 * GIB));
        // (Nobody knows how much there is.)
        assert!(!enough(u64::MAX, 1, 4 * GIB));
    }

    /// A folder of the test's own, gone with it.
    struct Folder(PathBuf);
    impl Folder {
        fn new() -> Folder {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let folder = std::env::temp_dir().join(format!("tequila-saves-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed)));
            std::fs::create_dir_all(&folder).unwrap();
            Folder(folder)
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn new(name: &str, bytes: &[u8]) -> (String, Option<Vec<u8>>) {
        (name.into(), Some(bytes.to_vec()))
    }
    fn all(root: &Path, name: &str) -> Vec<(String, Vec<u8>)> {
        read(root, name, None).unwrap()
    }
    fn listed(root: &Path) -> Vec<Saved> {
        slots(root, &Patience::of(PATIENCE), &OUT_OF_REACH).unwrap()
    }

    #[test]
    fn saves_of_the_first_layout_are_taken_over_whole_or_not_at_all() {
        let folder = Folder::new();
        let root = &folder.0;
        let old = |slot: &str, files: &[(&str, &[u8])]| {
            std::fs::create_dir_all(root.join(slot)).unwrap();
            files.iter().for_each(|(file, bytes)| std::fs::write(root.join(slot).join(file), bytes).unwrap());
        };
        old("SARC0001", &[("Save%20Game%20Data", b"abc"), ("Header", b"h"), (".display", b"Save 1"), ("notes.txt", b"mine")]);
        old("SARC0002", &[("Data", b"xyz")]);
        old("my notes", &[("Data", b"n")]);
        old("Empty", &[("save.bak", b"b")]);
        // One that is there already is not written over, and its old files stay.
        write(root, "Player", Some("P"), &vec![new("a", b"new")]).unwrap();
        old("Player", &[("a", b"old")]);
        // A part that is a folder: nothing of the slot is taken over.
        old("Half", &[("a", b"1")]);
        std::fs::create_dir(root.join("Half").join("b")).unwrap();
        assert_eq!(take_over(root).unwrap(), 2);
        assert_eq!(all(root, "SARC0001"), [("Header".into(), b"h".to_vec()), ("Save Game Data".into(), b"abc".to_vec())]);
        assert_eq!(all(root, "SARC0002"), [("Data".into(), b"xyz".to_vec())]);
        assert_eq!(all(root, "Player"), [("a".into(), b"new".to_vec())]);
        let names: Vec<_> = listed(root).into_iter().map(|saved| (saved.name, saved.shown)).collect();
        assert_eq!(names, [("Player", "P"), ("SARC0001", "Save 1"), ("SARC0002", "")].map(|(a, b)| (a.to_owned(), b.to_owned())));
        assert!(root.join("SARC0001").join("notes.txt").is_file() && !root.join("SARC0001").join("Header").exists() && !root.join("SARC0002").exists());
        for stays in ["my notes/Data", "Empty/save.bak", "Player/a", "Half/a"] {
            assert!(root.join(stays).is_file(), "{stays}");
        }
        assert_eq!(take_over(root).unwrap(), 0);
        assert_eq!(unsafe_name("a%2Fb").as_deref(), Some("a/b"));
        assert_eq!((unsafe_name("a%2"), unsafe_name("a.b"), unsafe_name("SARC0001~0123456789abcdef")), (None, None, None));
    }

    #[test]
    fn a_slot_is_what_was_written_last() {
        let folder = Folder::new();
        let root = &folder.0;
        assert_eq!(read(root, "Player", None), Err(NO_SUCH_PART));
        write(root, "Player", Some("Player One"), &vec![new("b", b"22"), new("a", b"1")]).unwrap();
        assert_eq!(all(root, "Player"), [("a".into(), b"1".to_vec()), ("b".into(), b"22".to_vec())]);
        // One part changes, one goes, one comes; what is said last counts; the name to show stays.
        write(root, "Player", None, &vec![new("c", b"x"), ("a".into(), None), new("c", b"333")]).unwrap();
        assert_eq!(all(root, "Player"), [("b".into(), b"22".to_vec()), ("c".into(), b"333".to_vec())]);
        let [saved] = &listed(root)[..] else { panic!("one slot") };
        assert_eq!((&*saved.name, &*saved.shown, saved.bytes(), saved.number, saved.highest), ("Player", "Player One", 5, 2, 2));
        assert_eq!(read(root, "Player", Some(vec!["c".into()])).unwrap(), [("c".into(), b"333".to_vec())]);
        assert_eq!(read(root, "Player", Some(vec!["a".into()])), Err(NO_SUCH_PART));
        remove(root, "Player").unwrap();
        remove(root, "Player").unwrap();
        assert!(listed(root).is_empty());
        assert_eq!(std::fs::read_dir(root).unwrap().count(), 0);
    }

    #[test]
    fn the_last_version_stays_and_the_one_the_game_began_with() {
        let folder = Folder::new();
        let root = &folder.0;
        let slot = slot_folder(root, "Player");
        let save = |n: u8| write(root, "Player", None, &vec![new("one", &[n])]).unwrap();
        // The evening before: this process has not written to the slot yet.
        [1, 2, 3].into_iter().for_each(save);
        assert_eq!(versions(&slot).unwrap(), [3, 2]);
        lock(&AS_IT_BEGAN).remove(&slot);
        // From then on it has the one from before for as long as it runs.
        save(4);
        assert_eq!(versions(&slot).unwrap(), [4, 3]);
        [5, 6, 7].into_iter().for_each(save);
        assert_eq!(versions(&slot).unwrap(), [7, 6, 3]);
        assert_eq!(all(root, "Player"), [("one".into(), vec![7])]);
        // The newest broke: the one before it counts, and the next is higher than both.
        std::fs::remove_file(slot.join("v7/0")).unwrap();
        assert_eq!(all(root, "Player"), [("one".into(), vec![6])]);
        save(8);
        assert_eq!(versions(&slot).unwrap(), [8, 6, 3]);
        assert_eq!(listed(root)[0].bytes(), 1, "only the last one counts for the room there is");
    }

    /// Somebody else has a file open: `others` says with what others may do meanwhile.
    fn held_open(path: &Path, others: u32) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt as _;
        std::fs::File::options().read(true).share_mode(others).open(path).unwrap()
    }

    #[test]
    fn what_somebody_looks_into_for_a_moment_is_waited_for() {
        const ALL: u32 = 7;
        let folder = Folder::new();
        let root = &folder.0;
        let slot = slot_folder(root, "Player");
        write(root, "Player", None, &vec![new("one", b"1"), new("two", b"2")]).unwrap();
        // A scanner has the next version's first file open as soon as it is there, whatever it lets others do. Windows renames no folder then.
        let scanner = {
            let file = slot.join("v2.new/0");
            std::thread::spawn(move || {
                let began = Instant::now();
                while !file.exists() && began.elapsed() < Duration::from_secs(5) {
                    std::hint::spin_loop();
                }
                let held = held_open(&file, ALL);
                std::thread::sleep(Duration::from_millis(400));
                let there = file.exists();
                drop(held);
                there
            })
        };
        write(root, "Player", None, &vec![new("one", b"11")]).unwrap();
        assert!(scanner.join().unwrap(), "it was renamed all the same: the test shows nothing");
        assert_eq!(all(root, "Player"), [("one".into(), b"11".to_vec()), ("two".into(), b"2".to_vec())]);
        // Another one lets nobody read a file for a while: it is not taken for a slot with nothing in it.
        for name in ["manifest", "blobs", "0"] {
            let held = held_open(&slot.join("v2").join(name), 0);
            let ends = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(200));
                drop(held);
            });
            assert_eq!((listed(root).len(), all(root, "Player").len()), (1, 2));
            ends.join().unwrap();
        }
    }

    #[test]
    fn a_list_without_a_slot_that_cannot_be_read_is_an_error() {
        extern "system" fn count(_: *const SlotInfo, context: *mut c_void) -> bool {
            // SAFETY: this test's number.
            unsafe { *context.cast::<u32>() += 1 };
            true
        }
        let folder = Folder::new();
        let root = &folder.0;
        for name in ["a", "b", "c"] {
            write(root, name, None, &vec![new("one", b"1")]).unwrap();
        }
        let store = Store(Place::Fixed(root.clone()));
        let list = || {
            let mut told = 0_u32;
            (each_slot(&store, (&raw mut told).cast(), Some(count)), told)
        };
        assert_eq!(list(), (S_OK, 3));
        // One that is broken for good has nothing to go on with, and is left out.
        std::fs::remove_file(slot_folder(root, "c").join("v1/0")).unwrap();
        assert_eq!(list(), (S_OK, 2));
        let held = held_open(&slot_folder(root, "b").join("v1/manifest"), 0);
        let began = Instant::now();
        assert_eq!(list(), (NO_ACCESS, 0));
        assert!(began.elapsed() < PATIENCE + Duration::from_secs(1));
        // It stays so: the others can be played, it costs no time any more, and nobody writes over it.
        let began = Instant::now();
        assert_eq!(list(), (S_OK, 1));
        let told = |name: &std::ffi::CStr| {
            let mut told = 0_u32;
            (slot_info(&store, name.as_ptr(), (&raw mut told).cast(), Some(count)), told)
        };
        assert_eq!((told(c"a"), told(c"nobody")), ((S_OK, 1), (S_OK, 0)));
        assert_eq!(used(root), 1);
        write(root, "a", None, &vec![new("one", b"22")]).unwrap();
        assert!(began.elapsed() < Duration::from_secs(1), "{:?}", began.elapsed());
        assert_eq!(write(root, "b", None, &vec![new("one", b"over it")]), Err(NO_ACCESS));
        drop(held);
        assert_eq!((list(), told(c"b")), ((S_OK, 2), (S_OK, 1)));
        assert_eq!(all(root, "b"), [("one".into(), b"1".to_vec())]);
        // One with a part that cannot be read looks as good as any, until somebody wants to read it.
        let held = held_open(&slot_folder(root, "b").join("v1/0"), 0);
        assert_eq!(list(), (S_OK, 2));
        assert_eq!(read(root, "b", None), Err(NO_ACCESS));
        assert_eq!((list(), list()), ((S_OK, 1), (S_OK, 1)));
        // Several with the same trouble are one error.
        drop(held);
        assert_eq!(list(), (S_OK, 2));
        let held = [("a", "v2"), ("b", "v1")].map(|(slot, version)| held_open(&slot_folder(root, slot).join(version).join(MANIFEST), 0));
        assert_eq!((list(), list()), ((NO_ACCESS, 0), (S_OK, 0)));
        drop(held);
        assert_eq!(list(), (S_OK, 2));
    }

    #[test]
    fn the_files_are_those_of_the_saves_there_are() {
        let folder = Folder::new();
        let root = &folder.0;
        write(root, "SARC0015", Some("SARC0015"), &vec![new("Save Game Header", b"head"), new("Save Game Data", b"data")]).unwrap();
        let slot = root.join("SARC0015~f3ad35e1a05a7da0");
        let version = slot.join("v1");
        assert_eq!(std::fs::read(version.join("0")).unwrap(), b"data");
        assert_eq!(std::fs::read(version.join("1")).unwrap(), b"head");
        assert_eq!(std::fs::read(version.join("blobs")).unwrap(), [2, 0, 0, 0]);
        let manifest = std::fs::read(version.join("manifest")).unwrap();
        assert_eq!(manifest, b"\x08\0\0\0SARC0015\x08\0\0\0SARC0015\x0E\0\0\0Save Game Data\x10\0\0\0Save Game Header");
        assert_eq!(std::fs::read_dir(&version).unwrap().count(), 4);
        // A slot's name in full: folders, signs, length.
        assert_eq!(slot_folder(Path::new(""), "a/b.c").to_str().unwrap().split('~').next(), Some("a%2Fb%2Ec"));
        assert!(slot_folder(Path::new(""), &"x".repeat(200)).to_str().unwrap().len() == 117);
        // Saves of before the count.
        std::fs::remove_file(version.join("blobs")).unwrap();
        assert_eq!(all(root, "SARC0015").len(), 2);
    }

    #[test]
    fn a_broken_version_does_not_stand_in_for_a_whole_one() {
        let folder = Folder::new();
        let root = &folder.0;
        write(root, "test", None, &vec![new("one", b"last good")]).unwrap();
        let slot = slot_folder(root, "test");
        // Cut off, without its part, another slot's, with a wrong count, and half made.
        std::fs::create_dir(slot.join("v2")).unwrap();
        std::fs::write(slot.join("v2/manifest"), b"\x04\0\0\0te").unwrap();
        std::fs::create_dir(slot.join("v3")).unwrap();
        std::fs::write(slot.join("v3/manifest"), manifest("test", "", ["missing"].into_iter())).unwrap();
        assert!(commit(&slot, 4, "another", "", &[("one", Part::New(b"wrong slot"))], &Patience::of(PATIENCE)).is_err());
        commit(&slot, 5, "test", "", &[("one", Part::New(b"wrong count"))], &Patience::of(PATIENCE)).unwrap();
        std::fs::write(slot.join("v5/blobs"), [9, 0, 0, 0]).unwrap();
        std::fs::create_dir(slot.join("v6.new")).unwrap();
        std::fs::write(slot.join("v6.new/0"), b"half").unwrap();
        assert_eq!(all(root, "test"), [("one".into(), b"last good".to_vec())]);
        // Reading leaves everything where it is; the next one is higher than all of them, and then they go.
        assert_eq!(versions(&slot).unwrap(), [5, 4, 3, 2, 1]);
        write(root, "test", None, &vec![new("one", b"next")]).unwrap();
        assert_eq!(versions(&slot).unwrap(), [6, 1]);
        assert_eq!(all(root, "test"), [("one".into(), b"next".to_vec())]);
        // With nothing whole left the slot is not taken for an empty one. What is there stays, out of the way, and the game can save again.
        std::fs::remove_file(slot.join("v6/0")).unwrap();
        std::fs::remove_dir_all(slot.join("v1")).unwrap();
        assert_eq!(read(root, "test", None), Err(NO_ACCESS));
        assert_eq!(versions(&slot).unwrap(), [6]);
        write(root, "test", None, &vec![new("one", b"anew")]).unwrap();
        assert_eq!((versions(&slot).unwrap(), slot.join("v6.broken/manifest").is_file()), (vec![7], true));
        assert_eq!(all(root, "test"), [("one".into(), b"anew".to_vec())]);
    }

    #[test]
    fn what_leads_elsewhere_is_no_save_nor_what_onedrive_marks() {
        let folder = Folder::new();
        let root = &folder.0;
        write(root, "test", None, &vec![new("one", b"1")]).unwrap();
        let version = slot_folder(root, "test").join("v1");
        // (A link needs no rights when it is one of folders.)
        let link = slot_folder(root, "test").join("v2");
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(&version).output().unwrap();
        assert!(made.status.success() && link.join("manifest").is_file(), "{made:?}");
        let why = latest(&slot_folder(root, "test")).unwrap_err();
        assert!(!of_windows(&why) && why.kind() != ErrorKind::InvalidData, "{why}");
        assert_eq!(write(root, "test", None, &vec![new("one", b"2")]), Err(NO_ACCESS));
        std::fs::remove_dir(&link).unwrap();
        assert_eq!(all(root, "test"), [("one".into(), b"1".to_vec())]);
        // A file with a mark like OneDrive's: no link, and refused all the same. (An older version does not stand in for it.)
        write(root, "test", None, &vec![new("one", b"2")]).unwrap();
        let part = slot_folder(root, "test").join("v2").join("0");
        mark(&part);
        assert!(!std::fs::symlink_metadata(&part).unwrap().is_symlink());
        let why = latest(&slot_folder(root, "test")).unwrap_err();
        assert!(why.to_string().starts_with("linked save record") && why.kind() != ErrorKind::InvalidData, "{why}");
        assert_eq!((read(root, "test", None), write(root, "test", None, &vec![new("one", b"3")])), (Err(NO_ACCESS), Err(NO_ACCESS)));
        assert!(listed(root).is_empty());
        // A slot's folder with it is not listed.
        write(root, "other", None, &vec![new("one", b"1")]).unwrap();
        assert_eq!(listed(root).len(), 1);
        let (slot, away) = (slot_folder(root, "other"), root.join("away"));
        std::fs::rename(&slot, &away).unwrap();
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&slot).arg(&away).output().unwrap();
        assert!(made.status.success() && listed(root).is_empty(), "{made:?}");
        std::fs::remove_dir(&slot).unwrap();
    }

    /// Puts a mark on a file that is no link's (a reparse point of nobody's, which needs no rights).
    fn mark(file: &Path) {
        use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn DeviceIoControl(file: *mut c_void, what: u32, from: *const c_void, size: u32, to: *mut c_void, room: u32, got: *mut u32, later: *mut c_void) -> i32;
        }
        const SET_REPARSE_POINT: u32 = 0x0009_00a4;
        // (Its tag, the length of what follows its GUID, the GUID, and that.)
        let mut bytes = [&0x0000_1234_u32.to_le_bytes()[..], &4_u32.to_le_bytes(), &[7; 16], &[1; 4]].concat();
        let file = std::fs::OpenOptions::new().write(true).custom_flags(0x0220_0000).open(file).unwrap();
        let mut got = 0;
        // SAFETY: an open file, and the bytes with their size.
        let done = unsafe {
            DeviceIoControl(file.as_raw_handle(), SET_REPARSE_POINT, bytes.as_mut_ptr().cast(), bytes.len() as u32, std::ptr::null_mut(), 0, &mut got, std::ptr::null_mut())
        };
        assert!(done != 0, "{}", Error::last_os_error());
    }

    #[test]
    fn what_stays_is_linked_and_the_limits_hold() {
        let folder = Folder::new();
        let root = &folder.0;
        write(root, "test", None, &vec![new("big", &[7; 4096]), new("small", b"1")]).unwrap();
        write(root, "test", None, &vec![new("small", b"2")]).unwrap();
        assert_eq!(all(root, "test"), [("big".into(), vec![7; 4096]), ("small".into(), b"2".to_vec())]);
        assert_eq!(room_left(root), (LIMIT - 4097).min(free_on_disk(root)));
        let much = vec![new("much", &vec![0; AT_ONCE + 1])];
        assert_eq!(write(root, "test", None, &much), Err(TOO_MUCH_AT_ONCE));
        assert_eq!(all(root, "test").len(), 2);
        // A full store: files without contents on disk, whose sizes count.
        let full = slot_folder(root, "full");
        commit(&full, 1, "full", "", &[("all", Part::New(b""))], &Patience::of(PATIENCE)).unwrap();
        std::fs::File::options().write(true).open(full.join("v1/0")).unwrap().set_len(LIMIT - 4097).unwrap();
        assert_eq!(write(root, "test", None, &vec![new("small", b"22")]), Err(OVER_THE_LIMIT));
        // What it replaces counts for it.
        assert_eq!(write(root, "test", None, &vec![new("small", b"3")]), Ok(()));
        assert_eq!(room_left(root), 0);
    }

    #[test]
    fn names_the_game_may_not_use() {
        let c = |name: &str| slot_name(c_string(name).as_ptr());
        for good in ["Player", "SARC0015", "a/b/c.d-e", "x_1"] {
            assert_eq!(c(good), Ok(good.into()));
        }
        for bad in ["", "a/", "a b", "../x", "a..b", "a.", "a.b/c", "ä", &"x".repeat(257)] {
            assert_eq!(c(bad), Err(BAD_NAME), "{bad}");
        }
        assert_eq!(slot_name(std::ptr::null()), Err(E_INVALIDARG));
    }

    #[test]
    fn a_profile_without_settings_is_seen_at_the_query() {
        let folder = Folder::new();
        let root = &folder.0;
        let one = |name: &str| write(root, name, None, &Changes::from([new("a", b"1")])).unwrap();
        // A new profile, then one with a save and no settings.
        assert!(settings_missing(root, SETTINGS).is_some());
        one("SARC0015");
        assert!(settings_missing(root, SETTINGS).is_some());
        // Another slot's absence says nothing.
        assert!(settings_missing(root, "Player").is_none());
        // Once it has them, their reading is what starts the row.
        one(SETTINGS);
        assert!(settings_missing(root, SETTINGS).is_none());
        // The query itself writes nothing.
        queried(root, "Player");
        assert!(!slot_folder(root, "Player").exists());
    }

    #[test]
    fn as_the_game_saves_and_loads() {
        let folder = Folder::new();
        let store = give(Store(Place::Fixed(folder.0.clone()))) as *const Store;
        let (name, header, data) = (c_string("SARC0000"), c_string("Save Game Header"), c_string("Save Game Data"));
        let mut handle = 0;
        assert_eq!(slot(store, name.as_ptr(), &mut handle), S_OK);
        let slot_of = handle as *mut Slot;
        // Two saves handed in one after another without waiting; the handle is closed at once.
        let done = [block(std::ptr::null(), std::ptr::null_mut(), None), block(std::ptr::null(), std::ptr::null_mut(), None)];
        for (n, &done) in done.iter().enumerate() {
            assert_eq!(update(slot_of, name.as_ptr(), &mut handle), S_OK);
            let update = handle as *mut Arc<Update>;
            assert_eq!(write_part(update, header.as_ptr(), [n as u8; 8].as_ptr(), 8), S_OK);
            assert_eq!(write_part(update, data.as_ptr(), [n as u8; 100].as_ptr(), 100), S_OK);
            assert_eq!(write_part(update, data.as_ptr(), std::ptr::null(), 100), E_INVALIDARG);
            assert_eq!(write_async(update, done), S_OK);
            close_update(update);
        }
        // Whoever reads now waits for both.
        extern "system" fn note(info: *const PartInfo, context: *mut c_void) -> bool {
            // SAFETY: this test's list, and what it is told of.
            unsafe { (*context.cast::<Vec<(String, u32)>>()).push((text((*info).name).unwrap(), (*info).bytes)) };
            true
        }
        let mut told: Vec<(String, u32)> = Vec::new();
        assert_eq!(each_part(slot_of, std::ptr::null(), (&raw mut told).cast(), Some(note)), S_OK);
        assert_eq!(told, [("Save Game Data".into(), 100), ("Save Game Header".into(), 8)]);
        for done in done {
            assert_eq!(tasks::status(done, true), S_OK);
            assert_eq!(plain_answer(done), S_OK);
        }
        assert!(settle(Duration::from_secs(1)));

        // Read into room the game reckons itself: 24 bytes, the name with its end and the contents of each.
        let room = 24 + 17 + 8 + 24 + 15 + 100;
        let wanted = [header.as_ptr(), data.as_ptr()];
        let mut out = vec![0_u8; room];
        let mut count = 2;
        assert_eq!(read_parts(slot_of, wanted.as_ptr(), &mut count, room - 1, out.as_mut_ptr()), NO_ROOM_GIVEN);
        assert_eq!(read_parts(slot_of, wanted.as_ptr(), &mut count, room, out.as_mut_ptr()), S_OK);
        let check = |out: &[u8]| {
            for (n, (name, bytes)) in [("Save Game Header", 8), ("Save Game Data", 100)].into_iter().enumerate() {
                // SAFETY: a record `lay_out` wrote, and what it leads to.
                unsafe {
                    let part = out.as_ptr().cast::<PartRead>().add(n).read_unaligned();
                    assert_eq!((text(part.name as *const c_char).unwrap(), part.bytes), (name.into(), bytes));
                    assert_eq!(std::slice::from_raw_parts(part.data as *const u8, bytes as usize), vec![1; bytes as usize]);
                }
            }
        };
        assert_eq!(count, 2);
        check(&out);
        // The same behind its back.
        let one = block(std::ptr::null(), std::ptr::null_mut(), None);
        assert_eq!(read_async(slot_of, wanted.as_ptr(), 2, one), S_OK);
        let mut size = 0;
        assert_eq!((tasks::size(one, &mut size), size), (S_OK, room));
        out.fill(0);
        assert_eq!(parts_read(one, room - 1, out.as_mut_ptr(), &mut count), NO_ROOM_GIVEN);
        assert_eq!(parts_read(one, room, out.as_mut_ptr(), &mut count), S_OK);
        check(&out);
        // An empty slot, the room left, and its end.
        assert_eq!(room_async(store, one), S_OK);
        let mut left = 0;
        assert_eq!(super::room(one, &mut left), S_OK);
        assert!(left > 0 && left as u64 <= LIMIT - 108);
        assert_eq!(remove_async(store, name.as_ptr(), one), S_OK);
        assert_eq!(plain_answer(one), S_OK);
        assert_eq!(read_async(slot_of, std::ptr::null(), 0, one), S_OK);
        assert_eq!(plain_answer(one), NO_SUCH_PART);
        close_slot(slot_of);
        close_store(store.cast_mut());
        for block in done.into_iter().chain([one]) {
            // SAFETY: the test's own blocks, all with their answers.
            drop(unsafe { Box::from_raw(block) });
        }
    }

    /// `TEQUILA_TEST_SAVES=<a copy of a configuration's folder>`: each slot written anew has the very files it had. (The oldest had no count of their
    /// parts: that is new then, and right.)
    #[test]
    #[ignore = "needs a copy of saves"]
    fn the_saves_there_are_read_and_written_alike() {
        let from = PathBuf::from(std::env::var_os("TEQUILA_TEST_SAVES").expect("TEQUILA_TEST_SAVES"));
        let folder = Folder::new();
        let slots = listed(&from);
        assert!(!slots.is_empty());
        for saved in slots {
            let changes = all(&from, &saved.name).into_iter().map(|(part, bytes)| (part, Some(bytes))).collect();
            write(&folder.0, &saved.name, Some(&saved.shown), &changes).unwrap();
            let made = latest(&slot_folder(&folder.0, &saved.name)).unwrap().unwrap();
            assert_eq!(made.folder.parent().unwrap().file_name(), saved.folder.parent().unwrap().file_name());
            let files = |of: &Path| {
                let mut files: Vec<_> = std::fs::read_dir(of).unwrap().map(|e| e.unwrap().path()).collect();
                files.sort();
                files.into_iter().map(|f| (f.file_name().unwrap().to_owned(), std::fs::read(f).unwrap())).collect::<Vec<_>>()
            };
            let (mut new, old) = (files(&made.folder), files(&saved.folder));
            let counted = old.iter().any(|(name, _)| name == COUNT);
            if !counted {
                let count = new.iter().position(|(name, _)| name == COUNT).map(|at| new.remove(at).1);
                assert_eq!(count, Some((saved.parts.len() as u32).to_le_bytes().to_vec()), "{}", saved.name);
            }
            assert!(new == old, "{}", saved.name);
            println!("{}: {} parts, {} bytes, alike{}", saved.name, saved.parts.len(), saved.bytes(), if counted { "" } else { ", and counted now" });
        }
    }
}
