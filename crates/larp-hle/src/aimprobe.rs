//! Aim probe (temporary, `LARP_AIM_PROBE=1`, build 1.0.2.1 only): finds where
//! the title keeps the on-foot aim mode (assisted / precise) by comparing
//! memory taken while the player aims in each mode.
//!
//! How to use: first-person view on (F7), aim (left trigger held), then
//! - F5 while the aim is **assisted**,
//! - F6 while the aim is **precise** (right stick click switches),
//!
//! alternating, at least three times each, without letting the trigger go
//! if possible. Each key takes a snapshot a moment after it is let go (so
//! the key itself is up again). After each one, `aim-probe.txt` in the data
//! folder lists the bytes whose value has been the same in every assisted
//! snapshot, the same in every precise one, and different between the two.
//!
//! Automatic test (Insert): while the player holds an assisted aim, each
//! candidate of [`AUTO`] is held in turn at its precise-aim value and a
//! witness of the mode is watched (see [`auto_test`]); the results go to
//! `aim-autotest.txt`.
//!
//! Watch (always on with the probe): a hardware write watchpoint (DR0) on
//! the witness of the mode (see [`witness_precise`]) names every title
//! instruction that writes it, with the code addresses found on its stack;
//! `aim-watch.txt` lists them (see [`watch`]).
//!
//! Read: the local player's ped, its ECS components and the gameplay camera
//! director, the objects they point to and the objects those point to (two
//! levels), and the image's `.data`. Every read goes through
//! `ReadProcessMemory` on our own process, so a stale pointer only skips a
//! region. Nothing is written to the title.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// The first 16 hex digits of build 1.0.2.1's BLAKE3 hash.
const BUILD_1_0_2_1: &str = "b99f876b74d4a77f";

const LOCAL_PLAYER: usize = 0x0ab5_6e38;
const CAM_GAMEPLAY_DIRECTOR: usize = 0x099f_ece8;
const PED_COMP_STRIDE: usize = 0x0abb_eecc;
const PED_COMP_MAP: usize = 0x0abb_eed8;
const PED_COMP_POOLS: usize = 0x0abb_eee8;
const DATA_RVA: usize = 0x067e_2000;
const DATA_SIZE: usize = 0x043e_c398;

const VK_F5: i32 = 0x74;
const VK_F6: i32 = 0x75;
const VK_INSERT: i32 = 0x2d;

/// Where a candidate lives: in the image's `.data` (an RVA) or in one of the
/// local player's ECS components (its id, an offset in it).
#[allow(dead_code)] // the write test's list changes from one session to the next
#[derive(Clone, Copy, Debug)]
enum Place {
    Data(usize),
    Comp(u64, u64),
    /// A root, the offsets of the pointers followed from it (as the report's
    /// `name+0x..->` path), then the offset in the last object.
    Path(Root, &'static [u64], u64),
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
enum Root {
    Ped,
    CamDir,
    Comp(u64),
}

/// The write test's candidates, in the order Insert walks them: where, the
/// value of precise aim, and the bits written (the rest of the byte kept).
#[allow(dead_code)]
const FORCED: &[(Place, u8, u8)] = &[
    // Tried 2026-12-15, no effect: component 0x1c +0xec = 3, +0x104 = 3; component 0x0c +0x22a8 = 1,
    // +0x22af |= 0x80; .data 0x6add8a4 = 2, 0x6b4de94 = 2, 0x7c175ae = 1. Component 0x1c +0x13c = 0 crashed.
    // Two-level probe, 2026-12-15 (14 + 14 snapshots):
    (Place::Path(Root::Comp(0x1c), &[0x5b0], 0x13c), 0x04, 0xff),
    (Place::Path(Root::Comp(0x1c), &[0x490], 0xc8), 0x07, 0xff),
    (Place::Path(Root::Comp(0x1c), &[0x570], 0xc8), 0x07, 0xff),
    (Place::Path(Root::Ped, &[0x2738, 0xb48], 0x1a0), 0x01, 0xff),
    (Place::Path(Root::Comp(0x06), &[0x298], 0xf26), 0x02, 0xff),
];

/// Bytes read from an object and from each object its first bytes point to.
const ROOT_SPAN: usize = 0x4000;
const COMP_SPAN: usize = 0x8000;
/// Of a component, the bytes whose pointers are followed.
const COMP_POINTERS: usize = 0x800;
const LEVEL1_SPAN: usize = 0x1000;
const LEVEL1_MAX: usize = 2500;
const LEVEL2_SPAN: usize = 0x800;
const LEVEL2_MAX: usize = 12000;
/// Candidates written out, at most.
const REPORT_MAX: usize = 400;

static BASE: AtomicUsize = AtomicUsize::new(0);

/// Starts the probe if `LARP_AIM_PROBE=1` and the image is build 1.0.2.1.
pub fn install(blake3_hex: &str, base: usize) {
    if !larp_core::switch::on("LARP_AIM_PROBE") {
        return;
    }
    if !blake3_hex.to_ascii_lowercase().starts_with(BUILD_1_0_2_1) {
        tracing::warn!("aim probe: not for this build, off");
        return;
    }
    BASE.store(base, Ordering::Release);
    WATCH_BASE.store(base, Ordering::Release);
    // push r15; push r14; push r13.
    const STATE_ENTRY: &[u8] = &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
    // SAFETY: build 1.0.2.1 (its hash), mapped at `base`, no title thread runs yet; the hook
    // keeps the method's registers and stack.
    match unsafe {
        larp_loader::detour(
            base + 0x0110_9dd0,
            STATE_ENTRY,
            &[],
            state_hook as *const () as usize,
            &STATE_ORIGINAL,
        )
    } {
        Ok(()) => tracing::info!("aim probe: aim state method hooked"),
        Err(e) => tracing::warn!("aim probe: aim state method not hooked: {e}"),
    }
    let _ = std::thread::Builder::new()
        .name("aim-probe-scan".into())
        .spawn(scan_loop);
    let _ = std::thread::Builder::new()
        .name("aim-probe-auto".into())
        .spawn(move || hold_test(base));
    let _ = std::thread::Builder::new()
        .name("aim-probe-watch".into())
        .spawn(move || watch(base));
    let spawned = std::thread::Builder::new().name("aim-probe".into()).spawn(run);
    match spawned {
        Ok(_) => tracing::info!("aim probe: on (F5 = assisted aim, F6 = precise aim; report in aim-probe.txt)"),
        Err(e) => tracing::warn!(error = %e, "aim probe: thread not started"),
    }
}

fn key_down(vk: i32) -> bool {
    // SAFETY: a plain query of the key's state.
    unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(vk) < 0 }
}

/// Copies `len` bytes at `at` of our own process, if all are readable.
fn read(at: u64, len: usize) -> Option<Vec<u8>> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if at < 0x1_0000 || (at >> 47) != 0 {
        return None;
    }
    let mut buf = vec![0u8; len];
    let mut done = 0usize;
    // SAFETY: `buf` has `len` bytes; the source is only read, by the OS, which fails on an
    // unreadable page instead of faulting.
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            at as *const _,
            buf.as_mut_ptr().cast(),
            len,
            &mut done,
        )
    };
    (ok != 0 && done == len).then_some(buf)
}

