//! A radio station of amertune's in the game's radio wheel beside the stock stations, none
//! removed: the player's own music ([`music`]). It is there when the music folder holds a song
//! (`LARP_RADIO=0`: never).
//!
//! The title keeps its stations in a table of the audio manager (`+0x40`, 256 places, their count
//! at `+0x840`). At each audio update it counts those open to the player, and when their number
//! changed sorts the table (the wheel's first, by their order) and keeps the number
//! (`+0x964`). So a station added at the table's end takes its place in the wheel by itself: this
//! adds one right before that count, on the title's own thread, with the title's own allocator,
//! constructor and initialiser. Nothing on disk changes, and nothing the title already holds.
//!
//! Its name and icon: the wheel asks one function for those of a station's key, which looks in a
//! table of the title's data. For our key [`info`] answers instead: a text key that
//! `crate::native_settings`' text lookup knows ([`name`]), and a picture of a pack of ours, that the title
//! loads after its own ([`load_pack`], [`icon`]).
//!
//! When it is heard: the same audio update asks which receiver the player listens to, and keeps how
//! loud the vehicle's radio is to be (`+0xfcc`, 0 to 1: it fades as the player gets in and out).
//! [`listen`] asks the same, there, and tells the music. Once the player is out, it goes on from
//! the vehicle while its radio is on and set to ours ([`left`]).
//!
//! The table's layout, the functions and the trackless station copied come from Spotify Radio
//! Bridge (Geovannisz, GPL-3.0, `src/radio-trial/RadioTrial.cpp`), which replaces a stock station
//! instead. On the known build only, after its code is checked.

pub(crate) mod icon;
mod left;
mod mf;
pub(crate) mod music;
mod song;

use std::ffi::{CStr, CString, c_char};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

use larp_loader::callhook::{self, Regs};

/// The audio update's call to the function that counts and sorts the stations (`rcx`: the manager).
const COUNT_CALL: u32 = 0x00bf_1183;
const COUNT: u32 = 0x0245_d970;
/// The interface's call for a station's name and icon (`ecx`: its key, `rdx`: where to).
const INFO_CALL: u32 = 0x04bf_4a17;
const INFO_CALL_BYTES: [u8; 5] = [0xe8, 0x04, 0x34, 0x01, 0x00];
const INFO: u32 = 0x04c0_7e20;
/// The receiver the player listens to (`rcx`: the manager), null for none.
const RECEIVER: u32 = 0x04fd_4560;
/// The call that loads a pack of pictures (`rcx`: its path; true when it is in).
const PACK_CALL: u32 = 0x01ac_d815;
const PACK_CALL_BYTES: [u8; 5] = [0xe8, 0x26, 0xfb, 0x10, 0x02];
const LOAD_PACK: u32 = 0x03bd_d340;
/// The interface's calls for the title and the artist of the song on a vehicle's radio (`rcx`: the
/// vehicle; the key of a text, 0 for none), shown under the wheel with the station's name.
const TITLE_CALL: u32 = 0x04bf_3a3e;
const TITLE_CALL_BYTES: [u8; 5] = [0xe8, 0x8d, 0x81, 0x01, 0x00];
const TITLE: u32 = 0x04c0_bbd0;
const ARTIST_CALL: u32 = 0x04bf_39de;
const ARTIST_CALL_BYTES: [u8; 5] = [0xe8, 0x1d, 0x83, 0x01, 0x00];
const ARTIST: u32 = 0x04c0_bd00;
/// Gives a text of the interface (`rcx`) the text of its key, else the one in `rdx`.
const LABEL: u32 = 0x00c3_f3e0;
const LABEL_BYTES: [u8; 10] = [0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x50];
/// Its key, and the set of texts the title found it in: a text of no set is one not loaded yet,
/// and is not shown.
const LABEL_KEY: usize = 0x28;
const LABEL_SET: usize = 0x20;
/// Finds the text of a key (`edx`) in the sets `rcx` points to, and writes in `r8` which had it.
const FIND: u32 = 0x00c3_f5d0;
/// Every set.
const ANY_SET: u64 = 0xffff_ffff_0000_0000;
/// The name of a stock station (AfroBank FM), in the set of all of them.
const STOCK_NAME: u32 = 0xf399_2334;
/// A volume of the settings (`ecx`: which), of 1.
const SETTING: u32 = 0x053a_58c0;
/// The radio's: the title weighs it against the others when the player's receiver plays.
const RADIO_SETTING: u32 = 1;
const ALLOCATE: u32 = 0x04f9_7130;
const CONSTRUCT: u32 = 0x0198_4410;
const INITIALISE: u32 = 0x0242_ecb0;
const ORDER_OF: u32 = 0x0104_6100;

