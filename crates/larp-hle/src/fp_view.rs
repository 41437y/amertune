//! The first-person view as the 4th step of the title's camera cycle (the settings'
//! `first_person_cycle`): View cycles 0 -> 1 -> 2 -> first person -> 0 through the title's own
//! view state, and the HUD camera menu lists it as `4` (and stays usable in first person).
//! In place of counting the presses (`gameinput::fp_cycle`, still the fallback when these
//! bytes differ). Installed at start ([`install`]), acting only while the option is on.
//!
//! From Villain-FPS v1.2.16 (Villain-GH/Villain-FPS, GPL-3.0-or-later, `src/win/first_person.rs`),
//! itself after PengVIn's `first_person.rs`; its page and protection helpers are at the end.
//!
//! Adapted from `pengvin-loader`'s `first_person.rs` for build 1.0.2.1:
//! - `+0x42242de`: hooks toggle-pressed call (`+0x14c9a0`) so View enters/leaves first person.
//!   Leaving first person stays active even if `first_person = false` is toggled mid-session.
//! - `+0xae25b4`: patches camera-menu list state check (`cmp [rsi+0x98], eax` -> `test dword [rsi+0x98], !2`)
//!   so the HUD Camera Menu (D-pad Down -> CAMERA / vehicle camera menu) stays usable in first person
//!   instead of greying out and trapping the player.
//! - `+0x422446f`: appends First Person as the 4th entry in the camera menu list (`1 / 2 / 3 / 4`).

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering::Relaxed};


const UPDATE: usize = 0x422_40e0;
const UPDATE_LEN: usize = 0x203;
const UPDATE_HASH: u64 = 0xb5b1_3a60_09fe_439d;

const WINDOW: usize = 0x422_42b4;
const CALL: usize = 0x2a;
const WINDOW_BYTES: [u8; 0x2f] = [
    0x48, 0x89, 0xf1, // mov rcx, rsi
    0x48, 0x89, 0xfa, // mov rdx, rdi
    0xe8, 0x81, 0x53, 0xe9, 0xfd, // call +0x20b9640
    0x48, 0x8b, 0x05, 0x52, 0xfb, 0x78, 0x06, // mov rax, [+0xa9b3e18]
    0x41, 0xb8, 0x81, 0xa7, 0x96, 0x55, // mov r8d, 0x5596a781
    0x8b, 0xb8, 0x94, 0x0e, 0x00, 0x00, // mov edi, [rax+0xe94]
    0x48, 0x8b, 0x98, 0x98, 0x0e, 0x00, 0x00, // mov rbx, [rax+0xe98]
    0x89, 0xf9, // mov ecx, edi
    0x48, 0x89, 0xda, // mov rdx, rbx
    0xe8, 0xbd, 0x86, 0xf2, 0xfb, // call +0x14c9a0
];

const PRESSED: usize = 0x14_c9a0;
const PRESSED_HEAD: [u8; 8] = [0x85, 0xc9, 0x74, 0x27, 0x89, 0xc8, 0x45, 0x31];

const NEXT: usize = 0x422_4870;
const NEXT_HEAD: [u8; 8] = [0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83];

const HELD: usize = 0x6d_e550;
const HELD_HEAD: [u8; 8] = [0x80, 0xb9, 0xdc, 0x00, 0x00, 0x00, 0x01, 0x75];

/// Camera menu list fill (`+0xae2580`) and its state test at `+0x34` (`+0xae25b4`).
const LIST: usize = 0xae_2580;
const LIST_HEAD: [u8; 0x40] = [
    0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, // push r15, r14, rsi, rdi, rbp, rbx
    0x48, 0x83, 0xec, 0x28, // sub rsp, 0x28
    0x40, 0x8a, 0xa9, 0xd9, 0x00, 0x00, 0x00, // mov bpl, [rcx+0xd9]
    0x44, 0x8b, 0xb1, 0xac, 0x00, 0x00, 0x00, // mov r14d, [rcx+0xac]
    0x48, 0x89, 0xce, // mov rsi, rcx
    0x31, 0xc0, // xor eax, eax
    0x40, 0x84, 0xed, // test bpl, bpl
    0x44, 0x89, 0xf1, // mov ecx, r14d
    0x0f, 0x45, 0xc8, // cmovne ecx, eax
    0x89, 0x8e, 0xf0, 0x00, 0x00, 0x00, // mov [rsi+0xf0], ecx
    0x89, 0x86, 0x84, 0x00, 0x00, 0x00, // mov [rsi+0x84], eax
    0x39, 0x86, 0x98, 0x00, 0x00, 0x00, // cmp [rsi+0x98], eax
    0x0f, 0x85, 0x30, 0x01, 0x00, 0x00, // jne +0xae26f0
];
const LIST_TEST: usize = 0x34;
const LIST_TEST_LEN: usize = 6;