/// Reads as much of `len` as is readable, in 4 KiB pages (unreadable pages stay zero).
fn read_pages(at: u64, len: usize) -> Vec<u8> {
    let mut out = vec![0u8; len];
    let mut off = 0;
    while off < len {
        let n = (len - off).min(0x1000);
        if let Some(b) = read(at + off as u64, n) {
            out[off..off + n].copy_from_slice(&b);
        }
        off += n;
    }
    out
}

fn read_u64(at: u64) -> Option<u64> {
    read(at, 8).map(|b| u64::from_le_bytes(b.try_into().unwrap_or([0; 8])))
}

fn read_u32(at: u64) -> Option<u32> {
    read(at, 4).map(|b| u32::from_le_bytes(b.try_into().unwrap_or([0; 4])))
}

fn ptr_ok(at: u64) -> bool {
    at >= 0x1_0000 && (at >> 47) == 0 && (at & 7) == 0
}

/// One region of a snapshot: where it was read and its bytes.
struct Region {
    at: u64,
    bytes: Vec<u8>,
}

type Snapshot = BTreeMap<String, Region>;

/// The objects a root's first `ROOT_SPAN` bytes point to, by the offset of the pointer.
/// The objects the roots point to, two levels deep (breadth first, each
/// object once, by the first path that reaches it): `LEVEL1_SPAN` bytes of
/// each object a root points to, `LEVEL2_SPAN` of each those point to.
fn descend(roots: &[(String, u64, usize)], snap: &mut Snapshot) {
    let mut seen: std::collections::HashSet<u64> = roots.iter().map(|r| r.1).collect();
    let mut level: Vec<(String, u64, usize)> = roots.to_vec();
    for (depth, (span, cap)) in [(LEVEL1_SPAN, LEVEL1_MAX), (LEVEL2_SPAN, LEVEL2_MAX)]
        .into_iter()
        .enumerate()
    {
        let mut next = Vec::new();
        'objects: for (name, at, len) in &level {
            let Some(region) = snap.get(name) else { continue };
            debug_assert_eq!(region.at, *at);
            let words: Vec<u64> = region.bytes[..(*len).min(region.bytes.len())]
                .chunks_exact(8)
                .map(|q| u64::from_le_bytes(q.try_into().unwrap_or([0; 8])))
                .collect();
            for (i, p) in words.into_iter().enumerate() {
                if next.len() == cap {
                    break 'objects;
                }
                if !ptr_ok(p) || !seen.insert(p) {
                    continue;
                }
                if let Some(bytes) = read(p, span) {
                    let child = format!("{name}+{:#x}->", i * 8);
                    snap.insert(child.clone(), Region { at: p, bytes });
                    next.push((child, p, span));
                }
            }
        }
        tracing::debug!(depth = depth + 1, objects = next.len(), "aim probe: objects read");
        level = next;
    }
}

fn take(base: usize) -> Snapshot {
    let mut snap = Snapshot::new();
    let b = base as u64;
    snap.insert(
        ".data".into(),
        Region {
            at: b + DATA_RVA as u64,
            bytes: read_pages(b + DATA_RVA as u64, DATA_SIZE),
        },
    );
    let mut roots = Vec::new();
    if let Some(player) = read_u64(b + LOCAL_PLAYER as u64).filter(|&p| ptr_ok(p)) {
        if let Some(bytes) = read(player, ROOT_SPAN) {
            snap.insert("ped".into(), Region { at: player, bytes });
            roots.push(("ped".to_owned(), player, ROOT_SPAN));
        }
        if let Some(handle) = read_u32(player + 0x9c) {
            components(b, handle, &mut snap);
        }
    }
    if let Some(dir) = read_u64(b + CAM_GAMEPLAY_DIRECTOR as u64).filter(|&p| ptr_ok(p))
        && let Some(bytes) = read(dir, ROOT_SPAN)
    {
        snap.insert("camdir".into(), Region { at: dir, bytes });
        roots.push(("camdir".to_owned(), dir, ROOT_SPAN));
    }
    // The components point on too (their first bytes only: some are large).
    for (name, r) in &snap {
        if name.starts_with("comp") {
            roots.push((name.clone(), r.at, r.bytes.len().min(COMP_POINTERS)));
        }
    }
    descend(&roots, &mut snap);
    snap
}

/// The local player's ECS components (as `crate::vehicle` finds the weapon's).
fn components(b: u64, handle: u32, snap: &mut Snapshot) {
    if (handle & 0x003e_0000) != 0x0006_0000 {
        return;
    }
    let (Some(stride), Some(map), Some(pools)) = (
        read_u32(b + PED_COMP_STRIDE as u64),
        read_u64(b + PED_COMP_MAP as u64),
        read_u64(b + PED_COMP_POOLS as u64),
    ) else {
        return;
    };
    let stride = stride as u64;
    if !(1..=512).contains(&stride) {
        return;
    }
    let idx = u64::from(handle & 0x1_ffff);
    for comp in 0..stride {
        let Some(slot) = read(map + (idx * stride + comp) * 2, 2).map(|s| u16::from_le_bytes([s[0], s[1]])) else {
            continue;
        };
        if slot == 0xffff {
            continue;
        }
        let (Some(pool), Some(size)) = (read_u64(pools + comp * 16), read_u64(pools + comp * 16 + 8)) else {
            continue;
        };
        if !ptr_ok(pool) || !(1..=0x4_0000).contains(&size) {
            continue;
        }
        let at = pool + u64::from(slot) * size;
        let len = (size as usize).min(COMP_SPAN);
        if let Some(bytes) = read(at, len) {
            snap.insert(format!("comp{comp:02x}"), Region { at, bytes });
        }
    }
}

/// The local player's component `comp`: its address and size.
fn comp_at(b: u64, comp: u64) -> Option<(u64, u64)> {
    let player = read_u64(b + LOCAL_PLAYER as u64).filter(|&p| ptr_ok(p))?;
    let handle = read_u32(player + 0x9c)?;
    if (handle & 0x003e_0000) != 0x0006_0000 {
        return None;
    }
    let stride = u64::from(read_u32(b + PED_COMP_STRIDE as u64)?);
    let map = read_u64(b + PED_COMP_MAP as u64)?;
    let pools = read_u64(b + PED_COMP_POOLS as u64)?;
    if !(1..=512).contains(&stride) || comp >= stride {
        return None;
    }
    let idx = u64::from(handle & 0x1_ffff);
    let slot = read(map + (idx * stride + comp) * 2, 2).map(|s| u16::from_le_bytes([s[0], s[1]]))?;
    if slot == 0xffff {
        return None;
    }
    let pool = read_u64(pools + comp * 16).filter(|&p| ptr_ok(p))?;
    let size = read_u64(pools + comp * 16 + 8).filter(|s| (1..=0x4_0000).contains(s))?;
    Some((pool + u64::from(slot) * size, size))
}

/// Writes `value` (the bits of `mask`) over the byte at `at`, if it is readable and writable.
fn force(at: u64, value: u8, mask: u8) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let Some(old) = read(at, 1) else { return false };
    let new = (old[0] & !mask) | (value & mask);
    if new == old[0] {
        return true;
    }
    let mut done = 0usize;
    // SAFETY: one byte of our own process that was just read; the OS fails on a page it cannot write.
    unsafe {
        WriteProcessMemory(
            GetCurrentProcess(),
            at as *const _,
            (&raw const new).cast(),
            1,
            &mut done,
        ) != 0
    }
}

