//! Series X 1.0.2.1: a script that reads a small value through an empty
//! reference gets 0, where the title would end (`+0x3de5030`, read of 0x2c:
//! the console game of the mission with Cal, at "New Game").
//! Only the interpreter's five loads of 8, 16 and 32 bits, and only from the
//! first 64 KiB of addresses, where nothing is ever mapped. Any other fault
//! goes on to the ordinary crash report. It costs nothing until such a fault:
//! it is looked at only in the crash handler.
//! From AURA v17 (nogueiraaaabb, GPL-3.0; issues #76, #85, #90, #91).
//!
//! And an entity search whose model lookup gave nothing (`+0x4aad563`, read of
//! 8): it leaves by its own "no match" exit, where the title would end. Only at
//! the loop's first read, with the registers and the code expected there; one
//! that repeats without the title getting on goes to the crash report.
//! From VODKA 0.9.1 (skuza-oss/vodka, GPL-3.0-or-later), after the LinkoArts
//! fork of larp and clancy-larp by ka1qux. Changed for amertune on 2026-12-24:
//! this search only, on its own switch, beside the loads above.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::EXCEPTION_ACCESS_VIOLATION;
use windows_sys::Win32::System::Diagnostics::Debug::{
    CONTEXT, EXCEPTION_RECORD, ReadProcessMemory,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// The title's hash (Series X 1.0.2.1).
const TITLE_HASH: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
/// Each load (`mov`/`movzx`/`movsx edx, [rdx]`) and its bytes. All five go on
/// to the same `mov [rcx-8], edx`, which puts the value on the script's stack.
const LOADS: [(usize, &[u8]); 5] = [
    (0x3de4412, &[0x0f, 0xbe, 0x12]),
    (0x3de45d8, &[0x0f, 0xb6, 0x12]),
    (0x3de475c, &[0x0f, 0xbf, 0x12]),
    (0x3de4ae7, &[0x0f, 0xb7, 0x12]),
    (0x3de5030, &[0x8b, 0x12]),
];
const NEVER_MAPPED: u64 = 0x1_0000;

/// The entity search's loop: `mov rcx, [r14+8]` (the fault) and the call after it.
const SEARCH_RVA: usize = 0x4aad563;
const SEARCH: [u8; 9] = [0x49, 0x8b, 0x4e, 0x08, 0xe8, 0x14, 0x8d, 0x30, 0x00];
/// Its exit with "no match": `xor ebp, ebp`, `mov eax, ebp`, and all up to the `ret`.
const NO_MATCH_RVA: usize = 0x4aad5e9;
const NO_MATCH: [u8; 21] = [
    0x31, 0xed, 0x89, 0xe8, 0x48, 0x83, 0xc4, 0x78, 0x5b, 0x5d, 0x5f, 0x5e, 0x41, 0x5c, 0x41, 0x5d,
    0x41, 0x5e, 0x41, 0x5f, 0xc3,
];
/// More searches than this for one entity on one thread within [`TIGHT`] is a loop that does not
/// get on. A retry each frame stays far below.
const MOST: u32 = 64;
const TIGHT: Duration = Duration::from_millis(100);

static TITLE_BASE: AtomicUsize = AtomicUsize::new(0);
/// Likewise, for the entity search.
static SEARCH_BASE: AtomicUsize = AtomicUsize::new(0);

/// The `N` bytes at `address`, or `None` where they can't be read.
fn read_all<const N: usize>(address: usize) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    let mut copied = 0;
    // SAFETY: the OS checks the source range. The destination is a live array of `N` bytes.
    let ok = unsafe {
        ReadProcessMemory(GetCurrentProcess(), address as _, bytes.as_mut_ptr().cast(), N, &mut copied)
    };
    (ok != 0 && copied == N).then_some(bytes)
}

/// Up to 3 bytes at `address`, or `None` where they can't be read.
fn read(address: usize, len: usize) -> Option<[u8; 3]> {
    let mut bytes = [0; 3];
    let mut copied = 0;
    // SAFETY: the OS checks the source range. The destination is a live 3-byte array.
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address as _,
            bytes.as_mut_ptr().cast(),
            len.min(3),
            &mut copied,
        )
    };
    (ok != 0 && copied == len.min(3)).then_some(bytes)
}

/// Turns the guard on for a mapped Series X 1.0.2.1 image whose code is the
/// expected one. Call before running title code, with the original title hash.
pub fn enable_script_guard(hash: &str, base: usize) -> bool {
    let enabled = hash == TITLE_HASH
        && base != 0
        && LOADS.iter().all(|&(rva, code)| {
            base.checked_add(rva)
                .and_then(|at| read(at, code.len()))
                .is_some_and(|b| b[..code.len()] == *code)
        });
    TITLE_BASE.store(if enabled { base } else { 0 }, Ordering::Relaxed);
    enabled
}

