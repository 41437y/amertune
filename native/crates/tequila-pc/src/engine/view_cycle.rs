//! The first-person view as the 4th step of the title's camera cycle (the setting `first_person_cycle`): View cycles 0 -> 1 -> 2 -> first person -> 0
//! through the title's own view state, and its camera menu lists it as `4` and stays usable in first person.
//!
//! From amertune's classic version (`larp-hle` `fp_view.rs`), which has it from Villain-FPS v1.2.16 (Villain-GH/Villain-FPS, GPL-3.0-or-later,
//! `src/win/first_person.rs`), itself after PengVIn's `first_person.rs`. Everything goes in before the title runs, so its code is changed the way
//! the engine's other changes are.
//!
//! - `+0x42242de`: the call that asks whether the view was switched (`+0x14c9a0`), so that View enters and leaves first person. Leaving it stays
//!   possible when the option goes off meanwhile.
//! - `+0xae25b4`: the camera menu's test of the view's state (`cmp [rsi+0x98], eax` -> `test dword [rsi+0x98], !2`), so that the menu is there in
//!   first person instead of greyed out.
//! - `+0x422446f`: the menu's list gets a 4th entry.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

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
static TITLE_PRESSED: AtomicUsize = AtomicUsize::new(0);
static TITLE_NEXT: AtomicUsize = AtomicUsize::new(0);
static TITLE_HELD: AtomicUsize = AtomicUsize::new(0);
static TITLE_FILL: AtomicUsize = AtomicUsize::new(0);


type PressedFn = unsafe extern "win64" fn(u32, *const usize, u32) -> u8;
type NextFn = unsafe extern "win64" fn(usize, i32) -> i32;
type HeldFn = unsafe extern "win64" fn(usize) -> u8;
type FillFn = unsafe extern "win64" fn(usize);

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Relaxed);
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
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

unsafe fn read_flag_behind(context: usize) -> bool {
    let read_ptr = |at: usize| unsafe { std::ptr::read_unaligned((context + at) as *const usize) };
    let (set, behind) = (read_ptr(HOLD_SET), read_ptr(HOLD_BEHIND));
    set != 0 && behind != 0 && unsafe { std::ptr::read(behind as *const u8) } != 0
}

/// The title's call names three arguments; the fourth is its view, which it has in `rsi`.
#[unsafe(naked)]
extern "win64" fn toggle_entry() {
    core::arch::naked_asm!("mov r9, rsi", "jmp {pressed}", pressed = sym toggle_pressed)
}

unsafe extern "win64" fn toggle_pressed(
    count: u32,
    events: *const usize,
    action: u32,
    context: usize,
) -> u8 {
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
    let out = should_toggle(enabled, seen, || unsafe { read_flag_behind(context) }, || unsafe { next_fn(context, seen.distance) });
    tracing::debug!(?seen, enabled, out, "first-person view: the camera button");
    u8::from(out)
}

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

/// # Safety
/// See [`super::install`].
pub(super) unsafe fn install(base: usize) -> Result<(), String> {
    const WHAT: &str = "first person in the camera cycle";
    // SAFETY: the mapped program, by contract.
    let bytes = |rva: usize, len: usize| unsafe { std::slice::from_raw_parts((base + rva) as *const u8, len) };
    let same = |rva: usize, known: &[u8]| {
        if bytes(rva, known.len()) == known { Ok(()) } else { Err(format!("the engine: {WHAT}: other code at +{rva:#x}")) }
    };
    if fnv1a(bytes(UPDATE, UPDATE_LEN)) != UPDATE_HASH {
        return Err(format!("the engine: {WHAT}: other code at +{UPDATE:#x}"));
    }
    same(WINDOW, &WINDOW_BYTES)?;
    same(PRESSED, &PRESSED_HEAD)?;
    same(NEXT, &NEXT_HEAD)?;
    same(HELD, &HELD_HEAD)?;
    same(LIST, &LIST_HEAD)?;
    same(LIST_CALL, &LIST_CALL_BYTES)?;
    TITLE_PRESSED.store(base + PRESSED, Relaxed);
    TITLE_NEXT.store(base + NEXT, Relaxed);
    TITLE_HELD.store(base + HELD, Relaxed);
    TITLE_FILL.store(base + LIST, Relaxed);
    let call = |code: &[u8]| <[u8; 5]>::try_from(code).expect("a call has five bytes");
    // SAFETY: by contract; the bytes are compared, and what comes in their place takes what they gave.
    unsafe {
        larp_loader::call_site(base + WINDOW + CALL, &call(&WINDOW_BYTES[CALL..]), toggle_entry as *const () as usize)
            .and_then(|()| larp_loader::call_stub(base + LIST + LIST_TEST, &LIST_HEAD[LIST_TEST..LIST_TEST + LIST_TEST_LEN], &build_list_stub()))
            .and_then(|()| larp_loader::call_site(base + LIST_CALL + LIST_CALL_AT, &call(&LIST_CALL_BYTES[LIST_CALL_AT..]), fill_list as *const () as usize))
    }
    .map_err(|e| format!("the engine: {WHAT}: {e}"))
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
    }

    /// The code the changes are for is this program's, and the title's own functions answer through ours.
    #[test]
    fn a_press_of_the_button_goes_through_the_title() {
        extern "win64" fn pressed(_: u32, _: *const usize, action: u32) -> u8 {
            u8::from(action == VIEW[0])
        }
        extern "win64" fn next(_: usize, camera: i32) -> i32 {
            camera + 1
        }
        extern "win64" fn held(_: usize) -> u8 {
            0
        }
        TITLE_PRESSED.store(pressed as *const () as usize, Relaxed);
        TITLE_NEXT.store(next as *const () as usize, Relaxed);
        TITLE_HELD.store(held as *const () as usize, Relaxed);
        let mut view = [0u32; 0x40];
        // The title's cameras 0 and 1 go on to its next one; after its third comes first person, and out of it again.
        for (state, camera, toggles) in [(0, 0, 0), (0, 1, 0), (0, 2, 1), (2, 2, 1)] {
            (view[STATE / 4], view[DISTANCE / 4]) = (state, camera);
            // SAFETY: a view of the test's, with all that is read of it.
            assert_eq!(unsafe { toggle_pressed(0, std::ptr::null(), TOGGLE, view.as_ptr() as usize) }, toggles, "{state} {camera}");
        }
    }
}