/// What the code there starts with.
const SIGNATURES: [(u32, &[u8]); 21] = [
    (COUNT, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0x88]),
    // The flags it counts by.
    (0x0245_dac3, &[0x48, 0x8b, 0x83, 0x60, 0x03, 0, 0, 0x8b, 0x40, 0x01, 0x89, 0xc1, 0x83, 0xe1, 0x0c, 0x83]),
    // The table's length, given to the sort.
    (0x0245_db15, &[0x48, 0x63, 0x96, 0x40, 0x08, 0, 0]),
    (ALLOCATE, &[0xba, 0x10, 0, 0, 0, 0xe9, 0x36, 0x50, 0xe0, 0xff]),
    (CONSTRUCT, &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x38, 0xc5, 0xf8, 0x29, 0x74, 0x24, 0x20, 0x48]),
    (INITIALISE, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0x80, 0, 0]),
    (INFO, &[0x48, 0x8b, 0x05, 0xd1, 0x4f, 0xf5, 0x05, 0x49, 0x89, 0xd1, 0x0f, 0xb7, 0x50, 0x10, 0x41, 0x89]),
    // What it writes of a row: the key, the text's key, the picture, a last word.
    (0x0246_298f, &[0x45, 0x89, 0x01, 0x8b, 0x41, 0x04, 0x41, 0x89, 0x41, 0x04, 0x48, 0x8b, 0x41, 0x08, 0x49, 0x89]),
    (RECEIVER, &[0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xce, 0x8b, 0x89, 0xa0, 0x0f, 0, 0, 0x48, 0x8b]),
    // The radio's fade, kept.
    (0x00bf_1168, &[0xc5, 0xfa, 0x11, 0x86, 0xcc, 0x0f, 0, 0]),
    (LOAD_PACK, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0x88]),
    // The mark of a pack's list it wants.
    (0x03bd_d4e4, &[0x81, 0x7c, 0x24, 0x4c, 0x45, 0x54, 0x50, 0x46]),
    (TITLE, &[0x56, 0x48, 0x83, 0xec, 0x50, 0x48, 0x8b, 0x01, 0x48, 0x8b, 0x49, 0x08, 0x48, 0x89, 0x44, 0x24]),
    (ARTIST, &[0x56, 0x48, 0x83, 0xec, 0x50, 0x48, 0x8b, 0x01, 0x48, 0x8b, 0x49, 0x08, 0x48, 0x89, 0x44, 0x24]),
    (LABEL, &LABEL_BYTES),
    // Where it reads its key, and where it takes the text given for want of another.
    (0x00c3_f422, &[0x8b, 0x56, 0x28, 0x85, 0xd2]),
    (0x00c3_f44d, &[0x4d, 0x85, 0xf6, 0x74, 0x51]),
    (FIND, &[
        0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x28, 0x4c, 0x8d, 0x35, 0xd8, 0x4e, 0xf0, 0x09, 0x48, 0x89, 0xcb,
        0x4c, 0x89, 0xc6, 0x89, 0xd7,
    ]),
    // Where a text's reader asks for the element's set.
    (0x0150_47e1, &[0x48, 0x8d, 0x4e, 0x20]),
    // All of it but its end.
    (SETTING, &[
        0x89, 0xc8, 0x48, 0x8d, 0x15, 0xcb, 0x05, 0xb7, 0x04, 0x8b, 0x04, 0x82, 0xc4, 0xe1, 0xfa, 0x2a, 0xc0, 0xc5, 0xfa,
        0x59, 0x05, 0x07, 0x61, 0xdb, 0x00, 0x8b, 0x05, 0xcd, 0x05, 0xb7, 0x04,
    ]),
    (ORDER_OF, &[0x48, 0x85, 0xc9, 0x74, 0x29, 0x8b, 0x51, 0x01, 0x8b, 0x41, 0x0c, 0x89, 0xd1, 0x83, 0xe1, 0x0c]),
];

