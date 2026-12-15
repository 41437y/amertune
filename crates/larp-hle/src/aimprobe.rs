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
//! Write test (second step): Insert picks the next candidate of the list
//! [`FORCED`] (one beep per its number; after the last, a long beep: none),
//! and the probe then holds that candidate at its precise-aim value, every
//! 2 ms, until Insert picks the next. Aim in assisted mode and watch whether the
//! aim turns precise: that candidate is the mode.
//!
//! Read: the local player's ped (and the objects its first bytes point to),
//! its ECS components, the gameplay camera director (and the objects it
//! points to), and the image's `.data`. Every read goes through
//! `ReadProcessMemory` on our own process, so a stale pointer only skips a
//! region. Nothing is written to the title.

use std::collections::BTreeMap;
use std::fmt::Write as _;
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
#[derive(Clone, Copy, Debug)]
enum Place {
    Data(usize),
    Comp(u64, u64),
}

/// The write test's candidates, in the order Insert walks them: where, the
/// value of precise aim, and the bits written (the rest of the byte kept).
const FORCED: &[(Place, u8, u8)] = &[
    (Place::Comp(0x1c, 0xec), 0x03, 0xff),
    (Place::Comp(0x1c, 0x104), 0x03, 0xff),
    (Place::Comp(0x1c, 0x13c), 0x00, 0xff),
    (Place::Comp(0x0c, 0x22a8), 0x01, 0xff),
    (Place::Comp(0x0c, 0x22af), 0x80, 0x80),
    (Place::Data(0x06ad_d8a4), 0x02, 0xff),
    (Place::Data(0x06b4_de94), 0x02, 0xff),
    (Place::Data(0x07c1_75ae), 0x01, 0xff),
];

/// Bytes read from an object and from each object its first bytes point to.
const ROOT_SPAN: usize = 0x3000;
const CHILD_SPAN: usize = 0x1000;
const COMP_SPAN: usize = 0x8000;
const MAX_CHILDREN: usize = 600;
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
    let _ = std::thread::Builder::new()
        .name("aim-probe-write".into())
        .spawn(move || write_test(base));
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
fn children(name: &str, root: &[u8], snap: &mut Snapshot, budget: &mut usize) {
    for (i, q) in root.chunks_exact(8).enumerate() {
        if *budget == 0 {
            return;
        }
        let p = u64::from_le_bytes(q.try_into().unwrap_or([0; 8]));
        if !ptr_ok(p) {
            continue;
        }
        if let Some(bytes) = read(p, CHILD_SPAN) {
            snap.insert(format!("{name}+{:#x}->", i * 8), Region { at: p, bytes });
            *budget -= 1;
        }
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
    let mut budget = MAX_CHILDREN;
    if let Some(player) = read_u64(b + LOCAL_PLAYER as u64).filter(|&p| ptr_ok(p)) {
        if let Some(bytes) = read(player, ROOT_SPAN) {
            children("ped", &bytes, &mut snap, &mut budget);
            snap.insert("ped".into(), Region { at: player, bytes });
        }
        if let Some(handle) = read_u32(player + 0x9c) {
            components(b, handle, &mut snap);
        }
    }
    if let Some(dir) = read_u64(b + CAM_GAMEPLAY_DIRECTOR as u64).filter(|&p| ptr_ok(p))
        && let Some(bytes) = read(dir, ROOT_SPAN)
    {
        children("camdir", &bytes, &mut snap, &mut budget);
        snap.insert("camdir".into(), Region { at: dir, bytes });
    }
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

fn place_at(b: u64, place: Place) -> Option<u64> {
    match place {
        Place::Data(rva) => Some(b + rva as u64),
        Place::Comp(id, off) => comp_at(b, id).filter(|&(_, size)| off < size).map(|(at, _)| at + off),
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

/// The write test: Insert walks [`FORCED`]; the one picked is held, every 2 ms.
fn write_test(base: usize) {
    let b = base as u64;
    let mut pick = 0usize; // 0: none
    let mut down = false;
    let mut said = false;
    loop {
        std::thread::sleep(Duration::from_millis(2));
        let now = key_down(VK_INSERT);
        if now && !down {
            pick = (pick + 1) % (FORCED.len() + 1);
            said = false;
            if pick == 0 {
                tracing::info!("aim probe: write test off");
                std::thread::spawn(|| beep(1, true));
            } else {
                tracing::info!(candidate = pick, place = ?FORCED[pick - 1].0, "aim probe: write test, candidate held");
                std::thread::spawn(move || beep(pick, false));
            }
        }
        down = now;
        if pick == 0 {
            continue;
        }
        let (place, value, mask) = FORCED[pick - 1];
        let ok = place_at(b, place).is_some_and(|at| force(at, value, mask));
        if !ok && !said {
            tracing::warn!(candidate = pick, "aim probe: write test, candidate not reachable now");
            said = true;
        }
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
