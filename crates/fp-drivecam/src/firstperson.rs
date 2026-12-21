// Copyright (c) 2026 reqlay
// SPDX-License-Identifier: MIT

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread::LocalKey;
use std::time::Instant;

use crate::game::{self, ptr_ok};
use crate::hook::{self, Regs};
use crate::probe::read;

const VIEW_STATE_PRE_TOGGLE_SITE: usize = 0x0422_42ba;
const VIEW_STATE_PRE_TOGGLE_FN: usize = 0x020b_9640;
const REGISTER_PROMPT_SITE: usize = 0x0422_426f;
const REGISTER_PROMPT_FN: usize = 0x0041_7e80;
const NATIVE_PROMPT_REFUSAL_AT: usize = 0x036c_a407;
const NATIVE_PROMPT_REFUSE: [u8; 5] = [0xb8, 0x98, 0x01, 0x00, 0x00];
const NATIVE_PROMPT_ALLOW: [u8; 5] = [0xb8, 0x01, 0x00, 0x00, 0x00];
const POSTFX_START_SITE: usize = 0x0423_8a7d;
const POSTFX_START_FN: usize = 0x00b2_cb00;
const FINALIZE_FN: usize = 0x0420_c260;
// push rsi; push rbx; sub rsp, 0x98
const FINALIZE_ENTRY: [u8; 9] = [0x56, 0x53, 0x48, 0x81, 0xec, 0x98, 0x00, 0x00, 0x00];
const ORIENT_APPLY_SITE: usize = 0x0420_a32c;
const ORIENT_APPLY_FN: usize = 0x008f_36c0;
const TC_SET_SITE: usize = 0x03c1_6553;
const TC_SET_FN: usize = 0x03c2_3680;
const TC_CLEAR_SITE: usize = 0x03c0_670a;
const TC_CLEAR_FN: usize = 0x03c3_5f40;
const TC_SCRIPT_STATE: usize = 0x0ab4_bb04;
const EXPOSURE_RESET_FRAMES: usize = 0x0765_9800;
const SET_VIEW_MODE_FN: usize = 0x0571_1080;
const GET_PREF_DIST_FN: usize = 0x006d_e5d0;
const APPLY_DIST_MODE_FN: usize = 0x0571_0fc0;
const UPDATE_PRESETS_FN: usize = 0x0422_4500;

const VS_SUPPRESS_OWNER_AT: usize = 0x30;
const VS_SUPPRESS_FLAG_PTR_AT: usize = 0x38;
const VS_MODE_AT: usize = game::VIEW_STATE_MODE_AT;
const VS_OVERRIDE_TARGET_AT: usize = 0xa8;
const VS_SUPPRESS_FRAME_AT: usize = 0xd3;
const VS_SUSPENDED_FP_AT: usize = 0xd4;
const VS_OVERRIDE_ACTIVE_AT: usize = 0xd6;
const VS_PREF_TP_AT: usize = 0xd8;
const VS_PED_FORBIDS_FP_AT: usize = 0xde;
const VS_USER_TOGGLED_AT: usize = 0xdf;
const VS_USE_PREF_DIST_AT: usize = 0xe8;
const VS_DIRECTOR_OVERRIDE_AT: usize = 0xe9;

const GP_ACTIVE_CAM_AT: u64 = 0x238;
const GP_META_AT: u64 = 0x270;
const GP_META_FP_BLINK_AT: u64 = 0x190;
const GP_CUT_PENDING_AT: u64 = 0xb8b;
const GP_FP_ACTIVE_AT: u64 = 0xbec;
const GP_SWITCHED_TO_TP_AT: u64 = 0xbf1;
const GP_SWITCHED_TO_FP_AT: u64 = 0xbf2;

const CAM_POS_AT: usize = game::CAM_POS_AT;
const CAM_FRAME_FLAGS_AT: u64 = 0xc4;
const CAM_CUT_FLAGS: u16 = 0x4c;

const ORIENT_MAX_PITCH_AT: usize = 0x1c24;
const ORIENT_PREV_PITCH_AT: usize = 0x1c44;
const ORIENT_BASE_PITCH_AT: usize = 0x1ca4;
const ORIENT_PITCH_COMP_AT: usize = 0x1cac;

const TC_IDX_AT: usize = 0x00;
const TC_STRENGTH_AT: usize = 0x04;
const TC_TRANS_IDX_AT: usize = 0x08;
const TC_TRANS_STR_AT: usize = 0x0c;
const TC_TRANS_SPEED_AT: usize = 0x10;
const TC_TRANS_OUT_AT: usize = 0x14;

const THIRD_PERSON: u32 = 0;
const FIRST_PERSON: u32 = 2;
const DEFAULT_TP_DIST: u32 = 2;
const NATIVE_FP_PROMPT_HASH: u32 = 0x5596_a781;
const FP_BLINK_LAYER: u32 = 0x11;
const PHONE_TC_HASH: u32 = 0x89fc_4a95;
const PHONE_TC_FADE_IN_SECS: f32 = 0.25;
const PHONE_TC_FADE_OUT_SECS: f32 = 0.20;
const BLINK_FLAG_MAX_AGE_US: u64 = 150_000;
const BLINK_POS_Z_JUMP_MIN_M: f32 = 0.20;
const BLINK_POS_JUMP_MAX_M: f32 = 15.0;
const BLINK_POS_STATIONARY_SPEED_MPS: f32 = 1.0;
const BLINK_POS_GAP_SECS: f32 = 0.25;
const PITCH_RELEASE_JUMP_RAD: f32 = 0.04;
const PITCH_RELEASE_MIN_PREV_RAD: f32 = -0.60;
const PITCH_CLAMP_MIN_RAD: f32 = -0.30;
const PITCH_SMOOTH_TIME_SECS: f32 = 0.18;
const PITCH_RELEASE_MAX_STEP_SECS: f32 = 0.08;
const PITCH_RELEASE_DONE_RAD: f32 = 0.0015;
const PITCH_RELEASE_DONE_VEL: f32 = 0.02;
const PITCH_RELEASE_PIN_TOL_RAD: f32 = 0.008;
const PITCH_RELEASE_GAP_SECS: f32 = 0.25;
const MIN_STEP_SECS: f32 = 0.001;

static ENABLED: AtomicBool = AtomicBool::new(false);
static ON: AtomicBool = AtomicBool::new(false);
static APPLIED: AtomicBool = AtomicBool::new(false);
static INSTALLED: AtomicBool = AtomicBool::new(false);
static BASE: AtomicUsize = AtomicUsize::new(0);
static VS_STUB: AtomicUsize = AtomicUsize::new(0);
static FINALIZE_STUB: AtomicUsize = AtomicUsize::new(0);
static TC_SET_STUB: AtomicUsize = AtomicUsize::new(0);
static TC_CLEAR_STUB: AtomicUsize = AtomicUsize::new(0);
static PHONE_TC_IDX: AtomicI32 = AtomicI32::new(-1);
static BLINK_SUPPRESSED_US: AtomicU64 = AtomicU64::new(0);
static BLINK_EPOCH: OnceLock<Instant> = OnceLock::new();
static BLINK_POS_GUARD: Mutex<BlinkPosGuard> = Mutex::new(BlinkPosGuard::IDLE);
static PITCH_RELEASE: Mutex<PitchCeilingRelease> = Mutex::new(PitchCeilingRelease::IDLE);

thread_local! {
    static VS_CALLS: RefCell<Vec<(u64, u64)>> = const { RefCell::new(Vec::new()) };
    static FINALIZE_CALLS: RefCell<Vec<(u64, u64)>> = const { RefCell::new(Vec::new()) };
    static TC_SET_CALLS: RefCell<Vec<(u64, f32, i32)>> = const { RefCell::new(Vec::new()) };
    static TC_CLEAR_CALLS: RefCell<Vec<TcClearCall>> = const { RefCell::new(Vec::new()) };
}