const TABLE: usize = 0x40;
const TABLE_COUNT: usize = 0x840;
const OPEN_COUNT: usize = 0x964;
const FADE: usize = 0xfcc;
/// A receiver's station, and whether it is on.
const TUNED: usize = 0x1c0;
const POWER: usize = 0x3d7;
/// The stations the known build has.
const STOCK: u32 = 141;
const STATION_SIZE: usize = 0x660;
/// A station's description.
const DESCRIPTION: usize = 0x360;

const DESCRIPTION_SIZE: usize = 80;
const DESCRIPTION_CLASS: u8 = 0x10;
const FLAGS: usize = 1;
const KEY: usize = 8;
const ORDER: usize = 12;
const TRACKS: usize = 0x3c;
/// The flags that keep a station out of the wheel.
const CATEGORY: u32 = 0x3c;
/// The stock station without a track that ours is copied from.
const TEMPLATE_KEY: u32 = 0xc774_fde1;
/// Orders from here on are those of the stations not in the wheel (`ORDER_OF`).
const OUT_OF_WHEEL: u32 = 100_000;

/// Ours: joaat of "amertune_radio".
const OUR_KEY: u32 = joaat(b"amertune_radio");

/// Updates with every stock station there before ours is added (the title is well past its start).
const SETTLE: u32 = 120;
/// Stations made at most in a run: the title may empty its table and fill it again.
const MADE_MAX: u32 = 8;

type Allocate = unsafe extern "system" fn(usize) -> *mut u8;
type Construct = unsafe extern "system" fn(*mut u8, *const u8) -> *mut u8;
type Receiver = unsafe extern "system" fn(usize) -> usize;
type Initialise = unsafe extern "system" fn(*mut u8);

static BASE: AtomicUsize = AtomicUsize::new(0);
static SETTLED: AtomicU32 = AtomicU32::new(0);
/// Our station.
static OURS: AtomicUsize = AtomicUsize::new(0);
static MADE: AtomicU32 = AtomicU32::new(0);
static REFUSED: AtomicBool = AtomicBool::new(false);
/// Ours is in the table and its place is still to be logged.
static TO_LOG: AtomicBool = AtomicBool::new(false);

/// The title's hash of a (lower case) name.
const fn joaat(name: &[u8]) -> u32 {
    let mut h = 0u32;
    let mut i = 0;
    while i < name.len() {
        h = h.wrapping_add(name[i] as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// A station's description, as far as this reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Described {
    flags: u32,
    key: u32,
    order: u32,
    tracks: u32,
}

fn word(d: &[u8; DESCRIPTION_SIZE], at: usize) -> u32 {
    u32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]])
}

fn described(d: &[u8; DESCRIPTION_SIZE]) -> Option<Described> {
    (d[0] == DESCRIPTION_CLASS).then(|| Described {
        flags: word(d, FLAGS),
        key: word(d, KEY),
        order: word(d, ORDER),
        tracks: word(d, TRACKS),
    })
}

/// Whether the title counts it among the wheel's.
fn in_wheel(flags: u32) -> bool {
    flags & 0x0c != 0x04 && flags & 0x30 != 0x10
}

/// The description of ours: the trackless station's, open, last in the wheel.
fn ours(all: &[[u8; DESCRIPTION_SIZE]]) -> Result<[u8; DESCRIPTION_SIZE], &'static str> {
    let mut template = None;
    let mut last = 0;
    for d in all {
        let s = described(d).ok_or("a station's description is not one")?;
        if s.key == OUR_KEY {
            return Err("ours is there already");
        }
        if in_wheel(s.flags) {
            last = last.max(s.order);
        }
        if s.key == TEMPLATE_KEY && s.tracks == 0 {
            template = Some((d, s.flags));
        }
    }
    let (from, flags) = template.ok_or("the trackless station is missing")?;
    if last == 0 || last + 1 >= OUT_OF_WHEEL {
        return Err("unexpected orders in the wheel");
    }
    let mut d = *from;
    d[FLAGS..FLAGS + 4].copy_from_slice(&(flags & !CATEGORY).to_le_bytes());
    d[KEY..KEY + 4].copy_from_slice(&OUR_KEY.to_le_bytes());
    d[ORDER..ORDER + 4].copy_from_slice(&(last + 1).to_le_bytes());
    Ok(d)
}

