//! The first-person view in a vehicle darkens a little as the speed rises (the settings'
//! `vehicle_exposure`): the cabin fills more of the picture, the title's auto-exposure
//! brightens for it, and the windscreen washes out. Each frame, once the title has filled
//! its post-processing exposure parameters (the call at `+0x162f0bd` to `+0xe82170`), their
//! exposure compensation (`[rsi+0x188]`) gets an offset: none at rest, the option's value
//! (in EV) from about 180 km/h, eased in between from about 43 km/h. Only in a vehicle, in
//! the first-person view. Build 1.0.2.1 only.
//!
//! From Villain-FPS v1.2.16 (Villain-GH/Villain-FPS, GPL-3.0-or-later, `src/exposure.rs`).

use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use larp_loader::callhook::{self, Regs};

const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const POSTFX_CALL: usize = 0x0162_f0bd;
const POSTFX_BUILD: usize = 0x00e8_2170;
const EV_COMP_AT: usize = 0x188;
/// The player is aboard a vehicle (a byte) and its speed (m/s), in the title's data.
const ABOARD: usize = 0x856_87f7;
const SPEED: usize = 0x9e2_a960;
const SPEED_START_MPS: f32 = 12.0;
const SPEED_FULL_MPS: f32 = 50.0;

static BASE: AtomicUsize = AtomicUsize::new(0);
static AFTER: AtomicUsize = AtomicUsize::new(0);
/// The option's value in EV (0 off).
static EV: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static CALLS: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
}

/// The option's value (`crate::settings`), in EV; 0 or none switches it off.
pub fn set(ev: f32) {
    let ev = if ev.is_finite() { ev.clamp(-4.0, 0.0) } else { 0.0 };
    EV.store(ev.to_bits(), Ordering::Relaxed);
}

fn delta_ev(ev: f32, speed_mps: f32) -> f32 {
    let speed = if speed_mps.is_finite() && speed_mps > 0.0 { speed_mps } else { 0.0 };
    let t = ((speed - SPEED_START_MPS) / (SPEED_FULL_MPS - SPEED_START_MPS)).clamp(0.0, 1.0);
    ev * t * t * (3.0 - 2.0 * t)
}

/// Before the title fills its parameters: the return taken when there is work to do.
unsafe extern "C" fn before(regs: *mut Regs) {
    let base = BASE.load(Ordering::Relaxed);
    if base == 0 || f32::from_bits(EV.load(Ordering::Relaxed)) == 0.0 || !crate::firstperson::in_first_person() {
        return;
    }
    // SAFETY: a byte of the title's data, mapped for the run.
    if unsafe { ((base + ABOARD) as *const u8).read_volatile() } == 0 {
        return;
    }
    // SAFETY: `callhook`'s saved registers and stack return slot.
    let regs = unsafe { &mut *regs };
    CALLS.with(|c| c.borrow_mut().push(regs.ret));
    regs.ret = AFTER.load(Ordering::Relaxed) as u64;
}

/// The title's function returned: `rsi` (kept by it) still points at its parameters.
#[unsafe(naked)]
unsafe extern "C" fn returned(_rax: u64, _slot: *mut u64) {
    core::arch::naked_asm!("mov r8, rsi", "jmp {real}", real = sym returned_with);
}

unsafe extern "C" fn returned_with(_rax: u64, slot: *mut u64, rsi: u64) {
    let Some(ret) = CALLS.with(|c| c.borrow_mut().pop()) else {
        crate::hook_return_lost("the vehicle exposure hook (vehicle_exposure)");
    };
    // SAFETY: `after_code`'s return-address slot on the stack.
    unsafe { *slot = ret };
    let base = BASE.load(Ordering::Relaxed);
    let pfx = rsi as usize;
    if base == 0 || pfx < 0x10000 {
        return;
    }
    // SAFETY: a float of the title's data, mapped for the run.
    let speed = unsafe { ((base + SPEED) as *const f32).read_volatile() };
    let delta = delta_ev(f32::from_bits(EV.load(Ordering::Relaxed)), speed);
    if delta.abs() < 1e-4 {
        return;
    }
    let at = (pfx + EV_COMP_AT) as *mut f32;
    // SAFETY: the title's post-processing parameters just filled, at `rsi`.
    unsafe {
        let now = at.read_unaligned();
        if now.is_finite() {
            at.write_unaligned(now + delta);
        }
    }
}

/// Places the hook on build 1.0.2.1 (`hash`, the image's).
///
/// # Safety
/// `base` is the mapped title image and no title thread runs yet.
pub unsafe fn install(hash: &str, base: usize) {
    if hash != BUILD {
        return;
    }
    let stub = match callhook::after_stub(returned) {
        Ok(stub) => stub,
        Err(e) => {
            tracing::warn!(error = %e, "vehicle exposure: no stub");
            return;
        }
    };
    AFTER.store(stub, Ordering::Relaxed);
    BASE.store(base, Ordering::Release);
    // SAFETY: the caller's promise; `redirect_call` checks the call's bytes.
    match unsafe { callhook::redirect_call(base + POSTFX_CALL, base + POSTFX_BUILD, before) } {
        Ok(()) => tracing::info!("vehicle exposure: hook placed (post-processing parameters)"),
        Err(e) => {
            BASE.store(0, Ordering::Release);
            tracing::warn!(error = %e, "vehicle exposure: hook not placed");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::delta_ev;

    #[test]
    fn eases_in_with_speed() {
        assert_eq!(delta_ev(-1.5, 0.0), 0.0);
        assert_eq!(delta_ev(-1.5, 12.0), 0.0);
        assert!((delta_ev(-1.5, 50.0) + 1.5).abs() < 1e-6);
        assert!((delta_ev(-1.5, 80.0) + 1.5).abs() < 1e-6);
        let mid = delta_ev(-1.5, 31.0);
        assert!(mid < 0.0 && mid > -1.5);
        assert_eq!(delta_ev(-1.5, f32::NAN), 0.0);
    }
}