/// Turns the entity search's guard on, under the same conditions.
pub fn enable_search_guard(hash: &str, base: usize) -> bool {
    let enabled = hash == TITLE_HASH && base != 0 && search_code(base);
    SEARCH_BASE.store(if enabled { base } else { 0 }, Ordering::Relaxed);
    enabled
}

fn search_code(base: usize) -> bool {
    base.checked_add(SEARCH_RVA).and_then(read_all) == Some(SEARCH)
        && base.checked_add(NO_MATCH_RVA).and_then(read_all) == Some(NO_MATCH)
}

/// `true` if `ctx` now goes on past the fault; `false` leaves it as it was.
pub(crate) fn recover(fault: &EXCEPTION_RECORD, ctx: &mut CONTEXT) -> bool {
    recover_load(fault, ctx) || recover_search(fault, ctx)
}

fn recover_search(fault: &EXCEPTION_RECORD, ctx: &mut CONTEXT) -> bool {
    let base = SEARCH_BASE.load(Ordering::Relaxed);
    if base == 0 || !search_for(base, fault, ctx, Instant::now) {
        return false;
    }
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Ordering::Relaxed) {
        tracing::warn!("entity search: one without a model answered \"no match\" instead of ending the title (said once)");
    }
    true
}

fn search_for(
    base: usize,
    fault: &EXCEPTION_RECORD,
    ctx: &mut CONTEXT,
    now: impl FnOnce() -> Instant,
) -> bool {
    if fault.ExceptionCode != EXCEPTION_ACCESS_VIOLATION
        || fault.ExceptionFlags != 0
        || fault.NumberParameters != 2
        || fault.ExceptionInformation[0] != 0
        || fault.ExceptionInformation[1] != 8
        || ctx.Rip != (base + SEARCH_RVA) as u64
        // As the code before the loop leaves them: no model, its list 0x40 into it, the first
        // entry, nothing found.
        || (ctx.R14, ctx.R15, ctx.Rbx, ctx.Rbp) != (0, 0x40, 0, 0)
        || !search_code(base)
    {
        return false;
    }
    let Some(entity) = (ctx.Rsp as usize).checked_add(0x60).and_then(read_all) else {
        return false;
    };
    if !gets_on(usize::from_le_bytes(entity), now()) {
        return false;
    }
    ctx.Rip = (base + NO_MATCH_RVA) as u64;
    true
}

/// An entity searched for, since when, and how often.
#[derive(Clone, Copy)]
struct Repeat(usize, Option<Instant>, u32);

/// Counts a search for `entity` on this thread; `false` if it repeats without the title getting on.
fn gets_on(entity: usize, now: Instant) -> bool {
    thread_local! {
        static REPEATS: Cell<[Repeat; 8]> = const { Cell::new([Repeat(0, None, 0); 8]) };
    }
    REPEATS
        .try_with(|repeats| {
            let mut all = repeats.get();
            let on = counted(&mut all, entity, now);
            repeats.set(all);
            on
        })
        .unwrap_or(false)
}

fn counted(repeats: &mut [Repeat; 8], entity: usize, now: Instant) -> bool {
    let recent = |r: &Repeat| r.1.is_some_and(|since| now.saturating_duration_since(since) < TIGHT);
    if let Some(repeat) = repeats.iter_mut().find(|r| r.0 == entity && recent(r)) {
        repeat.2 += 1;
        return repeat.2 <= MOST;
    }
    // The oldest makes room; an unused one is older than any.
    if let Some(oldest) = repeats.iter_mut().min_by_key(|r| r.1) {
        *oldest = Repeat(entity, Some(now), 1);
    }
    true
}

fn recover_load(fault: &EXCEPTION_RECORD, ctx: &mut CONTEXT) -> bool {
    let base = TITLE_BASE.load(Ordering::Relaxed);
    if base == 0 || !recover_for(base, fault, ctx) {
        return false;
    }
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Ordering::Relaxed) {
        tracing::warn!(
            address = format_args!("{:#x}", fault.ExceptionInformation[1]),
            "script: a read through an empty reference gave 0 instead of ending the title (said once)"
        );
    }
    true
}