/// The stations of the table (pointers), and their descriptions.
///
/// # Safety
/// `manager` is the title's audio manager, on the thread that changes its table.
unsafe fn table(manager: usize, count: u32) -> Result<Vec<[u8; DESCRIPTION_SIZE]>, &'static str> {
    (0..count as usize)
        .map(|i| {
            // SAFETY: as this function's contract: `count` places of the table are filled, each
            // with a station, whose description is set by its constructor.
            unsafe {
                let station = *((manager + TABLE + 8 * i) as *const usize);
                if station == 0 {
                    return Err("an empty place in the table");
                }
                let description = *((station + DESCRIPTION) as *const usize);
                if description == 0 {
                    return Err("a station without a description");
                }
                Ok(*(description as *const [u8; DESCRIPTION_SIZE]))
            }
        })
        .collect()
}

/// Makes our station and puts it at the table's end.
///
/// # Safety
/// As [`table`], with `count` stations, on the known build.
unsafe fn add(base: usize, manager: usize, count: u32) -> Result<(), &'static str> {
    // SAFETY: as this function's contract.
    let all = unsafe { table(manager, count)? };
    // Kept for the whole run: the title holds its address.
    #[repr(align(16))]
    struct Aligned([u8; DESCRIPTION_SIZE]);
    let description = &Box::leak(Box::new(Aligned(ours(&all)?))).0;
    tracing::info!("radio: adding a station: key {OUR_KEY:#010x}, order {}", word(description, ORDER));
    // SAFETY: the title's functions, their code checked at the start, called as the title calls
    // them; the table has room (`count` is `STOCK` of 256). The station goes in before the count.
    unsafe {
        let allocate: Allocate = std::mem::transmute(base + ALLOCATE as usize);
        let construct: Construct = std::mem::transmute(base + CONSTRUCT as usize);
        let initialise: Initialise = std::mem::transmute(base + INITIALISE as usize);
        let station = allocate(STATION_SIZE);
        if station.is_null() {
            return Err("no memory for a station");
        }
        construct(station, description.as_ptr());
        initialise(station);
        *((manager + TABLE + 8 * count as usize) as *mut usize) = station as usize;
        (*((manager + TABLE_COUNT) as *const AtomicU32)).store(count + 1, Ordering::Release);
        OURS.store(station as usize, Ordering::Release);
    }
    Ok(())
}

/// Logs the wheel's stations once the title has counted ours.
///
/// # Safety
/// As [`table`].
unsafe fn log_place(manager: usize, count: u32) {
    // SAFETY: as this function's contract.
    let (open, all) = unsafe { (*((manager + OPEN_COUNT) as *const u32), table(manager, count)) };
    let Ok(all) = all else { return };
    let keys: Vec<u32> = all.iter().filter_map(described).map(|s| s.key).collect();
    let place = keys.iter().position(|&k| k == OUR_KEY);
    tracing::info!("radio: {open} stations in the wheel of {count}, ours at {place:?}");
}

/// Tells the music how loud our station is on each side: from the player's receiver if it is on and
/// set to it, and from the vehicle left with it on.
///
/// # Safety
/// `manager` is the title's audio manager, in its audio update, on the known build at `base`.
unsafe fn listen(base: usize, manager: usize) {
    // SAFETY: as this function's contract: the update asks the same right after.
    let (receiver, fade) = unsafe {
        let receiver: Receiver = std::mem::transmute(base + RECEIVER as usize);
        (receiver(manager), *((manager + FADE) as *const f32))
    };
    // SAFETY: a receiver the title just gave, or none.
    let (on, tuned) = match receiver {
        0 => (false, false),
        r => unsafe { (*((r + POWER) as *const u8) != 0, *((r + TUNED) as *const usize) == OURS.load(Ordering::Acquire)) },
    };
    TUNED_TO_OURS.store(on && tuned, Ordering::Release);
    // SAFETY: the title's function, its code checked at the start: it reads two numbers.
    let setting = unsafe {
        let setting: unsafe extern "system" fn(u32) -> f32 = std::mem::transmute(base + SETTING as usize);
        setting(RADIO_SETTING)
    };
    if on && tuned {
        left::remember(base, manager, receiver);
    }
    let inside = if on && tuned { fade } else { 0.0 };
    let outside = left::level(base, manager, OURS.load(Ordering::Acquire), receiver, on, fade);
    // (Its square is what the music plays at.)
    let setting = of_one(setting).sqrt();
    music::heard(outside.map(|o| inside.max(o) * setting));
}

