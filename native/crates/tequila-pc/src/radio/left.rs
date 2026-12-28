//! Our station in a vehicle the player left with its radio on.
//!
//! The title places its own stations in the world; ours plays on an output of our own, so this
//! says how loud it is from where the player listens, and how much on each side.
//!
//! Only the vehicle's handle is kept: a slot of the title's pool and that slot's generation. At
//! each audio update the vehicle and its receiver are found again from it, the way the title does.
//! No function of the title's is called for that and nothing of it is written: all of it is read
//! with reads that give nothing where there is no memory, so a vehicle that goes away meanwhile on
//! another thread cannot do harm. Whatever cannot be read or is not as expected is silence.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use fp_drivecam::{PlayerSeat, probe};

/// The pools of the title's entities, by the handle's kind.
const POOLS: u32 = 0x0abb_e7c0;
/// The parts of the vehicles: the number of slots each has, the slots, and the tables (each a
/// place and a size).
const SLOTS_EACH: u32 = 0x0abb_dfe4;
const SLOTS: u32 = 0x0abb_dff0;
const TABLES: u32 = 0x0abb_e000;
/// The pool of what lists the components of a vehicle's audio.
const ITEMS: u32 = 0x0758_fc30;
/// The method that says where that list is, and the one the vehicles have.
const LIST_METHOD: usize = 0x160;
const LIST_OF_VEHICLES: u32 = 0x04e6_da50;
const LIST: usize = 0x1b0;
/// The methods of a vehicle's radio.
const RADIO_METHODS: u32 = 0x0662_d490;

const VEHICLE: u32 = 2;
/// The index of a handle to nothing.
const NO_INDEX: u32 = 0x1_ffff;
/// An entity's kind, its own handle, and its place: three numbers and two sectors.
const KIND: usize = 0x30;
const HANDLE: usize = 0x9c;
const PLACE: usize = 0x70;
const SECTOR: f32 = 32.0;

/// A vehicle's parts: which slot, and where its table is.
const AUDIO: (u32, usize) = (9, 0x90);
const STATE: (u32, usize) = (0x12, 0x120);
/// In the first, the audio itself, and whether the radio does without the engine (1).
const AUDIO_OBJECT: usize = 0x28;
const NO_ENGINE_NEEDED: usize = 0xac;
/// In the second, the flag of a running engine.
const FLAGS: usize = 0x10;
const ENGINE: u8 = 4;
/// The audio's vehicle.
const VEHICLE_OF: usize = 0xb0;

/// The names of an audio's radio, and of its description.
const RADIO: u32 = 0x6e24_e5b7;
const ABOUT: u32 = 0x172f_eb5a;
/// Where a radio's receiver is.
const RECEIVER: usize = 0x70;
/// How far a radio carries, in metres: the vehicle's description and the receiver's tuning each
/// have a number, the greatest counts, three times that for a loud one.
const ABOUT_RANGE: usize = 0x0c;
const TUNING: usize = 0x1c8;
const TUNING_RANGE: usize = 0x2c;
const LOUD: usize = 0x3d5;

/// The manager's vehicle: the player's.
const PLAYERS: usize = 0xf90;

/// The two listeners, the weight of each, and its first microphone: how many it has, the axes
/// (right, ahead, up) and the place.
const LISTENERS: u32 = 0x0ab7_3c40;
const LISTENER_SIZE: usize = 0x10b0;
const WEIGHT: usize = 0x1080;
const MICROPHONES: usize = 0x150;
const RIGHT: usize = 0x20;
const EAR: usize = 0x50;

