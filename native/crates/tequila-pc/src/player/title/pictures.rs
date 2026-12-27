//! The player's own portraits for the save profiles: pictures `1` to `5` (.png, .jpg, .jpeg or
//! .bmp) in the folder "profils" or "profiles" beside the launcher. Read once, on the profiles'
//! own thread, before the row shows; whatever cannot be used leaves the portrait that is built in,
//! with a line in the log. Where there is neither folder one is made, once, with the portraits built in
//! to replace ([`offer`]); from then on it is the player's: it is never completed nor written to.
//!
//! Windows decodes them (WIC). Its calls are declared here instead of asked of the `windows` crate,
//! for the reason in `radio/mf.rs`; each number is a method's place in its interface (`wincodec.h`).

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::core::{GUID, HRESULT, IUnknown, Interface};

use crate::panels::title_row::SIDE;
use crate::player::profiles::COUNT;

const FOLDERS: [&str; 2] = ["profils", "profiles"];
const KINDS: [&str; 4] = ["png", "jpg", "jpeg", "bmp"];
const MOST_BYTES: u64 = 20 << 20;
/// Pictures with a longer side, or more points, are left alone.
const MOST_SIDE: u32 = 16_384;
const MOST_POINTS: u64 = 100_000_000;
/// What shows through a picture's transparent points: the panel's colour.
const BEHIND: [u8; 3] = [18, 14, 24];

/// What the folder is called while it is filled: it gets its name when it is whole.
const UNFINISHED: &str = "profils.partiel";
/// (With the mark by which every Windows' Notepad knows the accents.)
const ABOUT: &str = concat!(
    "\u{feff}FRANÇAIS\r\n\r\n",
    "Ces images sont les portraits des 5 profils de sauvegarde.\r\n",
    "- Pour en changer une : la remplacer par la sienne, en gardant son numéro (1 à 5).\r\n",
    "- Formats : png, jpg, jpeg ou bmp, 20 Mo au plus.\r\n",
    "- Taille conseillée : 320 x 320. Une autre image est recadrée en carré.\r\n",
    "- Image supprimée : le portrait d'origine revient.\r\n",
    "- Les changements se voient au prochain démarrage du jeu.\r\n\r\n\r\n",
    "ENGLISH\r\n\r\n",
    "These pictures are the portraits of the 5 save profiles.\r\n",
    "- To change one: replace it with your own, and keep its number (1 to 5).\r\n",
    "- Formats: png, jpg, jpeg or bmp, 20 MB at most.\r\n",
    "- Recommended size: 320 x 320. Any other picture is cropped to a square.\r\n",
    "- Picture deleted: the original portrait comes back.\r\n",
    "- Changes show the next time the game starts.\r\n",
);

type Portrait = &'static [u8];

/// The portraits of the row: the player's, and where there is none those of `built_in`.
pub(super) fn portraits(built_in: [Portrait; COUNT]) -> [Portrait; COUNT] {
    match std::env::current_exe().ok().and_then(|exe| beside(&exe)) {
        Some(root) => {
            let all = portraits_in(&root, built_in);
            offer(&root, larp_core::i18n::language() == "fr", built_in);
            all
        }
        None => built_in,
    }
}

/// The folder with the launcher, both versions' (the exe is in its `bin\native` or `native`), or the one with the exe.
pub(crate) fn beside(exe: &Path) -> Option<PathBuf> {
    let mut dir = exe.parent()?;
    for name in ["native", "bin"] {
        if dir.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name)) {
            dir = dir.parent()?;
        }
    }
    Some(dir.to_owned())
}

