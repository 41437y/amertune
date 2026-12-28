//! Weapons on the keys 1 to 6, for build 1.0.2.1: 1 bare hands, 2 melee, 3 handguns, 4 tools
//! (binoculars, flashlight, fishing rod), 5 long guns, 6 throwables and the rest. The same key
//! again takes the next weapon of its kind.
//!
//! After truekeys 0.6.3 (`crates/controls/src/weapons.rs`, GPL-3.0, FiveNine; research and first
//! version by Night6767), which found the title's equip function, the player's inventory and what
//! tells the kinds apart. Here the weapon in hand is read at each press instead of followed by
//! hooks, and nothing of the title's is changed: its own function takes the weapon out, with its
//! animation, as its weapon wheel does.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

const EQUIP: usize = 0x0053_32f0;
const EQUIP_PROLOGUE: [u8; 7] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53];
const LOCAL_PLAYER: usize = 0x0ab5_6e38;
/// The components of the title's entities: where each entity's are, and their pools.
const ECS_TABLE: usize = 0x0abb_eed8;
const ECS_STRIDE: usize = 0x0abb_eecc;
const ECS_POOLS: usize = 0x0abb_eee8;
const EQUIPPED: usize = 0x19;
const INVENTORY: usize = 0x26;

const UNARMED: u32 = 0xa271_9263;
/// Tools, carried without a place among the weapons.
const TOOLS: [u32; 3] = [0x316c_3f7e, 0x44e7_75a3, 0x6260_cdb7];
/// Molotov, flash grenade, sticky bomb, grenade: some say neither that they shoot nor any ammunition.
const THROWABLES: [u32; 4] = [0x5d20_01c8, 0x4d00_bd75, 0x29d7_f359, 0x34c0_6751];
/// Its throw makes it look like a gun.
const KNIFE: u32 = 0x7155_cd2c;

/// Inventory records per group, after as many marks.
const GROUP: usize = 0x190;

static READY: AtomicBool = AtomicBool::new(false);

type Guid = (u64, u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Item {
    guid: Guid,
    weapon: u32,
    /// The key it is on.
    key: u8,
}

/// The equip function is the known build's.
pub(crate) fn ready() -> bool {
    READY.load(Ordering::Acquire)
}

/// # Safety
/// `base` is the mapped image of build 1.0.2.1.
pub(crate) unsafe fn prepare(base: usize) {
    // SAFETY: inside the known build's code.
    let found = unsafe { std::slice::from_raw_parts((base + EQUIP) as *const u8, EQUIP_PROLOGUE.len()) };
    if found == EQUIP_PROLOGUE {
        READY.store(true, Ordering::Release);
    } else {
        tracing::warn!(?found, "weapon keys: the title's equip function differs: the keys 1 to 6 stay the D-pad's");
    }
}

// Read through Windows: the title may be moving its inventory about meanwhile, and a page that is
// gone is then an answer, not a crash.
#[cfg(windows)]
fn copy(at: usize, out: &mut [u8]) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut read = 0;
    // SAFETY: `out` is ours; the call fails on memory that is not there.
    unsafe {
        ReadProcessMemory(GetCurrentProcess(), at as *const _, out.as_mut_ptr().cast(), out.len(), &mut read) != 0
            && read == out.len()
    }
}
#[cfg(not(windows))]
fn copy(_: usize, _: &mut [u8]) -> bool {
    false
}

fn word<const N: usize>(at: usize) -> [u8; N] {
    let mut out = [0; N];
    if copy(at, &mut out) { out } else { [0; N] }
}

fn r16(at: usize) -> u16 {
    u16::from_le_bytes(word(at))
}

fn r32(at: usize) -> u32 {
    u32::from_le_bytes(word(at))
}

fn r64(at: usize) -> usize {
    u64::from_le_bytes(word(at)) as usize
}

fn ptr_ok(at: usize) -> bool {
    at >= 0x1_0000 && (at as u64 >> 47) == 0 && at % 4 == 0
}

/// The local player's component `index`.
fn component(base: usize, index: usize) -> Option<usize> {
    let player = r64(base + LOCAL_PLAYER);
    if !ptr_ok(player) {
        return None;
    }
    let id = r32(player + 0x9c) as usize;
    if id & 0x3e_0000 != 0x6_0000 {
        return None;
    }
    let (table, stride) = (r64(base + ECS_TABLE), r32(base + ECS_STRIDE) as usize);
    if !ptr_ok(table & !3) || stride == 0 {
        return None;
    }
    let slot = r16(table + ((id & 0x1_ffff) * stride + index) * 2);
    if slot == 0xffff {
        return None;
    }
    let pools = r64(base + ECS_POOLS);
    let (start, size) = (r64(pools + index * 16), r64(pools + index * 16 + 8));
    (ptr_ok(start) && size != 0 && size < 0x10_0000).then_some(start + usize::from(slot) * size)
}