/// What the code that reads all that starts with.
#[rustfmt::skip]
pub(super) const SIGNATURES: [(u32, &[u8]); 15] = [
    // The vehicle's audio: its slot, and its place in the table.
    (0x04ec_34b0, &[
        0x89, 0xc8, 0x25, 0, 0, 0x3e, 0, 0x3d, 0, 0, 0x04, 0, 0x75, 0x3a, 0x81, 0xe1, 0xff, 0xff, 0x01, 0, 0x0f, 0xaf,
        0x0d, 0x19, 0xab, 0xcf, 0x05, 0x48, 0x8b, 0x05, 0x1e, 0xab, 0xcf, 0x05, 0x83, 0xc1, 0x09, 0x0f, 0xb7, 0x04,
        0x48, 0x48, 0x3d, 0xff, 0xff, 0, 0, 0x74, 0x17, 0x48, 0x8b, 0x0d, 0x18, 0xab, 0xcf, 0x05, 0x48, 0x0f, 0xaf,
        0x81, 0x98, 0, 0, 0, 0x48, 0x03, 0x81, 0x90, 0, 0, 0, 0xc3,
    ]),
    // Its radio: the component of that name, its receiver inside.
    (0x04fd_45c0, &[
        0x48, 0x83, 0xec, 0x28, 0x48, 0x85, 0xc9, 0x74, 0x3e, 0x8b, 0x89, 0x9c, 0, 0, 0, 0xe8, 0x4c, 0xeb, 0xdf, 0xff,
        0x48, 0x85, 0xc0, 0x74, 0x2e, 0x48, 0x8b, 0x08, 0x48, 0x8b, 0x91, 0x60, 0x01, 0, 0, 0x48, 0x8d, 0x0d, 0x66,
        0x94, 0xe9, 0xff, 0x48, 0x39, 0xca, 0x75, 0x25, 0x48, 0x05, 0xb0, 0x01, 0, 0, 0x48, 0x89, 0xc1, 0xba, 0xb7,
        0xe5, 0x24, 0x6e, 0xe8, 0x6e, 0x56, 0xe0, 0xff, 0x48, 0x85, 0xc0, 0x75, 0x07, 0x31, 0xc0, 0x48, 0x83, 0xc4,
        0x28, 0xc3, 0x48, 0x83, 0xc0, 0x70, 0xeb, 0xf5,
    ]),
    // Where its components are listed.
    (0x04e6_da50, &[
        0x48, 0x8d, 0x81, 0xb0, 0x01, 0, 0, 0xc3,
    ]),
    // How one is found.
    (0x04dd_9c90, &[
        0x56, 0xf6, 0x41, 0x46, 0x08, 0x74, 0x70, 0x0f, 0xb7, 0x41, 0x20, 0x48, 0x85, 0xc0, 0x74, 0x67, 0x48, 0x8b,
        0x49, 0x18, 0x49, 0x89, 0xc1, 0x49, 0x89, 0xc8, 0x4d, 0x89, 0xcb, 0x4d, 0x89, 0xc2, 0x49, 0xd1, 0xeb, 0x4c,
        0x89, 0xde, 0x48, 0xf7, 0xd6, 0x4c, 0x01, 0xce, 0x43, 0x39, 0x14, 0xd8, 0x4f, 0x8d, 0x44, 0xd8, 0x08, 0x49,
        0x0f, 0x43, 0xf3, 0x4d, 0x0f, 0x43, 0xc2, 0x49, 0x89, 0xf1, 0x48, 0x85, 0xf6, 0x7f, 0xd5, 0x48, 0x8d, 0x04,
        0xc1, 0x49, 0x39, 0xc0, 0x74, 0x29, 0x41, 0x39, 0x10, 0x75, 0x24, 0x48, 0x8b, 0x0d, 0x46, 0x5f, 0x7b, 0x02,
        0x41, 0x0f, 0xb7, 0x40, 0x04, 0x48, 0x8b, 0x51, 0x28, 0x8b, 0x14, 0x82, 0xc4, 0xe2, 0x68, 0xf2, 0x51, 0x30,
        0x75, 0x09, 0x0f, 0xaf, 0x41, 0x08, 0x48, 0x03, 0x01, 0x5e,
    ]),
    // How far the radio carries.
    (0x0026_10ce, &[
        0x48, 0x85, 0xc0, 0x0f, 0x84, 0x87, 0, 0, 0, 0xc5, 0xf8, 0x57, 0xc0, 0xc5, 0xfa, 0x5f, 0x70, 0x0c, 0x48, 0x8b,
        0x07, 0x48, 0x89, 0xf9, 0xff, 0x90, 0x60, 0x01, 0, 0, 0x48, 0x89, 0xc1, 0xba, 0xb7, 0xe5, 0x24, 0x6e, 0xe8,
        0x77, 0x8b, 0xb7, 0x04, 0x48, 0x85, 0xc0, 0x74, 0x22, 0x48, 0x8b, 0x88, 0x38, 0x02, 0, 0, 0x48, 0x85, 0xc9,
        0x74, 0x05, 0xc5, 0xca, 0x5f, 0x71, 0x2c, 0x80, 0xb8, 0x45, 0x04, 0, 0, 0, 0x74, 0x08, 0xc5, 0xca, 0x59, 0x35,
        0xe8, 0xe6, 0xee, 0x05,
    ]),
    // The name of what the distance is in, of the vehicle's kind.
    (0x0026_1170, &[
        0x48, 0x83, 0xec, 0x28, 0x48, 0x8b, 0x01, 0xff, 0x90, 0x60, 0x01, 0, 0, 0x48, 0x89, 0xc1, 0xba, 0x5a, 0xeb,
        0x2f, 0x17, 0xe8, 0x06, 0x8b, 0xb7, 0x04, 0x48, 0x85, 0xc0, 0x74, 0x09,
    ]),
    // Whether the engine runs, or the radio does without.
    (0x0026_03d0, &[
        0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0xba, 0x19, 0, 0, 0, 0x48, 0x89, 0xce, 0xe8, 0x7d, 0x30, 0xc6, 0x04, 0x48,
        0x89, 0xf1, 0x89, 0xc7, 0xe8, 0x13, 0, 0, 0, 0x83, 0xff, 0x01, 0x0f, 0x94, 0xc1, 0x08, 0xc8, 0x48, 0x83, 0xc4,
        0x28, 0x5f, 0x5e, 0xc3,
    ]),
    // The first of the two.
    (0x0505_72a0, &[
        0x89, 0xc8, 0x25, 0, 0, 0x3e, 0, 0x3d, 0, 0, 0x04, 0, 0x75, 0x3a, 0x81, 0xe1, 0xff, 0xff, 0x01, 0, 0x0f, 0xaf,
        0x0d, 0x29, 0x6d, 0xb6, 0x05, 0x48, 0x8b, 0x05, 0x2e, 0x6d, 0xb6, 0x05, 0x83, 0xc1, 0x12, 0x0f, 0xb7, 0x04,
        0x48, 0x48, 0x3d, 0xff, 0xff, 0, 0, 0x74, 0x17, 0x48, 0x8b, 0x0d, 0x28, 0x6d, 0xb6, 0x05, 0x48, 0x0f, 0xaf,
        0x81, 0x28, 0x01, 0, 0, 0x48, 0x03, 0x81, 0x20, 0x01, 0, 0, 0xc3,
    ]),
    // Where the second is.
    (0x04ec_34a0, &[
        0x89, 0xd0, 0x8b, 0x44, 0x81, 0x18, 0xc3,
    ]),
    // Where the pools are, and how a handle is taken apart.
    (0x0245_d0a1, &[
        0xb8, 0x11, 0x05, 0, 0, 0x4c, 0x8d, 0x05, 0x13, 0x17, 0x76, 0x08, 0xc4, 0xc2, 0x78, 0xf7, 0xc1,
    ]),
    // Where the listeners are.
    (0x04ea_6025, &[
        0x0f, 0xb6, 0xc1, 0x48, 0x8d, 0x0d, 0xe1, 0xdb, 0xcc, 0x05, 0x48, 0x69, 0xc0, 0xb0, 0x10, 0, 0, 0x48, 0x8d,
        0x44, 0x08, 0x30, 0xc3,
    ]),
    // A listener's weight, its microphones, and the axes of one.
    (0x04ea_5f6e, &[
        0xc5, 0xfa, 0x10, 0x80, 0x80, 0x10, 0, 0,
    ]),
    (0x04da_f0b0, &[
        0x83, 0xb9, 0x50, 0x01, 0, 0, 0, 0x74, 0x0a, 0xc5, 0xf8, 0x28, 0x41, 0x50,
    ]),
    (0x04da_fdfb, &[
        0xc5, 0xfc, 0x10, 0x41, 0x10, 0xc5, 0xfc, 0x10, 0x49, 0x30,
    ]),
    // The player's vehicle, whose receiver the title gives.
    (0x04fd_4588, &[
        0x48, 0x8b, 0x8e, 0x90, 0x0f, 0, 0, 0x48, 0x83, 0xc4, 0x20, 0x5e, 0xe9, 0x07, 0, 0, 0,
    ]),
];