#[allow(dead_code)]
fn place_at(b: u64, place: Place) -> Option<u64> {
    match place {
        Place::Data(rva) => Some(b + rva as u64),
        Place::Comp(id, off) => comp_at(b, id).filter(|&(_, size)| off < size).map(|(at, _)| at + off),
        Place::Path(root, hops, off) => {
            let mut at = match root {
                Root::Ped => read_u64(b + LOCAL_PLAYER as u64)?,
                Root::CamDir => read_u64(b + CAM_GAMEPLAY_DIRECTOR as u64)?,
                Root::Comp(id) => comp_at(b, id)?.0,
            };
            for &hop in hops {
                if !ptr_ok(at) {
                    return None;
                }
                at = read_u64(at + hop)?;
            }
            ptr_ok(at).then_some(at + off)
        }
    }
}

fn beep(times: usize, long: bool) {
    use windows_sys::Win32::System::Diagnostics::Debug::Beep;
    for _ in 0..times {
        // SAFETY: a plain call.
        unsafe { Beep(880, if long { 600 } else { 120 }) };
        std::thread::sleep(Duration::from_millis(120));
    }
}

/// The automatic test's candidates: `.data` bytes (RVA) and their value in
/// precise aim, from the two-level probe of 2026-12-15 (14 + 14 snapshots):
/// every lone byte whose two values are both 0 to 8.
const AUTO: &[(usize, u8)] = &[
    (0x6add8a4, 0x02),
    (0x6ade850, 0x02),
    (0x6b4de94, 0x02),
    (0x74dea94, 0x02),
    (0x74deb94, 0x02),
    (0x74decd4, 0x02),
    (0x74dedd4, 0x02),
    (0x765a1f4, 0x02),
    (0x765ef24, 0x02),
    (0x765f024, 0x02),
    (0x765f164, 0x02),
    (0x765f264, 0x02),
    (0x76b8a74, 0x02),
    (0x76b8ab4, 0x02),
    (0x76b8c54, 0x02),
    (0x76b8c94, 0x02),
    (0x8091670, 0x00),
    (0x8091674, 0x00),
    (0x8091680, 0x00),
    (0x8091690, 0x00),
    (0x82fa96c, 0x00),
    (0x82fa96e, 0x01),
    (0x8300b23, 0x00),
    (0x8300b25, 0x00),
    (0x8300b27, 0x00),
    (0x8300b29, 0x00),
    (0x8300b2b, 0x00),
    (0x8300b2d, 0x00),
    (0x8300b2f, 0x00),
    (0x8300b31, 0x00),
    (0x8300b33, 0x00),
    (0x8300b35, 0x00),
    (0x8300b37, 0x00),
    (0x8300b39, 0x00),
    (0x8300b3b, 0x00),
    (0x8300b3d, 0x00),
    (0x8300b3f, 0x00),
    (0x8300b41, 0x00),
    (0x8300b43, 0x00),
    (0x8300b45, 0x00),
    (0x8301987, 0x00),
    (0x83211a4, 0x00),
    (0x83d0d43, 0x00),
    (0x83d9083, 0x01),
    (0x84ddfd4, 0x02),
    (0x84de0d4, 0x02),
    (0x84de214, 0x02),
    (0x84de314, 0x02),
    (0x8528b84, 0x02),
    (0x852b8c4, 0x02),
    (0x852dab4, 0x02),
    (0x876eb84, 0x02),
    (0x876ec84, 0x02),
    (0x876edc4, 0x02),
    (0x876eec4, 0x02),
    (0x8982254, 0x01),
    (0x9199b04, 0x01),
    (0x91ab954, 0x01),
    (0x9a62e34, 0x02),
    (0x9dd8124, 0x02),
    (0x9dd8224, 0x02),
    (0x9dd8364, 0x02),
    (0x9dd8464, 0x02),
    (0x9e542f8, 0x01),
    (0x9e54358, 0x02),
    (0x9e68b10, 0x08),
    (0x9e68b42, 0x01),
    (0x9e68e25, 0x04),
    (0x9e696a0, 0x03),
    (0x9e696a4, 0x02),
    (0x9e696b4, 0x01),
    (0x9e69c40, 0x02),
    (0x9e69c54, 0x01),
    (0x9e69dc0, 0x00),
    (0x9e69dc4, 0x00),
    (0x9e69dd4, 0x00),
    (0x9e6a745, 0x04),
    (0x9e6af90, 0x03),
    (0x9e6af94, 0x02),
    (0x9e6afa4, 0x01),
    (0x9e6b560, 0x02),
    (0x9e6b574, 0x01),
    (0x9e6b6e0, 0x00),
    (0x9e6b6e4, 0x00),
    (0x9e6b6f4, 0x00),
    (0x9e6bdb0, 0x08),
    (0x9e6bde2, 0x01),
    (0x9e6c0c5, 0x04),
    (0x9e6c940, 0x03),
    (0x9e6c944, 0x02),
    (0x9e6c954, 0x01),
    (0x9e6cee0, 0x02),
    (0x9e6cef4, 0x01),
    (0x9e6d060, 0x00),
    (0x9e6d064, 0x00),
    (0x9e6d074, 0x00),
    (0x9e6d9e5, 0x04),
    (0x9e6e230, 0x03),
    (0x9e6e234, 0x02),
    (0x9e6e244, 0x01),
    (0x9e6e800, 0x02),
    (0x9e6e814, 0x01),
    (0x9e6e980, 0x00),
    (0x9e6e984, 0x00),
    (0x9e6e994, 0x00),
    (0x9e70ee4, 0x02),
    (0x9e70ee8, 0x07),
    (0x9e71052, 0x04),
    (0x9e71064, 0x01),
    (0x9e71068, 0x03),
    (0x9e71124, 0x03),
    (0x9e71128, 0x04),
    (0x9ed9b55, 0x04),
    (0x9edacde, 0x02),
    (0x9edb315, 0x04),
    (0x9edb715, 0x01),
    (0xa0bfc74, 0x06),
    (0xa145274, 0x04),
    (0xa151b84, 0x02),
    (0xa151c84, 0x02),
    (0xa151dc4, 0x02),
    (0xa151ec4, 0x02),
    (0xa152238, 0x04),
    (0xa210ca8, 0x01),
    (0xa94bc44, 0x02),
    (0xa94bd44, 0x02),
    (0xa94be84, 0x02),
    (0xa94bf84, 0x02),
    (0xa94c374, 0x02),
    (0xa94c474, 0x02),
    (0xa94c5b4, 0x02),
    (0xa94c6b4, 0x02),
    (0xa94caa4, 0x02),
    (0xa94cba4, 0x02),
    (0xa94cce4, 0x02),
    (0xa94cde4, 0x02),
    (0xa94d1d4, 0x02),
    (0xa94d2d4, 0x02),
    (0xa94d414, 0x02),
    (0xa94d514, 0x02),
    (0xa94dac4, 0x02),
    (0xa94dbc4, 0x02),
    (0xa94dd04, 0x02),
    (0xa94de04, 0x02),
    (0xaab8bec, 0x03),
    (0xab55254, 0x02),
    (0xab55354, 0x02),
    (0xab55494, 0x02),
    (0xab55594, 0x02),
    (0xab55984, 0x02),
    (0xab55a84, 0x02),
    (0xab55bc4, 0x02),
    (0xab55cc4, 0x02),
];