/// What the player carries: right hand, left hand, holsters, back.
fn carried(base: usize) -> Option<[Option<Guid>; 6]> {
    let owner = r64(component(base, EQUIPPED)? + 0x10);
    if !ptr_ok(owner) {
        return None;
    }
    let mut all = [None; 6];
    for (i, place) in all.iter_mut().enumerate() {
        let item = r64(owner + 0x88 + i * 0x28 + 8);
        if item == 0 {
            continue;
        }
        let guid = word::<16>(item);
        let guid = (u64::from_le_bytes(guid[..8].try_into().ok()?), u64::from_le_bytes(guid[8..].try_into().ok()?));
        *place = (guid != (0, 0)).then_some(guid);
    }
    Some(all)
}

/// What an inventory item is, if it goes in the right hand: its model, its weapon and its key.
fn item_at(at: usize) -> Option<(usize, u32, u8)> {
    let part = r64(at + 0x78);
    if !ptr_ok(part) {
        return None;
    }
    let model = r64(part + 0x28);
    let own = r64(part + 0x30);
    let places = if own == 0 && ptr_ok(model) { r64(model + 0x100) } else { own };
    if !ptr_ok(places) {
        return None;
    }
    let mut slots = Vec::new();
    for t in 0..3 {
        let holder = r64(places + 0x28 + 8 * t);
        let list = if ptr_ok(holder) { r64(holder + 0x10) } else { 0 };
        if !ptr_ok(list) {
            continue;
        }
        let (count, at) = (r32(list + 0x14).min(16) as usize, r64(list + 0x18));
        if ptr_ok(at) {
            slots.extend((0..count).map(|k| r32(at + 4 * k)));
        }
    }
    if !slots.contains(&0) {
        return None;
    }
    let (mut weapon, mut shoots, mut ammo) = (0, false, false);
    let info = if ptr_ok(model) { r64(model + 0x10) } else { 0 };
    if ptr_ok(info) {
        weapon = r32(info + 0x20);
        shoots = matches!(r32(info + 0x370), 2..=5);
        ammo = r16(info + 0x118) != 0;
    }
    Some((if ptr_ok(model) { model } else { part }, weapon, key_of(weapon, &slots, shoots, ammo)))
}

/// The key of a weapon: `slots` are the places it can go (0 right hand, 1 left hand, 2 and 3
/// holsters, 4 and more the back).
fn key_of(weapon: u32, slots: &[u32], shoots: bool, ammo: bool) -> u8 {
    if THROWABLES.contains(&weapon) {
        6
    } else if weapon == KNIFE {
        2
    } else if TOOLS.contains(&weapon) {
        4
    } else if slots.iter().any(|&s| s >= 4) {
        5
    } else if slots.iter().any(|&s| matches!(s, 2 | 3)) {
        3
    } else if shoots || ammo {
        6
    } else if slots.iter().all(|&s| s == 0) {
        4
    } else {
        2
    }
}

/// The weapons that can be taken in hand now, one of each model, in an order that stays.
fn weapons(base: usize, carried: &[Option<Guid>; 6]) -> Vec<Item> {
    let Some(inventory) = component(base, INVENTORY) else { return Vec::new() };
    let table = r64(r64(inventory + 0x18) + 0x10);
    if !ptr_ok(table) {
        return Vec::new();
    }
    let (groups, at) = (r32(table + 0x60) as usize, r64(table + 0x68));
    if groups == 0 || groups > 1024 || !groups.is_power_of_two() || !ptr_ok(at) {
        return Vec::new();
    }
    let mut raw = vec![0; groups * GROUP];
    if !copy(at, &mut raw) {
        return Vec::new();
    }
    let long = |o: usize| u64::from_le_bytes(raw[o..o + 8].try_into().expect("eight bytes"));
    let mut found: Vec<(usize, Item)> = Vec::new();
    for (g, i) in (0..groups).flat_map(|g| (0..16).map(move |i| (g, i))) {
        if raw[g * GROUP + i] & 0x80 != 0 {
            continue;
        }
        let record = g * GROUP + 0x10 + i * 0x18;
        let (guid, item) = ((long(record), long(record + 8)), long(record + 16) as usize);
        if guid == (0, 0) || !ptr_ok(item) {
            continue;
        }
        let Some((model, weapon, key)) = item_at(item) else { continue };
        // The inventory also keeps weapons the player no longer has on them.
        if (TOOLS.contains(&weapon) || carried.contains(&Some(guid))) && !found.iter().any(|(m, _)| *m == model) {
            found.push((model, Item { guid, weapon, key }));
        }
    }
    let mut all: Vec<Item> = found.into_iter().map(|(_, item)| item).collect();
    all.sort_by_key(|i| (i.key, i.weapon, i.guid));
    all
}