type TcClearCall = (u64, i32, f32, f32, i32);

pub fn set_enabled(base: usize, on: bool) {
    if on && !INSTALLED.swap(true, Ordering::AcqRel) {
        unsafe { install(base) };
    }
    if ENABLED.swap(on, Ordering::AcqRel) == on {
        return;
    }
    if !on {
        ON.store(false, Ordering::Release);
    }
    let at = base + NATIVE_PROMPT_REFUSAL_AT;
    let res = unsafe {
        if on {
            hook::patch_bytes(at, &NATIVE_PROMPT_REFUSE, &NATIVE_PROMPT_ALLOW)
        } else {
            hook::patch_bytes(at, &NATIVE_PROMPT_ALLOW, &NATIVE_PROMPT_REFUSE)
        }
    };
    if let Err(e) = res {
        crate::log_line(&format!("fp-drivecam: native 1P prompt unlock failed: {e}"));
    }
}

unsafe fn install(base: usize) {
    BASE.store(base, Ordering::Release);
    let log = |what: &str, res: Result<(), String>| match res {
        Ok(()) => crate::log_line(&format!("fp-drivecam: first person: {what} hooked")),
        Err(e) => crate::log_line(&format!("fp-drivecam: first person: {what} hook failed: {e}")),
    };
    let stub = |cb: hook::ReturnCallback| hook::return_stub(cb).unwrap_or(0);
    VS_STUB.store(stub(on_view_state_returned), Ordering::Release);
    FINALIZE_STUB.store(stub(on_finalize_returned), Ordering::Release);
    TC_SET_STUB.store(stub(on_tc_set_returned), Ordering::Release);
    TC_CLEAR_STUB.store(stub(on_tc_clear_returned), Ordering::Release);
    unsafe {
        let res = if VS_STUB.load(Ordering::Acquire) == 0 {
            Err("no return stub".to_owned())
        } else {
            hook::install_regs_call_hook(
                base + VIEW_STATE_PRE_TOGGLE_SITE,
                base + VIEW_STATE_PRE_TOGGLE_FN,
                on_view_state_pre_toggle,
            )
        };
        let failed = res.is_err();
        log("view state", res);
        if failed {
            return;
        }
        log(
            "prompt registration",
            hook::install_regs_call_hook(base + REGISTER_PROMPT_SITE, base + REGISTER_PROMPT_FN, on_register_prompt),
        );
        log(
            "transition blink",
            hook::install_regs_call_hook(base + POSTFX_START_SITE, base + POSTFX_START_FN, on_postfx_start),
        );
        log(
            "pitch ceiling",
            hook::install_regs_call_hook(base + ORIENT_APPLY_SITE, base + ORIENT_APPLY_FN, on_orient_apply),
        );
        if TC_SET_STUB.load(Ordering::Acquire) != 0 {
            log("phone grade in", hook::install_regs_call_hook(base + TC_SET_SITE, base + TC_SET_FN, on_tc_set));
        }
        if TC_CLEAR_STUB.load(Ordering::Acquire) != 0 {
            log("phone grade out", hook::install_regs_call_hook(base + TC_CLEAR_SITE, base + TC_CLEAR_FN, on_tc_clear));
        }
        if FINALIZE_STUB.load(Ordering::Acquire) != 0 {
            log("blink position", hook::install_entry_hook(base + FINALIZE_FN, &FINALIZE_ENTRY, on_finalize_entry));
        }
    }
}

fn enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

fn base() -> usize {
    BASE.load(Ordering::Acquire)
}

fn take_return<T: Copy + 'static>(calls: &'static LocalKey<RefCell<Vec<T>>>) -> T {
    calls.with(|c| c.borrow_mut().pop()).unwrap_or_else(|| std::process::abort())
}

unsafe extern "C" fn on_view_state_pre_toggle(regs: *mut Regs) {
    let regs = unsafe { &mut *regs };
    if (!enabled() && !APPLIED.load(Ordering::Acquire)) || !ptr_ok(regs.rcx) {
        return;
    }
    VS_CALLS.with(|c| c.borrow_mut().push((regs.ret, regs.rcx)));
    regs.ret = VS_STUB.load(Ordering::Acquire) as u64;
}

unsafe extern "C" fn on_view_state_returned(_rax: u64, slot: *mut u64) {
    let (ret, vs) = take_return(&VS_CALLS);
    unsafe {
        *slot = ret;
        step_view_state(vs as *mut u8, &TITLE_OPS);
    }
}

struct ViewStateOps {
    set_view_mode: unsafe fn(*mut u8, u32),
    pref_dist: unsafe fn(*mut u8) -> u32,
    apply_dist: unsafe fn(*mut u8, u32, u32),
    update_presets: unsafe fn(*mut u8),
    gameplay_dominant: fn() -> bool,
    prompt_pressed: fn() -> bool,
}

const TITLE_OPS: ViewStateOps = ViewStateOps {
    set_view_mode: |vs, mode| unsafe {
        std::mem::transmute::<usize, extern "C" fn(*mut u8, u32)>(base() + SET_VIEW_MODE_FN)(vs, mode)
    },
    pref_dist: |vs| unsafe { std::mem::transmute::<usize, extern "C" fn(*mut u8) -> u32>(base() + GET_PREF_DIST_FN)(vs) },
    apply_dist: |vs, dist, fallback| unsafe {
        std::mem::transmute::<usize, extern "C" fn(*mut u8, u32, u32)>(base() + APPLY_DIST_MODE_FN)(vs, dist, fallback)
    },
    update_presets: |vs| unsafe { std::mem::transmute::<usize, extern "C" fn(*mut u8)>(base() + UPDATE_PRESETS_FN)(vs) },
    gameplay_dominant: || unsafe { game::gameplay_dominant(base()) },
    prompt_pressed: || enabled() && unsafe { game::prompt_fired(base(), NATIVE_FP_PROMPT_HASH) },
};

unsafe fn step_view_state(vs: *mut u8, ops: &ViewStateOps) {
    unsafe {
        let mode = vs.add(VS_MODE_AT).cast::<u32>().read_unaligned();
        let override_target = vs.add(VS_OVERRIDE_TARGET_AT).cast::<i32>().read_unaligned();
        let suppress_frame = vs.add(VS_SUPPRESS_FRAME_AT).read();
        let suspended_fp = vs.add(VS_SUSPENDED_FP_AT);
        let override_active = vs.add(VS_OVERRIDE_ACTIVE_AT).read();
        let pref_tp = vs.add(VS_PREF_TP_AT);
        let ped_forbids_fp = vs.add(VS_PED_FORBIDS_FP_AT).read();
        let user_toggled = vs.add(VS_USER_TOGGLED_AT);
        let use_pref_dist = vs.add(VS_USE_PREF_DIST_AT).read();
        let director_override = vs.add(VS_DIRECTOR_OVERRIDE_AT).read();
        let ext_suppress = {
            let owner = vs.add(VS_SUPPRESS_OWNER_AT).cast::<u64>().read_unaligned();
            let flag = vs.add(VS_SUPPRESS_FLAG_PTR_AT).cast::<u64>().read_unaligned();
            owner != 0 && flag >= 0x1_0000 && read::<u8>(flag).is_some_and(|b| b != 0)
        };
        let gameplay_dominant = (ops.gameplay_dominant)();

        let blocked_for_entry = suppress_frame != 0
            || ped_forbids_fp != 0
            || (override_active != 0 && override_target == THIRD_PERSON as i32);
        let suppressed = blocked_for_entry || suspended_fp.read() != 0 || director_override != 0 || ext_suppress;

        // The title's own prompt handler right after this applies the switch; only follow it here
        if (ops.prompt_pressed)() {
            if director_override == 0 {
                if mode == THIRD_PERSON {
                    if !blocked_for_entry {
                        ON.store(true, Ordering::Release);
                        APPLIED.store(true, Ordering::Release);
                    }
                } else {
                    ON.store(false, Ordering::Release);
                    APPLIED.store(false, Ordering::Release);
                }
            }
            return;
        }

        if ON.load(Ordering::Acquire) {
            let applied = APPLIED.load(Ordering::Acquire);
            if gameplay_dominant && !suppressed && (!applied || mode == THIRD_PERSON) {
                (ops.set_view_mode)(vs, FIRST_PERSON);
                user_toggled.write(1);
                pref_tp.write(0);
                (ops.update_presets)(vs);
                APPLIED.store(true, Ordering::Release);
            }
            return;
        }

        if !APPLIED.load(Ordering::Acquire) {
            return;
        }
        suspended_fp.write(0);
        if !gameplay_dominant || director_override != 0 {
            return;
        }
        APPLIED.store(false, Ordering::Release);
        (ops.set_view_mode)(vs, THIRD_PERSON);
        if use_pref_dist != 0 {
            let dist = (ops.pref_dist)(vs);
            (ops.apply_dist)(vs, if dist == 0 { DEFAULT_TP_DIST } else { dist }, 1);
        }
        user_toggled.write(1);
        pref_tp.write(1);
        (ops.update_presets)(vs);
    }
}