/// The level right beside the vehicle, of the one inside.
const OUTSIDE: f32 = 0.7;
/// Up to here it does not fade yet, in metres.
const NEAR: f32 = 2.0;
/// How far it carries at least and at most: the title may have no number for our station.
const CARRIES: (f32, f32) = (15.0, 80.0);
/// How much one ear loses with the vehicle right on the other side.
const SIDE: f32 = 0.7;

/// The vehicle the player last listened to our station in, 0 for none.
static LAST: AtomicU32 = AtomicU32::new(0);

/// The level at `distance` from a vehicle whose radio carries `range`, 0 to [`OUTSIDE`].
fn gain(distance: f32, range: f32) -> f32 {
    if !distance.is_finite() || !range.is_finite() || distance < 0.0 {
        return 0.0;
    }
    let range = range.clamp(CARRIES.0, CARRIES.1);
    OUTSIDE * (1.0 - (distance - NEAR).max(0.0) / (range - NEAR)).clamp(0.0, 1.0)
}

/// Where the vehicle is heard, -1 (left) to 1 (right): `to` goes from the ear to it. In the middle
/// when it is right there, so that it does not jump from side to side.
fn side(right: [f32; 3], to: [f32; 3]) -> f32 {
    let dot: f32 = right.iter().zip(to).map(|(a, b)| a * b).sum();
    let distance = to.iter().map(|x| x * x).sum::<f32>().sqrt();
    let side = dot / distance.max(NEAR);
    if side.is_finite() { side.clamp(-1.0, 1.0) } else { 0.0 }
}

/// The part of the level for the left and the right.
fn ears(side: f32) -> [f32; 2] {
    [1.0 - SIDE * side.max(0.0), 1.0 + SIDE * side.min(0.0)]
}