/// View update's call to `+0xae2580`.
const LIST_CALL: usize = 0x422_446c;
const LIST_CALL_BYTES: [u8; 8] = [
    0x48, 0x89, 0xf1, // mov rcx, rsi
    0xe8, 0x0c, 0xe1, 0x8b, 0xfc, // call +0xae2580
];
const LIST_CALL_AT: usize = 3;

const SHOWN: usize = 0xf0;
const COUNT: usize = 0x84;
const CAMERAS: usize = 0x88;
const LIST_SLOTS: u32 = 4;
const FIRST_PERSON_CAMERA: u32 = 0xee38_e8e0;

const TOGGLE: u32 = 0x5596_a781;
const VIEW: [u32; 2] = [0xbd4a_4d8d, 0xb363_75c2];

const STATE: usize = 0x98;
const DISTANCE: usize = 0xac;
const FOURTH: usize = 0xd9;
const FORCED: usize = 0xd0;
const REQUEST: usize = 0xd6;
const PHONE: [usize; 2] = [0xd7, 0xed];
const LATCH: usize = 0xe9;
const REFUSALS: [usize; 2] = [0xd3, 0xde];
const HOLD: usize = 0xe0;
const HOLD_SET: usize = 0x10;
const HOLD_BEHIND: usize = 0x18;

const NORMAL: i32 = 0;
const FIRST_PERSON: i32 = 2;
const PAST_THREE: i32 = 3;

static ENABLED: AtomicBool = AtomicBool::new(true);
/// The toggle hook is ours (else the count in `gameinput::fp_cycle` does the work).
static INSTALLED: AtomicBool = AtomicBool::new(false);

/// Whether the native cycle is in place.
pub fn installed() -> bool {
    INSTALLED.load(Relaxed)
}
static TITLE_PRESSED: AtomicUsize = AtomicUsize::new(0);
static TITLE_NEXT: AtomicUsize = AtomicUsize::new(0);
static TITLE_HELD: AtomicUsize = AtomicUsize::new(0);
static TITLE_FILL: AtomicUsize = AtomicUsize::new(0);

static LAST_STATE: AtomicI64 = AtomicI64::new(i64::MIN);
static STATE_LOGS: AtomicUsize = AtomicUsize::new(0);
static VIEW_LOGS: AtomicUsize = AtomicUsize::new(0);

type PressedFn = unsafe extern "win64" fn(u32, *const usize, u32) -> u8;
type NextFn = unsafe extern "win64" fn(usize, i32) -> i32;
type HeldFn = unsafe extern "win64" fn(usize) -> u8;
type FillFn = unsafe extern "win64" fn(usize);

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Relaxed);
}

#[cfg(any(windows, test))]
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}

/// Passes `rsi` (view context) in `r9` and jumps to `hook`.
fn build_toggle_stub(hook: usize) -> [u8; 15] {
    let mut code = [0u8; 15];
    code[..3].copy_from_slice(&[0x49, 0x89, 0xf1]); // mov r9, rsi
    code[3..5].copy_from_slice(&[0x48, 0xb8]); // mov rax, hook
    code[5..13].copy_from_slice(&(hook as u64).to_le_bytes());
    code[13..].copy_from_slice(&[0xff, 0xe0]); // jmp rax
    code
}

/// Replaces `cmp [rsi+0x98], eax` (with `eax == 0`): sets ZF for both `NORMAL` (0) and `FIRST_PERSON` (2).
fn build_list_stub() -> [u8; 11] {
    let mut code = [0u8; 11];
    code[..2].copy_from_slice(&[0xf7, 0x86]); // test dword [rsi+STATE], !FIRST_PERSON
    code[2..6].copy_from_slice(&(STATE as u32).to_le_bytes());
    code[6..10].copy_from_slice(&(!(FIRST_PERSON as u32)).to_le_bytes());
    code[10] = 0xc3; // ret
    code
}