/// The witness: in the local player's targeting component (0x1c), a float
/// at +0x5dc that is 0.35 in assisted aim and 1.0 in precise aim (every
/// snapshot of two probes). It follows the mode, it does not set it.
fn witness_precise(b: u64) -> Option<bool> {
    let (at, size) = comp_at(b, 0x1c)?;
    if size < 0x5e0 {
        return None;
    }
    let bits = read_u32(at + 0x5dc)?;
    Some(f32::from_bits(bits) > 0.9)
}

/// What the hardware watch looks at (DR0 to DR2): in the local player's
/// component 0x1c, the clip-set request the aim asks for (+0x1c0, an id the
/// title applies and clears), the request applied (+0x340, a pointer: one
/// value in assisted aim, another in precise aim), and the witness (+0x5dc).
const WATCHES: [(u64, u64, u64, &str); 3] = [
    (0x1c, 0x1c0, 4, "request id +0x1c0"),
    (0x1c, 0x340, 8, "request +0x340"),
    (PLACE, 0, 8, "the aim state's place (found by the scans)"),
];
/// Not a component: the place the scans found for the aim's current state
/// (the first still standing, or the last one standing before none was).
const PLACE: u64 = u64::MAX - 2;
static LAST_PLACE: AtomicU64 = AtomicU64::new(0);
/// Not a component: the object the local player's ped points to at +0xdd8.
const PED_DD8: u64 = u64::MAX - 1;

fn ped_dd8(b: u64) -> Option<u64> {
    let player = read_u64(b + LOCAL_PLAYER as u64).filter(|&p| ptr_ok(p))?;
    read_u64(player + 0xdd8).filter(|&p| ptr_ok(p))
}
/// Not a component: the watch's "component" for the aim state descriptor the
/// title's method at title+0x1109dd0 is given (its second argument) for the
/// local player.
const STATE_DESC: u64 = u64::MAX;
/// That descriptor, seen by the hook ([`state_seen`]).
static DESC: AtomicU64 = AtomicU64::new(0);
static STATE_ORIGINAL: AtomicUsize = AtomicUsize::new(0);

/// Calls of title+0x1109dd0 for the local player seen, by caller (return
/// address), and the descriptor's two info pointers (+0x10, +0x20): their
/// flags pick the aim's clip set (title+0x110a140).
const COMBOS: usize = 32;
static COMBO_RET: [AtomicU64; COMBOS] = [const { AtomicU64::new(0) }; COMBOS];
static COMBO_P10: [AtomicU64; COMBOS] = [const { AtomicU64::new(0) }; COMBOS];
static COMBO_P20: [AtomicU64; COMBOS] = [const { AtomicU64::new(0) }; COMBOS];
static COMBO_N: [AtomicU32; COMBOS] = [const { AtomicU32::new(0) }; COMBOS];
/// The aim's clip request id (component 0x1c +0x1c0's last aim value) when the
/// combo was last seen: tells assisted (0xec345767) from precise (0xb7f462d5).
static COMBO_MODE: [AtomicU32; COMBOS] = [const { AtomicU32::new(0) }; COMBOS];
static LAST_AIM_ID: AtomicU32 = AtomicU32::new(0);