/// How much of the level outside is heard: what the fade leaves to the radio the player listens
/// to, if there is one (`listens`: it is on). All of it when that radio is the same vehicle's
/// (`receives`: getting in or out), for the louder of the two is heard: each at its part would
/// make a dip half-way.
fn outside_part(listens: bool, receives: bool, fade: f32) -> f32 {
    if listens && !receives && fade.is_finite() { 1.0 - fade.clamp(0.0, 1.0) } else { 1.0 }
}

/// Whether the vehicle is heard from outside: not by a player seated in it, who has the level inside
/// (none in a cutscene), but by one getting in or out. `receives`: the player's receiver is that
/// vehicle's, which decides when the seat is not known.
fn from_outside(seat: Option<PlayerSeat>, vehicle: usize, receives: bool) -> bool {
    match seat {
        Some(seat) => !seat.in_vehicle || seat.vehicle != vehicle as u64 || seat.changing,
        None => !receives,
    }
}

/// A read that gives nothing where there is no memory.
fn read<T: Copy>(at: usize) -> Option<T> {
    // SAFETY: `probe::read` catches the fault of a bad address; numbers only are asked here.
    unsafe { probe::read(at as u64) }
}

fn pointer(at: usize) -> Option<usize> {
    read(at).filter(|&p| p != 0)
}

/// Where the title keeps what is looked up here.
struct Title {
    pools: usize,
    slots_each: usize,
    slots: usize,
    tables: usize,
    items: usize,
    list_of_vehicles: usize,
    radio_methods: usize,
}

impl Title {
    fn at(base: usize) -> Title {
        Title {
            pools: base + POOLS as usize,
            slots_each: base + SLOTS_EACH as usize,
            slots: base + SLOTS as usize,
            tables: base + TABLES as usize,
            items: base + ITEMS as usize,
            list_of_vehicles: base + LIST_OF_VEHICLES as usize,
            radio_methods: base + RADIO_METHODS as usize,
        }
    }

    /// The vehicle of a handle in its pool, if it is still there.
    fn vehicle(&self, handle: u32) -> Option<usize> {
        let (index, kind, generation) = (handle & NO_INDEX, handle >> 17 & 0x1f, handle >> 22);
        if index == NO_INDEX || kind != VEHICLE {
            return None;
        }
        let pool = pointer(self.pools + 8 * kind as usize)?;
        let state = read::<u32>(pointer(pool + 0x28)? + 4 * index as usize)?;
        let live = read::<u32>(pool + 0x30)?;
        if state >> 17 & 0x3ff != generation || state & live != live {
            return None;
        }
        let entity = pointer(pool)? + index as usize * read::<u32>(pool + 8)? as usize;
        (read::<u8>(entity + KIND)? == VEHICLE as u8 && read::<u32>(entity + HANDLE)? == handle).then_some(entity)
    }

    /// A part of a vehicle.
    fn part(&self, handle: u32, (slot, table): (u32, usize)) -> Option<usize> {
        let slot = (handle & NO_INDEX).wrapping_mul(read(self.slots_each)?).wrapping_add(slot);
        let row = read::<u16>(pointer(self.slots)? + 2 * slot as usize).filter(|&r| r != 0xffff)?;
        let tables = pointer(self.tables)?;
        Some(pointer(tables + table)?.wrapping_add(usize::from(row).wrapping_mul(read(tables + table + 8)?)))
    }

    /// The component of a name in an audio's list (sorted by name).
    fn component(&self, audio: usize, name: u32) -> Option<usize> {
        if read::<usize>(pointer(audio)? + LIST_METHOD)? != self.list_of_vehicles {
            return None;
        }
        let list = audio + LIST;
        if read::<u8>(list + 0x46)? & 8 == 0 {
            return None;
        }
        let (rows, count) = (pointer(list + 0x18)?, read::<u16>(list + 0x20)?);
        let row = (0..usize::from(count)).map(|i| rows + 8 * i).find(|&r| read::<u32>(r) == Some(name))?;
        let (index, pool) = (usize::from(read::<u16>(row + 4)?), pointer(self.items)?);
        let live = read::<u32>(pool + 0x30)?;
        if read::<u32>(pointer(pool + 0x28)? + 4 * index)? & live != live {
            return None;
        }
        Some(pointer(pool)? + index * read::<u32>(pool + 8)? as usize)
    }

    /// The audio of a vehicle and its radio's receiver.
    fn receiver(&self, handle: u32, vehicle: usize) -> Option<(usize, usize)> {
        let audio = pointer(self.part(handle, AUDIO)? + AUDIO_OBJECT)?;
        let radio = pointer(self.component(audio, RADIO)?)?;
        (read::<usize>(audio + VEHICLE_OF)? == vehicle && read::<usize>(radio)? == self.radio_methods)
            .then_some((audio, radio + RECEIVER))
    }

    /// Whether the engine runs, or the radio does without.
    fn powered(&self, handle: u32) -> Option<bool> {
        let engine = read::<u8>(self.part(handle, STATE)? + FLAGS)? & ENGINE != 0;
        Some(engine || read::<u32>(self.part(handle, AUDIO)? + NO_ENGINE_NEEDED)? == 1)
    }