/// Plain `mov rax, hook; jmp rax` trampoline for a 5-byte `call` detour.
fn build_jmp_stub(hook: usize) -> [u8; 12] {
    let mut code = [0u8; 12];
    code[..2].copy_from_slice(&[0x48, 0xb8]); // mov rax, hook
    code[2..10].copy_from_slice(&(hook as u64).to_le_bytes());
    code[10..].copy_from_slice(&[0xff, 0xe0]); // jmp rax
    code
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Seen {
    state: i32,
    distance: i32,
    fourth: bool,
    forced: bool,
    phone: bool,
    latched: bool,
    held: bool,
    refused: bool,
}

fn should_toggle(
    enabled: bool,
    seen: Seen,
    flag: impl FnOnce() -> bool,
    next: impl FnOnce() -> i32,
) -> bool {
    if seen.phone || seen.latched {
        return false;
    }
    match seen.state {
        // Always allow leaving first person even if `first_person = false` was toggled mid-session
        // or a view-hold flag is set.
        FIRST_PERSON => true,
        NORMAL => {
            if !enabled || seen.held || seen.forced || flag() {
                return false;
            }
            !seen.fourth && (0..PAST_THREE).contains(&seen.distance) && next() >= PAST_THREE
        }
        _ => false,
    }
}

fn with_first_person(
    enabled: bool,
    seen: Seen,
    count: u32,
    shown: u32,
    flag: impl FnOnce() -> bool,
) -> Option<(u32, u32)> {
    if count == 0 || count >= LIST_SLOTS || seen.phone {
        return None;
    }
    match seen.state {
        FIRST_PERSON => Some((count + 1, count)),
        NORMAL if enabled && !seen.refused && !seen.held && !seen.forced && !flag() => {
            Some((count + 1, shown))
        }
        _ => None,
    }
}

#[cfg(windows)]
unsafe fn read_seen(context: usize) -> Seen {
    let read_i32 = |at: usize| unsafe { std::ptr::read_unaligned((context + at) as *const i32) };
    let read_u8 = |at: usize| unsafe { std::ptr::read((context + at) as *const u8) } != 0;
    let held_addr = TITLE_HELD.load(Relaxed);
    let check = if held_addr != 0 {
        let held_fn: HeldFn = unsafe { std::mem::transmute(held_addr) };
        unsafe { held_fn(context) != 0 }
    } else {
        false
    };
    Seen {
        state: read_i32(STATE),
        distance: read_i32(DISTANCE),
        fourth: read_u8(FOURTH),
        forced: read_u8(FORCED),
        phone: read_u8(REQUEST) || PHONE.iter().any(|&at| read_u8(at)),
        latched: read_u8(LATCH),
        held: check || read_u8(HOLD),
        refused: REFUSALS.iter().any(|&at| read_u8(at)),
    }
}

#[cfg(windows)]
unsafe fn read_flag_behind(context: usize) -> bool {
    let read_ptr = |at: usize| unsafe { std::ptr::read_unaligned((context + at) as *const usize) };
    let (set, behind) = (read_ptr(HOLD_SET), read_ptr(HOLD_BEHIND));
    set != 0 && behind != 0 && unsafe { std::ptr::read(behind as *const u8) } != 0
}

#[cfg(windows)]
unsafe extern "win64" fn toggle_pressed(
    count: u32,
    events: *const usize,
    action: u32,
    context: usize,
) -> u8 {
    let state = i64::from(unsafe { std::ptr::read_unaligned((context + STATE) as *const i32) });
    let prev = LAST_STATE.swap(state, Relaxed);
    if prev != state && STATE_LOGS.fetch_add(1, Relaxed) < 16 {
        log(&format!("first-person: state {prev} -> {state}"));
    }

    let title: PressedFn = unsafe { std::mem::transmute(TITLE_PRESSED.load(Relaxed)) };
    let pressed = |a: u32| unsafe { title(count, events, a) } != 0;
    if pressed(action) {
        return 1;
    }
    if action != TOGGLE || !VIEW.iter().any(|&v| pressed(v)) {
        return 0;
    }

    let seen = unsafe { read_seen(context) };
    let enabled = ENABLED.load(Relaxed);
    let next_fn: NextFn = unsafe { std::mem::transmute(TITLE_NEXT.load(Relaxed)) };
    let out = should_toggle(
        enabled,
        seen,
        || unsafe { read_flag_behind(context) },
        || unsafe { next_fn(context, seen.distance) },
    );
    if VIEW_LOGS.fetch_add(1, Relaxed) < 12 {
        log(&format!(
            "first-person: View pressed state={} dist={} phone={} latched={} forced={} held={} enabled={} -> toggle={}",
            seen.state,
            seen.distance,
            seen.phone,
            seen.latched,
            seen.forced,
            seen.held,
            enabled,
            out
        ));
    }
    u8::from(out)
}

#[cfg(windows)]
unsafe extern "win64" fn fill_list(context: usize) {
    let fill: FillFn = unsafe { std::mem::transmute(TITLE_FILL.load(Relaxed)) };
    unsafe { fill(context) };
    let seen = unsafe { read_seen(context) };
    let field = |at: usize| (context + at) as *mut u32;
    unsafe {
        let count = std::ptr::read_unaligned(field(COUNT));
        let shown = std::ptr::read_unaligned(field(SHOWN));
        if let Some((now, lit)) =
            with_first_person(ENABLED.load(Relaxed), seen, count, shown, || {
                read_flag_behind(context)
            })
        {
            std::ptr::write_unaligned(field(CAMERAS + 4 * count as usize), FIRST_PERSON_CAMERA);
            std::ptr::write_unaligned(field(SHOWN), lit);
            std::ptr::write_unaligned(field(COUNT), now);
        }
    }
}

#[cfg(windows)]
unsafe fn patch_call_stub(site: usize, patch_len: usize, stub: &[u8]) -> Result<(), &'static str> {
    let Some(stub_ptr) = (unsafe { alloc_near(site, stub.len()) }) else {
        return Err("alloc_near failed");
    };
    let stub_addr = stub_ptr as usize;
    let Ok(rel32) = i32::try_from(stub_addr as i64 - (site + 5) as i64) else {
        return Err("stub out of rel32 range");
    };
    unsafe {
        std::ptr::copy_nonoverlapping(stub.as_ptr(), stub_ptr, stub.len());
        if !seal_near_rx(stub_ptr, stub.len()) {
            return Err("VirtualProtect RX failed on stub");
        }

        let Some(old_prot) = make_rwx(site, patch_len) else {
            return Err("VirtualProtect RWX failed");
        };
        let dst = std::slice::from_raw_parts_mut(site as *mut u8, patch_len);
        dst[0] = 0xE8;
        dst[1..5].copy_from_slice(&rel32.to_le_bytes());
        for b in &mut dst[5..] {
            *b = 0x90;
        }
        restore_protect(site, patch_len, old_prot);
        flush_icache(site, patch_len);
    }
    Ok(())
}