/// Makes the player's folder with the portraits built in, if there is none under either name.
fn offer(root: &Path, french: bool, built_in: [Portrait; COUNT]) {
    // (Also not where one cannot be asked for, or a file has the name.)
    if FOLDERS.iter().any(|folder| root.join(folder).symlink_metadata().is_ok()) {
        return;
    }
    let (folder, about) = if french { (FOLDERS[0], "LISEZ-MOI.txt") } else { (FOLDERS[1], "README.txt") };
    let unfinished = root.join(UNFINISHED);
    let files = || (1..).zip(built_in).map(|(n, p)| (format!("{n}.png"), png(p))).chain([(about.to_owned(), ABOUT.as_bytes().to_vec())]);
    let made = std::fs::create_dir(&unfinished)
        // (One that a run cut short left is filled anew.)
        .or_else(|why| if unfinished.is_dir() { Ok(()) } else { Err(why) })
        .and_then(|()| files().try_for_each(|(name, bytes)| std::fs::write(unfinished.join(name), bytes)))
        .and_then(|()| std::fs::rename(&unfinished, root.join(folder)));
    match made {
        Ok(()) => tracing::info!(folder, "save profiles: a folder for the player's own portraits is made"),
        Err(why) => {
            tracing::warn!(folder, %why, "save profiles: the folder for the player's own portraits cannot be made");
            // (Only what is written here, and the folder if nothing else is in it.)
            for name in (1..=COUNT).map(|n| format!("{n}.png")).chain([about.to_owned()]) {
                let _ = std::fs::remove_file(unfinished.join(name));
            }
            let _ = std::fs::remove_dir(&unfinished);
        }
    }
}

/// A portrait as a PNG file: the very bytes of the classic version, which knows its own by them.
fn png(rgb: &[u8]) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut part = |kind: &[u8; 4], data: &[u8]| {
        out.extend((data.len() as u32).to_be_bytes());
        let from = out.len();
        out.extend(kind);
        out.extend(data);
        let sum = zlib_rs::crc32::crc32(0, &out[from..]);
        out.extend(sum.to_be_bytes());
    };
    let side = (SIDE as u32).to_be_bytes();
    // (8 bits of red, green and blue a point.)
    part(b"IHDR", &[&side[..], &side, &[8, 2, 0, 0, 0]].concat());
    // (Each line behind the number of its filter: none.)
    let lines: Vec<u8> = rgb.chunks(SIDE * 3).flat_map(|line| std::iter::once(&0).chain(line)).copied().collect();
    part(b"IDAT", &larp_deflate::zlib(&lines).expect("there is memory for a portrait"));
    part(b"IEND", &[]);
    out
}

fn portraits_in(root: &Path, mut all: [Portrait; COUNT]) -> [Portrait; COUNT] {
    let built_in = |p: usize| all[p];
    let found: Vec<_> = (0..COUNT).filter_map(|p| Some((p, file_of(root, p, built_in(p))?))).collect();
    if found.is_empty() {
        return all;
    }
    // SAFETY: COM on this thread of ours. (An answer that it is there already is as good.)
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    for (p, file) in found {
        match read(&file) {
            // (Five at most, for as long as the game runs.)
            Ok(picture) => {
                all[p] = Box::leak(picture.into_boxed_slice());
                tracing::info!(profile = p + 1, file = %file.file_name().unwrap_or_default().display(), "save profiles: the player's portrait");
            }
            Err(why) => {
                tracing::warn!(profile = p + 1, file = %file.file_name().unwrap_or_default().display(), %why, "save profiles: this picture is not used, the built-in portrait stays");
            }
        }
    }
    all
}

/// The player's picture for a profile. One of ours that lies there unchanged is none: a `1.jpg` put beside our `1.png` is what the player wants.
fn file_of(root: &Path, profile: usize, built_in: Portrait) -> Option<PathBuf> {
    let named = |folder: &str, kind: &str| root.join(folder).join(format!("{}.{kind}", profile + 1));
    FOLDERS.iter().flat_map(|folder| KINDS.iter().map(move |kind| named(folder, kind))).find(|file| file.is_file() && !is_ours(file, built_in))
}

fn is_ours(file: &Path, built_in: &[u8]) -> bool {
    // (Read only where it can be.)
    if file.extension().is_none_or(|kind| kind != "png") || std::fs::metadata(file).is_ok_and(|m| m.len() > built_in.len() as u64 * 2) {
        return false;
    }
    std::fs::read(file).is_ok_and(|bytes| points_in(&bytes).is_some_and(|points| points == built_in))
}