    /// How far a radio carries.
    fn range(&self, audio: usize, receiver: usize) -> f32 {
        let about = self.component(audio, ABOUT).and_then(|c| pointer(c + 0x10)).and_then(|d| read::<f32>(d + ABOUT_RANGE));
        let tuning = pointer(receiver + TUNING).and_then(|t| read::<f32>(t + TUNING_RANGE));
        let loud = if read::<u8>(receiver + LOUD).is_some_and(|l| l != 0) { 3.0 } else { 1.0 };
        about.unwrap_or(0.0).max(tuning.unwrap_or(0.0)) * loud
    }
}

/// The code is the known one and the safe reads work: without that, all this stays off.
static USABLE: AtomicBool = AtomicBool::new(false);

/// Whether the program mapped at `base`, `size` bytes of it, has the code all this was read from; the safe reads are put in then.
///
/// # Safety
/// The image is mapped there.
pub(super) unsafe fn prepare(base: usize, size: usize) -> Result<(), String> {
    for (rva, bytes) in SIGNATURES {
        let at = rva as usize;
        // SAFETY: inside the mapped image.
        if at + bytes.len() > size || unsafe { std::slice::from_raw_parts((base + at) as *const u8, bytes.len()) } != bytes {
            return Err(format!("unexpected code at {rva:#x}"));
        }
    }
    if !probe::install() {
        return Err("no safe reads".to_owned());
    }
    USABLE.store(true, Ordering::Release);
    Ok(())
}

/// Keeps the player's vehicle, whose `receiver` plays our station; none if it is not a vehicle's.
pub(super) fn remember(base: usize, manager: usize, receiver: usize) {
    if !USABLE.load(Ordering::Acquire) {
        return;
    }
    let title = Title::at(base);
    let handle = pointer(manager + PLAYERS).and_then(|v| read::<u32>(v + HANDLE)).filter(|&h| {
        // What is found here is what the title just found.
        title.vehicle(h).and_then(|v| title.receiver(h, v)).is_some_and(|(_, r)| r == receiver)
    });
    if handle.is_none() {
        trace(|| ("the player's receiver is not found again from a vehicle".to_owned(), String::new()));
    }
    LAST.store(handle.unwrap_or(0), Ordering::Relaxed);
}

/// The right of the listener in use, and where it is.
fn listener(base: usize) -> Option<([f32; 3], [f32; 3])> {
    (0..2).find_map(|i| {
        let at = base + LISTENERS as usize + i * LISTENER_SIZE;
        (read::<f32>(at + WEIGHT)? > 1e-5 && read::<u32>(at + MICROPHONES)? != 0)
            .then_some((read(at + RIGHT)?, read(at + EAR)?))
    })
}

/// The level of our station (`ours`) from the vehicle it was left on in, for each ear, of the one
/// inside. The player listens to `receiver` (0 for none; `listens`: it is on), as loud as `fade`.
pub(super) fn level(base: usize, manager: usize, ours: usize, receiver: usize, listens: bool, fade: f32) -> [f32; 2] {
    let handle = LAST.load(Ordering::Relaxed);
    if handle == 0 || ours == 0 || !USABLE.load(Ordering::Acquire) {
        return [0.0; 2];
    }
    let title = Title::at(base);
    let Some(vehicle) = title.vehicle(handle) else {
        LAST.store(0, Ordering::Relaxed);
        trace(|| (format!("vehicle {handle:#x} is gone"), String::new()));
        return [0.0; 2];
    };
    let radio = title.radio(handle, vehicle, ours);
    let receives = receiver != 0 && radio.is_some_and(|r| r.receiver == receiver);
    // SAFETY: the known build's image, whose player this reads as the vehicle camera does.
    let seat = unsafe { fp_drivecam::player_seat(base) };
    let outside = from_outside(seat, vehicle, receives);
    let heard = radio.filter(Radio::plays).and_then(|r| from(vehicle, r.carries, listener(base)));
    let part = if outside { outside_part(listens, receives, fade) } else { 0.0 };
    trace(|| {
        let kept = read::<usize>(manager + PLAYERS);
        let state = format!(
            "vehicle {handle:#x}: {}; seated {:?}, changing {:?}; the title's {}, listens {listens}, to it {receives}; from outside {outside}",
            radio.map_or("no radio".to_owned(), |r| format!("ours {}, on {}, engine {:?}", r.ours, r.on, r.powered)),
            seat.map(|s| s.in_vehicle && s.vehicle == vehicle as u64),
            seat.map(|s| s.changing),
            if kept == Some(vehicle) { "too" } else if kept == Some(0) { "none" } else { "another" },
        );
        let numbers = heard.map_or("silent".to_owned(), |h| {
            format!("{:.1} m of {:.1}, side {:.2}, level {:.2}", h.away, h.carries, h.side, h.gain)
        });
        (state, format!("fade {fade:.2}, {numbers}"))
    });
    heard.map_or([0.0; 2], |h| ears(h.side).map(|e| part * h.gain * e.sqrt()))
}