#[cfg(windows)]
fn install_camera_menu(base: usize) {
    let Some(list_head) = read_mem::<[u8; LIST_HEAD.len()]>(base + LIST) else {
        log("first-person: unreadable camera menu fill (+0xae2580); skipped");
        return;
    };

    let test_site = base + LIST + LIST_TEST;
    let test_already_patched = list_head[..LIST_TEST] == LIST_HEAD[..LIST_TEST]
        && list_head[LIST_TEST] == 0xE8
        && list_head[LIST_TEST..LIST_TEST + LIST_TEST_LEN]
            != LIST_HEAD[LIST_TEST..LIST_TEST + LIST_TEST_LEN];

    let menu_unblocked = if test_already_patched {
        log("first-person: camera menu state test (+0xae25b4) already patched");
        true
    } else if list_head == LIST_HEAD {
        match unsafe { patch_call_stub(test_site, LIST_TEST_LEN, &build_list_stub()) } {
            Ok(()) => {
                log(
                    "first-person: patched camera menu (+0xae25b4) so CAMERA stays usable in FP",
                );
                true
            }
            Err(e) => {
                log(&format!(
                    "first-person: camera menu patch (+0xae25b4) failed: {e}"
                ));
                false
            }
        }
    } else {
        log("first-person: camera menu fill (+0xae2580) bytes differ; skipped");
        false
    };

    if !menu_unblocked {
        return;
    }

    let Some(list_call) = read_mem::<[u8; LIST_CALL_BYTES.len()]>(base + LIST_CALL) else {
        return;
    };
    if list_call == LIST_CALL_BYTES {
        TITLE_FILL.store(base + LIST, Relaxed);
        let call_site = base + LIST_CALL + LIST_CALL_AT;
        let stub = build_jmp_stub(fill_list as *const () as usize);
        match unsafe { patch_call_stub(call_site, 5, &stub) } {
            Ok(()) => {
                log(
                    "first-person: hooked camera menu list fill (+0x422446f) for 4th FP entry",
                );
            }
            Err(e) => {
                log(&format!(
                    "first-person: camera menu list hook (+0x422446f) failed: {e}"
                ));
            }
        }
    }
}