/// The points of a PNG that [`png`] made, or the classic version, whose packing differs (its folder is this one): three parts, no filters. None for any other.
fn points_in(png: &[u8]) -> Option<Vec<u8>> {
    const LINE: usize = SIDE * 3 + 1;
    let of_ours = self::png(&[0; SIDE * SIDE * 3]);
    // (The mark, the header with its sum, then the length and kind of the points' part.)
    let rest = png.strip_prefix(&of_ours[..33])?;
    let (length, rest) = rest.split_first_chunk::<4>()?;
    let packed = rest.strip_prefix(b"IDAT")?.get(..u32::from_be_bytes(*length) as usize)?;
    let mut lines = vec![0; LINE * SIDE];
    let (got, rc) = zlib_rs::decompress_slice(&mut lines, packed, zlib_rs::InflateConfig::default());
    if rc != zlib_rs::ReturnCode::Ok || got.len() != LINE * SIDE {
        return None;
    }
    got.chunks(LINE).all(|line| line[0] == 0).then(|| got.chunks(LINE).flat_map(|line| &line[1..]).copied().collect())
}

/// The largest square in the middle: its corner and side.
fn middle(width: u32, height: u32) -> (u32, u32, u32) {
    let side = width.min(height);
    ((width - side) / 2, (height - side) / 2, side)
}

fn size_allowed(width: u32, height: u32) -> bool {
    (1..=MOST_SIDE).contains(&width) && (1..=MOST_SIDE).contains(&height) && u64::from(width) * u64::from(height) <= MOST_POINTS
}

/// A square of premultiplied BGRA as RGB over [`BEHIND`], turned upright: `turn` is the camera's
/// note (EXIF orientation, 1 to 8), of how the picture lies in the file.
fn upright(bgra: &[u8], turn: u16) -> Vec<u8> {
    let last = SIDE - 1;
    let mut out = Vec::with_capacity(SIDE * SIDE * 3);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (fx, fy) = match turn {
                2 => (last - x, y),
                3 => (last - x, last - y),
                4 => (x, last - y),
                5 => (y, x),
                6 => (y, last - x),
                7 => (last - y, last - x),
                8 => (last - y, x),
                _ => (x, y),
            };
            let at = (fy * SIDE + fx) * 4;
            let through = 255 - u32::from(bgra[at + 3]);
            for (k, behind) in BEHIND.iter().enumerate() {
                let colour = u32::from(bgra[at + 2 - k]) + (u32::from(*behind) * through + 127) / 255;
                out.push(colour.min(255) as u8);
            }
        }
    }
    out
}

fn read(file: &Path) -> Result<Vec<u8>, String> {
    use std::os::windows::ffi::OsStrExt;
    let bytes = std::fs::metadata(file).map_err(|e| e.to_string())?.len();
    if bytes > MOST_BYTES {
        return Err(format!("{} MB, more than {}", bytes >> 20, MOST_BYTES >> 20));
    }
    let name: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
    decode(&name).map_err(|e| e.to_string())?.map_err(|(w, h)| format!("{w} x {h} points"))
}

// ---- WIC -----------------------------------------------------------------------------------------------

const FACTORY: GUID = GUID::from_u128(0xcacaf262_9370_4615_a13b_9f5539da4c0a);
const IFACTORY: GUID = GUID::from_u128(0xec5ec8a9_c395_4314_9c77_54d7a935ff70);
/// 32 bits a point: blue, green, red, alpha, the colours times the alpha.
const PBGRA: GUID = GUID::from_u128(0x6fddc324_4e03_4bfe_b185_3d77768dc910);
const GENERIC_READ: u32 = 0x8000_0000;
/// `WICBitmapInterpolationModeFant`: every point of the picture counts.
const FANT: u32 = 3;

type Raw = *mut c_void;

/// Calls method `$at` of the object.
macro_rules! call {
    ($object:expr, $at:literal, ($($kind:ty),*), $($value:expr),*) => {{
        let this = $object.as_raw();
        // SAFETY: a live object, whose method there has this signature, by its interface.
        unsafe {
            let methods = *this.cast::<*const usize>();
            let method: unsafe extern "system" fn(*mut c_void $(, $kind)*) -> HRESULT = std::mem::transmute(*methods.add($at));
            method(this $(, $value)*)
        }
    }};
}