/// A vehicle's radio, as it is now.
#[derive(Clone, Copy)]
struct Radio {
    receiver: usize,
    ours: bool,
    on: bool,
    powered: Option<bool>,
    carries: f32,
}

impl Radio {
    fn plays(&self) -> bool {
        self.ours && self.on && self.powered == Some(true)
    }
}

impl Title {
    fn radio(&self, handle: u32, vehicle: usize, ours: usize) -> Option<Radio> {
        let (audio, receiver) = self.receiver(handle, vehicle)?;
        Some(Radio {
            receiver,
            ours: read::<usize>(receiver + super::TUNED)? == ours,
            on: read::<u8>(receiver + super::POWER)? != 0,
            powered: self.powered(handle),
            carries: self.range(audio, receiver),
        })
    }
}

/// How a vehicle is heard from where the player listens.
#[derive(Clone, Copy)]
struct Heard {
    away: f32,
    carries: f32,
    side: f32,
    gain: f32,
}

fn from(vehicle: usize, carries: f32, listener: Option<([f32; 3], [f32; 3])>) -> Option<Heard> {
    let place = in_world(read(vehicle + PLACE)?, read(vehicle + PLACE + 12)?);
    let (right, ear) = listener?;
    let to: [f32; 3] = std::array::from_fn(|i| place[i] - ear[i]);
    let away = to.iter().map(|x| x * x).sum::<f32>().sqrt();
    Some(Heard { away, carries, side: side(right, to), gain: gain(away, carries) })
}

fn in_world(within: [f32; 3], sector: [i16; 2]) -> [f32; 3] {
    [within[0] + f32::from(sector[0]) * SECTOR, within[1] + f32::from(sector[1]) * SECTOR, within[2]]
}

/// The conditions last told, and when the numbers are told again.
struct Told {
    state: String,
    next: u64,
}

impl Told {
    /// Whether to tell it now: at once when a condition changed, else once a second.
    fn wants(&mut self, state: &str, now: u64) -> bool {
        if self.state == state && now < self.next {
            return false;
        }
        self.next = now + 1000;
        if self.state != state {
            state.clone_into(&mut self.state);
        }
        true
    }
}