/// Installs the First Person 4th View step hook (`+0x42242de`) and Camera Menu patches
/// (`+0xae25b4`, `+0x422446f`). Returns `true` if `+0x42242de` was patched by us.
#[cfg(windows)]
pub fn install(base: usize) -> bool {
    if let Some(held_head) = read_mem::<[u8; 8]>(base + HELD)
        && held_head == HELD_HEAD
    {
        TITLE_HELD.store(base + HELD, Relaxed);
    }

    let Some(update_bytes) = read_mem::<[u8; UPDATE_LEN]>(base + UPDATE) else {
        log("first-person: unreadable view update; skipped");
        return false;
    };
    let Some(window_bytes) = read_mem::<[u8; WINDOW_BYTES.len()]>(base + WINDOW) else {
        log("first-person: unreadable call window; skipped");
        return false;
    };

    if window_bytes[..CALL] == WINDOW_BYTES[..CALL]
        && window_bytes[CALL] == 0xE8
        && window_bytes[CALL..] != WINDOW_BYTES[CALL..]
    {
        log(
            "first-person: +0x42242de already patched (launcher FP active?); skipping toggle hook",
        );
        // Still patch camera menu if the launcher didn't, so CAMERA isn't greyed out in FP.
        install_camera_menu(base);
        return false;
    }

    if fnv1a(&update_bytes) != UPDATE_HASH || window_bytes != WINDOW_BYTES {
        log("first-person: bytes at +0x42242de differ (different build?); skipped");
        return false;
    }

    let Some(pressed_head) = read_mem::<[u8; 8]>(base + PRESSED) else {
        log("first-person: unreadable +0x14c9a0; skipped");
        return false;
    };
    let Some(next_head) = read_mem::<[u8; 8]>(base + NEXT) else {
        log("first-person: unreadable +0x4224870; skipped");
        return false;
    };
    if pressed_head != PRESSED_HEAD || next_head != NEXT_HEAD {
        log("first-person: helper prologues differ; skipped");
        return false;
    }

    TITLE_PRESSED.store(base + PRESSED, Relaxed);
    TITLE_NEXT.store(base + NEXT, Relaxed);

    let site = base + WINDOW + CALL;
    let stub = build_toggle_stub(toggle_pressed as *const () as usize);
    if let Err(e) = unsafe { patch_call_stub(site, 5, &stub) } {
        log(&format!(
            "first-person: toggle hook failed at +0x42242de: {e}"
        ));
        return false;
    }

    INSTALLED.store(true, Relaxed);
    log("first-person: hooked View 4th step at +0x42242de");
    install_camera_menu(base);
    true
}

// Helpers (Villain-FPS `src/win/ffi.rs`, `src/win/hook.rs`, `src/lib.rs`), for this module.

fn log(line: &str) {
    tracing::info!("{line}");
}

/// The title's image is mapped and readable when [`install`] runs.
fn read_mem<T: Copy>(addr: usize) -> Option<T> {
    (addr != 0).then(|| unsafe { std::ptr::read_unaligned(addr as *const T) })
}

#[cfg(windows)]
unsafe fn make_rwx(addr: usize, len: usize) -> Option<u32> {
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
    let mut old = 0u32;
    (unsafe { VirtualProtect(addr as *const _, len, PAGE_EXECUTE_READWRITE, &mut old) } != 0).then_some(old)
}

#[cfg(windows)]
unsafe fn restore_protect(addr: usize, len: usize, old: u32) {
    use windows_sys::Win32::System::Memory::VirtualProtect;
    let mut dummy = 0u32;
    unsafe { VirtualProtect(addr as *const _, len, old, &mut dummy) };
}

#[cfg(windows)]
unsafe fn flush_icache(addr: usize, len: usize) {
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    unsafe { FlushInstructionCache(GetCurrentProcess(), addr as *const _, len) };
}