/// The object a call gives.
fn given(call: impl FnOnce(*mut Raw) -> HRESULT) -> windows::core::Result<IUnknown> {
    let mut raw = std::ptr::null_mut();
    call(&mut raw).ok()?;
    if raw.is_null() {
        // E_POINTER
        return Err(HRESULT(0x8000_4003_u32 as i32).into());
    }
    // SAFETY: the call gave it, with a reference of ours.
    Ok(unsafe { IUnknown::from_raw(raw) })
}

/// The camera's note of how the picture lies in a JPEG; 1, upright, where there is none.
fn turn_of(frame: &IUnknown) -> u16 {
    #[repr(C, align(8))]
    struct Value([u8; 24]);
    const VT_UI2: u16 = 18;
    let Ok(notes) = given(|to| call!(frame, 8, (*mut Raw), to)) else { return 1 };
    let name: Vec<u16> = "/app1/ifd/{ushort=274}\0".encode_utf16().collect();
    let mut value = Value([0; 24]);
    let said = call!(notes, 5, (*const u16, *mut Value), name.as_ptr(), &mut value);
    let word = |at: usize| u16::from_ne_bytes([value.0[at], value.0[at + 1]]);
    // (Any other kind would be a value to release; the note is a plain number by its definition.)
    if said.is_ok() && word(0) == VT_UI2 { word(8) } else { 1 }
}

/// The picture of a file (its path with the zero behind), or its size if that is not allowed.
fn decode(file: &[u16]) -> windows::core::Result<Result<Vec<u8>, (u32, u32)>> {
    // SAFETY: COM is there on this thread; the class and its interface are WIC's.
    let any: IUnknown = unsafe { CoCreateInstance(&FACTORY, None, CLSCTX_INPROC_SERVER)? };
    // SAFETY: as above.
    let factory = given(|to| unsafe { any.query(&IFACTORY, to) })?;
    let decoder = given(|to| {
        call!(factory, 3, (*const u16, *const GUID, u32, u32, *mut Raw), file.as_ptr(), std::ptr::null(), GENERIC_READ, 0, to)
    })?;
    let frame = given(|to| call!(decoder, 13, (u32, *mut Raw), 0, to))?;
    let (mut width, mut height) = (0u32, 0u32);
    call!(frame, 3, (*mut u32, *mut u32), &mut width, &mut height).ok()?;
    if !size_allowed(width, height) {
        return Ok(Err((width, height)));
    }
    let turn = turn_of(&frame);
    // (Each works on the one before as it is asked: the whole picture never lies in memory for this.)
    let (left, top, side) = middle(width, height);
    let square = given(|to| call!(factory, 12, (*mut Raw), to))?;
    let part = [left as i32, top as i32, side as i32, side as i32];
    call!(square, 8, (Raw, *const [i32; 4]), frame.as_raw(), &part).ok()?;
    let colours = given(|to| call!(factory, 10, (*mut Raw), to))?;
    call!(colours, 8, (Raw, *const GUID, u32, Raw, f64, u32), square.as_raw(), &PBGRA, 0, std::ptr::null_mut(), 0.0, 0).ok()?;
    let small = given(|to| call!(factory, 11, (*mut Raw), to))?;
    call!(small, 8, (Raw, u32, u32, u32), colours.as_raw(), SIDE as u32, SIDE as u32, FANT).ok()?;
    let mut out = vec![0u8; SIDE * SIDE * 4];
    call!(small, 7, (*const [i32; 4], u32, u32, *mut u8), std::ptr::null(), SIDE as u32 * 4, out.len() as u32, out.as_mut_ptr()).ok()?;
    Ok(Ok(upright(&out, turn)))
}

#[cfg(test)]
mod tests {
    use super::*;

    static BUILT_IN: [u8; 3] = [9; 3];

