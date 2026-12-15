//! A probe (temporary, branch fp-cycle): where the title keeps its view
//! button's setting (camera or map) and its camera in the cycle, to read
//! them instead of counting presses. Started with the option
//! `first_person_cycle`.
//!
//! Keys: Insert, Home, End and Page Up take a snapshot labelled 0 to 3
//! (one beep when taken; two when the first candidates are found); Delete
//! starts over. The title's writable memory (its image and its heap, 4 to
//! 16 GiB) is read once whole; the first snapshot with another label keeps
//! the bytes (0 to 15) that differ, and every later one keeps those whose
//! value under each label stays the same and differs from the other
//! labels'. Written to play.log.

use std::sync::Once;
use std::time::Duration;

const HEAP_FROM: usize = 0x1_0000_0000;
const HEAP_TO: usize = 0x4_0000_0000;
const CAP: usize = 3 << 30;
const MAX_CANDIDATES: usize = 4 << 20;
const KEYS: [(i32, usize); 4] = [(0x2d, 0), (0x24, 1), (0x23, 2), (0x21, 3)];
const DELETE: i32 = 0x2e;

static START: Once = Once::new();

pub fn start() {
    START.call_once(|| {
        std::thread::spawn(run);
        tracing::info!("view probe: Insert/Home/End/PageUp snapshot (labels 0-3), Delete starts over");
    });
}

fn key_down(vk: i32) -> bool {
    // SAFETY: a plain call.
    unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(vk) < 0 }
}

