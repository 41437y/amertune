//! Which of the title's controls has the right stick now, for build 1.0.2.1
//! (RVAs from the preferred base `0x140000000`): read only. In a minigame that
//! wants the right stick (lockpick, slim jim, hotwire, carjack, safe, fishing)
//! the mouse goes to that stick by itself (`gameinput::mouse`), as it does
//! while `right_stick_mouse` (Alt) is held.
//!
//! Ported from Tequila (`crates/tequila-input/src/native_actions.rs`,
//! GPL-3.0-or-later, recompdev and Xmarc): the title's per-frame input update
//! is hooked, and its control tables are read under their own lock. The hook
//! also gives their turn to the title's own keyboard and mouse actions
//! (`crate::pcactions`); nothing is written to the title's tables here.
//!
//! Any doubt (another build, a table not as expected, no news from the title)
//! says [`Stick::Camera`], and the mouse stays on the camera.

use std::sync::atomic::{AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

use larp_loader::callhook::{self, Regs};

const PREFERRED: usize = 0x1_4000_0000;
const INPUT_UPDATE: usize = 0x0223_2ff0;
const INPUT_UPDATE_PROLOGUE: [u8; 6] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x48];
const LOCK_FN: usize = 0x0000_4b40;
const UNLOCK_FN: usize = 0x04d9_dab0;

/// Code that must be there before anything is read: the lock's two functions,
/// and the title's own uses of the lock, of the controls (count, `0x160` bytes
/// each) and of the table of sources (groups, where they are).
const CHECKS: [(usize, &[u8]); 8] = [
    (INPUT_UPDATE, &INPUT_UPDATE_PROLOGUE),
    (LOCK_FN, &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57]),
    (UNLOCK_FN, &[0x48, 0x8b, 0x01, 0xff, 0x49, 0x10]),
    (0x041c_b335, &[0x48, 0x8d, 0x0d, 0x5c, 0xc8, 0x9a, 0x06, 0xe8, 0xff, 0x97, 0xe3, 0xfb]),
    (0x010e_68de, &[0x8b, 0x05, 0xf0, 0x12, 0xa9, 0x09]),
    (0x041c_b48a, &[0x8b, 0x0d, 0xf0, 0xc9, 0x9a, 0x06]),
    (0x010e_6919, &[0x48, 0x8b, 0x1d, 0x68, 0x15, 0xa9, 0x09]),
    // `or byte [control + 0x158], 2`: a control switched on.
    (0x001d_66b0, &[0x80, 0x89, 0x58, 0x01, 0x00, 0x00, 0x02, 0xc3]),
];

const SYSTEM_LOCK: usize = 0x0ab7_7b98;
/// The controls: how many (`u32`), then where (`u64`, 4 bytes further).
pub(crate) const CONTROLS_COUNT: usize = 0x0ab7_7bd4;
pub(crate) const CONTROL_SIZE: usize = 0x160;
const CONTROL_HASH: u64 = 0x128;
pub(crate) const CONTROL_FLAGS: u64 = 0x158;
pub(crate) const CONTROL_ENABLED: u8 = 0x02;
/// The controls each source moves: a hash table in groups of 16.
pub(crate) const SOURCES: usize = 0x0ab7_7e80;

const RIGHT_X: u32 = 0x3012;
const RIGHT_Y: u32 = 0x3013;
/// The radio's station list also takes the stick from the camera.
const RADIO_STICK_HASH: u32 = 0x69cf_4b1f;

/// How long what the title said stands without a new word from it.
const FRESH_US: u64 = 250_000;