fn recover_for(base: usize, fault: &EXCEPTION_RECORD, ctx: &mut CONTEXT) -> bool {
    if fault.ExceptionCode != EXCEPTION_ACCESS_VIOLATION
        || fault.ExceptionFlags != 0
        || fault.NumberParameters != 2
        || fault.ExceptionInformation[0] != 0
        || fault.ExceptionInformation[1] as u64 != ctx.Rdx
        || ctx.Rdx >= NEVER_MAPPED
    {
        return false;
    }
    let Some(&(_, code)) = LOADS.iter().find(|(rva, _)| (base + rva) as u64 == ctx.Rip) else {
        return false;
    };
    ctx.Rdx = 0;
    ctx.Rip += code.len() as u64;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_load_through_an_empty_reference_reads_zero() {
        let first = LOADS[0].0;
        let mut image = vec![0u8; LOADS[4].0 - first + 3];
        for (rva, code) in LOADS {
            image[rva - first..][..code.len()].copy_from_slice(code);
        }
        let base = image.as_ptr() as usize - first;
        assert!(!enable_script_guard("other image", base));
        assert!(!enable_script_guard(TITLE_HASH, 0));
        assert!(enable_script_guard(TITLE_HASH, base));

        let at = |rva: usize, address: u64| {
            // SAFETY: the Windows structs hold integers, pointers and byte arrays.
            let (mut f, mut c): (EXCEPTION_RECORD, CONTEXT) =
                unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
            f.ExceptionCode = EXCEPTION_ACCESS_VIOLATION;
            f.NumberParameters = 2;
            f.ExceptionInformation[1] = address as usize;
            c.Rip = (base + rva) as u64;
            c.Rdx = address;
            (f, c)
        };
        for (rva, code) in LOADS {
            let (f, mut c) = at(rva, 0x2c);
            assert!(recover(&f, &mut c));
            assert_eq!((c.Rdx, c.Rip), (0, (base + rva + code.len()) as u64));
        }
        // another instruction, a real address, a write, a register that is not the address
        let (f, mut c) = at(0x3de5032, 0x2c);
        assert!(!recover(&f, &mut c));
        let (f, mut c) = at(0x3de5030, NEVER_MAPPED);
        assert!(!recover(&f, &mut c));
        let (mut f, mut c) = at(0x3de5030, 0x2c);
        f.ExceptionInformation[0] = 1;
        assert!(!recover(&f, &mut c));
        f.ExceptionInformation[0] = 0;
        c.Rdx = 0x30;
        assert!(!recover(&f, &mut c));
        assert_eq!(c.Rip, (base + 0x3de5030) as u64);

        image[LOADS[4].0 - first] ^= 1;
        assert!(!enable_script_guard(TITLE_HASH, base));
        TITLE_BASE.store(0, Ordering::Relaxed);
    }

    #[test]
    fn a_search_without_a_model_leaves_by_the_no_match_exit() {
        let mut image = vec![0u8; NO_MATCH_RVA - SEARCH_RVA + NO_MATCH.len()];
        image[..SEARCH.len()].copy_from_slice(&SEARCH);
        image[NO_MATCH_RVA - SEARCH_RVA..].copy_from_slice(&NO_MATCH);
        let base = image.as_ptr() as usize - SEARCH_RVA;
        let mut stack = [0usize; 16];
        stack[0x60 / 8] = 0x1234;
        let start = Instant::now();
        let run = |at: Duration, spoil: fn(&mut EXCEPTION_RECORD, &mut CONTEXT)| {
            // SAFETY: the Windows structs hold integers, pointers and byte arrays.
            let (mut f, mut c): (EXCEPTION_RECORD, CONTEXT) =
                unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
            f.ExceptionCode = EXCEPTION_ACCESS_VIOLATION;
            f.NumberParameters = 2;
            f.ExceptionInformation[1] = 8;
            c.Rip = (base + SEARCH_RVA) as u64;
            c.R15 = 0x40;
            c.Rsp = stack.as_ptr() as u64;
            spoil(&mut f, &mut c);
            let before = c.Rip;
            let on = search_for(base, &f, &mut c, || start + at);
            assert_eq!(c.Rip, if on { (base + NO_MATCH_RVA) as u64 } else { before });
            on
        };
        let first = Duration::ZERO;
        assert!(run(first, |_, _| ()));
        // a model, another entry, a match, no stack, another address, a write, another instruction
        assert!(!run(first, |_, c| c.R14 = 0x10));
        assert!(!run(first, |_, c| c.Rbx = 1));
        assert!(!run(first, |_, c| c.Rbp = 1));
        assert!(!run(first, |_, c| c.Rsp = 0));
        assert!(!run(first, |f, _| f.ExceptionInformation[1] = 0x10));
        assert!(!run(first, |f, _| f.ExceptionInformation[0] = 1));
        assert!(!run(first, |_, c| c.Rip += 4));
        // A retry each frame goes on; a tight loop goes to the crash report.
        assert!((1..1000).all(|frame| run(Duration::from_millis(frame * 4), |_, _| ())));
        let later = Duration::from_secs(10);
        assert!((0..MOST).all(|_| run(later, |_, _| ())));
        assert!(!run(later, |_, _| ()));
        assert!(run(later + TIGHT, |_, _| ()));

        assert!(search_code(base));
        for at in [0, SEARCH.len() - 1, NO_MATCH_RVA - SEARCH_RVA, image.len() - 1] {
            image[at] ^= 1;
            assert!(!search_code(base), "{at}");
            image[at] ^= 1;
        }
    }
}