/// `LARP_RADIO_TRACE=1`: says in the log the conditions and the numbers it is given.
fn trace(what: impl FnOnce() -> (String, String)) {
    static ON: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("LARP_RADIO_TRACE").is_ok_and(|v| v.trim() == "1"));
    static TOLD: Mutex<Told> = Mutex::new(Told { state: String::new(), next: 0 });
    if !*ON {
        return;
    }
    let (state, numbers) = what();
    if TOLD.lock().is_ok_and(|mut told| told.wants(&state, super::music::now_ms())) {
        tracing::info!("radio: left on: {state}; {numbers}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_fades_with_the_distance_and_is_quieter_outside() {
        assert_eq!((gain(0.0, 40.0), gain(NEAR, 40.0)), (OUTSIDE, OUTSIDE));
        let levels: Vec<_> = (0..60).map(|d| gain(d as f32, 40.0)).collect();
        assert!(levels.windows(2).all(|w| w[1] <= w[0] && w[0] - w[1] < 0.03), "never a jump");
        assert!(gain(39.0, 40.0) > 0.0 && gain(40.0, 40.0) == 0.0 && gain(500.0, 40.0) == 0.0);
        assert!(gain(10.0, 0.0) > 0.0 && gain(20.0, 0.0) == 0.0, "no number for our station");
        assert_eq!(gain(90.0, 1e9), 0.0);
        for (d, r) in [(f32::NAN, 40.0), (3.0, f32::NAN), (-1.0, 40.0), (f32::INFINITY, 40.0)] {
            assert_eq!(gain(d, r), 0.0);
        }
    }

    #[test]
    fn it_is_heard_from_its_side() {
        let right = [1.0, 0.0, 0.0];
        assert_eq!((side(right, [10.0, 0.0, 0.0]), side(right, [-10.0, 0.0, 0.0]), side(right, [0.0, 10.0, 0.0])), (1.0, -1.0, 0.0));
        assert!(side(right, [0.2, 0.0, 0.0]) <= 0.1, "right there: in the middle");
        assert_eq!((side(right, [0.0; 3]), side([f32::NAN; 3], [1.0; 3])), (0.0, 0.0));
        assert_eq!(ears(0.0), [1.0, 1.0]);
        let ([l, r], [ll, rr]) = (ears(1.0), ears(-1.0));
        assert!(r == 1.0 && ll == 1.0 && l == rr && l > 0.0 && l < 0.5);
    }

    #[test]
    fn inside_and_outside_cross() {
        assert_eq!(outside_part(false, false, 1.0), 1.0, "on foot");
        let other = [0.0, 0.25, 1.0].map(|fade| outside_part(true, false, fade));
        assert_eq!(other, [1.0, 0.75, 0.0], "another radio");
        assert_eq!(outside_part(true, false, f32::NAN), 1.0);
        // Getting in or out of the same vehicle: never under the level outside, nor over the one inside.
        for fade in [0.0f32, 0.2, 0.4, 0.6, 0.8, 1.0] {
            let heard = fade.max(outside_part(true, true, fade) * OUTSIDE);
            assert!((OUTSIDE..=1.0).contains(&heard), "{fade}: {heard}");
        }
    }

    #[test]
    fn a_player_seated_in_it_does_not_hear_it_from_outside() {
        let seat = |vehicle: u64, changing| Some(PlayerSeat { in_vehicle: vehicle != 0, changing, vehicle });
        for receives in [false, true] {
            assert!(!from_outside(seat(8, false), 8, receives), "seated, in a cutscene too");
            assert!(from_outside(seat(8, true), 8, receives), "getting in or out");
            assert!(from_outside(seat(0, false), 8, receives) && from_outside(seat(0, true), 8, receives), "on foot");
            assert!(from_outside(seat(16, false), 8, receives), "in another");
        }
        assert!(from_outside(None, 8, false) && !from_outside(None, 8, true), "the seat is not known");
    }

    /// Another program, or no safe reads: this alone stays off, and says so to who asked.
    #[test]
    fn another_program_leaves_only_this_off() {
        let other = [0u8; 64];
        // SAFETY: 64 bytes are there.
        let why = unsafe { prepare(other.as_ptr() as usize, other.len()) };
        assert!(why.is_err() && !USABLE.load(Ordering::Acquire));
        LAST.store(5 << 22 | VEHICLE << 17 | 3, Ordering::Relaxed);
        // (Nothing is read: there is nothing at these addresses.)
        assert_eq!(level(0x10, 0x10, 8, 0, false, 1.0), [0.0; 2]);
        remember(0x10, 0x10, 8);
        LAST.store(0, Ordering::Relaxed);
    }

    #[test]
    fn a_change_is_told_at_once() {
        let mut told = Told { state: String::new(), next: 0 };
        assert!(told.wants("a", 10) && !told.wants("a", 900) && told.wants("b", 901) && told.wants("a", 902));
        assert!(!told.wants("a", 1901) && told.wants("a", 1902));
    }

    #[test]
    fn a_place_is_its_sector_and_the_rest() {
        assert_eq!(in_world([1.0, 2.0, 3.0], [2, -1]), [65.0, -30.0, 3.0]);
    }

    /// A made-up title with one vehicle, number 3 of its pool, its radio on our station.
    struct Made {
        vehicles: Vec<u64>,
        states: Vec<u32>,
        audio: Vec<u64>,
        radio: Vec<u64>,
        state: Vec<u8>,
        part: Vec<u8>,
        item_states: Vec<u32>,
        title: Title,
        handle: u32,
        _kept: Vec<Vec<u64>>,
    }

    const OURS: usize = 0x1234_5670;

    fn put(words: &mut [u64], at: usize, value: u64) {
        words[at / 8] |= value << (8 * (at % 8));
    }

    fn made() -> Made {
        assert!(fp_drivecam::probe::install());
        let mut kept: Vec<Vec<u64>> = Vec::new();
        let mut keep = |v: Vec<u64>| {
            kept.push(v);
            kept.last().unwrap().as_ptr() as usize
        };
        let handle = 5 << 22 | VEHICLE << 17 | 3;
        let mut vehicles = vec![0u64; 4 * 0x20];
        put(&mut vehicles[3 * 0x20..], KIND, u64::from(VEHICLE));
        put(&mut vehicles[3 * 0x20..], HANDLE, u64::from(handle));
        put(&mut vehicles[3 * 0x20..], PLACE, u64::from(10f32.to_bits()));
        let vehicle = vehicles.as_ptr() as usize + 3 * 0x100;
        let states = vec![0, 0, 0, 5 << 17 | 1];
        let pool = keep(vec![vehicles.as_ptr() as u64, 0x100, 0, 0, 0, states.as_ptr() as u64, 1]);
        let pools = keep(vec![0, 0, pool as u64]);

        let mut radio = vec![0u64; 0xa0];
        radio[0] = 0xbbbb;
        put(&mut radio, RECEIVER + super::super::TUNED, OURS as u64);
        put(&mut radio, RECEIVER + super::super::POWER, 1);
        let about = keep(vec![0, u64::from(30f32.to_bits()) << 32]);
        let items = keep(vec![0, 0, 0, radio.as_ptr() as u64, 0, 0, 0, 0, about as u64]);
        let item_states = vec![0, 1, 1];
        let item_pool = keep(vec![items as u64, 0x18, 0, 0, 0, item_states.as_ptr() as u64, 1]);
        let rows = keep(vec![2 << 32 | u64::from(ABOUT), 1 << 32 | u64::from(RADIO)]);
        let mut methods = vec![0u64; 0x40];
        methods[LIST_METHOD / 8] = 0xaaaa;
        let mut audio = vec![0u64; 0x60];
        audio[0] = keep(methods) as u64;
        put(&mut audio, VEHICLE_OF, vehicle as u64);
        put(&mut audio, LIST + 0x18, rows as u64);
        put(&mut audio, LIST + 0x20, 2);
        put(&mut audio, LIST + 0x46, 8);

        let mut part = vec![0u8; 0x100];
        part[AUDIO_OBJECT..AUDIO_OBJECT + 8].copy_from_slice(&(audio.as_ptr() as u64).to_le_bytes());
        let mut state = vec![0u8; 0x20];
        state[FLAGS] = ENGINE;
        // 0x13 slots each, none but the two filled, each with the first of its table.
        let mut slots = vec![u64::MAX; 0x20];
        for slot in [3 * 0x13 + AUDIO.0 as usize, 3 * 0x13 + STATE.0 as usize] {
            slots[slot / 4] &= !(0xffff << (16 * (slot % 4)));
        }
        let slots = keep(slots);
        let mut tables = vec![0u64; 0x30];
        put(&mut tables, AUDIO.1, part.as_ptr() as u64);
        put(&mut tables, STATE.1, state.as_ptr() as u64);
        let tables = keep(tables);
        let title = Title {
            pools,
            slots_each: keep(vec![0x13]),
            slots: keep(vec![slots as u64]),
            tables: keep(vec![tables as u64]),
            items: keep(vec![item_pool as u64]),
            list_of_vehicles: 0xaaaa,
            radio_methods: 0xbbbb,
        };
        Made { vehicles, states, audio, radio, state, part, item_states, title, handle, _kept: kept }
    }

    impl Made {
        fn heard(&self) -> Option<Heard> {
            let vehicle = std::hint::black_box(self).title.vehicle(self.handle)?;
            let radio = self.title.radio(self.handle, vehicle, OURS).filter(Radio::plays)?;
            from(vehicle, radio.carries, Some(([1.0, 0.0, 0.0], [0.0; 3])))
        }
    }

    #[test]
    fn a_vehicle_left_with_our_station_is_heard() {
        let made = made();
        let vehicle = made.title.vehicle(made.handle).unwrap();
        assert_eq!(vehicle, made.vehicles.as_ptr() as usize + 3 * 0x100);
        let (audio, receiver) = made.title.receiver(made.handle, vehicle).unwrap();
        assert_eq!((audio, receiver), (made.audio.as_ptr() as usize, made.radio.as_ptr() as usize + RECEIVER));
        assert_eq!(made.title.range(audio, receiver), 30.0);
        let heard = made.heard().unwrap();
        assert_eq!((heard.away, heard.carries, heard.side, heard.gain), (10.0, 30.0, 1.0, gain(10.0, 30.0)));
        assert!(from(vehicle, 30.0, None).is_none(), "nobody listens");
        assert!(!made.title.radio(made.handle, vehicle, OURS + 8).unwrap().plays());
    }

    #[test]
    fn it_stops_with_the_radio_the_engine_or_the_vehicle() {
        let silent = |change: fn(&mut Made)| {
            let mut made = made();
            assert!(made.heard().is_some());
            change(&mut made);
            made.heard().is_none()
        };
        assert!(silent(|m| m.radio[(RECEIVER + super::super::TUNED) / 8] = 1), "another station");
        assert!(silent(|m| m.radio[(RECEIVER + super::super::POWER) / 8] = 0), "switched off");
        assert!(silent(|m| m.state[FLAGS] = 0), "engine off");
        assert!(silent(|m| m.states[3] = 5 << 17), "gone");
        assert!(silent(|m| m.states[3] = 6 << 17 | 1), "its place given to another");
        assert!(silent(|m| m.item_states[1] = 0), "its radio gone");
        assert!(silent(|m| m.audio[VEHICLE_OF / 8] = 0x10), "the audio of another");
        assert!(silent(|m| m.audio[(LIST + 0x18) / 8] = 0x10), "no memory there");
        assert!(silent(|m| m.radio[0] = 0), "not a vehicle's radio");
        let mut made = made();
        made.state[FLAGS] = 0;
        made.part[NO_ENGINE_NEEDED] = 1;
        assert!(made.heard().is_some(), "a radio that does without the engine");
    }

    #[test]
    fn only_a_vehicles_handle_is_followed() {
        let made = made();
        for other in [0, NO_INDEX | VEHICLE << 17, 5 << 22 | 3 << 17 | 3, 6 << 22 | VEHICLE << 17 | 3, 5 << 22 | VEHICLE << 17 | 2] {
            assert_eq!(made.title.vehicle(other), None, "{other:#x}");
        }
    }
}