/// At the entry of title+0x1109dd0 (`this`, `desc`, and the caller's return
/// address): tallies the local player's calls.
extern "C" fn state_seen(this: usize, desc: usize, ret: usize) {
    let b = WATCH_BASE.load(Ordering::Relaxed) as u64;
    if b == 0 || this == 0 || desc == 0 {
        return;
    }
    let Some(player) = read_u64(b + LOCAL_PLAYER as u64) else {
        return;
    };
    if read_u64(this as u64 + 0x10) != Some(player) {
        return;
    }
    DESC.store(desc as u64, Ordering::Relaxed);
    let (Some(p10), Some(p20)) = (read_u64(desc as u64 + 0x10), read_u64(desc as u64 + 0x20)) else {
        return;
    };
    if read_u32(desc as u64) == Some(1) {
        // A state change: from +0x10 to +0x20. The first one seen is the
        // first aim: from "not aiming" to assisted.
        let _ = IDLE_STATE.compare_exchange(0, p10, Ordering::AcqRel, Ordering::Relaxed);
        let _ = ASSISTED_STATE.compare_exchange(0, p20, Ordering::AcqRel, Ordering::Relaxed);
        let a = ASSISTED_STATE.load(Ordering::Relaxed);
        if p10 == a && p20 != IDLE_STATE.load(Ordering::Relaxed) {
            let _ = PRECISE_STATE.compare_exchange(0, p20, Ordering::AcqRel, Ordering::Relaxed);
        }
        TRANS_TO.store(p20, Ordering::Relaxed);
        TRANS_FROM.store(p10, Ordering::Relaxed);
        TRANS_N.fetch_add(1, Ordering::Release);
        // Aim start with the test on: the click goes to the title from now,
        // for two presented frames.
        if HELD.load(Ordering::Relaxed) && p10 == IDLE_STATE.load(Ordering::Relaxed) && p20 == a {
            CLICK_FROM.store(larp_gpu::queue::presented() + 1, Ordering::Release);
            CLICK_SINCE_POLL.store(true, Ordering::Release);
        }
    }
    let ret = (ret as u64).wrapping_sub(b);
    for i in 0..COMBOS {
        let r = COMBO_RET[i].load(Ordering::Relaxed);
        let same =
            r == ret && COMBO_P10[i].load(Ordering::Relaxed) == p10 && COMBO_P20[i].load(Ordering::Relaxed) == p20;
        if same {
            COMBO_N[i].fetch_add(1, Ordering::Relaxed);
            COMBO_MODE[i].store(LAST_AIM_ID.load(Ordering::Relaxed), Ordering::Relaxed);
            return;
        }
        if r == 0
            && COMBO_RET[i]
                .compare_exchange(0, ret, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
        {
            COMBO_P10[i].store(p10, Ordering::Relaxed);
            COMBO_P20[i].store(p20, Ordering::Relaxed);
            COMBO_N[i].store(1, Ordering::Relaxed);
            return;
        }
    }
}

/// The aim's states, learnt from the first changes seen, and the last change.
static IDLE_STATE: AtomicU64 = AtomicU64::new(0);
static ASSISTED_STATE: AtomicU64 = AtomicU64::new(0);
static PRECISE_STATE: AtomicU64 = AtomicU64::new(0);
static TRANS_FROM: AtomicU64 = AtomicU64::new(0);
static TRANS_TO: AtomicU64 = AtomicU64::new(0);
static TRANS_N: AtomicU64 = AtomicU64::new(0);
/// Where the current state is kept, as far as the scans tell: the places
/// that held each state the aim was in after every change seen.
static WHERE: Mutex<Vec<u64>> = Mutex::new(Vec::new());
static WHERE_ROUNDS: AtomicU32 = AtomicU32::new(0);
static FORCED_N: AtomicU32 = AtomicU32::new(0);
/// The synced click: the frame it started on (plus one; 0: none), and
/// whether no poll has carried it yet.
static CLICK_FROM: AtomicU64 = AtomicU64::new(0);
static CLICK_SINCE_POLL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
const CLICK_FRAMES: u64 = 2;

/// For the pad poll (`gameinput`): whether the right stick is to be held now.
/// Held from the poll after the aim entered the assisted state, for at least
/// one poll and `CLICK_FRAMES` presented frames.
pub fn click_now() -> bool {
    let from = CLICK_FROM.load(Ordering::Acquire);
    if from == 0 {
        return false;
    }
    let first = CLICK_SINCE_POLL.swap(false, Ordering::AcqRel);
    if first || larp_gpu::queue::presented() + 1 < from + CLICK_FRAMES {
        return true;
    }
    CLICK_FROM.store(0, Ordering::Release);
    FORCED_N.fetch_add(1, Ordering::Relaxed);
    false
}

/// Writes the precise state into every place still standing (at most 8).
#[allow(dead_code)]
fn force_precise_state() {
    let p = PRECISE_STATE.load(Ordering::Relaxed);
    if p == 0 {
        return;
    }
    let Ok(places) = WHERE.try_lock() else { return };
    if places.is_empty() || places.len() > 8 {
        return;
    }
    use windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    for &at in places.iter() {
        let mut done = 0usize;
        // SAFETY: 8 bytes of our own process the scans read; the OS fails on a page it cannot write.
        unsafe { WriteProcessMemory(GetCurrentProcess(), at as *const _, (&raw const p).cast(), 8, &mut done) };
    }
    FORCED_N.fetch_add(1, Ordering::Relaxed);
}

const SCAN_FROM: usize = 0x1_0000_0000;
const SCAN_TO: usize = 0x4_0000_0000;

/// Every 8-byte-aligned place in committed writable memory holding `value`.
fn scan_for(value: u64) -> Vec<u64> {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READWRITE, PAGE_GUARD, PAGE_READWRITE, PAGE_WRITECOPY,
        VirtualQuery,
    };
    let mut found = Vec::new();
    // The title's heap, where its objects live (its peds, components and
    // aim states all lie between 4 and 16 GiB): the whole address space is
    // far too large to read.
    let mut at: usize = SCAN_FROM;
    let mut buf = vec![0u8; 4 << 20];
    while at < SCAN_TO {
        // SAFETY: a zeroed struct of ours, filled by the query.
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: as above.
        if unsafe {
            VirtualQuery(
                at as *const _,
                &mut mbi,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        } == 0
        {
            break;
        }
        let start = mbi.BaseAddress as usize;
        let size = mbi.RegionSize.min(SCAN_TO.saturating_sub(start));
        let writable = mbi.Protect & (PAGE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_READWRITE) != 0;
        if mbi.State == MEM_COMMIT && writable && mbi.Protect & PAGE_GUARD == 0 {
            let mut off = 0;
            while off < size {
                let n = (size - off).min(buf.len());
                let mut done = 0usize;
                // SAFETY: `buf` has room for `n` bytes; the source is only read.
                let ok = unsafe {
                    windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory(
                        windows_sys::Win32::System::Threading::GetCurrentProcess(),
                        (start + off) as *const _,
                        buf.as_mut_ptr().cast(),
                        n,
                        &mut done,
                    )
                };
                if ok != 0 {
                    for (k, q) in buf[..done].chunks_exact(8).enumerate() {
                        if u64::from_le_bytes(q.try_into().unwrap_or([0; 8])) == value {
                            found.push((start + off + k * 8) as u64);
                        }
                    }
                }
                off += n;
            }
        }
        at = start + size.max(0x1000);
    }
    found
}

/// After each state change: the first scan finds every place holding the new
/// state, the next ones keep the places that now hold the new state.
fn scan_loop() {
    let mut seen = 0u64;
    loop {
        std::thread::sleep(Duration::from_millis(50));
        let n = TRANS_N.load(Ordering::Acquire);
        if n == seen || PRECISE_STATE.load(Ordering::Relaxed) == 0 {
            continue;
        }
        seen = n;
        std::thread::sleep(Duration::from_millis(150));
        let to = TRANS_TO.load(Ordering::Relaxed);
        if WHERE_ROUNDS.load(Ordering::Relaxed) == 0 {
            // Scanned without the lock: the hook and the keys only try it.
            let start = std::time::Instant::now();
            let found = scan_for(to);
            tracing::info!(
                found = found.len(),
                ms = start.elapsed().as_millis() as u64,
                "aim probe: first scan for the aim state"
            );
            *WHERE.lock().unwrap_or_else(|e| e.into_inner()) = found;
        } else {
            WHERE
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .retain(|&at| read_u64(at) == Some(to));
        }
        WHERE_ROUNDS.fetch_add(1, Ordering::Relaxed);
    }
}

/// In place of title+0x1109dd0: every register a caller may pass something
/// in is kept over [`state_seen`], then the method runs as it was.
#[unsafe(naked)]
extern "C" fn state_hook() {
    core::arch::naked_asm!(
        "pushfq",
        "push rax",
        "push rcx",
        "push rdx",
        "push r8",
        "push r9",
        "push r10",
        "push r11",
        "sub rsp, 0x88",
        "movups [rsp + 0x20], xmm0",
        "movups [rsp + 0x30], xmm1",
        "movups [rsp + 0x40], xmm2",
        "movups [rsp + 0x50], xmm3",
        "movups [rsp + 0x60], xmm4",
        "movups [rsp + 0x70], xmm5",
        // The caller's return address, above our 8 pushes and 0x88 bytes.
        "mov r8, [rsp + 0xc8]",
        "call {seen}",
        "movups xmm0, [rsp + 0x20]",
        "movups xmm1, [rsp + 0x30]",
        "movups xmm2, [rsp + 0x40]",
        "movups xmm3, [rsp + 0x50]",
        "movups xmm4, [rsp + 0x60]",
        "movups xmm5, [rsp + 0x70]",
        "add rsp, 0x88",
        "pop r11",
        "pop r10",
        "pop r9",
        "pop r8",
        "pop rdx",
        "pop rcx",
        "pop rax",
        "popfq",
        "jmp qword ptr [rip + {original}]",
        seen = sym state_seen,
        original = sym STATE_ORIGINAL,
    )
}

/// Writers seen: the watch, the address after the writing instruction, how
/// many writes, the values written (up to four), and the writer's raw stack
/// at its first write (for unwinding offline with the image's `.pdata`).
const SLOTS: usize = 48;
const RAW: usize = 192;
const VALUES: usize = 4;
use std::sync::atomic::{AtomicU32, AtomicU64};
static WATCH_BASE: AtomicUsize = AtomicUsize::new(0);
static WATCH_AT: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static KEYS: [AtomicU64; SLOTS] = [const { AtomicU64::new(0) }; SLOTS];
static COUNTS: [AtomicU32; SLOTS] = [const { AtomicU32::new(0) }; SLOTS];
static VALS: [[AtomicU64; VALUES]; SLOTS] = [const { [const { AtomicU64::new(u64::MAX) }; VALUES] }; SLOTS];
static VAL_COUNTS: [[AtomicU32; VALUES]; SLOTS] = [const { [const { AtomicU32::new(0) }; VALUES] }; SLOTS];
static RSPS: [AtomicU64; SLOTS] = [const { AtomicU64::new(0) }; SLOTS];
static STACKS: [[AtomicU64; RAW]; SLOTS] = [const { [const { AtomicU64::new(0) }; RAW] }; SLOTS];

/// The vectored handler: a hit of one of our watchpoints is noted and the
/// title goes on; anything else is someone else's.
unsafe extern "system" fn on_watch(
    info: *mut windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS,
) -> i32 {
    use windows_sys::Win32::Foundation::EXCEPTION_SINGLE_STEP;
    use windows_sys::Win32::System::Diagnostics::Debug::{EXCEPTION_CONTINUE_EXECUTION, EXCEPTION_CONTINUE_SEARCH};
    // SAFETY: the system passes the exception being dispatched and its context.
    let (rec, ctx) = unsafe { (&*(*info).ExceptionRecord, &mut *(*info).ContextRecord) };
    let hit = ctx.Dr6 & 0x7;
    if rec.ExceptionCode != EXCEPTION_SINGLE_STEP || hit == 0 {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    ctx.Dr6 = 0;
    let w = hit.trailing_zeros() as usize;
    let at = WATCH_AT[w].load(Ordering::Relaxed);
    if at == 0 {
        return EXCEPTION_CONTINUE_EXECUTION;
    }
    // SAFETY: the watched word was just written by this thread, so it is mapped.
    let value = unsafe {
        match WATCHES[w].2 {
            8 => (at as *const u64).read_volatile(),
            4 => u64::from((at as *const u32).read_volatile()),
            _ => u64::from((at as *const u8).read_volatile()),
        }
    };
    // One slot per writer and value written (low 16 bits), so each value's
    // first writer keeps its stack.
    if WATCHES[w].1 == 0x1c0 && (value == 0xec34_5767 || value == 0xb7f4_62d5) {
        LAST_AIM_ID.store(value as u32, Ordering::Relaxed);
    }
    let rva = ctx.Rip.wrapping_sub(WATCH_BASE.load(Ordering::Relaxed) as u64) & 0xfff_ffff_ffff;
    let key = (rva << 20) | ((value & 0xffff) << 2) | w as u64;
    for i in 0..SLOTS {
        let cur = KEYS[i].load(Ordering::Relaxed);
        let fresh = cur == 0
            && KEYS[i]
                .compare_exchange(0, key, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok();
        if fresh {
            RSPS[i].store(ctx.Rsp, Ordering::Relaxed);
            // Copied by the system, which stops at the stack's end instead of faulting
            // (no allocation here: the thread may hold the heap's lock).
            let mut raw = [0u64; RAW];
            let mut done = 0usize;
            // SAFETY: `raw` has RAW words; the source is only read.
            unsafe {
                windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory(
                    windows_sys::Win32::System::Threading::GetCurrentProcess(),
                    ctx.Rsp as *const _,
                    raw.as_mut_ptr().cast(),
                    RAW * 8,
                    &mut done,
                )
            };
            for (slot, q) in STACKS[i].iter().zip(raw) {
                slot.store(q, Ordering::Relaxed);
            }
        }
        if fresh || KEYS[i].load(Ordering::Relaxed) == key {
            COUNTS[i].fetch_add(1, Ordering::Relaxed);
            for v in 0..VALUES {
                let seen = VALS[i][v].load(Ordering::Relaxed);
                if seen == value
                    || (seen == u64::MAX
                        && VALS[i][v]
                            .compare_exchange(u64::MAX, value, Ordering::AcqRel, Ordering::Relaxed)
                            .is_ok())
                {
                    VAL_COUNTS[i][v].fetch_add(1, Ordering::Relaxed);
                    break;
                }
            }
            break;
        }
    }
    EXCEPTION_CONTINUE_EXECUTION
}

/// Sets DR0..DR2 on every thread of the process to the watches' addresses.
fn arm_all(addrs: &[u64; 3]) -> usize {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::Debug::{
        CONTEXT, CONTEXT_DEBUG_REGISTERS_AMD64, GetThreadContext, SetThreadContext,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcessId, GetCurrentThreadId, OpenThread, ResumeThread, SuspendThread, THREAD_GET_CONTEXT,
        THREAD_SET_CONTEXT, THREAD_SUSPEND_RESUME,
    };
    #[repr(C, align(16))]
    struct Aligned(CONTEXT);
    let mut dr7: u64 = 0;
    for (i, w) in WATCHES.iter().enumerate() {
        if addrs[i] == 0 {
            continue;
        }
        let len = match w.2 {
            8 => 0b10,
            4 => 0b11,
            _ => 0b00,
        };
        dr7 |= (1 << (2 * i)) | (0b01 << (16 + 4 * i)) | (len << (18 + 4 * i));
    }
    let mut armed = 0;
    // SAFETY: plain Win32 calls on our own process's threads; every handle is closed, every
    // suspended thread resumed, and nothing is allocated while one is suspended.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snap == INVALID_HANDLE_VALUE {
            return 0;
        }
        let (pid, me) = (GetCurrentProcessId(), GetCurrentThreadId());
        let mut te: THREADENTRY32 = std::mem::zeroed();
        te.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
        let mut more = Thread32First(snap, &mut te) != 0;
        while more {
            if te.th32OwnerProcessID == pid && te.th32ThreadID != me {
                let h = OpenThread(
                    THREAD_GET_CONTEXT | THREAD_SET_CONTEXT | THREAD_SUSPEND_RESUME,
                    0,
                    te.th32ThreadID,
                );
                if !h.is_null() {
                    if SuspendThread(h) != u32::MAX {
                        let mut c: Aligned = std::mem::zeroed();
                        c.0.ContextFlags = CONTEXT_DEBUG_REGISTERS_AMD64;
                        if GetThreadContext(h, &mut c.0) != 0 {
                            c.0.Dr0 = addrs[0];
                            c.0.Dr1 = addrs[1];
                            c.0.Dr2 = addrs[2];
                            // Our three slots replaced, DR3 left as it was.
                            c.0.Dr7 = (c.0.Dr7 & !0x00ff_f03f) | dr7;
                            c.0.ContextFlags = CONTEXT_DEBUG_REGISTERS_AMD64;
                            if SetThreadContext(h, &c.0) != 0 {
                                armed += 1;
                            }
                        }
                        ResumeThread(h);
                    }
                    CloseHandle(h);
                }
            }
            more = Thread32Next(snap, &mut te) != 0;
        }
        CloseHandle(snap);
    }
    armed
}

/// The watch: once component 0x1c is found, the watchpoints on every thread
/// (again every two seconds, for threads started since, or if it moved),
/// and the writers seen written to `aim-watch.txt`.
fn watch(base: usize) {
    use windows_sys::Win32::System::Diagnostics::Debug::AddVectoredExceptionHandler;
    WATCH_BASE.store(base, Ordering::Release);
    // SAFETY: the handler only reads the faulting thread's context and stack and our atomics.
    unsafe { AddVectoredExceptionHandler(1, Some(on_watch)) };
    let b = base as u64;
    loop {
        std::thread::sleep(Duration::from_secs(2));
        let mut addrs = [0u64; 3];
        for (i, w) in WATCHES.iter().enumerate() {
            if w.0 == PLACE {
                if let Ok(p) = WHERE.try_lock()
                    && let Some(&first) = p.first()
                {
                    LAST_PLACE.store(first, Ordering::Relaxed);
                }
                addrs[i] = LAST_PLACE.load(Ordering::Relaxed);
            } else if w.0 == PED_DD8 {
                if let Some(o) = ped_dd8(b) {
                    addrs[i] = o + w.1;
                }
            } else if w.0 == STATE_DESC {
                let d = DESC.load(Ordering::Relaxed);
                if ptr_ok(d) {
                    addrs[i] = d + w.1;
                }
            } else if let Some((comp, size)) = comp_at(b, w.0)
                && w.1 + w.2 <= size
            {
                addrs[i] = comp + w.1;
            }
        }
        if addrs == [0; 3] {
            continue;
        }
        let mut moved = false;
        for i in 0..3 {
            moved |= WATCH_AT[i].swap(addrs[i], Ordering::AcqRel) != addrs[i];
        }
        if moved {
            tracing::info!(addrs = format!("{addrs:x?}"), "aim probe: watching");
        }
        let armed = arm_all(&addrs);
        let mut text = format!(
            "aim watch: {addrs:x?}, {armed} threads armed, image {b:#x}, test on: {}, forced {} times\nstates: idle {:#x} assisted {:#x} precise {:#x}; scan rounds {}; places {:x?}\n",
            HELD.load(Ordering::Relaxed),
            FORCED_N.load(Ordering::Relaxed),
            IDLE_STATE.load(Ordering::Relaxed),
            ASSISTED_STATE.load(Ordering::Relaxed),
            PRECISE_STATE.load(Ordering::Relaxed),
            WHERE_ROUNDS.load(Ordering::Relaxed),
            WHERE
                .try_lock()
                .map(|p| p.iter().take(40).copied().collect::<Vec<_>>())
                .unwrap_or_default()
        );
        let _ = writeln!(
            text,
            "\naim state calls (caller rva, desc+0x10, desc+0x20, count, aim id when last seen):"
        );
        for i in 0..COMBOS {
            let r = COMBO_RET[i].load(Ordering::Relaxed);
            if r == 0 {
                continue;
            }
            let p = |v: u64| {
                if v > b && v < b + 0x1_0000_0000 {
                    format!("title+{:#x}", v - b)
                } else {
                    format!("{v:#x}")
                }
            };
            let _ = writeln!(
                text,
                "state {r:#x} {} {} {} {:#x}",
                p(COMBO_P10[i].load(Ordering::Relaxed)),
                p(COMBO_P20[i].load(Ordering::Relaxed)),
                COMBO_N[i].load(Ordering::Relaxed),
                COMBO_MODE[i].load(Ordering::Relaxed)
            );
        }
        for i in 0..SLOTS {
            let key = KEYS[i].load(Ordering::Relaxed);
            if key == 0 {
                continue;
            }
            let (rva, w) = (key >> 20, (key & 3) as usize);
            let values: Vec<String> = (0..VALUES)
                .filter_map(|v| {
                    let x = VALS[i][v].load(Ordering::Relaxed);
                    (x != u64::MAX).then(|| format!("{x:#x}x{}", VAL_COUNTS[i][v].load(Ordering::Relaxed)))
                })
                .collect();
            let _ = writeln!(
                text,
                "\nwatch {} | after {:#x} | writes {} | values {}",
                WATCHES[w].3,
                rva,
                COUNTS[i].load(Ordering::Relaxed),
                values.join(" ")
            );
            let _ = write!(text, "rsp {:#x} stack", RSPS[i].load(Ordering::Relaxed));
            for k in 0..RAW {
                let _ = write!(text, " {:x}", STACKS[i][k].load(Ordering::Relaxed));
            }
            text.push('\n');
        }
        let _ = std::fs::write(report_path().with_file_name("aim-watch.txt"), text);
    }
}

/// Insert switches the synced click: while on, at each aim start (the title's
/// aim enters the assisted state) the right stick is clicked for the title at
/// once ([`click_now`]), not after a fixed delay.
static HELD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn hold_test(_base: usize) {
    let mut down = false;
    loop {
        std::thread::sleep(Duration::from_millis(5));
        let now = key_down(VK_INSERT);
        if now && !down {
            let on = !HELD.fetch_xor(true, Ordering::AcqRel);
            tracing::info!(
                on,
                places = WHERE.try_lock().map(|p| p.len()).unwrap_or(0),
                "aim probe: state test"
            );
            std::thread::spawn(move || beep(if on { 1 } else { 2 }, false));
        }
        down = now;
    }
}

fn auto_path() -> std::path::PathBuf {
    report_path().with_file_name("aim-autotest.txt")
}

/// The automatic test, on Insert: each candidate of [`AUTO`] in turn is held
/// at its precise value for `HOLD`, while the witness is watched; then its
/// old value is put back. Each step is written to `aim-autotest.txt` before
/// it is tried, so after a crash the next run skips the one that crashed
/// and the ones done.
#[allow(dead_code)]
fn auto_test(base: usize) {
    const HOLD: Duration = Duration::from_millis(400);
    const REST: Duration = Duration::from_millis(250);
    let b = base as u64;
    let mut down = false;
    loop {
        std::thread::sleep(Duration::from_millis(10));
        let now = key_down(VK_INSERT);
        let pressed = now && !down;
        down = now;
        if !pressed {
            continue;
        }
        if witness_precise(b) != Some(false) {
            tracing::warn!(
                "aim probe: automatic test needs assisted aim held (witness: {:?})",
                witness_precise(b)
            );
            beep(1, true);
            continue;
        }
        let path = auto_path();
        let done: Vec<usize> = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| {
                l.split_whitespace()
                    .nth(1)
                    .and_then(|t| usize::from_str_radix(t.trim_start_matches("0x"), 16).ok())
            })
            .collect();
        let mut log = std::fs::OpenOptions::new().create(true).append(true).open(&path).ok();
        let mut say = |line: String| {
            if let Some(f) = log.as_mut() {
                use std::io::Write as _;
                let _ = writeln!(f, "{line}");
                let _ = f.sync_data();
            }
        };
        tracing::info!(
            left = AUTO.len() - done.len().min(AUTO.len()),
            "aim probe: automatic test starts"
        );
        beep(2, false);
        let mut hits = 0;
        for (i, &(rva, value)) in AUTO.iter().enumerate() {
            if done.contains(&rva) {
                continue;
            }
            if witness_precise(b) != Some(false) {
                say(format!("stopped before {i} (aim no longer assisted: trigger let go?)"));
                tracing::warn!("aim probe: automatic test stopped, aim no longer assisted");
                break;
            }
            let at = b + rva as u64;
            let Some(old) = read(at, 1).map(|v| v[0]) else { continue };
            say(format!("try {rva:#x} {value:#04x} (was {old:#04x})"));
            let start = std::time::Instant::now();
            let mut turned = false;
            while start.elapsed() < HOLD {
                force(at, value, 0xff);
                if witness_precise(b) == Some(true) {
                    turned = true;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            force(at, old, 0xff);
            say(format!("done {rva:#x} {}", if turned { "PRECISE" } else { "-" }));
            if turned {
                hits += 1;
                tracing::info!(
                    rva = format!("{rva:#x}"),
                    "aim probe: automatic test, the aim turned precise"
                );
            }
            std::thread::sleep(REST);
            // A hit left the aim precise: wait for it to come back.
            let wait = std::time::Instant::now();
            while turned && witness_precise(b) == Some(true) && wait.elapsed() < Duration::from_secs(2) {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        say(format!("end: {hits} hit(s)"));
        tracing::info!(hits, "aim probe: automatic test ends");
        if hits > 0 { beep(3, false) } else { beep(1, true) }
    }
}

/// The first snapshot of each kind, and the offsets still standing per region.
#[derive(Default)]
struct Probe {
    assisted: Option<Snapshot>,
    precise: Option<Snapshot>,
    counts: [usize; 2],
    candidates: BTreeMap<String, Vec<usize>>,
}

impl Probe {
    fn add(&mut self, precise: bool, snap: Snapshot) {
        self.counts[usize::from(precise)] += 1;
        let first = if precise { &mut self.precise } else { &mut self.assisted };
        if first.is_none() {
            *first = Some(snap);
            if let (Some(a), Some(p)) = (&self.assisted, &self.precise) {
                for (name, ra) in a {
                    let Some(rp) = p.get(name) else { continue };
                    if ra.at != rp.at {
                        continue;
                    }
                    let offs: Vec<usize> = (0..ra.bytes.len().min(rp.bytes.len()))
                        .filter(|&i| ra.bytes[i] != rp.bytes[i])
                        .collect();
                    if !offs.is_empty() {
                        self.candidates.insert(name.clone(), offs);
                    }
                }
            }
            return;
        }
        let Some(reference) = (if precise { &self.precise } else { &self.assisted }) else {
            return;
        };
        let mut gone = Vec::new();
        for (name, offs) in &mut self.candidates {
            match (snap.get(name), reference.get(name)) {
                (Some(now), Some(r)) if now.at == r.at => {
                    offs.retain(|&i| now.bytes.get(i) == r.bytes.get(i));
                    if offs.is_empty() {
                        gone.push(name.clone());
                    }
                }
                _ => gone.push(name.clone()),
            }
        }
        for name in gone {
            self.candidates.remove(&name);
        }
    }

    fn report(&self, base: usize) -> String {
        let mut s = String::new();
        let _ = writeln!(
            s,
            "aim probe: {} assisted (F5), {} precise (F6) snapshots",
            self.counts[0], self.counts[1]
        );
        let total: usize = self.candidates.values().map(Vec::len).sum();
        let _ = writeln!(s, "{total} candidate bytes in {} regions", self.candidates.len());
        if self.counts[0] < 3 || self.counts[1] < 3 {
            let _ = writeln!(s, "(take at least 3 of each, alternating)");
        }
        let (Some(a), Some(p)) = (&self.assisted, &self.precise) else {
            return s;
        };
        let _ = writeln!(s, "\n== per region: candidate bytes, address");
        for (name, offs) in &self.candidates {
            let _ = writeln!(s, "{name}  {}  {:#x}", offs.len(), a[name].at);
        }
        // Flag-like first: a lone changed byte (its neighbours steady), both values small.
        let _ = writeln!(
            s,
            "\n== flags: lone bytes, both values 0..=8 (region  offset  address  [rva]  assisted -> precise)"
        );
        let line = |s: &mut String, name: &str, i: usize| {
            let (ra, rp) = (&a[name], &p[name]);
            let addr = ra.at + i as u64;
            let rva = if name == ".data" {
                format!(" [rva {:#x}]", addr - base as u64)
            } else {
                String::new()
            };
            let _ = writeln!(
                s,
                "{name}  +{i:#x}  {addr:#x}{rva}  {:#04x} -> {:#04x}",
                ra.bytes[i], rp.bytes[i]
            );
        };
        let mut flags = 0;
        for (name, offs) in &self.candidates {
            let (ra, rp) = (&a[name], &p[name]);
            for (k, &i) in offs.iter().enumerate() {
                let lone = (k == 0 || offs[k - 1] + 1 != i) && offs.get(k + 1).is_none_or(|&n| n != i + 1);
                if lone && ra.bytes[i] <= 8 && rp.bytes[i] <= 8 && flags < REPORT_MAX {
                    line(&mut s, name, i);
                    flags += 1;
                }
            }
        }
        let _ = writeln!(
            s,
            "\n== every candidate outside .data (at most {REPORT_MAX} per region)"
        );
        for (name, offs) in &self.candidates {
            if name == ".data" {
                continue;
            }
            for &i in offs.iter().take(REPORT_MAX) {
                line(&mut s, name, i);
            }
        }
        let _ = writeln!(s, "\n== .data (first {REPORT_MAX})");
        if let Some(offs) = self.candidates.get(".data") {
            for &i in offs.iter().take(REPORT_MAX) {
                line(&mut s, ".data", i);
            }
        }
        s
    }
}

impl Probe {
    /// Every candidate, one line each (region, offset, address, assisted, precise).
    fn dump(&self) -> String {
        let mut s = String::new();
        let (Some(a), Some(p)) = (&self.assisted, &self.precise) else {
            return s;
        };
        for (name, offs) in &self.candidates {
            let (ra, rp) = (&a[name], &p[name]);
            for &i in offs {
                let _ = writeln!(
                    s,
                    "{name} {i:#x} {:#x} {:#04x} {:#04x}",
                    ra.at + i as u64,
                    ra.bytes[i],
                    rp.bytes[i]
                );
            }
        }
        s
    }
}

fn report_path() -> std::path::PathBuf {
    std::env::var_os("LARP_DATA_DIR")
        .map_or_else(|| std::path::PathBuf::from("."), std::path::PathBuf::from)
        .join("aim-probe.txt")
}

fn run() {
    let base = BASE.load(Ordering::Acquire);
    let mut probe = Probe::default();
    let mut held: Option<bool> = None;
    loop {
        std::thread::sleep(Duration::from_millis(20));
        let now = if key_down(VK_F5) {
            Some(false)
        } else if key_down(VK_F6) {
            Some(true)
        } else {
            None
        };
        // A snapshot once the key is let go, and a moment later.
        if let (Some(precise), None) = (held, now) {
            std::thread::sleep(Duration::from_millis(250));
            let snap = take(base);
            probe.add(precise, snap);
            let text = probe.report(base);
            let first = text.lines().take(2).collect::<Vec<_>>().join("; ");
            tracing::info!(
                "aim probe: {} snapshot taken; {first}",
                if precise { "precise" } else { "assisted" }
            );
            if let Err(e) = std::fs::write(report_path(), text) {
                tracing::warn!(error = %e, "aim probe: report not written");
            }
            let _ = std::fs::write(report_path().with_file_name("aim-probe-all.txt"), probe.dump());
        }
        held = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(bytes: &[u8]) -> Snapshot {
        let mut s = Snapshot::new();
        s.insert(
            "r".into(),
            Region {
                at: 0x1000,
                bytes: bytes.to_vec(),
            },
        );
        s
    }

    #[test]
    fn keeps_only_bytes_that_follow_the_mode() {
        let mut p = Probe::default();
        // Byte 0 follows the mode, byte 1 is noise, byte 2 never changes.
        p.add(false, snap(&[0, 5, 9]));
        p.add(true, snap(&[1, 6, 9]));
        assert_eq!(p.candidates["r"], vec![0, 1]);
        p.add(false, snap(&[0, 7, 9]));
        p.add(true, snap(&[1, 6, 9]));
        assert_eq!(p.candidates["r"], vec![0]);
        p.add(true, snap(&[1, 2, 9]));
        assert_eq!(p.candidates["r"], vec![0]);
        assert!(p.report(0).contains("r  +0x0  0x1000  0x00 -> 0x01"));
        assert!(p.report(0).contains("== flags"));
    }

    #[test]
    fn a_region_that_moved_is_dropped() {
        let mut p = Probe::default();
        p.add(false, snap(&[0]));
        p.add(true, snap(&[1]));
        let mut moved = snap(&[0]);
        moved.get_mut("r").unwrap().at = 0x2000;
        p.add(false, moved);
        assert!(p.candidates.is_empty());
    }
}