/// Minigame right-stick actions
/// (dual-stick and single-stick lockpicking, car slimjim/hotwire, safe cracking,
/// fishing reel, rotate-right-stick minigames).
const MINIGAME_RIGHT_STICK_HASHES: &[u32] = &[
    joaat("INPUT_LOCKPICK_RIGHT_LR"),
    joaat("INPUT_LOCKPICK_RIGHT_UD"),
    joaat("INPUT_LOCKPICK_LR"),
    joaat("INPUT_LOCKPICK_UD"),
    joaat("INPUT_LOCKPICK_X"),
    joaat("INPUT_LOCKPICK_Y"),
    joaat("INPUT_LOCKPICK_AXIS_X"),
    joaat("INPUT_LOCKPICK_AXIS_Y"),
    joaat("INPUT_LOCKPICK_ROTATE_X"),
    joaat("INPUT_LOCKPICK_ROTATE_Y"),
    joaat("INPUT_SLIMJIM_LR"),
    joaat("INPUT_SLIMJIM_UD"),
    joaat("INPUT_SLIMJIM_RIGHT_LR"),
    joaat("INPUT_SLIMJIM_RIGHT_UD"),
    joaat("INPUT_SLIMJIM_X"),
    joaat("INPUT_SLIMJIM_Y"),
    joaat("INPUT_VEH_LOCKPICK_LR"),
    joaat("INPUT_VEH_LOCKPICK_UD"),
    joaat("INPUT_VEH_LOCKPICK_RIGHT_LR"),
    joaat("INPUT_VEH_LOCKPICK_RIGHT_UD"),
    joaat("INPUT_VEH_SLIMJIM_LR"),
    joaat("INPUT_VEH_SLIMJIM_UD"),
    joaat("INPUT_VEH_HOTWIRE_LR"),
    joaat("INPUT_VEH_HOTWIRE_UD"),
    joaat("INPUT_VEH_HOTWIRE_RIGHT_LR"),
    joaat("INPUT_VEH_HOTWIRE_RIGHT_UD"),
    joaat("INPUT_VEHICLE_LOCKPICK_LR"),
    joaat("INPUT_VEHICLE_LOCKPICK_UD"),
    joaat("INPUT_CARJACK_LR"),
    joaat("INPUT_CARJACK_UD"),
    joaat("INPUT_HIJACK_LR"),
    joaat("INPUT_HIJACK_UD"),
    joaat("INPUT_DOOR_LOCKPICK_LR"),
    joaat("INPUT_DOOR_LOCKPICK_UD"),
    joaat("INPUT_HOTWIRE_RIGHT_LR"),
    joaat("INPUT_HOTWIRE_RIGHT_UD"),
    joaat("INPUT_HOTWIRE_LR"),
    joaat("INPUT_HOTWIRE_UD"),
    joaat("INPUT_SAFE_CRACK_LR"),
    joaat("INPUT_SAFE_CRACK_UD"),
    joaat("INPUT_SAFE_DIAL_LR"),
    joaat("INPUT_SAFE_DIAL_UD"),
    joaat("INPUT_MINIGAME_FISHING_RIGHT_AXIS_X"),
    joaat("INPUT_MINIGAME_FISHING_RIGHT_AXIS_Y"),
    joaat("INPUT_MINIGAME_ROTATE_RIGHT_STICK_X"),
    joaat("INPUT_MINIGAME_ROTATE_RIGHT_STICK_Y"),
    joaat("INPUT_MINIGAME_RIGHT_AXIS_X"),
    joaat("INPUT_MINIGAME_RIGHT_AXIS_Y"),
    joaat("INPUT_MINIGAME_RIGHT_LR"),
    joaat("INPUT_MINIGAME_RIGHT_UD"),
    joaat("INPUT_MINIGAME_RIGHT_STICK_X"),
    joaat("INPUT_MINIGAME_RIGHT_STICK_Y"),
    joaat("INPUT_MINIGAME_RIGHT_X"),
    joaat("INPUT_MINIGAME_RIGHT_Y"),
    joaat("INPUT_MINIGAME_STICK_LR"),
    joaat("INPUT_MINIGAME_STICK_UD"),
    // The van's slim jim break-in (names unknown): it disables `INPUT_LOOK_LR` / `INPUT_LOOK_UD`
    // but leaves `INPUT_LOOK_*_ONLY` enabled, so the camera-look fallback below misses it.
    0x8ca2_e22a,
    0xbba2_a415,
];