fn beep(times: usize) {
    for _ in 0..times {
        // SAFETY: a plain call.
        unsafe { windows_sys::Win32::System::Diagnostics::Debug::Beep(880, 120) };
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn read_into(at: usize, buf: &mut [u8]) -> bool {
    let mut done = 0usize;
    // SAFETY: `buf` is ours; the OS reads the source and fails on an
    // unreadable page instead of faulting.
    let ok = unsafe {
        windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory(
            windows_sys::Win32::System::Threading::GetCurrentProcess(),
            at as *const _,
            buf.as_mut_ptr().cast(),
            buf.len(),
            &mut done,
        )
    };
    ok != 0 && done == buf.len()
}

/// The title's writable regions: (start, length).
fn regions() -> Vec<(usize, usize)> {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READWRITE, PAGE_GUARD, PAGE_READWRITE, PAGE_WRITECOPY,
        VirtualQuery,
    };
    let base = crate::vehicle::base();
    let mut spans = vec![(HEAP_FROM, HEAP_TO)];
    if base != 0 {
        // The image's own size, from its headers.
        let mut h = [0u8; 0x400];
        if read_into(base, &mut h) {
            let nt = u32::from_le_bytes([h[0x3c], h[0x3d], h[0x3e], h[0x3f]]) as usize;
            if nt + 0x54 <= h.len() {
                let size = u32::from_le_bytes([h[nt + 0x50], h[nt + 0x51], h[nt + 0x52], h[nt + 0x53]]) as usize;
                spans.insert(0, (base, base + size));
            }
        }
    }
    let mut out = Vec::new();
    let mut total = 0usize;
    for (from, to) in spans {
        let mut at = from;
        while at < to {
            // SAFETY: a zeroed struct of ours, filled by the query.
            let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
            // SAFETY: as above.
            if unsafe { VirtualQuery(at as *const _, &mut mbi, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
                break;
            }
            let start = (mbi.BaseAddress as usize).max(at);
            let end = (mbi.BaseAddress as usize + mbi.RegionSize).min(to);
            let writable = mbi.Protect & (PAGE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_READWRITE) != 0;
            if mbi.State == MEM_COMMIT && writable && mbi.Protect & PAGE_GUARD == 0 && end > start {
                let len = (end - start).min(CAP.saturating_sub(total));
                if len > 0 {
                    out.push((start, len));
                    total += len;
                }
            }
            at = end.max(at + 0x1000);
        }
    }
    out
}

struct Cand {
    at: usize,
    vals: [u8; 4],
}

const NONE: u8 = 0xff;

/// The title's camera in its cycle, candidates of the second séance (image
/// RVAs; cameras 1/2/3: 0/2/1, 0/1/3, 0/2/3, 4/0/2, 0/2/1).
const SETTING: [usize; 5] = [0x940e48a, 0x94127c3, 0x94127ca, 0x94398ce, 0x9aedebe];

fn watch_setting(last: &mut [u8; 5]) {
    let base = crate::vehicle::base();
    if base == 0 {
        return;
    }
    let mut now = [NONE; 5];
    for (i, rva) in SETTING.iter().enumerate() {
        let mut b = [0u8; 1];
        if read_into(base + rva, &mut b) {
            now[i] = b[0];
        }
    }
    if now != *last {
        tracing::info!(values = ?now, "view probe: camera (candidates)");
        *last = now;
    }
}

fn name(at: usize) -> String {
    let base = crate::vehicle::base();
    if base != 0 && at >= base && at < base + (1 << 30) {
        format!("img+{:#x}", at - base)
    } else {
        format!("{at:#x}")
    }
}

fn run() {
    let mut first: Option<(usize, Vec<(usize, Vec<u8>)>)> = None;
    let mut cands: Option<Vec<Cand>> = None;
    let mut down = [false; 5];
    let mut setting = [0xfe; 5];
    loop {
        std::thread::sleep(Duration::from_millis(25));
        watch_setting(&mut setting);
        let del = key_down(DELETE);
        if del && !down[4] {
            first = None;
            cands = None;
            tracing::info!("view probe: start over");
            beep(3);
        }
        down[4] = del;
        for (i, &(vk, label)) in KEYS.iter().enumerate() {
            let d = key_down(vk);
            let fresh = d && !down[i];
            down[i] = d;
            if !fresh {
                continue;
            }
            tracing::info!(label, "view probe: key");
            let t = std::time::Instant::now();
            match cands.as_mut() {
                Some(list) => {
                    let mut page = [0u8; 0x1000];
                    let mut page_at = usize::MAX;
                    let mut ok_page = false;
                    list.retain_mut(|c| {
                        let p = c.at & !0xfff;
                        if p != page_at {
                            page_at = p;
                            ok_page = read_into(p, &mut page);
                        }
                        if !ok_page {
                            return false;
                        }
                        let v = page[c.at & 0xfff];
                        if v >= 16 || (c.vals[label] != NONE && c.vals[label] != v) {
                            return false;
                        }
                        if (0..4).any(|l| l != label && c.vals[l] == v) {
                            return false;
                        }
                        c.vals[label] = v;
                        true
                    });
                    tracing::info!(label, candidates = list.len(), ms = t.elapsed().as_millis() as u64, "view probe: snapshot");
                    if list.len() <= 60 {
                        for c in list.iter() {
                            let vals: Vec<String> = c.vals.iter().map(|&v| if v == NONE { String::from("-") } else { v.to_string() }).collect();
                            tracing::info!(at = %name(c.at), values = %vals.join("/"), "view probe: candidate");
                        }
                    }
                    beep(1);
                }
                None => match first.take() {
                    Some((l0, copy)) if l0 != label => {
                        let mut list = Vec::new();
                        let mut buf = vec![0u8; 4 << 20];
                        'outer: for (start, old) in &copy {
                            let mut off = 0;
                            while off < old.len() {
                                let n = (old.len() - off).min(buf.len());
                                if read_into(start + off, &mut buf[..n]) {
                                    for k in 0..n {
                                        let (a, b) = (old[off + k], buf[k]);
                                        if a != b && a < 16 && b < 16 {
                                            let mut vals = [NONE; 4];
                                            vals[l0] = a;
                                            vals[label] = b;
                                            list.push(Cand { at: start + off + k, vals });
                                            if list.len() >= MAX_CANDIDATES {
                                                break 'outer;
                                            }
                                        }
                                    }
                                }
                                off += n;
                            }
                        }
                        tracing::info!(label, candidates = list.len(), ms = t.elapsed().as_millis() as u64, "view probe: first comparison");
                        cands = Some(list);
                        beep(2);
                    }
                    _ => {
                        let mut copy = Vec::new();
                        let mut bytes = 0usize;
                        for (start, len) in regions() {
                            let mut v = vec![0u8; len];
                            let mut off = 0;
                            while off < len {
                                let n = (len - off).min(0x1000);
                                if !read_into(start + off, &mut v[off..off + n]) {
                                    v[off..off + n].fill(0xff);
                                }
                                off += n;
                            }
                            bytes += len;
                            copy.push((start, v));
                        }
                        tracing::info!(label, mib = bytes >> 20, regions = copy.len(), ms = t.elapsed().as_millis() as u64, "view probe: first snapshot");
                        first = Some((label, copy));
                        beep(1);
                    }
                },
            }
        }
    }
}