/// A volume as a part of 1, should the title give it of 100; the full one if it is not a volume.
fn of_one(volume: f32) -> f32 {
    match volume {
        v if !v.is_finite() || v < 0.0 => 1.0,
        v if v > 1.5 => (v / 100.0).min(1.0),
        v => v.min(1.0),
    }
}

/// The player's receiver is on, and set to ours.
static TUNED_TO_OURS: AtomicBool = AtomicBool::new(false);

type Asked = unsafe extern "system" fn(*const u8) -> u32;

/// The title's answer, or `ours` when it has none and the player listens to our station.
///
/// # Safety
/// `at` is the function the interface called with `vehicle`.
unsafe fn asked(at: u32, vehicle: *const u8, ours: fn(u32) -> u32) -> u32 {
    // SAFETY: as this function's contract; its code was checked at the start.
    let key = unsafe {
        let stock: Asked = std::mem::transmute(BASE.load(Ordering::Acquire) + at as usize);
        stock(vehicle)
    };
    match song::playing() {
        Some(song) if key == 0 && TUNED_TO_OURS.load(Ordering::Acquire) => ours(song),
        _ => key,
    }
}

unsafe extern "system" fn title_key(vehicle: *const u8) -> u32 {
    // SAFETY: the call this one is in place of.
    unsafe { asked(TITLE, vehicle, song::title_key) }
}

unsafe extern "system" fn artist_key(vehicle: *const u8) -> u32 {
    // SAFETY: the call this one is in place of.
    unsafe { asked(ARTIST, vehicle, song::artist_key) }
}

/// What [`LABEL`] was.
static ORIGINAL_LABEL: AtomicUsize = AtomicUsize::new(0);

/// Whether it is a set of texts, as the title tells.
fn is_set(set: u64) -> bool {
    set as u32 != 0 && set >> 32 != 0xffff_ffff
}

/// A text of the interface with one of our keys gets ours: the title finds none and takes the one
/// given. It is then said to be of the stock stations' set, which is loaded when they have names.
unsafe extern "system" fn label(element: *mut u8, text: *const c_char) -> usize {
    // SAFETY: an element of the title's, whose key it reads the same way.
    let ours = if element.is_null() { None } else { name(unsafe { *element.add(LABEL_KEY).cast::<u32>() }) };
    let base = BASE.load(Ordering::Acquire);
    // SAFETY: the title's function, with its own arguments or a text kept for the whole run.
    let done = unsafe {
        let stock: unsafe extern "system" fn(*mut u8, *const c_char) -> usize =
            std::mem::transmute(ORIGINAL_LABEL.load(Ordering::Acquire));
        stock(element, ours.unwrap_or(text))
    };
    if ours.is_some() {
        // SAFETY: the title's functions, their code checked at the start: the first is the one it
        // just called for this element, with the same place for the set.
        unsafe {
            let set = element.add(LABEL_SET).cast::<u64>();
            if !is_set(set.read_unaligned()) {
                let find: unsafe extern "system" fn(*mut u64, u32, *mut u64) -> usize = std::mem::transmute(base + FIND as usize);
                find(&mut { ANY_SET }, STOCK_NAME, set);
            }
        }
    }
    done
}