/// The last weapon taken with each key, from 2.
static LAST: Mutex<[Option<Guid>; 5]> = Mutex::new([None; 5]);

/// What key `key` (2 to 6) takes: with one of its weapons in hand the next one, else the one it
/// took last, else its first. None: nothing on it, or nothing else.
fn pick(all: &[Item], key: u8, hand: Option<Guid>, last: Option<Guid>) -> Option<Item> {
    let mine: Vec<&Item> = all.iter().filter(|i| i.key == key).collect();
    let at = |guid: Option<Guid>| mine.iter().position(|i| Some(i.guid) == guid);
    let next = match at(hand) {
        Some(_) if mine.len() == 1 => return None,
        Some(now) => (now + 1) % mine.len(),
        None => at(last).unwrap_or(0),
    };
    mine.get(next).map(|i| **i)
}

/// Key `key` (1 to 6) went down.
///
/// # Safety
/// The known build's image at `base` with [`ready`], on the title's input thread, the player on
/// foot and free to act.
pub(crate) unsafe fn press(base: usize, key: u8) {
    if !ready() || !(1..=6).contains(&key) {
        return;
    }
    let Some(carried) = carried(base) else {
        tracing::info!(key, "weapon keys: what the player carries is not known now");
        return;
    };
    let hand = carried[0];
    let item = if key == 1 {
        if hand.is_none() {
            return;
        }
        None
    } else {
        let all = weapons(base, &carried);
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        let last = &mut last[usize::from(key - 2)];
        let Some(item) = pick(&all, key, hand, *last) else {
            tracing::info!(key, weapons = all.len(), "weapon keys: nothing else on this key");
            return;
        };
        *last = Some(item.guid);
        Some(item)
    };
    let Some(owner) = component(base, EQUIPPED).map(|c| c + 0x10) else { return };
    // SAFETY: the function checked by `prepare`, the player's own component and one of their items.
    let answer = unsafe { equip(base, owner, item) };
    tracing::info!(key, weapon = format_args!("{:#010x}", item.map_or(UNARMED, |i| i.weapon)), accepted = answer & 0xff != 0, "weapon keys: asked for");
}

/// The title's own equip, in the right hand and with its animation; `None`: bare hands.
unsafe fn equip(base: usize, owner: usize, item: Option<Item>) -> u32 {
    #[repr(C, align(32))]
    struct Options([u8; 64]);
    #[repr(C, align(16))]
    struct Id([u64; 2]);
    let mut options = Options([0; 64]);
    options.0[..8].copy_from_slice(&0x0000_0003_0000_0002u64.to_le_bytes());
    options.0[0x0d..0x0f].copy_from_slice(&[1, 1]);
    let id = item.map_or(Id([0, 0]), |i| Id([i.guid.0, i.guid.1]));
    if item.is_none() {
        options.0[0x20..0x24].copy_from_slice(&UNARMED.to_le_bytes());
    }
    // SAFETY: the caller's promise.
    unsafe {
        let equip: extern "C" fn(usize, *const Id, u32, *const Options) -> u32 = std::mem::transmute(base + EQUIP);
        equip(owner, &id, 0, &options)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(key: u8, n: u32) -> Item {
        Item { guid: (u64::from(n), 1), weapon: n, key }
    }

    #[test]
    fn each_kind_has_its_key() {
        for (weapon, slots, shoots, ammo, key) in [
            (THROWABLES[0], &[0][..], false, false, 6),
            (KNIFE, &[0, 2], true, false, 2),
            (TOOLS[1], &[0, 1], false, false, 4),
            (1, &[0, 4], true, true, 5),
            (1, &[0, 2, 3], true, true, 3),
            (1, &[0], false, true, 6),
            (1, &[0], false, false, 4),
            (1, &[0, 1], false, false, 2),
        ] {
            assert_eq!(key_of(weapon, slots, shoots, ammo), key, "{weapon:#x} {slots:?}");
        }
    }

    #[test]
    fn a_key_takes_its_last_weapon_and_then_the_next() {
        let all = [item(3, 10), item(3, 11), item(5, 30)];
        let g = |n: u64| Some((n, 1));
        assert_eq!(pick(&all, 3, None, None), Some(all[0]));
        assert_eq!(pick(&all, 3, g(30), g(11)), Some(all[1]), "the one it took last");
        assert_eq!(pick(&all, 3, g(10), g(10)), Some(all[1]), "again: the next");
        assert_eq!(pick(&all, 3, g(11), g(11)), Some(all[0]));
        assert_eq!(pick(&all, 3, g(30), g(99)), Some(all[0]), "the last one is gone");
        assert_eq!(pick(&all, 5, g(30), g(30)), None, "in hand already, and alone");
        assert_eq!(pick(&all, 2, None, None), None);
    }
}