fn should_inject_native_prompt(mgr: u64, hash: u32, ctx: u64) -> bool {
    ptr_ok(mgr) && ptr_ok(ctx) && hash != NATIVE_FP_PROMPT_HASH
}

unsafe extern "C" fn on_register_prompt(regs: *mut Regs) {
    let r = unsafe { &*regs };
    if !enabled() || !should_inject_native_prompt(r.rcx, r.rdx as u32, r.r8) {
        return;
    }
    unsafe {
        std::mem::transmute::<usize, extern "C" fn(u64, u32, u64) -> u64>(base() + REGISTER_PROMPT_FN)(
            r.rcx,
            NATIVE_FP_PROMPT_HASH,
            r.r8,
        );
    }
}

fn should_suppress_blink(
    layer: u32,
    fx_hash: u32,
    fp_blink_hash: u32,
    gameplay_dominant: bool,
    fp_active: bool,
    switched_to_tp: bool,
    switched_to_fp: bool,
) -> bool {
    layer == FP_BLINK_LAYER
        && fp_blink_hash != 0
        && fx_hash == fp_blink_hash
        && gameplay_dominant
        && fp_active
        && !switched_to_tp
        && !switched_to_fp
}

unsafe extern "C" fn on_postfx_start(regs: *mut Regs) {
    let regs = unsafe { &mut *regs };
    let layer = regs.rdx as u32;
    if !enabled() || layer != FP_BLINK_LAYER {
        return;
    }
    unsafe {
        let gp = game::gameplay_director(base());
        if !ptr_ok(gp) {
            return;
        }
        let Some(blink_hash) = read::<u64>(gp + GP_META_AT)
            .filter(|&m| ptr_ok(m))
            .and_then(|m| read::<u32>(m + GP_META_FP_BLINK_AT))
        else {
            return;
        };
        let flag = |at: u64| read::<u8>(gp + at).is_some_and(|b| b != 0);
        if should_suppress_blink(
            layer,
            regs.rcx as u32,
            blink_hash,
            game::gameplay_dominant(base()),
            flag(GP_FP_ACTIVE_AT),
            flag(GP_SWITCHED_TO_TP_AT),
            flag(GP_SWITCHED_TO_FP_AT),
        ) {
            // POSTFX_START_FN returns at once for hash 0
            regs.rcx = 0;
            BLINK_SUPPRESSED_US.store(blink_now_us(), Ordering::Release);
            clear_cut_flags(0, gp);
        }
    }
}

fn blink_now_us() -> u64 {
    let us = BLINK_EPOCH.get_or_init(Instant::now).elapsed().as_micros();
    u64::try_from(us).unwrap_or(u64::MAX - 1) + 1
}

fn blink_flag_is_fresh(stamped_us: u64, now_us: u64) -> bool {
    stamped_us != 0 && now_us.saturating_sub(stamped_us) <= BLINK_FLAG_MAX_AGE_US
}

unsafe fn clear_cut_flags(cam: u64, gp: u64) {
    unsafe {
        let clear = |c: u64| {
            if ptr_ok(c) {
                let flags = (c + CAM_FRAME_FLAGS_AT) as *mut u16;
                flags.write_unaligned(flags.read_unaligned() & !CAM_CUT_FLAGS);
            }
        };
        if ptr_ok(gp) {
            ((gp + GP_CUT_PENDING_AT) as *mut u8).write(0);
            let active = ((gp + GP_ACTIVE_CAM_AT) as *const u64).read_unaligned();
            if active != cam {
                clear(active);
            }
        }
        clear(cam);
    }
}

unsafe extern "C" fn on_finalize_entry(regs: *mut Regs) {
    let regs = unsafe { &mut *regs };
    if !enabled() || !ptr_ok(regs.rcx) {
        return;
    }
    FINALIZE_CALLS.with(|c| c.borrow_mut().push((regs.ret, regs.rcx)));
    regs.ret = FINALIZE_STUB.load(Ordering::Acquire) as u64;
}