/// Before the title counts its stations (`rcx`: the manager).
unsafe extern "C" fn before_count(regs: *mut Regs) {
    // SAFETY: `callhook`'s saved registers.
    let manager = unsafe { (*regs).rcx } as usize;
    let base = BASE.load(Ordering::Acquire);
    if manager == 0 || base == 0 || REFUSED.load(Ordering::Relaxed) {
        return;
    }
    // SAFETY: the manager the title is about to read the same way.
    let count = unsafe { *((manager + TABLE_COUNT) as *const u32) };
    if count == STOCK + 1 {
        if TO_LOG.swap(false, Ordering::Relaxed) {
            // SAFETY: on the thread that sorts the table, not sorting it now.
            let _ = std::panic::catch_unwind(|| unsafe { log_place(manager, count) });
        }
        // SAFETY: in the audio update, which gave us its manager.
        unsafe { listen(base, manager) };
        return;
    }
    // SAFETY: as above.
    let open = unsafe { *((manager + OPEN_COUNT) as *const u32) };
    if count != STOCK || open == 0 {
        SETTLED.store(0, Ordering::Relaxed);
        return;
    }
    if SETTLED.fetch_add(1, Ordering::Relaxed) < SETTLE {
        return;
    }
    SETTLED.store(0, Ordering::Relaxed);
    if MADE.fetch_add(1, Ordering::Relaxed) >= MADE_MAX {
        REFUSED.store(true, Ordering::Relaxed);
        tracing::warn!("radio: the title emptied its stations too often, ours is left out");
        return;
    }
    tracing::info!("radio: {count} stock stations, {open} in the wheel");
    // SAFETY: the known build, on the thread that counts and sorts the table.
    match std::panic::catch_unwind(|| unsafe { add(base, manager, count) }) {
        Ok(Ok(())) => {
            TO_LOG.store(true, Ordering::Relaxed);
            tracing::info!("radio: the station is in the table");
        }
        Ok(Err(why)) => {
            REFUSED.store(true, Ordering::Relaxed);
            tracing::warn!("radio: no station added: {why}");
        }
        Err(_) => REFUSED.store(true, Ordering::Relaxed),
    }
}

/// Our pack is in: the wheel can show our icon.
static ICON: AtomicBool = AtomicBool::new(false);

/// Loads a pack of the title's, and ours after the one of the interface's pictures.
unsafe extern "system" fn load_pack(path: *const c_char) -> u32 {
    // SAFETY: the function this call was to, its code checked at the start.
    let stock: unsafe extern "system" fn(*const c_char) -> u32 =
        unsafe { std::mem::transmute(BASE.load(Ordering::Acquire) + LOAD_PACK as usize) };
    // SAFETY: the title's own path.
    let (loaded, name) = unsafe { (stock(path), CStr::from_ptr(path)) };
    if loaded & 0xff != 0
        && let Some(ours) = name.to_str().ok().and_then(icon::next_after).and_then(|p| CString::new(p).ok())
    {
        // SAFETY: as the title's own call, on its thread, with a path of the same kind.
        let there = unsafe { stock(ours.as_ptr()) } & 0xff != 0;
        ICON.store(there, Ordering::Release);
        if !there {
            tracing::warn!("radio: our icon's pack was refused, one of the title's pictures is shown");
        }
    }
    loaded
}

/// A station's name and icon, as the title gives them to its interface.
#[repr(C)]
struct Info {
    key: u32,
    text: u32,
    picture: u64,
    rest: u32,
}

/// The name and icon of the station `key`: ours, or the title's answer.
unsafe extern "system" fn info(key: u32, out: *mut Info) {
    if key == OUR_KEY {
        // SAFETY: the title's place for them, of which its own function writes the same fields.
        unsafe {
            (*out).key = key;
            (*out).text = key;
            (*out).picture = if ICON.load(Ordering::Acquire) { icon::KEY } else { icon::STOCK };
            (*out).rest = 0;
        }
        return;
    }
    // SAFETY: the function this call was to, its code checked at the start.
    unsafe {
        let stock: unsafe extern "system" fn(u32, *mut Info) = std::mem::transmute(BASE.load(Ordering::Acquire) + INFO as usize);
        stock(key, out);
    }
}

/// The text of `hash`, when it is our station's name or the song it plays.
pub(crate) fn name(hash: u32) -> Option<*const c_char> {
    if hash != OUR_KEY {
        return song::text(hash);
    }
    if BASE.load(Ordering::Acquire) == 0 {
        return None;
    }
    Some(kept(larp_core::i18n::text("radio.name")).as_ptr())
}

/// A name of ours (one a language) as the title reads its texts, kept for the whole run.
fn kept(name: &'static str) -> &'static CStr {
    static KEPT: Mutex<Vec<(&'static str, &'static CStr)>> = Mutex::new(Vec::new());
    let mut all = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, text)) = all.iter().find(|(n, _)| *n == name) {
        return text;
    }
    let text = Box::leak(CString::new(name).unwrap_or_default().into_boxed_c_str());
    all.push((name, text));
    text
}

