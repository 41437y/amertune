//! A probe for the title's camera cycle (the view button), build 1.0.2.1:
//! where its camera is kept, as the view mode the first-person view uses
//! stays put while it cycles. At each press of the view button (option
//! `first_person_cycle` on, first person off) it reads the title's writable
//! sections, the view state around its mode and what that state points to,
//! then again 0.7 s and 1.4 s after; small values that changed after the
//! press and then held are counted, and the ones changed by (nearly) every
//! press are written to play.log, on foot and in a vehicle apart.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

static BUSY: AtomicBool = AtomicBool::new(false);
static PRESSES: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];
/// (on foot?, region, offset) → (presses that changed it, last before, last after).
static SEEN: Mutex<Option<HashMap<(bool, String, u64), (u32, u8, u8)>>> = Mutex::new(None);

fn read(at: u64, len: usize) -> Option<Vec<u8>> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if at < 0x1_0000 || (at >> 47) != 0 {
        return None;
    }
    let mut buf = vec![0u8; len];
    let mut done = 0usize;
    // SAFETY: `buf` has `len` bytes; the OS reads the source and fails on an
    // unreadable page instead of faulting.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, buf.as_mut_ptr().cast(), len, &mut done) };
    (ok != 0 && done == len).then_some(buf)
}

fn read_pages(at: u64, len: usize) -> Vec<u8> {
    let mut out = vec![0u8; len];
    let mut off = 0;
    while off < len {
        let n = (len - off).min(0x1000 - ((at as usize + off) & 0xfff));
        if let Some(b) = read(at + off as u64, n) {
            out[off..off + n].copy_from_slice(&b);
        }
        off += n;
    }
    out
}

fn u16_at(b: &[u8], o: usize) -> usize {
    u16::from_le_bytes([b[o], b[o + 1]]) as usize
}
fn u32_at(b: &[u8], o: usize) -> u64 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as u64
}

/// Where to read: (name, address, length).
fn regions(base: u64, mode_at: u64) -> Vec<(String, u64, usize)> {
    let mut out = Vec::new();
    if let Some(dos) = read(base, 0x40) {
        let nt = base + u32_at(&dos, 0x3c);
        if let Some(h) = read(nt, 0x18) {
            let count = u16_at(&h, 6);
            let opt = u16_at(&h, 0x14) as u64;
            if let Some(sec) = read(nt + 0x18 + opt, count * 40) {
                let mut total = 0usize;
                for i in 0..count {
                    let s = &sec[i * 40..i * 40 + 40];
                    let size = u32_at(s, 8) as usize;
                    let rva = u32_at(s, 12);
                    let ch = u32_at(s, 36);
                    if ch & 0x8000_0000 != 0 && total + size <= 160 << 20 {
                        total += size;
                        out.push((String::from("img"), base + rva, size));
                    }
                }
            }
        }
    }
    if mode_at != 0 {
        let state = mode_at - 0x98;
        out.push((String::from("state"), state.saturating_sub(0x800), 0x1000));
        if let Some(b) = read(state, 0x400) {
            for q in (0..0x400).step_by(8) {
                let p = u64::from_le_bytes(b[q..q + 8].try_into().unwrap_or([0; 8]));
                if p >= 0x1_0000 && (p >> 47) == 0 && p & 7 == 0 && read(p, 8).is_some() {
                    out.push((format!("state+{q:#x}->"), p, 0x800));
                }
            }
        }
    }
    out
}

/// A press of the view button (`crate::firstperson::view_pressed`).
pub fn pressed(mode_at: usize, first_person: bool) {
    let base = crate::vehicle::base();
    if base == 0 || first_person || !crate::firstperson::cycle() || BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let foot = crate::vehicle::on_foot_in_play();
    let regions = regions(base as u64, mode_at as u64);
    let before: Vec<Vec<u8>> = regions.iter().map(|r| read_pages(r.1, r.2)).collect();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(700));
        let after: Vec<Vec<u8>> = regions.iter().map(|r| read_pages(r.1, r.2)).collect();
        std::thread::sleep(Duration::from_millis(700));
        let late: Vec<Vec<u8>> = regions.iter().map(|r| read_pages(r.1, r.2)).collect();
        let presses = PRESSES[foot as usize].fetch_add(1, Ordering::Relaxed) + 1;
        let mut changed = 0usize;
        let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        let seen = seen.get_or_insert_with(HashMap::new);
        for (i, r) in regions.iter().enumerate() {
            let (b, a, l) = (&before[i], &after[i], &late[i]);
            for o in 0..r.2 {
                if b[o] != a[o] && a[o] == l[o] && b[o] < 16 && a[o] < 16 {
                    changed += 1;
                    let off = if r.0 == "img" { r.1 + o as u64 - base as u64 } else { o as u64 };
                    let name = if r.0 == "img" { String::from("img") } else if r.0 == "state" { String::from("state-0x800") } else { r.0.clone() };
                    let e = seen.entry((foot, name, off)).or_insert((0, 0, 0));
                    *e = (e.0 + 1, b[o], a[o]);
                }
            }
        }
        let mut best: Vec<_> = seen.iter().filter(|(k, v)| k.0 == foot && v.0 + 1 >= presses && v.0 >= 2).collect();
        best.sort_by(|x, y| y.1.0.cmp(&x.1.0).then(x.0.cmp(y.0)));
        tracing::info!(foot, presses, changed, candidates = best.len(), "camera-cycle probe: press");
        for (k, v) in best.iter().take(30) {
            tracing::info!(foot, region = %k.1, off = format_args!("{:#x}", k.2), hits = v.0, from = v.1, to = v.2, "camera-cycle probe: candidate");
        }
        BUSY.store(false, Ordering::Release);
    });
}