unsafe extern "C" fn on_finalize_returned(_rax: u64, slot: *mut u64) {
    let (ret, cam) = take_return(&FINALIZE_CALLS);
    unsafe {
        *slot = ret;
        let stamped = BLINK_SUPPRESSED_US.swap(0, Ordering::AcqRel);
        let blink_suppressed = blink_flag_is_fresh(stamped, blink_now_us());
        if blink_suppressed {
            // Camera behaviours may have raised the cut again during the finalize
            clear_cut_flags(cam, game::gameplay_director(base()));
        }
        let p = (cam as *mut u8).add(CAM_POS_AT).cast::<f32>();
        let pos = [p.read_unaligned(), p.add(1).read_unaligned(), p.add(2).read_unaligned()];
        if let Ok(mut guard) = BLINK_POS_GUARD.lock()
            && let Some(fixed) = guard.step(cam, Instant::now(), blink_suppressed, pos)
        {
            for (i, v) in fixed.into_iter().enumerate() {
                p.add(i).write_unaligned(v);
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct BlinkPosGuard {
    cam: u64,
    has_p1: bool,
    has_p2: bool,
    p1: [f32; 3],
    p2: [f32; 3],
    prev_dt: f32,
    masked_this_blink: bool,
    clamped_this_frame: bool,
    clamped_pos: [f32; 3],
    last_frame: Option<Instant>,
}

impl BlinkPosGuard {
    const IDLE: Self = Self {
        cam: 0,
        has_p1: false,
        has_p2: false,
        p1: [0.0; 3],
        p2: [0.0; 3],
        prev_dt: 0.0,
        masked_this_blink: false,
        clamped_this_frame: false,
        clamped_pos: [0.0; 3],
        last_frame: None,
    };

    fn step_dt(&mut self, cam: u64, dt_secs: f32, blink_suppressed: bool, pos: [f32; 3]) -> Option<[f32; 3]> {
        if !pos.iter().all(|v| v.is_finite()) {
            *self = Self::IDLE;
            return None;
        }
        if self.cam != cam || !dt_secs.is_finite() || dt_secs > BLINK_POS_GAP_SECS {
            *self = Self { cam, has_p1: true, p1: pos, last_frame: self.last_frame, ..Self::IDLE };
            return None;
        }
        if dt_secs < MIN_STEP_SECS {
            return self.clamped_this_frame.then_some(self.clamped_pos);
        }
        if !blink_suppressed {
            self.masked_this_blink = false;
        }

        let (expected, horiz_speed) = if self.has_p2 && self.prev_dt >= MIN_STEP_SECS {
            let scale = (dt_secs / self.prev_dt).clamp(0.0, 2.0);
            let d = [self.p1[0] - self.p2[0], self.p1[1] - self.p2[1], self.p1[2] - self.p2[2]];
            (
                [self.p1[0] + d[0] * scale, self.p1[1] + d[1] * scale, self.p1[2] + d[2] * scale],
                d[0].hypot(d[1]) / self.prev_dt,
            )
        } else {
            (self.p1, 0.0)
        };

        if blink_suppressed && self.has_p1 && !self.masked_this_blink {
            let dz = pos[2] - expected[2];
            let jump = (pos[0] - expected[0]).hypot(pos[1] - expected[1]).hypot(dz);
            // A vertical gate keeps a moving vehicle's frame-time jitter from pulling X/Y out of the seat
            if dz.abs() > BLINK_POS_Z_JUMP_MIN_M && jump < BLINK_POS_JUMP_MAX_M {
                let masked = if horiz_speed < BLINK_POS_STATIONARY_SPEED_MPS {
                    expected
                } else {
                    [pos[0], pos[1], expected[2]]
                };
                self.p2 = self.p1;
                self.p1 = masked;
                self.has_p2 = true;
                self.prev_dt = dt_secs;
                self.masked_this_blink = true;
                self.clamped_this_frame = true;
                self.clamped_pos = masked;
                return Some(masked);
            }
        }

        self.p2 = self.p1;
        self.p1 = pos;
        self.has_p2 = self.has_p1;
        self.has_p1 = true;
        self.prev_dt = dt_secs;
        self.clamped_this_frame = false;
        None
    }

    fn step(&mut self, cam: u64, now: Instant, blink_suppressed: bool, pos: [f32; 3]) -> Option<[f32; 3]> {
        let dt = self
            .last_frame
            .map_or(f32::INFINITY, |prev| now.saturating_duration_since(prev).as_secs_f32());
        if self.cam != cam || dt >= MIN_STEP_SECS {
            self.last_frame = Some(now);
        }
        self.step_dt(cam, dt, blink_suppressed, pos)
    }
}

fn settled_first_person() -> bool {
    unsafe {
        let b = base();
        if !game::gameplay_dominant(b) {
            return false;
        }
        let gp = game::gameplay_director(b);
        let flag = |at: u64| read::<u8>(gp + at).is_some_and(|v| v != 0);
        flag(GP_FP_ACTIVE_AT) && !flag(GP_SWITCHED_TO_TP_AT) && !flag(GP_SWITCHED_TO_FP_AT)
    }
}

unsafe extern "C" fn on_orient_apply(regs: *mut Regs) {
    let orient = unsafe { (*regs).rcx };
    let Ok(mut state) = PITCH_RELEASE.lock() else {
        return;
    };
    if !enabled() || !ptr_ok(orient) || !settled_first_person() {
        state.reset();
        return;
    }
    unsafe {
        let p = orient as *mut u8;
        let max_pitch = p.add(ORIENT_MAX_PITCH_AT).cast::<f32>();
        let comp = p.add(ORIENT_PITCH_COMP_AT).cast::<f32>();
        let in_vehicle = game::player_seat(base()).is_some_and(|s| s.in_vehicle);
        let (override_max, clear_comp) = state.step(
            orient,
            Instant::now(),
            in_vehicle,
            max_pitch.read_unaligned(),
            p.add(ORIENT_BASE_PITCH_AT).cast::<f32>().read_unaligned(),
            comp.read_unaligned(),
            p.add(ORIENT_PREV_PITCH_AT).cast::<f32>().read_unaligned(),
        );
        if let Some(m) = override_max {
            max_pitch.write_unaligned(m);
        }
        if clear_comp {
            comp.write_unaligned(0.0);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PitchPhase {
    Idle,
    ClampDown,
    ReleaseUp,
}

#[derive(Clone, Copy, Debug)]
struct PitchCeilingRelease {
    cam: u64,
    prev_max_pitch: f32,
    eff_max_pitch: f32,
    vel: f32,
    phase: PitchPhase,
    first_step: bool,
    last_frame: Option<Instant>,
}

impl PitchCeilingRelease {
    const IDLE: Self = Self {
        cam: 0,
        prev_max_pitch: 0.0,
        eff_max_pitch: 0.0,
        vel: 0.0,
        phase: PitchPhase::Idle,
        first_step: false,
        last_frame: None,
    };

    fn reset(&mut self) {
        *self = Self::IDLE;
    }

    fn advance_spring(&mut self, target: f32, dt_secs: f32) -> f32 {
        let dt = dt_secs.min(PITCH_RELEASE_MAX_STEP_SECS);
        let omega = 2.0 / PITCH_SMOOTH_TIME_SECS;
        let delta = self.eff_max_pitch - target;
        let temp = (self.vel + omega * delta) * dt;
        let decay = (-omega * dt).exp();
        self.vel = (self.vel - omega * temp) * decay;
        target + (delta + temp) * decay
    }

    fn go_idle(&mut self, raw_max_pitch: f32) {
        self.phase = PitchPhase::Idle;
        self.vel = 0.0;
        self.prev_max_pitch = raw_max_pitch;
    }

    #[allow(clippy::too_many_arguments)]
    fn step_dt(
        &mut self,
        cam: u64,
        dt_secs: f32,
        in_vehicle: bool,
        raw_max_pitch: f32,
        base_pitch: f32,
        pitch_comp: f32,
        prev_pitch: f32,
    ) -> (Option<f32>, bool) {
        if ![raw_max_pitch, base_pitch, pitch_comp, prev_pitch].iter().all(|v| v.is_finite()) {
            self.reset();
            return (None, false);
        }
        if self.cam != cam || !dt_secs.is_finite() || dt_secs > PITCH_RELEASE_GAP_SECS {
            *self = Self {
                cam,
                prev_max_pitch: raw_max_pitch,
                eff_max_pitch: raw_max_pitch,
                last_frame: self.last_frame,
                ..Self::IDLE
            };
            return (None, false);
        }
        if dt_secs < MIN_STEP_SECS {
            return ((self.phase != PitchPhase::Idle).then_some(self.eff_max_pitch), false);
        }

        let has_comp = base_pitch < -1e-4 && pitch_comp > 1e-4;
        let release_target = if has_comp { base_pitch.min(raw_max_pitch) } else { 0.0f32.min(raw_max_pitch) };
        let cur_final = prev_pitch + base_pitch + pitch_comp;
        let clamping = |from: f32, margin: f32| {
            in_vehicle
                && base_pitch < -1e-4
                && (PITCH_CLAMP_MIN_RAD..-0.02).contains(&raw_max_pitch)
                && raw_max_pitch < from - margin
        };

        match self.phase {
            PitchPhase::Idle => {
                let jumped_up = self.prev_max_pitch < -0.02
                    && self.prev_max_pitch >= PITCH_RELEASE_MIN_PREV_RAD
                    && raw_max_pitch > 0.20
                    && raw_max_pitch > self.prev_max_pitch + PITCH_RELEASE_JUMP_RAD;
                let pinned = prev_pitch >= self.prev_max_pitch - PITCH_RELEASE_PIN_TOL_RAD;
                if jumped_up && pinned && has_comp && release_target > self.prev_max_pitch + PITCH_RELEASE_DONE_RAD {
                    self.phase = PitchPhase::ReleaseUp;
                    self.eff_max_pitch = self.prev_max_pitch;
                    self.vel = 0.0;
                    self.first_step = true;
                } else if clamping(self.prev_max_pitch, 0.005) && raw_max_pitch < cur_final - 0.005 {
                    self.phase = PitchPhase::ClampDown;
                    self.eff_max_pitch = cur_final.min(self.prev_max_pitch);
                    self.vel = 0.0;
                    self.first_step = true;
                } else {
                    self.prev_max_pitch = raw_max_pitch;
                    return (None, false);
                }
            }
            PitchPhase::ClampDown => {
                if raw_max_pitch > 0.20 && has_comp && release_target > self.eff_max_pitch + PITCH_RELEASE_DONE_RAD {
                    self.phase = PitchPhase::ReleaseUp;
                    self.vel = self.vel.max(0.0);
                    self.first_step = true;
                } else if raw_max_pitch >= self.eff_max_pitch {
                    self.go_idle(raw_max_pitch);
                    return (None, false);
                }
            }
            PitchPhase::ReleaseUp => {
                if raw_max_pitch <= self.eff_max_pitch {
                    if clamping(self.eff_max_pitch, PITCH_RELEASE_DONE_RAD) {
                        self.phase = PitchPhase::ClampDown;
                        self.vel = self.vel.min(0.0);
                        self.first_step = true;
                    } else {
                        self.go_idle(raw_max_pitch);
                        return (None, false);
                    }
                }
            }
        }

        let was_first = std::mem::replace(&mut self.first_step, false);
        let (next, target) = match self.phase {
            PitchPhase::ClampDown => (self.advance_spring(raw_max_pitch, dt_secs).max(raw_max_pitch), raw_max_pitch),
            PitchPhase::ReleaseUp => (self.advance_spring(release_target, dt_secs).min(release_target), release_target),
            PitchPhase::Idle => return (None, false),
        };
        if self.phase == PitchPhase::ClampDown {
            self.prev_max_pitch = raw_max_pitch;
        }
        if !was_first && (target - next).abs() <= PITCH_RELEASE_DONE_RAD && self.vel.abs() <= PITCH_RELEASE_DONE_VEL {
            // A manual pitch-down during the release has already drained the compensation
            let clear = self.phase == PitchPhase::ReleaseUp && has_comp;
            self.eff_max_pitch = raw_max_pitch;
            self.go_idle(raw_max_pitch);
            return (None, clear);
        }
        self.eff_max_pitch = next;
        (Some(next), false)
    }

    #[allow(clippy::too_many_arguments)]
    fn step(
        &mut self,
        cam: u64,
        now: Instant,
        in_vehicle: bool,
        raw_max_pitch: f32,
        base_pitch: f32,
        pitch_comp: f32,
        prev_pitch: f32,
    ) -> (Option<f32>, bool) {
        let dt = self
            .last_frame
            .map_or(f32::INFINITY, |prev| now.saturating_duration_since(prev).as_secs_f32());
        if self.cam != cam || dt >= MIN_STEP_SECS {
            self.last_frame = Some(now);
        }
        self.step_dt(cam, dt, in_vehicle, raw_max_pitch, base_pitch, pitch_comp, prev_pitch)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct TcScriptState {
    idx: i32,
    strength: f32,
    trans_idx: i32,
    trans_str: f32,
    trans_speed: f32,
    trans_out: bool,
}

impl TcScriptState {
    unsafe fn read(at: *const u8) -> Self {
        unsafe {
            Self {
                idx: at.add(TC_IDX_AT).cast::<i32>().read_unaligned(),
                strength: at.add(TC_STRENGTH_AT).cast::<f32>().read_unaligned(),
                trans_idx: at.add(TC_TRANS_IDX_AT).cast::<i32>().read_unaligned(),
                trans_str: at.add(TC_TRANS_STR_AT).cast::<f32>().read_unaligned(),
                trans_speed: at.add(TC_TRANS_SPEED_AT).cast::<f32>().read_unaligned(),
                trans_out: at.add(TC_TRANS_OUT_AT).read() != 0,
            }
        }
    }

    unsafe fn write(self, at: *mut u8) {
        unsafe {
            at.add(TC_IDX_AT).cast::<i32>().write_unaligned(self.idx);
            at.add(TC_STRENGTH_AT).cast::<f32>().write_unaligned(self.strength);
            at.add(TC_TRANS_IDX_AT).cast::<i32>().write_unaligned(self.trans_idx);
            at.add(TC_TRANS_STR_AT).cast::<f32>().write_unaligned(self.trans_str);
            at.add(TC_TRANS_SPEED_AT).cast::<f32>().write_unaligned(self.trans_speed);
            at.add(TC_TRANS_OUT_AT).write(u8::from(self.trans_out));
        }
    }
}

fn phone_tc_fade_in_start(cur: TcScriptState, phone_idx: i32) -> Option<f32> {
    if cur.idx < 0 && cur.trans_idx < 0 {
        Some(0.0)
    } else if phone_idx >= 0
        && ((cur.idx == phone_idx && cur.trans_out) || (cur.idx < 0 && cur.trans_idx == phone_idx && !cur.trans_out))
        && cur.trans_str.is_finite()
    {
        Some(cur.trans_str.max(0.0))
    } else {
        None
    }
}

fn phone_tc_apply_fade_in(after: TcScriptState, start_str: f32) -> Option<(i32, TcScriptState)> {
    if after.idx < 0 || !after.strength.is_finite() || after.strength <= 0.01 {
        return None;
    }
    let next = TcScriptState {
        idx: -1,
        strength: after.strength,
        trans_idx: after.idx,
        trans_str: start_str.clamp(0.0, after.strength),
        trans_speed: after.strength / PHONE_TC_FADE_IN_SECS,
        trans_out: false,
    };
    Some((after.idx, next))
}

fn phone_tc_fade_out_params(cur: TcScriptState, phone_idx: i32) -> Option<(f32, f32)> {
    if phone_idx < 0 || !cur.strength.is_finite() || cur.strength <= 0.01 {
        return None;
    }
    let start = if cur.idx == phone_idx {
        if cur.trans_out { cur.trans_str } else { cur.strength }
    } else if cur.idx < 0 && cur.trans_idx == phone_idx {
        cur.trans_str
    } else {
        return None;
    };
    if !start.is_finite() || start <= 0.005 {
        return None;
    }
    Some((start.clamp(0.0, cur.strength), cur.strength))
}

fn phone_tc_fade_out_state(phone_idx: i32, start_str: f32, target_str: f32) -> TcScriptState {
    TcScriptState {
        idx: phone_idx,
        strength: target_str,
        trans_idx: -1,
        trans_str: start_str.clamp(0.0, target_str),
        trans_speed: target_str / PHONE_TC_FADE_OUT_SECS,
        trans_out: true,
    }
}

unsafe fn tc_state_and_exposure() -> (TcScriptState, i32) {
    let b = base();
    unsafe {
        (
            TcScriptState::read((b + TC_SCRIPT_STATE) as *const u8),
            ((b + EXPOSURE_RESET_FRAMES) as *const i32).read_unaligned(),
        )
    }
}

unsafe extern "C" fn on_tc_set(regs: *mut Regs) {
    let regs = unsafe { &mut *regs };
    if !enabled() || regs.rcx as u32 != PHONE_TC_HASH || !settled_first_person() {
        return;
    }
    let (cur, exposure_reset) = unsafe { tc_state_and_exposure() };
    let Some(start) = phone_tc_fade_in_start(cur, PHONE_TC_IDX.load(Ordering::Acquire)) else {
        return;
    };
    TC_SET_CALLS.with(|c| c.borrow_mut().push((regs.ret, start, exposure_reset)));
    regs.ret = TC_SET_STUB.load(Ordering::Acquire) as u64;
}

unsafe extern "C" fn on_tc_set_returned(_rax: u64, slot: *mut u64) {
    let (ret, start, exposure_reset) = take_return(&TC_SET_CALLS);
    unsafe {
        *slot = ret;
        let b = base();
        let at = (b + TC_SCRIPT_STATE) as *mut u8;
        if let Some((idx, next)) = phone_tc_apply_fade_in(TcScriptState::read(at), start) {
            PHONE_TC_IDX.store(idx, Ordering::Release);
            next.write(at);
            // The grade now fades, so the title's three-frame exposure reset would only flash
            ((b + EXPOSURE_RESET_FRAMES) as *mut i32).write_unaligned(exposure_reset);
        }
    }
}

unsafe extern "C" fn on_tc_clear(regs: *mut Regs) {
    let regs = unsafe { &mut *regs };
    let phone_idx = PHONE_TC_IDX.load(Ordering::Acquire);
    if !enabled() || phone_idx < 0 || !settled_first_person() {
        return;
    }
    let (cur, exposure_reset) = unsafe { tc_state_and_exposure() };
    let Some((start, target)) = phone_tc_fade_out_params(cur, phone_idx) else {
        return;
    };
    TC_CLEAR_CALLS.with(|c| c.borrow_mut().push((regs.ret, phone_idx, start, target, exposure_reset)));
    regs.ret = TC_CLEAR_STUB.load(Ordering::Acquire) as u64;
}

unsafe extern "C" fn on_tc_clear_returned(_rax: u64, slot: *mut u64) {
    let (ret, phone_idx, start, target, exposure_reset) = take_return(&TC_CLEAR_CALLS);
    unsafe {
        *slot = ret;
        let b = base();
        phone_tc_fade_out_state(phone_idx, start, target).write((b + TC_SCRIPT_STATE) as *mut u8);
        ((b + EXPOSURE_RESET_FRAMES) as *mut i32).write_unaligned(exposure_reset);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe fn mock_set_view_mode(vs: *mut u8, mode: u32) {
        unsafe { vs.add(VS_MODE_AT).cast::<u32>().write_unaligned(mode) };
    }

    unsafe fn mock_pref_dist(vs: *mut u8) -> u32 {
        unsafe { vs.add(0xbc).cast::<u32>().read_unaligned() }
    }

    unsafe fn mock_apply_dist(vs: *mut u8, dist: u32, _fallback: u32) {
        unsafe { vs.add(0xac).cast::<u32>().write_unaligned(dist) };
    }

    unsafe fn mock_update_presets(_vs: *mut u8) {}

    static MOCK_DOMINANT: AtomicBool = AtomicBool::new(true);
    static MOCK_PRESSED: AtomicBool = AtomicBool::new(false);

    const MOCK_OPS: ViewStateOps = ViewStateOps {
        set_view_mode: mock_set_view_mode,
        pref_dist: mock_pref_dist,
        apply_dist: mock_apply_dist,
        update_presets: mock_update_presets,
        gameplay_dominant: || MOCK_DOMINANT.load(Ordering::Relaxed),
        prompt_pressed: || MOCK_PRESSED.load(Ordering::Relaxed),
    };

    fn make_vs() -> Vec<u8> {
        let mut buf = vec![0u8; 0x100];
        buf[0xa8..0xac].copy_from_slice(&(-1i32).to_le_bytes());
        buf[0xbc..0xc0].copy_from_slice(&DEFAULT_TP_DIST.to_le_bytes());
        buf[VS_PREF_TP_AT] = 1;
        buf[VS_USE_PREF_DIST_AT] = 1;
        buf
    }

    fn rd32(buf: &[u8], off: usize) -> u32 {
        u32::from_le_bytes(buf[off..off + 4].try_into().unwrap())
    }

    fn wr32(buf: &mut [u8], off: usize, v: u32) {
        buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }

    fn wr64(buf: &mut [u8], off: usize, v: u64) {
        buf[off..off + 8].copy_from_slice(&v.to_le_bytes());
    }

    fn set_on(on: bool) {
        ON.store(on, Ordering::Relaxed);
    }

    fn on() -> bool {
        ON.load(Ordering::Relaxed)
    }

    fn step(vs: &mut [u8]) {
        unsafe { step_view_state(vs.as_mut_ptr(), &MOCK_OPS) };
    }

    #[test]
    fn view_state_follows_the_prompt_and_waits_out_suppressions() {
        let mut vs = make_vs();
        let ext_flag = std::sync::atomic::AtomicU8::new(1);
        set_on(false);
        APPLIED.store(false, Ordering::Relaxed);

        // Off: untouched
        step(&mut vs);
        assert_eq!(rd32(&vs, VS_MODE_AT), THIRD_PERSON);
        assert_eq!(vs[VS_PREF_TP_AT], 1);

        // A refused prompt press leaves the switch alone
        MOCK_PRESSED.store(true, Ordering::Relaxed);
        for at in [VS_PED_FORBIDS_FP_AT, VS_SUPPRESS_FRAME_AT, VS_DIRECTOR_OVERRIDE_AT] {
            vs[at] = 1;
            step(&mut vs);
            assert!(!on());
            vs[at] = 0;
        }
        vs[VS_OVERRIDE_ACTIVE_AT] = 1;
        wr32(&mut vs, VS_OVERRIDE_TARGET_AT, THIRD_PERSON);
        step(&mut vs);
        assert!(!on());
        vs[VS_OVERRIDE_ACTIVE_AT] = 0;
        wr32(&mut vs, VS_OVERRIDE_TARGET_AT, (-1i32) as u32);

        // An allowed press follows the title in and out
        step(&mut vs);
        assert!(on() && APPLIED.load(Ordering::Relaxed));
        wr32(&mut vs, VS_MODE_AT, FIRST_PERSON);
        step(&mut vs);
        assert!(!on() && !APPLIED.load(Ordering::Relaxed));
        wr32(&mut vs, VS_MODE_AT, THIRD_PERSON);
        MOCK_PRESSED.store(false, Ordering::Relaxed);

        // A cinematic or an external suppress flag defers entry
        MOCK_DOMINANT.store(false, Ordering::Relaxed);
        set_on(true);
        step(&mut vs);
        assert_eq!(rd32(&vs, VS_MODE_AT), THIRD_PERSON);
        MOCK_DOMINANT.store(true, Ordering::Relaxed);
        wr64(&mut vs, VS_SUPPRESS_OWNER_AT, 0x1_0000);
        wr64(&mut vs, VS_SUPPRESS_FLAG_PTR_AT, ext_flag.as_ptr() as u64);
        step(&mut vs);
        assert_eq!(rd32(&vs, VS_MODE_AT), THIRD_PERSON);
        ext_flag.store(0, Ordering::Relaxed);

        step(&mut vs);
        assert_eq!(rd32(&vs, VS_MODE_AT), FIRST_PERSON);
        assert_eq!(vs[VS_PREF_TP_AT], 0);
        assert_eq!(vs[VS_USER_TOGGLED_AT], 1);

        // A character swap suspends first person; it is not fought
        vs[VS_USER_TOGGLED_AT] = 0;
        wr32(&mut vs, VS_MODE_AT, THIRD_PERSON);
        vs[VS_SUSPENDED_FP_AT] = 1;
        step(&mut vs);
        assert_eq!(rd32(&vs, VS_MODE_AT), THIRD_PERSON);
        assert_eq!(vs[VS_USER_TOGGLED_AT], 0);

        // A wardrobe or a save load drops to third person; first person comes back
        vs[VS_SUSPENDED_FP_AT] = 0;
        vs[VS_PREF_TP_AT] = 1;
        step(&mut vs);
        assert_eq!(rd32(&vs, VS_MODE_AT), FIRST_PERSON);
        assert_eq!(vs[VS_PREF_TP_AT], 0);

        // Switching off waits for the gameplay camera and no director override
        set_on(false);
        MOCK_DOMINANT.store(false, Ordering::Relaxed);
        step(&mut vs);
        assert_eq!(rd32(&vs, VS_MODE_AT), FIRST_PERSON);
        MOCK_DOMINANT.store(true, Ordering::Relaxed);
        vs[VS_DIRECTOR_OVERRIDE_AT] = 1;
        step(&mut vs);
        assert_eq!(rd32(&vs, VS_MODE_AT), FIRST_PERSON);
        vs[VS_DIRECTOR_OVERRIDE_AT] = 0;

        // Leaving with no preferred distance falls back to the default one
        wr32(&mut vs, 0xbc, 0);
        step(&mut vs);
        assert_eq!(rd32(&vs, VS_MODE_AT), THIRD_PERSON);
        assert_eq!(rd32(&vs, 0xac), DEFAULT_TP_DIST);
        assert_eq!(vs[VS_PREF_TP_AT], 1);
        assert!(!APPLIED.load(Ordering::Relaxed));

        // Without the preferred-distance flag the distance is left alone
        set_on(true);
        step(&mut vs);
        assert_eq!(rd32(&vs, VS_MODE_AT), FIRST_PERSON);
        wr32(&mut vs, 0xac, 99);
        vs[VS_USE_PREF_DIST_AT] = 0;
        set_on(false);
        step(&mut vs);
        assert_eq!(rd32(&vs, VS_MODE_AT), THIRD_PERSON);
        assert_eq!(rd32(&vs, 0xac), 99);
    }

    #[test]
    fn blink_is_suppressed_only_when_settled_in_first_person() {
        const BLINK: u32 = 0xb3bb_5c45;
        assert!(should_suppress_blink(FP_BLINK_LAYER, BLINK, BLINK, true, true, false, false));
        assert!(!should_suppress_blink(FP_BLINK_LAYER, BLINK, BLINK, true, false, false, false));
        assert!(!should_suppress_blink(FP_BLINK_LAYER, BLINK, BLINK, true, true, true, false));
        assert!(!should_suppress_blink(FP_BLINK_LAYER, BLINK, BLINK, true, true, false, true));
        assert!(!should_suppress_blink(FP_BLINK_LAYER, BLINK, BLINK, false, true, false, false));
        assert!(!should_suppress_blink(FP_BLINK_LAYER, 0x1234_5678, BLINK, true, true, false, false));
        assert!(!should_suppress_blink(0x0c, BLINK, BLINK, true, true, false, false));
        assert!(!should_suppress_blink(FP_BLINK_LAYER, 0, 0, true, true, false, false));
    }

    #[test]
    fn native_prompt_is_injected_once_with_valid_pointers() {
        const VALID: u64 = 0x1000_0000;
        const CAM_CYCLE_HASH: u32 = 0xb363_75c2;
        assert!(should_inject_native_prompt(VALID, CAM_CYCLE_HASH, VALID));
        assert!(!should_inject_native_prompt(VALID, NATIVE_FP_PROMPT_HASH, VALID));
        assert!(!should_inject_native_prompt(0, CAM_CYCLE_HASH, VALID));
        assert!(!should_inject_native_prompt(VALID, CAM_CYCLE_HASH, 0));
    }

    #[test]
    fn pitch_ceiling_release_eases_up_after_the_phone_and_clears_compensation() {
        const CAM: u64 = 0x25b3_1df00;
        let base_pitch = -0.04;
        let mut r = PitchCeilingRelease::IDLE;
        assert_eq!(r.step_dt(CAM, 0.025, true, -0.10, base_pitch, 0.04, -0.10), (None, false));
        assert_eq!(r.step_dt(CAM, 0.025, true, -0.10, base_pitch, 0.04, -0.10), (None, false));

        let mut prev = -0.10;
        let (mut cleared, mut steps, mut first, mut peak) = (false, 0, 0.0, 0.0f32);
        for _ in 0..50 {
            let (ov, clr) = r.step_dt(CAM, 0.025, true, 0.50, base_pitch, 0.04, prev);
            let Some(m) = ov else {
                cleared = clr;
                break;
            };
            assert!(m > prev && m <= base_pitch && !clr);
            if steps == 0 {
                first = m - prev;
            }
            peak = peak.max(m - prev);
            prev = m;
            steps += 1;
        }
        assert!(steps >= 6 && first < peak && cleared);
        assert!((prev - base_pitch).abs() < 0.005);
        assert_eq!(r.step_dt(CAM, 0.025, true, 0.50, base_pitch, 0.0, 0.0), (None, false));
    }

    #[test]
    fn pitch_ceiling_eases_down_for_the_phone_and_reverses() {
        const CAM: u64 = 0x25b3_1df00;
        let base_pitch = -0.04;
        let mut r = PitchCeilingRelease::IDLE;
        assert_eq!(r.step_dt(CAM, 0.025, true, 0.50, base_pitch, 0.0, 0.0), (None, false));

        let mut prev = base_pitch;
        let (mut steps, mut first, mut peak) = (0, 0.0, 0.0f32);
        for _ in 0..50 {
            let (ov, clr) = r.step_dt(CAM, 0.025, true, -0.10, base_pitch, 0.04, prev);
            assert!(!clr);
            let Some(m) = ov else { break };
            assert!(m < prev && m >= -0.10);
            if steps == 0 {
                first = prev - m;
            }
            peak = peak.max(prev - m);
            prev = m;
            steps += 1;
        }
        assert!(steps >= 6 && first < peak);
        assert!((prev + 0.10).abs() < 0.005);

        r.reset();
        r.step_dt(CAM, 0.025, true, 0.50, base_pitch, 0.0, 0.0);
        let (ov1, _) = r.step_dt(CAM, 0.058, true, -0.10, base_pitch, 0.0, 0.0);
        let (ov2, _) = r.step_dt(CAM, 0.058, true, -0.10, base_pitch, 0.04, ov1.unwrap());
        assert!(ov2.unwrap() < ov1.unwrap());
        let (ov_rev, clr_rev) = r.step_dt(CAM, 0.058, true, 0.50, base_pitch, 0.04, ov2.unwrap());
        assert!(ov_rev.is_some() && !clr_rev);
        let cleared = (0..40)
            .map(|_| r.step_dt(CAM, 0.058, true, 0.50, base_pitch, 0.04, ov2.unwrap()))
            .find(|(ov, _)| ov.is_none())
            .is_some_and(|(_, clr)| clr);
        assert!(cleared);
    }

    #[test]
    fn pitch_ceiling_release_survives_spring_lag_and_respects_drained_compensation() {
        const CAM: u64 = 0x25b3_1df00;
        let base_pitch = -0.02;
        let mut r = PitchCeilingRelease::IDLE;
        r.step_dt(CAM, 0.058, true, -0.10, base_pitch, 0.02, -0.10);
        let (ov1, clr1) = r.step_dt(CAM, 0.058, true, 0.50, base_pitch, 0.02, -0.10);
        assert!(ov1.is_some() && !clr1);
        let (ov2, clr2) = r.step_dt(CAM, 0.058, true, 0.50, base_pitch, 0.02, ov1.unwrap());
        assert!(ov2.is_some() && !clr2);
        let (ov3, clr3) = r.step_dt(CAM, 0.058, true, 0.50, base_pitch, 0.02, ov1.unwrap() + 0.0024);
        assert!(ov3.is_some() && !clr3);
        let finish = |r: &mut PitchCeilingRelease, comp: f32, prev: f32| {
            (0..30)
                .map(|_| r.step_dt(CAM, 0.058, true, 0.50, base_pitch, comp, prev))
                .find(|(ov, _)| ov.is_none())
                .is_some_and(|(_, clr)| clr)
        };
        assert!(finish(&mut r, 0.02, -0.055));

        r.reset();
        r.step_dt(CAM, 0.058, true, -0.10, base_pitch, 0.02, -0.10);
        assert!(r.step_dt(CAM, 0.058, true, 0.50, base_pitch, 0.02, -0.10).0.is_some());
        assert!(!finish(&mut r, 0.0, -0.10));

        // A wheelie or remount without compensation never triggers
        r.reset();
        r.step_dt(CAM, 0.058, true, -0.38, 0.0, 0.0, -0.38);
        assert_eq!(r.step_dt(CAM, 0.058, true, -0.30, 0.0, 0.0, -0.38), (None, false));
        assert_eq!(r.step_dt(CAM, 0.058, true, 0.50, 0.0, 0.0, -0.30), (None, false));
    }

    #[test]
    fn pitch_ceiling_handles_a_hitch_a_reopen_and_a_camera_switch() {
        const CAM_A: u64 = 0x1000_0000;
        const CAM_B: u64 = 0x2000_0000;
        let mut r = PitchCeilingRelease::IDLE;
        r.step_dt(CAM_A, 0.025, true, -0.10, -0.04, 0.04, -0.10);
        let (ov, clr) = r.step_dt(CAM_A, 0.20, true, 0.50, -0.04, 0.04, -0.10);
        assert!(ov.is_some() && !clr);
        let (down, clr_down) = r.step_dt(CAM_A, 0.025, true, -0.10, -0.04, 0.04, ov.unwrap());
        assert!(down.is_some() && !clr_down && down.unwrap() < ov.unwrap());
        assert_eq!(r.step_dt(CAM_B, 0.025, true, 0.50, -0.04, 0.04, -0.10), (None, false));
        r.step_dt(CAM_B, 0.025, true, -0.10, -0.04, 0.04, -0.10);
        assert_eq!(r.step_dt(CAM_B, 0.50, true, 0.50, -0.04, 0.04, -0.10), (None, false));
    }

    #[test]
    fn blink_position_guard_masks_a_one_frame_jump_only() {
        const CAM: u64 = 0x25b3_10000;
        let mut g = BlinkPosGuard::IDLE;
        let p0 = [-2.989, -24.748, 4.372];
        assert_eq!(g.step_dt(CAM, 0.060, false, p0), None);
        assert_eq!(g.step_dt(CAM, 0.060, false, p0), None);
        let glitch = [-2.960, -24.815, 4.847];
        let fixed = g.step_dt(CAM, 0.060, true, glitch).expect("stationary jump masked");
        assert!((fixed[0] - p0[0]).abs() < 1e-4 && (fixed[2] - p0[2]).abs() < 1e-4);
        assert_eq!(g.step_dt(CAM, 0.0, false, glitch), Some(fixed));
        assert_eq!(g.step_dt(CAM, 0.060, true, p0), None);

        // Moving: the vertical jump is masked, live X/Y kept
        let mut gm = BlinkPosGuard::IDLE;
        gm.step_dt(CAM, 0.050, false, [0.0, 0.0, 4.37]);
        gm.step_dt(CAM, 0.050, false, [1.5, 0.0, 4.37]);
        let fixed_m = gm.step_dt(CAM, 0.050, true, [2.7, 0.0, 4.85]).expect("moving jump masked");
        assert!((fixed_m[0] - 2.7).abs() < 1e-4 && (fixed_m[2] - 4.37).abs() < 1e-4);

        // Braking error with no vertical jump is left alone
        let mut gc = BlinkPosGuard::IDLE;
        gc.step_dt(CAM, 0.045, false, [0.0, 0.0, 4.37]);
        gc.step_dt(CAM, 0.045, false, [1.5, 0.0, 4.37]);
        assert_eq!(gc.step_dt(CAM, 0.060, true, [3.1, 0.0, 4.38]), None);

        // A sector wrap is left alone, and so is any jump without a suppressed blink
        let mut gs = BlinkPosGuard::IDLE;
        gs.step_dt(CAM, 0.050, false, [31.9, 0.0, 4.37]);
        gs.step_dt(CAM, 0.050, false, [31.95, 0.0, 4.37]);
        assert_eq!(gs.step_dt(CAM, 0.050, true, [0.0, 0.0, 4.37]), None);
        assert_eq!(gs.step_dt(CAM, 0.050, false, [0.0, 0.0, 4.85]), None);
    }

    #[test]
    fn cut_flags_are_cleared_and_other_frame_bits_kept() {
        let mut gp = vec![0u8; GP_CUT_PENDING_AT as usize + 16];
        let mut cam_a = vec![0u8; CAM_FRAME_FLAGS_AT as usize + 16];
        let mut cam_b = vec![0u8; CAM_FRAME_FLAGS_AT as usize + 16];
        let f = CAM_FRAME_FLAGS_AT as usize;
        let keep: u16 = 0x0193;
        cam_a[f..f + 2].copy_from_slice(&(keep | CAM_CUT_FLAGS).to_le_bytes());
        cam_b[f..f + 2].copy_from_slice(&(keep | 0x48).to_le_bytes());
        gp[GP_CUT_PENDING_AT as usize] = 1;
        wr64(&mut gp, GP_ACTIVE_CAM_AT as usize, cam_b.as_mut_ptr() as u64);

        unsafe { clear_cut_flags(cam_a.as_mut_ptr() as u64, gp.as_mut_ptr() as u64) };

        assert_eq!(gp[GP_CUT_PENDING_AT as usize], 0);
        assert_eq!(u16::from_le_bytes(cam_a[f..f + 2].try_into().unwrap()), keep);
        assert_eq!(u16::from_le_bytes(cam_b[f..f + 2].try_into().unwrap()), keep);
    }

    #[test]
    fn phone_grade_fades_in_and_out_and_reverses_mid_fade() {
        const PHONE_IDX: i32 = 3553;
        let idle = TcScriptState { idx: -1, strength: 1.0, trans_idx: -1, trans_str: 0.0, trans_speed: 0.0, trans_out: false };

        let start = phone_tc_fade_in_start(idle, -1).expect("fade-in start");
        assert_eq!(start, 0.0);
        let (idx, fading_in) = phone_tc_apply_fade_in(TcScriptState { idx: PHONE_IDX, ..idle }, start).expect("fade-in");
        assert_eq!((idx, fading_in.idx, fading_in.trans_idx), (PHONE_IDX, -1, PHONE_IDX));
        assert_eq!(fading_in.trans_str, 0.0);
        assert!((fading_in.trans_speed - 1.0 / PHONE_TC_FADE_IN_SECS).abs() < 1e-4);
        assert!(!fading_in.trans_out);

        let partial_in = TcScriptState { trans_str: 0.42, ..fading_in };
        let (out_start, out_target) = phone_tc_fade_out_params(partial_in, PHONE_IDX).expect("mid fade-out");
        assert!((out_start - 0.42).abs() < 1e-6 && (out_target - 1.0).abs() < 1e-6);
        let fading_out = phone_tc_fade_out_state(PHONE_IDX, out_start, out_target);
        assert_eq!(fading_out.idx, PHONE_IDX);
        assert!(fading_out.trans_out && (fading_out.trans_str - 0.42).abs() < 1e-6);

        assert_eq!(phone_tc_fade_in_start(partial_in, PHONE_IDX), Some(0.42));
        assert_eq!(phone_tc_fade_in_start(TcScriptState { trans_str: 0.25, ..fading_out }, PHONE_IDX), Some(0.25));

        assert!(blink_flag_is_fresh(100_000, 150_000));
        assert!(!blink_flag_is_fresh(100_000, 100_000 + BLINK_FLAG_MAX_AGE_US + 1));
        assert!(!blink_flag_is_fresh(0, 100_000));

        let other = TcScriptState { idx: 777, ..idle };
        assert_eq!(phone_tc_fade_in_start(other, PHONE_IDX), None);
        assert_eq!(phone_tc_fade_out_params(other, PHONE_IDX), None);
    }
}