fn wanted(value: Option<&str>) -> bool {
    value.is_none_or(|v| v.trim() != "0")
}

/// Puts the station in the program mapped at `base`, `size` bytes of it. `cache`: where the icon's pack goes.
///
/// # Safety
/// The image is the known build's, mapped, and its threads have not started.
pub(crate) unsafe fn install(base: usize, size: usize, cache: &std::path::Path) {
    // SAFETY: by contract.
    match unsafe { add_station(base, size, cache) } {
        Ok(true) => tracing::info!("radio: the music folder has its station in the radio wheel (LARP_RADIO=0 leaves it out)"),
        Ok(false) => tracing::info!("radio: no station of ours (no song in the music folder, or LARP_RADIO=0)"),
        Err(why) => tracing::warn!("radio: no station added: {why}"),
    }
}

/// Has the station added once the title's are there. `Ok(false)`: turned off, or no song to play.
///
/// # Safety
/// As [`install`].
unsafe fn add_station(base: usize, size: usize, cache: &std::path::Path) -> Result<bool, String> {
    if !wanted(std::env::var("LARP_RADIO").ok().as_deref()) {
        return Ok(false);
    }
    let songs = music::found();
    if songs.is_empty() {
        return Ok(false);
    }
    for (rva, bytes) in SIGNATURES {
        let at = rva as usize;
        // SAFETY: inside the mapped image.
        if at + bytes.len() > size || unsafe { std::slice::from_raw_parts((base + at) as *const u8, bytes.len()) } != bytes {
            return Err(format!("unexpected code at {rva:#x}"));
        }
    }
    // (The station's name and its songs' are texts the engine looks up.)
    // SAFETY: by contract.
    unsafe { crate::texts::install(base, size) }?;
    // SAFETY: by contract.
    if let Err(why) = unsafe { left::prepare(base, size) } {
        tracing::warn!("radio: {why}: our station will not go on in a vehicle left with it on");
    }
    BASE.store(base, Ordering::Release);
    // SAFETY: as this function's contract; `redirect_call` checks that the bytes are that call.
    unsafe { callhook::redirect_call(base + COUNT_CALL as usize, base + COUNT as usize, before_count) }
        .map_err(|e| e.to_string())?;
    match icon::prepare(cache) {
        // SAFETY: as below.
        Ok(()) => unsafe {
            larp_loader::call_site(base + PACK_CALL as usize, &PACK_CALL_BYTES, load_pack as *const () as usize)
        }
        .map_err(|e| e.to_string())?,
        Err(e) => tracing::warn!(error = %e, "radio: our icon could not be written, one of the title's is shown"),
    }
    music::start(songs, tequila_input::paused);
    // SAFETY: as below.
    unsafe {
        larp_loader::call_site(base + TITLE_CALL as usize, &TITLE_CALL_BYTES, title_key as *const () as usize)
            .and_then(|()| larp_loader::call_site(base + ARTIST_CALL as usize, &ARTIST_CALL_BYTES, artist_key as *const () as usize))
            .map_err(|e| e.to_string())?;
        larp_loader::detour(base + LABEL as usize, &LABEL_BYTES, &[], label as *const () as usize, &ORIGINAL_LABEL)
            .map_err(|e| e.to_string())?;
    }
    // SAFETY: as this function's contract; `call_site` checks the bytes of that call.
    unsafe { larp_loader::call_site(base + INFO_CALL as usize, &INFO_CALL_BYTES, info as *const () as usize) }
        .map_err(|e| e.to_string())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn station(flags: u32, key: u32, order: u32, tracks: u32) -> [u8; DESCRIPTION_SIZE] {
        let mut d = [0x55; DESCRIPTION_SIZE];
        d[0] = DESCRIPTION_CLASS;
        for (at, v) in [(FLAGS, flags), (KEY, key), (ORDER, order), (TRACKS, tracks)] {
            d[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        d
    }

    #[test]
    fn only_0_turns_the_station_off() {
        assert!(wanted(None) && wanted(Some("1")) && wanted(Some("")));
        assert!(!wanted(Some("0")) && !wanted(Some(" 0 ")));
    }

    #[test]
    fn only_our_name_is_answered() {
        assert!(name(OUR_KEY).is_none(), "nothing installed");
        assert_eq!(std::mem::size_of::<Info>(), 0x18);
        assert_eq!(std::mem::offset_of!(Info, picture), 8);
        assert_eq!(std::mem::offset_of!(Info, rest), 0x10);
    }

    #[test]
    fn every_set_is_not_one() {
        assert!(!is_set(ANY_SET) && !is_set(0) && !is_set(0xffff_ffff_0000_0001));
        assert!(is_set(0x0000_0002_0000_0001) && is_set(1));
    }

    #[test]
    fn a_name_is_made_once() {
        let name = kept("Ma musique");
        assert_eq!((name, kept("My music")), (c"Ma musique", c"My music"));
        assert_eq!(name.as_ptr(), kept("Ma musique").as_ptr());
        assert_ne!(larp_core::i18n::text("radio.name"), "radio.name");
    }

    #[test]
    fn a_volume_is_a_part_of_one() {
        assert_eq!((of_one(0.0), of_one(0.5), of_one(1.0)), (0.0, 0.5, 1.0));
        assert_eq!((of_one(70.0), of_one(100.0), of_one(5000.0)), (0.7, 1.0, 1.0));
        assert_eq!((of_one(f32::NAN), of_one(-1.0)), (1.0, 1.0));
    }

    #[test]
    fn joaat_is_the_titles() {
        assert_eq!(joaat(b""), 0);
        assert_eq!(joaat(b"a"), 0xca2e_9442);
    }

    #[test]
    fn ours_is_a_copy_of_the_trackless_station_last_in_the_wheel() {
        let template = station(0xaaaa_aa52, TEMPLATE_KEY, 7, 0);
        // An out-of-wheel station with a higher order does not count.
        let all = [station(0, 1, 1000, 5), station(0x10, 2, 90_000, 5), template, station(0, 3, 22_000, 5)];
        let d = ours(&all).unwrap();
        let s = described(&d).unwrap();
        assert_eq!((s.key, s.order, s.tracks), (OUR_KEY, 22_001, 0));
        assert!(in_wheel(s.flags));
        assert_eq!(s.flags, 0xaaaa_aa52 & !CATEGORY);
        assert_eq!(d[0x10..TRACKS], template[0x10..TRACKS]);
    }

    #[test]
    fn anything_unexpected_adds_no_station() {
        let template = station(0x10, TEMPLATE_KEY, 7, 0);
        assert!(ours(&[station(0, 1, 1000, 5)]).is_err(), "no trackless station");
        assert!(ours(&[template]).is_err(), "nothing in the wheel");
        assert!(ours(&[template, station(0, 1, OUT_OF_WHEEL, 5)]).is_err());
        assert!(ours(&[template, station(0, OUR_KEY, 9, 0)]).is_err(), "never twice");
        let mut other = station(0, 1, 1000, 5);
        other[0] = 0x15;
        assert!(ours(&[template, other]).is_err());
    }

    /// A made-up title: a manager and its stations, the title's functions ours.
    #[test]
    fn a_station_goes_at_the_tables_end_before_the_count() {
        let descriptions: Vec<_> = (0..STOCK)
            .map(|i| if i == 100 { station(0x10, TEMPLATE_KEY, 1, 0) } else { station(0, i + 1, 1000 + i, 1) })
            .collect();
        let stations: Vec<Vec<usize>> = descriptions
            .iter()
            .map(|d| {
                let mut s = vec![0usize; STATION_SIZE / 8];
                s[DESCRIPTION / 8] = d.as_ptr() as usize;
                s
            })
            .collect();
        let mut manager = vec![0usize; 0x200];
        for (i, s) in stations.iter().enumerate() {
            manager[TABLE / 8 + i] = s.as_ptr() as usize;
        }
        // SAFETY: the made-up manager above.
        let all = unsafe { table(manager.as_ptr() as usize, STOCK) }.unwrap();
        assert_eq!(all.len(), STOCK as usize);
        assert_eq!(described(&ours(&all).unwrap()).unwrap().order, 1000 + STOCK);
        manager[TABLE / 8 + 3] = 0;
        // SAFETY: as above.
        assert!(unsafe { table(manager.as_ptr() as usize, STOCK) }.is_err());
    }
}