/// Normal world camera-look right-stick actions. When NONE of these are enabled
/// (`mapping + 0x41 == 1` AND `[control + 0x158] & 2 != 0`) while another right-stick
/// control IS enabled, the game has suppressed camera look (e.g. via `DISABLE_CONTROL_ACTION`
/// in clone-car-key / slimjim / single-stick minigames) and handed the right stick to a
/// minigame, so mouse goes to the right stick without holding Alt.
/// Frontend menus and the weapon wheel are left out in `gameinput::mouse`.
const CAMERA_LOOK_RIGHT_STICK_HASHES: &[u32] = &[
    joaat("INPUT_LOOK_LR"),
    joaat("INPUT_LOOK_UD"),
    joaat("INPUT_LOOK_UP_ONLY"),
    joaat("INPUT_LOOK_DOWN_ONLY"),
    joaat("INPUT_LOOK_LEFT_ONLY"),
    joaat("INPUT_LOOK_RIGHT_ONLY"),
    joaat("INPUT_VEH_LOOK_LR"),
    joaat("INPUT_VEH_LOOK_UD"),
    joaat("INPUT_VEH_GUN_LR"),
    joaat("INPUT_VEH_GUN_UD"),
    joaat("INPUT_VEH_TURRET_LR"),
    joaat("INPUT_VEH_TURRET_UD"),
    joaat("INPUT_VEH_SUB_TURN_LR"),
    joaat("INPUT_VEH_SUB_PITCH_UD"),
    joaat("INPUT_AIM_LOOK_LR"),
    joaat("INPUT_AIM_LOOK_UD"),
];

/// Logical action slots.

