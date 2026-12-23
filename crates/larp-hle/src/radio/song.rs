//! The name of the song our station plays, where the title shows the name of a station's.
//!
//! The title gives its interface the keys of two texts, the song's title and its artist; ours have
//! keys of their own, whose texts [`text`] knows, from the file's tags or its name.

use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex};

use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use windows::Win32::UI::Shell::PropertiesSystem::{GPS_DEFAULT, IPropertyStore, SHGetPropertyStoreFromParsingName};
use windows::core::{GUID, PCWSTR};

/// The keys of our songs' titles and artists: these, and the song's number from 1.
const TITLES: u32 = 0xbf1e_0000;
const ARTISTS: u32 = 0xbf1f_0000;
const LONGEST: usize = 120;

/// The number of the song playing, 0 for none.
static PLAYING: AtomicU32 = AtomicU32::new(0);
/// Kept for the whole run: the title is given their addresses.
static TEXTS: LazyLock<Mutex<HashMap<u32, &'static CStr>>> = LazyLock::new(Mutex::default);

fn texts() -> std::sync::MutexGuard<'static, HashMap<u32, &'static CStr>> {
    TEXTS.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn playing() -> Option<u32> {
    Some(PLAYING.load(Ordering::Acquire)).filter(|&k| k != 0)
}

pub(super) fn title_key(song: u32) -> u32 {
    TITLES | song
}

/// 0 when the file says nothing of its artist.
pub(super) fn artist_key(song: u32) -> u32 {
    let key = ARTISTS | song;
    if texts().contains_key(&key) { key } else { 0 }
}

pub(super) fn text(hash: u32) -> Option<*const c_char> {
    if !matches!(hash & 0xffff_0000, TITLES | ARTISTS) {
        return None;
    }
    texts().get(&hash).map(|t| t.as_ptr())
}

/// Song `index` starts. Its tags are read apart: the music does not wait for them.
pub(super) fn plays(index: usize, path: &Path) {
    let song = (index as u32 + 1) & 0xffff;
    if texts().contains_key(&title_key(song)) {
        PLAYING.store(song, Ordering::Release);
        return;
    }
    PLAYING.store(0, Ordering::Release);
    static LAST: AtomicU32 = AtomicU32::new(0);
    LAST.store(song, Ordering::Release);
    let path = path.to_owned();
    let _ = std::thread::Builder::new().name("larp-radio-song".into()).spawn(move || {
        let (title, artist) = name(&path);
        let kept = |text: String| CString::new(text.replace('\0', "")).ok().map(|t| &*Box::leak(t.into_boxed_c_str()));
        {
            let mut texts = texts();
            if let Some(artist) = artist.and_then(kept) {
                texts.insert(ARTISTS | song, artist);
            }
            let Some(title) = kept(title) else { return };
            texts.insert(TITLES | song, title);
        }
        if LAST.load(Ordering::Acquire) == song {
            PLAYING.store(song, Ordering::Release);
        }
    });
}

/// The title and the artist: the tags', else the file name's ("Artist - Title", or all of it).
fn shown(title: Option<String>, artist: Option<String>, file: &str) -> (String, Option<String>) {
    // (`~` starts a code in the title's texts.)
    let clean = |s: &str| {
        let s = s.split_whitespace().collect::<Vec<_>>().join(" ").replace('~', "-");
        Some(s.chars().take(LONGEST).collect::<String>()).filter(|s| !s.is_empty())
    };
    let artist = artist.as_deref().and_then(clean);
    if let Some(title) = title.as_deref().and_then(clean) {
        return (title, artist);
    }
    let named = match file.split_once(" - ") {
        // (A number first is the track's.)
        Some((first, rest)) if clean(first).is_some_and(|f| f.chars().any(|c| !c.is_ascii_digit())) => (clean(rest), clean(first)),
        Some((_, rest)) => (clean(rest), None),
        None => (clean(file), None),
    };
    (named.0.or_else(|| clean(file)).unwrap_or_else(|| "?".to_owned()), artist.or(named.1))
}

fn name(path: &Path) -> (String, Option<String>) {
    let file = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let [title, artist] = tags(path).unwrap_or_default();
    shown(title, artist, &file)
}

/// The title and the artist in the file's tags, as Windows reads them.
fn tags(path: &Path) -> windows::core::Result<[Option<String>; 2]> {
    use std::os::windows::ffi::OsStrExt;
    // PKEY_Title and PKEY_Music_Artist.
    const TITLE: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xf29f85e0_4ff9_1068_ab91_08002b27b3d9), pid: 2 };
    const ARTIST: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x56a3372e_ce9c_11d2_9f0e_006097c686f6), pid: 2 };
    let wide: Vec<u16> = std::path::absolute(path)?.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: COM on this thread, let go of after the store; strings freed as documented.
    unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let read = || -> windows::core::Result<[Option<String>; 2]> {
            let store: IPropertyStore = SHGetPropertyStoreFromParsingName(PCWSTR(wide.as_ptr()), None, GPS_DEFAULT)?;
            Ok([TITLE, ARTIST].map(|key| {
                let text = PropVariantToStringAlloc(&store.GetValue(&key).ok()?).ok()?;
                let owned = text.to_string().ok();
                CoTaskMemFree(Some(text.as_ptr().cast()));
                owned
            }))
        };
        let tags = read();
        if com {
            CoUninitialize();
        }
        tags
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_song_is_named_by_its_tags_else_by_its_file() {
        let s = |t: &str| Some(t.to_owned());
        let named = |t: &str, a: Option<&str>| (t.to_owned(), a.map(str::to_owned));
        assert_eq!(shown(s("Song"), s("Band"), "01 x"), named("Song", Some("Band")));
        assert_eq!(shown(s(" A \n song "), None, "01 x"), named("A song", None));
        assert_eq!(shown(None, s("Band"), "01 x"), named("01 x", Some("Band")));
        assert_eq!(shown(s(" "), s(""), "a ~b~"), named("a -b-", None));
        assert_eq!(shown(None, None, "The Band - The Song - Live"), named("The Song - Live", Some("The Band")));
        assert_eq!(shown(None, None, "01 - Song"), named("Song", None));
        assert_eq!(shown(None, None, "").0, "?");
        assert_eq!(shown(None, None, &"\u{e9}".repeat(300)).0.chars().count(), LONGEST);
    }

    /// An MP3 with an ID3 tag, and one without.
    #[test]
    fn the_tags_are_read_and_the_text_kept() {
        let dir = std::env::temp_dir().join(format!("larp-radio-song-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let frame = |id: &[u8; 4], text: &str| {
            let mut f = id.to_vec();
            f.extend((text.len() as u32 + 1).to_be_bytes());
            f.extend([0, 0, 0]);
            f.extend(text.bytes());
            f
        };
        let body = [frame(b"TIT2", "The Song"), frame(b"TPE1", "The Band")].concat();
        let mut mp3 = b"ID3\x03\0\0\0\0\0".to_vec();
        mp3.push(body.len() as u8);
        mp3.extend(body);
        // Silent frames of 128 kbit/s at 44.1 kHz.
        let silence: Vec<u8> = (0..20).flat_map(|_| [vec![0xff, 0xfb, 0x90, 0x00], vec![0; 413]].concat()).collect();
        mp3.extend(&silence);
        std::fs::write(dir.join("tagged.mp3"), mp3).unwrap();
        std::fs::write(dir.join("No tag \u{e9}.mp3"), silence).unwrap();
        assert_eq!(name(&dir.join("tagged.mp3")), ("The Song".to_owned(), Some("The Band".to_owned())));
        assert_eq!(name(&dir.join("No tag \u{e9}.mp3")), ("No tag \u{e9}".to_owned(), None));
        plays(6, &dir.join("tagged.mp3"));
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while playing().is_none() && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(playing(), Some(7));
        // SAFETY: texts of ours, kept.
        let read = |key| unsafe { CStr::from_ptr(text(key).unwrap()) };
        assert_eq!((read(title_key(7)), read(artist_key(7))), (c"The Song", c"The Band"));
        assert!(text(title_key(8)).is_none() && artist_key(8) == 0 && text(7).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