    struct Folder(PathBuf);
    impl Folder {
        fn new(name: &str) -> Folder {
            let at = std::env::temp_dir().join(format!("larp-portraits-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&at);
            std::fs::create_dir_all(at.join("profils")).unwrap();
            Folder(at)
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn at(picture: &[u8], x: usize, y: usize) -> [u8; 3] {
        let i = (y * SIDE + x) * 3;
        [picture[i], picture[i + 1], picture[i + 2]]
    }

    fn near(a: [u8; 3], b: [u8; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 6)
    }

    /// A 24-bit BMP of `colour(x, y)`.
    fn bmp(width: usize, height: usize, colour: impl Fn(usize, usize) -> [u8; 3]) -> Vec<u8> {
        let row = (width * 3).next_multiple_of(4);
        let mut b = b"BM".to_vec();
        for v in [54 + row * height, 0, 54, 40, width, height, 1 | 24 << 16, 0, row * height, 2835, 2835, 0, 0] {
            b.extend((v as u32).to_le_bytes());
        }
        for y in (0..height).rev() {
            let from = b.len();
            for x in 0..width {
                let [r, g, bl] = colour(x, y);
                b.extend([bl, g, r]);
            }
            b.resize(from + row, 0);
        }
        b
    }

    /// The same picture written by WIC as another kind (`IWICBitmapEncoder`).
    fn as_kind(kind: &GUID, side: u32, pbgra: &[u8], turn: Option<u16>) -> Vec<u8> {
        const BGRA: GUID = GUID::from_u128(0x6fddc324_4e03_4bfe_b185_3d77768dc90f);
        // SAFETY: COM on the test's thread; the calls are those of the interfaces.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let any: IUnknown = CoCreateInstance(&FACTORY, None, CLSCTX_INPROC_SERVER).unwrap();
            let factory = given(|to| any.query(&IFACTORY, to)).unwrap();
            let file = std::env::temp_dir().join(format!("larp-wic-{}-{:x}-{turn:?}", std::process::id(), kind.data1));
            let name: Vec<u16> = std::os::windows::ffi::OsStrExt::encode_wide(file.as_os_str()).chain([0]).collect();
            let stream = given(|to| call!(factory, 14, (*mut Raw), to)).unwrap();
            // (15: `InitializeFromFilename`, behind the 14 of `IStream`.)
            call!(stream, 15, (*const u16, u32), name.as_ptr(), 0x4000_0000).unwrap();
            let encoder = given(|to| call!(factory, 8, (*const GUID, *const GUID, *mut Raw), kind, std::ptr::null(), to)).unwrap();
            call!(encoder, 3, (Raw, u32), stream.as_raw(), 2).unwrap();
            let frame = given(|to| call!(encoder, 10, (*mut Raw, *mut Raw), to, std::ptr::null_mut())).unwrap();
            call!(frame, 3, (Raw), std::ptr::null_mut()).unwrap();
            call!(frame, 4, (u32, u32), side, side).unwrap();
            let mut format = BGRA;
            call!(frame, 6, (*mut GUID), &mut format).unwrap();
            let source = given(|to| {
                call!(factory, 20, (u32, u32, *const GUID, u32, u32, *const u8, *mut Raw), side, side, &BGRA, side * 4, pbgra.len() as u32, pbgra.as_ptr(), to)
            })
            .unwrap();
            call!(frame, 11, (Raw, *const [i32; 4]), source.as_raw(), std::ptr::null()).unwrap();
            call!(frame, 12, (),).unwrap();
            call!(encoder, 11, (),).unwrap();
            drop((source, frame, encoder, stream));
            let mut bytes = std::fs::read(&file).unwrap();
            let _ = std::fs::remove_file(&file);
            if let Some(turn) = turn {
                // The camera's note, as a camera writes it: a part of its own behind the JPEG's beginning.
                let mut note = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
                note.extend(turn.to_le_bytes());
                note.extend([0; 6]);
                let mut part = vec![0xff, 0xe1];
                part.extend((note.len() as u16 + 2).to_be_bytes());
                part.extend(note);
                bytes.splice(2..2, part);
            }
            bytes
        }
    }

    const PNG: GUID = GUID::from_u128(0x1b7cfaf4_713f_473c_bbcd_6137425faeaf);
    const JPEG: GUID = GUID::from_u128(0x19e4a5aa_5662_4fc5_a0c0_1758028e1057);

    #[test]
    fn a_portrait_of_ours_is_known_however_it_was_packed() {
        let f = Folder::new("packed");
        let ours: Vec<u8> = (0..SIDE * SIDE * 3).map(|i| (i / 7) as u8).collect();
        assert_eq!(points_in(&png(&ours)).as_deref(), Some(&ours[..]));
        // As the classic version packs it: the same lines, other bytes.
        let lines: Vec<u8> = ours.chunks(SIDE * 3).flat_map(|line| std::iter::once(&0).chain(line)).copied().collect();
        let mut room = vec![0; zlib_rs::compress_bound(lines.len())];
        let (packed, _) = zlib_rs::compress_slice(&mut room, &lines, zlib_rs::DeflateConfig::new(1));
        let whole = png(&ours);
        let other = [&whole[..33], &(packed.len() as u32).to_be_bytes(), b"IDAT", packed, &[0; 4], &whole[whole.len() - 12..]].concat();
        assert_ne!(other, whole);
        let file = f.0.join("profils/1.png");
        std::fs::write(&file, other).unwrap();
        assert!(is_ours(&file, &ours) && !is_ours(&file, &vec![1; ours.len()]));
        std::fs::write(&file, b"no picture").unwrap();
        assert!(!is_ours(&file, &ours));
    }

    #[test]
    fn the_folder_is_the_launchers() {
        for exe in ["L/bin/native/x.exe", "L/native/x.exe", "L/bin/x.exe", "L/x.exe"] {
            assert_eq!(beside(Path::new(exe)).as_deref(), Some(Path::new("L")), "{exe}");
        }
    }

    #[test]
    fn the_middle_is_the_largest_square() {
        assert_eq!(middle(400, 200), (100, 0, 200));
        assert_eq!(middle(200, 401), (0, 100, 200));
        assert_eq!(middle(7, 7), (0, 0, 7));
    }

    #[test]
    fn absurd_sizes_are_refused() {
        assert!(size_allowed(1, 1) && size_allowed(10_000, 10_000));
        assert!(!size_allowed(0, 5) && !size_allowed(20_000, 10) && !size_allowed(16_000, 16_000));
    }

    #[test]
    fn a_wide_bmp_is_cut_and_every_size_becomes_a_portraits() {
        let f = Folder::new("bmp");
        // Red, green in the middle, blue: only the green is left.
        let of = |x: usize, _: usize| [[250, 0, 0], [0, 250, 0], [0, 0, 250]][x / 100];
        for (width, name) in [(300, "1.bmp"), (300, "2.BMP")] {
            std::fs::write(f.0.join("profils").join(name), bmp(width, 100, of)).unwrap();
        }
        let all = portraits_in(&f.0, [&BUILT_IN; COUNT]);
        for p in &all[..2] {
            assert_eq!(p.len(), SIDE * SIDE * 3);
            for (x, y) in [(3, 3), (160, 160), (316, 316)] {
                assert!(near(at(p, x, y), [0, 250, 0]), "{:?}", at(p, x, y));
            }
        }
        assert!(all[2..].iter().all(|p| *p == BUILT_IN));
        std::fs::write(f.0.join("profils/3.bmp"), bmp(1, 1, |_, _| [200, 10, 10])).unwrap();
        std::fs::write(f.0.join("profils/4.bmp"), bmp(1000, 900, |_, y| if y < 450 { [255; 3] } else { [0; 3] })).unwrap();
        let all = portraits_in(&f.0, [&BUILT_IN; COUNT]);
        assert!(near(at(all[2], 100, 200), [200, 10, 10]));
        assert!(near(at(all[3], 50, 20), [255; 3]) && near(at(all[3], 50, 300), [0; 3]), "top first");
    }

    #[test]
    fn a_png_shows_the_panel_through_its_clear_points() {
        let f = Folder::new("png");
        let half: Vec<u8> = (0..64 * 64).flat_map(|i| if i % 64 < 32 { [0, 0, 255, 255] } else { [255, 255, 255, 0] }).collect();
        std::fs::write(f.0.join("profils/1.png"), as_kind(&PNG, 64, &half, None)).unwrap();
        let p = portraits_in(&f.0, [&BUILT_IN; COUNT])[0];
        assert!(near(at(p, 20, 100), [255, 0, 0]) && near(at(p, 300, 100), BEHIND), "{:?} {:?}", at(p, 20, 100), at(p, 300, 100));
    }

    #[test]
    fn a_jpeg_is_turned_as_the_camera_was() {
        let f = Folder::new("jpg");
        // White above, black below, as the file has it.
        let picture: Vec<u8> = (0..64 * 64).flat_map(|i| if i / 64 < 32 { [255; 4] } else { [0, 0, 0, 255] }).collect();
        // The side that is white once upright: (x, y).
        let white = [(None, (160, 20)), (Some(3), (160, 300)), (Some(6), (300, 160)), (Some(8), (20, 160))];
        for (n, (turn, _)) in white.iter().enumerate() {
            let kind = if n % 2 == 0 { "jpg" } else { "jpeg" };
            std::fs::write(f.0.join(format!("profils/{}.{kind}", n + 1)), as_kind(&JPEG, 64, &picture, *turn)).unwrap();
        }
        let all = portraits_in(&f.0, [&BUILT_IN; COUNT]);
        for (p, (turn, (x, y))) in all.iter().zip(white) {
            assert!(near(at(p, x, y), [255; 3]) && near(at(p, 319 - x, 319 - y), [0; 3]), "{turn:?}: {:?}", at(p, x, y));
        }
    }

    #[test]
    fn what_is_missing_broken_or_too_large_leaves_the_built_in_one() {
        let f = Folder::new("bad");
        let in_folder = |name: &str| f.0.join("profils").join(name);
        std::fs::write(in_folder("1.png"), b"no picture").unwrap();
        std::fs::write(in_folder("2.jpg"), b"").unwrap();
        let mut cut = bmp(300, 300, |_, _| [1; 3]);
        cut.truncate(40);
        std::fs::write(in_folder("3.bmp"), cut).unwrap();
        std::fs::File::create(in_folder("4.png")).unwrap().set_len(MOST_BYTES + 1).unwrap();
        std::fs::write(in_folder("6.bmp"), bmp(4, 4, |_, _| [1; 3])).unwrap();
        assert!(portraits_in(&f.0, [&BUILT_IN; COUNT]).iter().all(|p| *p == BUILT_IN));
        assert!(portraits_in(Path::new("C:/no/such/folder"), [&BUILT_IN; COUNT]).iter().all(|p| *p == BUILT_IN));
        assert!(!Path::new("C:/no/such/folder").exists());
    }

    #[test]
    fn either_folder_is_read() {
        let f = Folder::new("english");
        std::fs::create_dir(f.0.join("profiles")).unwrap();
        std::fs::write(f.0.join("profiles/5.jpeg"), b"x").unwrap();
        assert_eq!(file_of(&f.0, 4, &BUILT_IN), Some(f.0.join("profiles/5.jpeg")));
        assert_eq!(file_of(&f.0, 0, &BUILT_IN), None);
    }

    /// Five portraits unlike each other, with every value a byte has.
    fn five() -> [Portrait; COUNT] {
        std::array::from_fn(|p| {
            let all: Vec<u8> = (0..SIDE * SIDE * 3).map(|i| (i * (p + 3) + i / 977) as u8).collect();
            &*Box::leak(all.into_boxed_slice())
        })
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut all: Vec<_> = std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        all.sort();
        all
    }

    fn empty(name: &str) -> Folder {
        let f = Folder::new(name);
        std::fs::remove_dir(f.0.join("profils")).unwrap();
        f
    }

    #[test]
    fn a_folder_with_our_portraits_is_made_once() {
        for (french, folder, about) in [(true, "profils", "LISEZ-MOI.txt"), (false, "profiles", "README.txt")] {
            let f = empty(folder);
            offer(&f.0, french, five());
            assert_eq!(names(&f.0), [folder]);
            assert_eq!(names(&f.0.join(folder)), ["1.png", "2.png", "3.png", "4.png", "5.png", about]);
            // What the player does there stays, and no other folder comes beside it.
            std::fs::remove_file(f.0.join(folder).join("2.png")).unwrap();
            std::fs::write(f.0.join(folder).join("3.png"), b"mine").unwrap();
            offer(&f.0, french, five());
            offer(&f.0, !french, five());
            assert_eq!(names(&f.0), [folder]);
            assert_eq!(names(&f.0.join(folder)), ["1.png", "3.png", "4.png", "5.png", about]);
            assert_eq!(std::fs::read(f.0.join(folder).join("3.png")).unwrap(), b"mine");
        }
    }

    /// Length and CRC-32 of the files the classic version writes, from its own code (`profiles/pictures.rs`, libdeflater 1.26.1): it takes a file with
    /// other bytes for the player's.
    #[test]
    fn the_folder_is_the_classic_versions_byte_for_byte() {
        const ITS: [(usize, u32); COUNT] = [(288394, 0xc4e2_7f6e), (271576, 0x37b1_50c2), (242410, 0xd3ff_9ea0), (275165, 0x05d1_8e62), (283098, 0x57f3_9a06)];
        for (french, folder, about) in [(true, "profils", "LISEZ-MOI.txt"), (false, "profiles", "README.txt")] {
            let f = empty(&format!("classic-{folder}"));
            offer(&f.0, french, super::super::PORTRAITS);
            let of = |name: &str| std::fs::read(f.0.join(folder).join(name)).map(|b| (b.len(), zlib_rs::crc32::crc32(0, &b))).unwrap();
            assert_eq!(std::array::from_fn(|p| of(&format!("{}.png", p + 1))), ITS);
            assert_eq!(of(about), (774, 0x348f_630a));
        }
    }

    #[test]
    fn an_empty_folder_stays_empty() {
        let f = Folder::new("own");
        offer(&f.0, false, five());
        assert_eq!((names(&f.0), names(&f.0.join("profils")).len()), (vec!["profils".to_owned()], 0));
    }

    #[test]
    fn our_files_show_exactly_what_is_built_in() {
        let f = empty("same");
        offer(&f.0, true, five());
        // Unchanged they are not even read as pictures ...
        for (p, built_in) in five().into_iter().enumerate() {
            assert_eq!(file_of(&f.0, p, built_in), None);
        }
        // ... and as pictures they are the same to the last bit.
        // SAFETY: COM on the test's thread.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        for (n, built_in) in (1..).zip(five()) {
            assert!(read(&f.0.join(format!("profils/{n}.png"))).unwrap() == built_in, "{n}");
        }
    }

    #[test]
    fn the_players_picture_wins_over_ours_beside_it() {
        let f = empty("beside");
        offer(&f.0, true, five());
        std::fs::write(f.0.join("profils/1.bmp"), bmp(20, 20, |_, _| [250, 0, 0])).unwrap();
        // A PNG of the player's in the place of ours, too.
        let blue: Vec<u8> = (0..64 * 64).flat_map(|_| [255, 0, 0, 255]).collect();
        std::fs::write(f.0.join("profils/2.png"), as_kind(&PNG, 64, &blue, None)).unwrap();
        // What cannot be read beside ours leaves ours.
        std::fs::write(f.0.join("profils/4.jpg"), b"no picture").unwrap();
        let (all, built_in) = (portraits_in(&f.0, five()), five());
        assert!(near(at(all[0], 100, 100), [250, 0, 0]) && near(at(all[1], 100, 100), [0, 0, 255]));
        assert!((2..5).all(|p| all[p] == built_in[p]));
    }

    #[test]
    fn where_nothing_can_be_written_nothing_is_left() {
        let f = empty("full");
        // A file where the folder would be filled, as good as a disk that refuses.
        std::fs::write(f.0.join(UNFINISHED), b"x").unwrap();
        offer(&f.0, true, five());
        assert_eq!(names(&f.0), [UNFINISHED]);
        offer(&f.0.join("nowhere"), true, five());
        assert_eq!(names(&f.0), [UNFINISHED]);
        // What a run that was cut short left is used, not in the way.
        std::fs::remove_file(f.0.join(UNFINISHED)).unwrap();
        std::fs::create_dir(f.0.join(UNFINISHED)).unwrap();
        std::fs::write(f.0.join(UNFINISHED).join("1.png"), b"half").unwrap();
        offer(&f.0, true, five());
        assert_eq!(names(&f.0), ["profils"]);
        assert_eq!(file_of(&f.0, 0, five()[0]), None);
    }
}