/// A read-write page within rel32 reach of `target` (1.75 GiB either side).
#[cfg(windows)]
unsafe fn alloc_near(target: usize, len: usize) -> Option<*mut u8> {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_FREE, MEM_RESERVE, MEMORY_BASIC_INFORMATION, PAGE_READWRITE, VirtualAlloc, VirtualQuery,
    };
    const GRAIN: usize = 0x1_0000;
    const REACH: usize = 0x7000_0000;
    if len == 0 || len > 0x1000 {
        return None;
    }
    let (low, high) = (target.saturating_sub(REACH).max(GRAIN), target.saturating_add(REACH));
    let try_at = |at: usize| -> Option<*mut u8> {
        let p = unsafe { VirtualAlloc(at as *const _, 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) };
        (!p.is_null()).then_some(p.cast())
    };
    let query = |at: usize| -> Option<MEMORY_BASIC_INFORMATION> {
        let mut m: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let got = unsafe { VirtualQuery(at as *const _, &mut m, size_of::<MEMORY_BASIC_INFORMATION>()) };
        (got != 0 && m.RegionSize != 0).then_some(m)
    };
    // Upward from the target.
    let mut at = target.saturating_add(GRAIN) & !(GRAIN - 1);
    while at < high {
        let m = query(at)?;
        let end = (m.BaseAddress as usize).saturating_add(m.RegionSize);
        if m.State == MEM_FREE {
            let cand = at.saturating_add(GRAIN - 1) & !(GRAIN - 1);
            if cand < high && cand + GRAIN <= end && let Some(p) = try_at(cand) {
                return Some(p);
            }
        }
        if end <= at {
            break;
        }
        at = end;
    }
    // Downward.
    let mut at = target.saturating_sub(GRAIN) & !(GRAIN - 1);
    while at >= low {
        let m = query(at)?;
        let start = m.BaseAddress as usize;
        if m.State == MEM_FREE {
            let cand = at & !(GRAIN - 1);
            if cand >= start && cand >= low && cand + GRAIN <= start + m.RegionSize && let Some(p) = try_at(cand) {
                return Some(p);
            }
        }
        if start < GRAIN || start <= low {
            break;
        }
        at = start - GRAIN;
    }
    None
}

/// A page from [`alloc_near`] made execute-read, and the instruction cache flushed.
#[cfg(windows)]
unsafe fn seal_near_rx(ptr: *mut u8, len: usize) -> bool {
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READ, VirtualProtect};
    let mut old = 0u32;
    let ok = unsafe { VirtualProtect(ptr.cast(), len, PAGE_EXECUTE_READ, &mut old) } != 0;
    if ok {
        unsafe { flush_icache(ptr as usize, len) };
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_seen(state: i32) -> Seen {
        Seen {
            state,
            distance: 2,
            fourth: false,
            forced: false,
            phone: false,
            latched: false,
            held: false,
            refused: false,
        }
    }

    #[test]
    fn leaves_first_person_even_when_disabled_or_held() {
        let mut s = base_seen(FIRST_PERSON);
        s.forced = true;
        s.held = true;
        assert!(should_toggle(false, s, || true, || 0));
        assert!(should_toggle(true, s, || true, || 0));
    }

    #[test]
    fn blocks_entering_first_person_when_disabled_or_held() {
        let s = base_seen(NORMAL);
        assert!(should_toggle(true, s, || false, || 3));
        assert!(!should_toggle(false, s, || false, || 3));
        assert!(!should_toggle(true, s, || true, || 3));

        let mut forced = s;
        forced.forced = true;
        assert!(!should_toggle(true, forced, || false, || 3));
    }

    #[test]
    fn camera_menu_lists_fp_and_allows_leaving_when_disabled() {
        let fp = base_seen(FIRST_PERSON);
        assert_eq!(with_first_person(false, fp, 3, 0, || true), Some((4, 3)));
        assert_eq!(with_first_person(true, fp, 3, 0, || false), Some((4, 3)));

        let norm = base_seen(NORMAL);
        assert_eq!(with_first_person(true, norm, 3, 1, || false), Some((4, 1)));
        assert_eq!(with_first_person(false, norm, 3, 1, || false), None);
        assert_eq!(with_first_person(true, norm, 4, 1, || false), None);
    }

    #[test]
    fn stubs_have_expected_opcodes() {
        let ls = build_list_stub();
        assert_eq!(
            ls,
            [
                0xf7, 0x86, 0x98, 0x00, 0x00, 0x00, 0xfd, 0xff, 0xff, 0xff, 0xc3
            ]
        );
        let ts = build_toggle_stub(0x1122_3344_5566_7788);
        assert_eq!(&ts[..5], &[0x49, 0x89, 0xf1, 0x48, 0xb8]);
        assert_eq!(&ts[13..], &[0xff, 0xe0]);
        let js = build_jmp_stub(0x1122_3344_5566_7788);
        assert_eq!(&js[..2], &[0x48, 0xb8]);
        assert_eq!(&js[10..], &[0xff, 0xe0]);
    }
}