/// The title's hash of a control's name (Jenkins one-at-a-time, lower case).
pub(crate) const fn joaat(name: &str) -> u32 {
    let bytes = name.as_bytes();
    let mut h: u32 = 0;
    let mut i = 0;
    while i < bytes.len() {
        h = h.wrapping_add(bytes[i].to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// What the title's right stick is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Stick {
    /// The camera, or not known.
    Camera,
    /// Not the camera, and a control this file does not know.
    Other,
    /// A minigame's control.
    Minigame,
    /// The radio's station list.
    Radio,
}

/// The image, once the hook is in (0: not hooked).
static BASE: AtomicUsize = AtomicUsize::new(0);
static STICK: AtomicU8 = AtomicU8::new(Stick::Camera as u8);
/// When the title last updated its input (µs since [`START`]; 0: never).
static LAST_US: AtomicU64 = AtomicU64::new(0);
static START: LazyLock<Instant> = LazyLock::new(Instant::now);

fn now_us() -> u64 {
    START.elapsed().as_micros() as u64 + 1
}

/// What the right stick is for now.
pub fn stick() -> Stick {
    let last = LAST_US.load(Ordering::Acquire);
    if last == 0 || now_us().saturating_sub(last) > FRESH_US {
        return Stick::Camera;
    }
    match STICK.load(Ordering::Acquire) {
        s if s == Stick::Other as u8 => Stick::Other,
        s if s == Stick::Minigame as u8 => Stick::Minigame,
        s if s == Stick::Radio as u8 => Stick::Radio,
        _ => Stick::Camera,
    }
}

/// Whether the mouse moves the right stick by itself. A known minigame always
/// takes it; a control not known only `plainly_on_foot`: on foot, not aiming,
/// no cinematic camera. The radio's list never does: a stick held by the mouse
/// would run through the stations.
pub fn mouse_to_stick(stick: Stick, plainly_on_foot: impl FnOnce() -> bool) -> bool {
    match stick {
        Stick::Minigame => true,
        Stick::Other => plainly_on_foot(),
        Stick::Camera | Stick::Radio => false,
    }
}

/// Places the hook, on build 1.0.2.1 with the direct mouse camera only: with
/// the camera on the stick, the mouse is on the stick already.
///
/// # Safety
/// `base` is the mapped image of the title whose BLAKE3 is `blake3_hex`, and no
/// title thread runs yet.
pub unsafe fn install(blake3_hex: &str, base: usize) {
    if !crate::mousehook::active() || !blake3_hex.to_ascii_lowercase().starts_with(crate::vehicle::BUILD_1_0_2_1) {
        return;
    }
    for (at, expected) in CHECKS {
        // SAFETY: inside the known build's code.
        let found = unsafe { std::slice::from_raw_parts((base + at) as *const u8, expected.len()) };
        if found != expected {
            tracing::warn!(at = format_args!("{:#x}", PREFERRED + at), ?found, "minigames: the title's input code differs: the mouse needs the right_stick_mouse key (Alt) there");
            return;
        }
    }
    // SAFETY: the caller's promise, for the known build.
    unsafe { crate::menumouse::install(base) };
    BASE.store(base, Ordering::Release);
    // SAFETY: the caller's promise; `hook_entry` checks the prologue again.
    match unsafe { callhook::hook_entry(base + INPUT_UPDATE, &INPUT_UPDATE_PROLOGUE, input_update) } {
        Ok(()) => {
            // SAFETY: the known build's image, as above; the title does not run yet.
            unsafe { crate::pcactions::prepare(base) };
            tracing::info!("minigames: the mouse moves the right stick by itself when the title gives them that stick");
        }
        Err(e) => {
            BASE.store(0, Ordering::Release);
            tracing::warn!(error = %e, "minigames: hook not placed: the mouse needs the right_stick_mouse key (Alt) there");
        }
    }
}

/// The controls of the two lists above, by number. The same as long as the
/// title keeps its table.
#[derive(Default)]
struct Known {
    table: (usize, u64),
    minigame: Vec<u16>,
    camera: Vec<u16>,
}

static KNOWN: Mutex<Known> =
    Mutex::new(Known { table: (0, 0), minigame: Vec::new(), camera: Vec::new() });

unsafe extern "C" fn input_update(_regs: *mut Regs) {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return;
    }
    let _ = std::panic::catch_unwind(|| {
        // SAFETY: the known build's functions and tables, whose code `install`
        // checked, on the title's own input thread and under the tables' lock.
        let (stick, control) = unsafe {
            let lock: extern "C" fn(usize) = std::mem::transmute(base + LOCK_FN);
            let unlock: extern "C" fn(usize) = std::mem::transmute(base + UNLOCK_FN);
            lock(base + SYSTEM_LOCK);
            let read = read_stick(base);
            crate::pcactions::locked(base);
            unlock(base + SYSTEM_LOCK);
            crate::pcactions::unlocked(base);
            read
        };
        LAST_US.store(now_us(), Ordering::Release);
        if STICK.swap(stick as u8, Ordering::AcqRel) != stick as u8 {
            tracing::info!(?stick, control = format_args!("{control:#010x}"), "minigames: the right stick changed hands");
        }
    });
}

pub(crate) fn ptr_ok(at: u64) -> bool {
    at >= 0x1_0000 && (at >> 47) == 0 && (at & 3) == 0
}

/// # Safety
/// As [`input_update`]: `base` is the known build's image, its lock held.
unsafe fn read_stick(base: usize) -> (Stick, u32) {
    // SAFETY: the caller's promise; every pointer is checked before it is read through.
    unsafe {
        let count = ((base + CONTROLS_COUNT) as *const u32).read_unaligned() as usize;
        let controls = ((base + CONTROLS_COUNT + 4) as *const u64).read_unaligned();
        if count == 0 || count >= 100_000 || !ptr_ok(controls) {
            return (Stick::Camera, 0);
        }
        let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
        if known.table != (count, controls) {
            *known = Known { table: (count, controls), ..Known::default() };
            for i in 0..count.min(usize::from(u16::MAX)) {
                let hash = control_hash(controls, i);
                if MINIGAME_RIGHT_STICK_HASHES.contains(&hash) {
                    known.minigame.push(i as u16);
                } else if CAMERA_LOOK_RIGHT_STICK_HASHES.contains(&hash) {
                    known.camera.push(i as u16);
                }
            }
        }
        let groups = (((base + SOURCES) as *const u32).read_unaligned() & 0x0fff_ffff) as usize;
        let table = ((base + SOURCES + 8) as *const u64).read_unaligned();
        let (stick, control) = scan(groups, table, count, controls, &known.minigame, &known.camera);
        (stick, control.map_or(0, |c| control_hash(controls, usize::from(c))))
    }
}

pub(crate) unsafe fn control_hash(controls: u64, i: usize) -> u32 {
    // SAFETY: the caller's table has more than `i` controls.
    unsafe { ((controls + (i * CONTROL_SIZE) as u64 + CONTROL_HASH) as *const u32).read_unaligned() }
}

/// Goes through what the right stick moves (`table`: `groups` of 16 records
/// after 16 marks; a record has its source and two lists of mappings) and
/// tells which control has it: a minigame's first; none while the camera's
/// look is on; else the radio's list, else the first other control.
///
/// # Safety
/// `table` and `controls` are the title's tables of `groups` and `count`, or
/// copies made for a test.
unsafe fn scan(
    groups: usize,
    table: u64,
    count: usize,
    controls: u64,
    minigame: &[u16],
    camera: &[u16],
) -> (Stick, Option<u16>) {
    if groups == 0 || groups >= 4096 || !ptr_ok(table) || camera.is_empty() {
        return (Stick::Camera, None);
    }
    let (mut looks, mut radio, mut other) = (false, None, None);
    for record in 0..groups * 16 {
        let group = table + (record / 16 * 0x790) as u64;
        let slot = (record % 16) as u64;
        // SAFETY: the caller's table; lists and mappings are checked first.
        unsafe {
            if ((group + slot) as *const u8).read() >= 0x80 {
                continue;
            }
            let rec = group + 0x10 + slot * 0x78;
            if !matches!((rec as *const u32).read_unaligned(), RIGHT_X | RIGHT_Y) {
                continue;
            }
            for (len_at, list_at) in [(0x0c, 0x10), (0x1c, 0x20)] {
                let len = ((rec + len_at) as *const u32).read_unaligned() as u64;
                let list = ((rec + list_at) as *const u64).read_unaligned();
                if len == 0 || len > 256 || !ptr_ok(list) {
                    continue;
                }
                for q in 0..len {
                    let mapping = ((list + q * 8) as *const u64).read_unaligned();
                    if !ptr_ok(mapping) || ((mapping + 0x41) as *const u8).read() != 1 {
                        continue;
                    }
                    let control = ((mapping + 0x18) as *const u16).read_unaligned();
                    let i = usize::from(control);
                    if i >= count {
                        continue;
                    }
                    let flags = controls + (i * CONTROL_SIZE) as u64 + CONTROL_FLAGS;
                    if (flags as *const u8).read() & CONTROL_ENABLED == 0 {
                        continue;
                    }
                    if minigame.contains(&control) {
                        return (Stick::Minigame, Some(control));
                    }
                    if camera.contains(&control) {
                        looks = true;
                    } else if control_hash(controls, i) == RADIO_STICK_HASH {
                        radio.get_or_insert(control);
                    } else {
                        other.get_or_insert(control);
                    }
                }
            }
        }
    }
    if looks {
        (Stick::Camera, None)
    } else if radio.is_some() {
        (Stick::Radio, radio)
    } else if other.is_some() {
        (Stick::Other, other)
    } else {
        (Stick::Camera, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[repr(align(8))]
    struct Aligned<T>(T);

    /// `(source, control's hash, control on, mapping active)`, each a record of
    /// one table; every second one in the record's second list.
    fn seen<const N: usize>(records: [(u32, u32, bool, bool); N]) -> (Stick, Option<u16>) {
        let mut controls = Aligned([[0u8; CONTROL_SIZE]; N]);
        let mut mappings = Aligned([[0u8; 0x60]; N]);
        let mut lists = [0u64; N];
        let mut group = Aligned([0xffu8; 0x790]);
        let (mut minigame, mut camera) = (vec![], vec![0xfff0]);
        for (i, (source, hash, on, active)) in records.into_iter().enumerate() {
            controls.0[i][0x128..0x12c].copy_from_slice(&hash.to_le_bytes());
            controls.0[i][0x158] = if on { CONTROL_ENABLED } else { 0 };
            if MINIGAME_RIGHT_STICK_HASHES.contains(&hash) {
                minigame.push(i as u16);
            }
            if CAMERA_LOOK_RIGHT_STICK_HASHES.contains(&hash) {
                camera.push(i as u16);
            }
            mappings.0[i][0x18..0x1a].copy_from_slice(&(i as u16).to_le_bytes());
            mappings.0[i][0x41] = u8::from(active);
            lists[i] = mappings.0[i].as_ptr() as u64;
            group.0[i] = 1;
            let rec = 0x10 + i * 0x78;
            group.0[rec..rec + 4].copy_from_slice(&source.to_le_bytes());
            let list = rec + 0x0c + (i % 2) * 0x10;
            group.0[list..list + 4].copy_from_slice(&1u32.to_le_bytes());
            let at = std::ptr::addr_of!(lists[i]) as u64;
            group.0[list + 4..list + 12].copy_from_slice(&at.to_le_bytes());
        }
        // SAFETY: the table and all it points to stay live here.
        unsafe { scan(1, group.0.as_ptr() as u64, N, controls.0.as_ptr() as u64, &minigame, &camera) }
    }

    const LOOK: u32 = joaat("INPUT_LOOK_LR");
    const PICK: u32 = joaat("INPUT_LOCKPICK_RIGHT_LR");

    #[test]
    fn hashes_are_the_titles() {
        assert_eq!(PICK, 0xbd20_44f6);
        assert_eq!(joaat("INPUT_LOCKPICK_RIGHT_UD"), 0x1aaa_e62a);
        assert_eq!(joaat("INPUT_MINIGAME_FISHING_RIGHT_AXIS_X"), 0x4fd4_e558);
    }

    #[test]
    fn a_minigame_has_the_stick_while_its_control_is_on() {
        for source in [RIGHT_X, RIGHT_Y] {
            assert_eq!(seen([(source, LOOK, true, true), (source, PICK, true, true)]), (Stick::Minigame, Some(1)));
        }
        assert_eq!(seen([(RIGHT_X, LOOK, true, true), (RIGHT_X, PICK, false, true)]).0, Stick::Camera);
        assert_eq!(seen([(RIGHT_X, LOOK, true, true), (RIGHT_X, PICK, true, false)]).0, Stick::Camera);
        // Another source's record is not the right stick's.
        assert_eq!(seen([(0x3010, PICK, true, true)]).0, Stick::Camera);
    }

    #[test]
    fn a_control_not_known_has_it_only_with_the_look_off() {
        assert_eq!(seen([(RIGHT_X, 7, true, true), (RIGHT_Y, LOOK, true, true)]).0, Stick::Camera);
        assert_eq!(seen([(RIGHT_X, 7, true, true), (RIGHT_Y, LOOK, false, true)]), (Stick::Other, Some(0)));
        assert_eq!(seen([(RIGHT_X, 7, true, true), (RIGHT_Y, RADIO_STICK_HASH, true, true)]), (Stick::Radio, Some(1)));
        assert_eq!(seen([(RIGHT_X, LOOK, false, true)]).0, Stick::Camera);
    }

    #[test]
    fn a_table_not_as_expected_leaves_the_camera() {
        // SAFETY: nothing is read through these.
        unsafe {
            assert_eq!(scan(0, 0x10000, 0, 0, &[], &[1]).0, Stick::Camera);
            assert_eq!(scan(1, 0, 0, 0, &[], &[1]).0, Stick::Camera);
            assert_eq!(scan(5000, 0x10000, 0, 0, &[], &[1]).0, Stick::Camera);
            // Without the camera's controls, "the look is off" means nothing.
            assert_eq!(scan(1, 0x10000, 0, 0, &[1], &[]).0, Stick::Camera);
        }
    }

    #[test]
    fn the_mouse_follows_only_where_it_is_sure() {
        assert!(mouse_to_stick(Stick::Minigame, || false));
        assert!(mouse_to_stick(Stick::Other, || true));
        assert!(!mouse_to_stick(Stick::Other, || false));
        assert!(!mouse_to_stick(Stick::Camera, || true));
        assert!(!mouse_to_stick(Stick::Radio, || true));
    }
}
