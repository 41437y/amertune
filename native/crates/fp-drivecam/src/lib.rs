// Copyright (c) 2026 reqlay
// SPDX-License-Identifier: MIT
//
// fp-drivecam v0.6.1 (github.com/reqlay/fp-drivecam, 648513e) inside amertune: started by the
// layer's "Vehicle camera" option ([`set_enabled`]) instead of a DLL's entry, without its
// view-button toggle (the option is the toggle; the button stays the layer's camera cycle),
// and without its own first-person view and field of view (the layer has both). Changes by
// 41437 are marked "amertune".
#![allow(dead_code)]

mod config;
mod firstperson;
mod fov;
mod game;
mod hook;
mod physics;
pub mod probe;

pub use game::{PlayerSeat, player_seat};

use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};


use crate::config::ConfigWatcher;
use crate::fov::{FovState, View};
use crate::physics::{DriveCamState, EyeOffsetState, Vec3, apply_offset};

static TITLE_BASE: AtomicUsize = AtomicUsize::new(0);
static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();
static RUNTIME: OnceLock<Mutex<Runtime>> = OnceLock::new();
static CONFIG_ENABLED: AtomicBool = AtomicBool::new(true);
/// amertune: the layer's option is on.
static MENU_ON: AtomicBool = AtomicBool::new(false);
static STARTED: std::sync::Once = std::sync::Once::new();
/// amertune: where the game's program is mapped, by [`title_at`].
static MAPPED: AtomicUsize = AtomicUsize::new(0);

/// amertune: the game's program (build 1.0.2.1) is mapped at `base`. Before [`set_enabled`].
pub fn title_at(base: usize) {
    MAPPED.store(base, Ordering::Release);
}

/// amertune: the "Vehicle camera" option. The first time it is on, the mod starts (its
/// `fp-drivecam.ini` and log in `dir`) and places its hooks; off, they pass through.
pub fn set_enabled(on: bool, dir: PathBuf) {
    MENU_ON.store(on, Ordering::Release);
    if on {
        STARTED.call_once(|| {
            let _ = std::thread::Builder::new().name("fp-drivecam-init".to_owned()).spawn(move || init_thread(dir));
        });
    }
}

/// amertune: the ini's values, within what the layer leaves to the mod.
fn effective(mut cfg: config::DriveCamConfig) -> config::DriveCamConfig {
    cfg.enabled &= MENU_ON.load(Ordering::Acquire);
    cfg.first_person_enabled = false;
    cfg.fov_enabled = false;
    cfg.drivecam_active = true;
    cfg
}
static AIRCRAFT_ENABLED: AtomicBool = AtomicBool::new(true);
static DRIVECAM_ACTIVE: AtomicBool = AtomicBool::new(true);
static ORIG_CAM_CYCLE_CAN_ACTIVATE: AtomicUsize = AtomicUsize::new(0);
static ORIG_CAM_CYCLE_UPDATE_LABEL: AtomicUsize = AtomicUsize::new(0);
static ORIG_FP_ANCHOR_UPDATE: AtomicUsize = AtomicUsize::new(0);
struct Runtime {
    config: ConfigWatcher,
    physics: DriveCamState,
    eye: EyeOffsetState,
    last_eye_frame: Option<Instant>,
    fov: FovState,
    last_fov_frame: Option<Instant>,
    start: Instant,
    last_frame: Option<Instant>,
    last_game_ms: Option<u32>,
    last_log: Option<Instant>,
    trace_path: PathBuf,
    trace_out: Option<BufWriter<File>>,
    trace_rows: u32,
}

fn log_line(msg: &str) {
    let Some(path) = LOG_PATH.get() else { return };
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{msg}");
    }
}


unsafe extern "C" fn on_cam_cycle_can_activate(
    prompt: *mut u8,
    a2: usize,
    a3: usize,
    a4: usize,
) -> u32 {
    let orig_addr = ORIG_CAM_CYCLE_CAN_ACTIVATE.load(Ordering::Acquire);
    if orig_addr == 0 {
        return 0x363;
    }
    let orig = unsafe {
        std::mem::transmute::<usize, unsafe extern "C" fn(*mut u8, usize, usize, usize) -> u32>(
            orig_addr,
        )
    };
    let base = TITLE_BASE.load(Ordering::Acquire);
    if base != 0
        && CONFIG_ENABLED.load(Ordering::Acquire)
        && let Some(vs) = unsafe { game::fp_vehicle_toggle_view_state(base, AIRCRAFT_ENABLED.load(Ordering::Acquire)) }
    {
        unsafe {
            let count_p = vs.add(game::VIEW_STATE_PRESET_COUNT_AT).cast::<u32>();
            let saved = count_p.read_unaligned();
            count_p.write_unaligned(2);
            let res = orig(prompt, a2, a3, a4);
            count_p.write_unaligned(saved);
            return res;
        }
    }
    unsafe { orig(prompt, a2, a3, a4) }
}

unsafe extern "C" fn on_cam_cycle_update_label(
    prompt: *mut u8,
    out: *mut u8,
    ctx: *mut u8,
    a4: usize,
) {
    let orig_addr = ORIG_CAM_CYCLE_UPDATE_LABEL.load(Ordering::Acquire);
    if orig_addr == 0 {
        return;
    }
    let orig = unsafe {
        std::mem::transmute::<usize, unsafe extern "C" fn(*mut u8, *mut u8, *mut u8, usize)>(
            orig_addr,
        )
    };
    let base = TITLE_BASE.load(Ordering::Acquire);
    if base != 0
        && CONFIG_ENABLED.load(Ordering::Acquire)
        && let Some(vs) = unsafe { game::fp_vehicle_toggle_view_state(base, AIRCRAFT_ENABLED.load(Ordering::Acquire)) }
    {
        unsafe {
            let count_p = vs.add(game::VIEW_STATE_PRESET_COUNT_AT).cast::<u32>();
            let p0_p = vs.add(game::VIEW_STATE_PRESET_0_AT).cast::<u32>();
            let p1_p = vs.add(game::VIEW_STATE_PRESET_1_AT).cast::<u32>();
            let idx_p = vs.add(game::VIEW_STATE_ACTIVE_IDX_AT).cast::<u32>();
            let saved = (
                count_p.read_unaligned(),
                p0_p.read_unaligned(),
                p1_p.read_unaligned(),
                idx_p.read_unaligned(),
            );
            count_p.write_unaligned(2);
            p0_p.write_unaligned(1);
            p1_p.write_unaligned(1);
            idx_p.write_unaligned(u32::from(DRIVECAM_ACTIVE.load(Ordering::Acquire)));
            orig(prompt, out, ctx, a4);
            count_p.write_unaligned(saved.0);
            p0_p.write_unaligned(saved.1);
            p1_p.write_unaligned(saved.2);
            idx_p.write_unaligned(saved.3);
            return;
        }
    }
    unsafe { orig(prompt, out, ctx, a4) }
}

unsafe extern "C" fn on_view_state_cycle_check(_vs: *mut u8, _xmm0: *mut f32) {
    let base = TITLE_BASE.load(Ordering::Acquire);
    if base == 0 || !CONFIG_ENABLED.load(Ordering::Acquire) {
        return;
    }
    unsafe {
        if game::fp_vehicle_toggle_view_state(base, AIRCRAFT_ENABLED.load(Ordering::Acquire)).is_none() {
            return;
        }
        if game::cam_cycle_prompt_fired(base) {
            let next = !DRIVECAM_ACTIVE.load(Ordering::Acquire);
            DRIVECAM_ACTIVE.store(next, Ordering::Release);
            log_line(&format!(
                "fp-drivecam: 1P vehicle camera mode -> {}",
                if next { "drivecam (2/2)" } else { "Standard 1P (1/2)" }
            ));
        }
    }
}

fn step_game_dt(last_ms: &mut Option<u32>, game_ms: u32, time_step: f32) -> f32 {
    match *last_ms {
        None => {
            *last_ms = Some(game_ms);
            if time_step.is_finite() && (0.0005..=0.25).contains(&time_step) {
                time_step
            } else {
                0.016
            }
        }
        Some(prev_ms) if game_ms == prev_ms => 0.0,
        Some(prev_ms) => {
            *last_ms = Some(game_ms);
            let delta_ms = game_ms.wrapping_sub(prev_ms);
            if delta_ms > 350 {
                1.0
            } else if time_step.is_finite() && (0.0005..=0.25).contains(&time_step) {
                time_step
            } else {
                delta_ms as f32 * 0.001
            }
        }
    }
}

unsafe extern "C" fn on_fp_anchor_update(comp: *mut u8) {
    let orig_addr = ORIG_FP_ANCHOR_UPDATE.load(Ordering::Acquire);
    if orig_addr == 0 {
        return;
    }
    let orig = unsafe { std::mem::transmute::<usize, unsafe extern "C" fn(*mut u8)>(orig_addr) };
    unsafe { orig(comp) };

    let base = TITLE_BASE.load(Ordering::Acquire);
    if base == 0 || !unsafe { game::is_fp_anchor_component(base, comp) } {
        return;
    }
    let Some(rt_lock) = RUNTIME.get() else {
        return;
    };
    let Ok(mut rt) = rt_lock.try_lock() else {
        return;
    };
    let cfg = effective(rt.config.current);
    if !cfg.enabled {
        rt.eye.reset();
        rt.last_eye_frame = None;
        return;
    }
    let Some(seat) = (unsafe { game::active_vehicle_seat(base, cfg.aircraft_enabled) }) else {
        rt.eye.reset();
        rt.last_eye_frame = None;
        return;
    };
    let (fwd_m, up_m) = if seat.paused {
        rt.last_eye_frame = None;
        rt.eye.current()
    } else {
        let now = Instant::now();
        let dt_wall = rt
            .last_eye_frame
            .map_or(0.016, |prev| now.saturating_duration_since(prev).as_secs_f32());
        if rt.last_eye_frame.is_none() || dt_wall >= 0.001 {
            rt.last_eye_frame = Some(now);
        }
        let active = DRIVECAM_ACTIVE.load(Ordering::Acquire);
        let keep = if active { rt.physics.eye_keep } else { 0.0 };
        let (base_fwd, base_up) = cfg.eye_offset(seat.class);
        rt.eye.step(seat.ptr, base_fwd, base_up, keep, dt_wall)
    };
    if fwd_m.abs() > 1e-5 || up_m.abs() > 1e-5 {
        let delta = seat.pose.fwd.scale(fwd_m).add(seat.pose.up.scale(up_m));
        unsafe {
            game::shift_packed_pos(comp.add(game::CAM_FP_ANCHOR_CUR_POS_OFF), delta);
            game::shift_packed_pos(comp.add(game::CAM_FP_ANCHOR_TGT_POS_OFF), delta);
        }
    }
}

unsafe extern "C" fn on_cam_finalize(cam: *mut u8, focal: *mut f32) {
    let base = TITLE_BASE.load(Ordering::Acquire);
    if base == 0 || !game::ptr_ok(cam as u64) {
        return;
    }
    let Some(rt_lock) = RUNTIME.get() else {
        return;
    };
    let Ok(mut rt) = rt_lock.try_lock() else {
        return;
    };

    let now = Instant::now();
    if rt.config.reload_if_changed(now, false) {
        apply_reload(&rt, base);
    }
    let active = DRIVECAM_ACTIVE.load(Ordering::Acquire);
    if active != rt.config.current.drivecam_active && !rt.config.persist_drivecam_active(active) {
        log_line("fp-drivecam: failed to save camera mode to INI");
    }
    let cfg = effective(rt.config.current);

    let fov_gap = rt.last_fov_frame.replace(now).map(|prev| now.saturating_duration_since(prev).as_secs_f32());
    match unsafe { game::player_seat(base) } {
        Some(seat) => unsafe {
            let view = if seat.in_vehicle { View::Vehicle } else { View::OnFoot };
            let lens = focal.read_unaligned();
            let made = rt.fov.step(lens, view, seat.changing, fov_gap, &cfg);
            if made != lens {
                focal.write_unaligned(made);
            }
        },
        None => rt.fov.reset(),
    }

    if !cfg.enabled {
        rt.physics.reset();
        rt.last_frame = None;
        rt.last_game_ms = None;
        return;
    }

    let Some(veh) = (unsafe { game::active_vehicle(base, cfg.aircraft_enabled) }) else {
        rt.physics.reset();
        rt.last_frame = None;
        rt.last_game_ms = None;
        return;
    };
    let veh_ptr = veh.ptr;
    let veh_pose = veh.pose;

    let dt_wall = rt
        .last_frame
        .map_or(0.016, |prev| now.saturating_duration_since(prev).as_secs_f32());
    if rt.last_frame.is_none() || dt_wall >= 0.001 {
        rt.last_frame = Some(now);
    }

    let (game_ms, time_step) = unsafe { game::game_time(base) };
    let dt_game = step_game_dt(&mut rt.last_game_ms, game_ms, time_step);
    let effective_wall = if dt_game > 0.35 { 1.0 } else { dt_wall };

    unsafe {
        let read_v3 = |off: usize| -> Vec3 {
            let f = cam.add(off).cast::<f32>();
            Vec3::new(f.read_unaligned(), f.add(1).read_unaligned(), f.add(2).read_unaligned())
        };
        let right = read_v3(game::CAM_RIGHT_AT);
        let fwd = read_v3(game::CAM_FWD_AT);
        let up = read_v3(game::CAM_UP_AT);
        let pos = read_v3(game::CAM_POS_AT);
        if !right.is_finite() || !fwd.is_finite() || !up.is_finite() || !pos.is_finite() {
            return;
        }

        let zoom_x = cam.add(game::CAM_ZOOM_X_AT).cast::<f32>().read_unaligned();
        let aiming = veh.armed || (0.05..0.95).contains(&zoom_x);

        const LOOK_RECENT_MS: u32 = 2500;
        let looked_recently = game::look_input(base, cam)
            .map(|l| l.active || (l.last_ms != 0 && game_ms.wrapping_sub(l.last_ms) < LOOK_RECENT_MS));

        rt.physics.set_bike_peek_scale(veh.bike_peek_scale);
        rt.physics.set_gearbox(veh.gearbox);
        rt.physics.set_phone(game::phone_active(base));
        rt.physics.set_director_weight(veh.director_weight);
        rt.physics.set_looked_recently(looked_recently);
        let off = rt.physics.step(
            veh_ptr,
            veh_pose,
            right,
            fwd,
            veh.class,
            aiming,
            active,
            dt_game,
            effective_wall,
            &cfg,
        );

        let scale = rt.physics.fov_scale;
        let lens = focal.read_unaligned();
        if scale != 1.0 && lens.is_finite() && lens.abs() > 1e-3 {
            focal.write_unaligned(fov::within_widest(lens / scale));
        }

        if cfg.trace_csv {
            if rt.trace_out.is_none()
                && let Ok(f) = File::create(&rt.trace_path)
            {
                let mut w = BufWriter::new(f);
                let _ = writeln!(
                    w,
                    "t_ms,dt_ms,wall_ms,active,veh_type,cam_ptr,sec_x,sec_y,step_dist,v_fwd,v_right,yaw_rate,a_fwd_g,a_right_g,a_up_g,bump_g,impact_kick,look_deg,blend,out_yaw,out_pitch,out_roll,sx,sy,sz,cam_fx,cam_fy,cam_fz,veh_fx,veh_fy,veh_fz,cam_rz,veh_rz,note"
                );
                rt.trace_out = Some(w);
                rt.trace_rows = 0;
            }
            let t = rt.physics.last_trace;
            let t_ms = now.saturating_duration_since(rt.start).as_secs_f64() * 1000.0;
            let rows = rt.trace_rows.wrapping_add(1);
            rt.trace_rows = rows;
            if let Some(w) = rt.trace_out.as_mut() {
                let _ = writeln!(
                    w,
                    "{t_ms:.1},{:.2},{:.2},{},{},{:#x},{},{},{:.4},{:.2},{:.2},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.2},{:.3},{:.3},{:.3},{:.3},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{}",
                    t.dt_ms,
                    t.wall_ms,
                    u8::from(active),
                    veh.veh_type,
                    cam as usize,
                    veh_pose.sector[0],
                    veh_pose.sector[1],
                    t.step_dist,
                    t.v_fwd,
                    t.v_right,
                    t.yaw_rate,
                    t.a_fwd_g,
                    t.a_right_g,
                    t.a_up_g,
                    t.bump_g,
                    t.impact_kick,
                    t.look_deg,
                    t.blend,
                    t.out_yaw_deg,
                    t.out_pitch_deg,
                    t.out_roll_deg,
                    t.shift_x,
                    t.shift_y,
                    t.shift_z,
                    fwd.x,
                    fwd.y,
                    fwd.z,
                    veh_pose.fwd.x,
                    veh_pose.fwd.y,
                    veh_pose.fwd.z,
                    right.z,
                    veh_pose.right.z,
                    t.note,
                );
                if rows.is_multiple_of(30) {
                    let _ = w.flush();
                }
            }
        } else if let Some(mut w) = rt.trace_out.take() {
            let _ = w.flush();
        }

        if cfg.debug_log
            && rt
                .last_log
                .is_none_or(|prev| now.saturating_duration_since(prev).as_secs_f32() >= 1.0)
        {
            rt.last_log = Some(now);
            let (pitch_deg, roll_deg) = off.map_or((0.0, 0.0), |o| (o.pitch_rad.to_degrees(), o.roll_rad.to_degrees()));
            let vpitch = veh_pose.fwd.z.clamp(-1.0, 1.0).asin().to_degrees();
            let cpitch = fwd.z.clamp(-1.0, 1.0).asin().to_degrees();
            let vroll = (-veh_pose.right.z).clamp(-1.0, 1.0).asin().to_degrees();
            let croll = (-right.z).clamp(-1.0, 1.0).asin().to_degrees();
            log_line(&format!(
                "speed={:.1}m/s slip={:+.1}deg yaw={:+.1}deg pitch={:+.1}deg roll={:+.1}deg vp={:+.1} cp={:+.1} vr={:+.1} cr={:+.1} blend={:.2} aim={} zx={:.3} class={:?} vtype={} peek_scale={:.2} fov_scale={:.3}",
                rt.physics.last_speed_mps,
                rt.physics.last_slip_deg,
                rt.physics.last_yaw_deg,
                pitch_deg,
                roll_deg,
                vpitch,
                cpitch,
                vroll,
                croll,
                rt.physics.last_trace.blend,
                aiming,
                zoom_x,
                veh.class,
                veh.veh_type,
                veh.bike_peek_scale,
                rt.physics.fov_scale,
            ));
        }

        let Some(off) = off else {
            return;
        };

        if let Some((r2, f2, u2, p2)) = apply_offset(right, fwd, up, pos, off) {
            let write_v3 = |off: usize, v: Vec3| {
                let f = cam.add(off).cast::<f32>();
                f.write_unaligned(v.x);
                f.add(1).write_unaligned(v.y);
                f.add(2).write_unaligned(v.z);
            };
            write_v3(game::CAM_RIGHT_AT, r2);
            write_v3(game::CAM_FWD_AT, f2);
            write_v3(game::CAM_UP_AT, u2);
            write_v3(game::CAM_POS_AT, p2);
        }
    }
}

fn apply_reload(rt: &Runtime, base: usize) {
    let cfg = effective(rt.config.current);
    CONFIG_ENABLED.store(rt.config.current.enabled, Ordering::Release);
    AIRCRAFT_ENABLED.store(cfg.aircraft_enabled, Ordering::Release);
    DRIVECAM_ACTIVE.store(cfg.drivecam_active, Ordering::Release);
    firstperson::set_enabled(base, cfg.first_person_enabled);
    log_line(&format!("reloaded {}", rt.config.path().display()));
}

/// Reloads the ini in any view; the camera hook only runs while the first-person camera does.
fn watch_ini(ini: &Path, base: usize) {
    let mtime = || fs::metadata(ini).and_then(|m| m.modified()).ok();
    let mut seen = mtime();
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let now = mtime();
        if now == seen {
            continue;
        }
        // The camera hooks skip a frame while the lock is held, so the file is read before taking it
        let Some((mtime, cfg)) = ConfigWatcher::read(ini) else { continue };
        seen = now;
        let Some(rt_lock) = RUNTIME.get() else { return };
        if let Ok(mut rt) = rt_lock.lock()
            && rt.config.adopt(mtime, cfg)
        {
            apply_reload(&rt, base);
        }
    }
}

fn init_thread(dir: PathBuf) {
    let _ = LOG_PATH.set(dir.join("fp-drivecam.log"));
    let ini = dir.join("fp-drivecam.ini");
    let watcher = ConfigWatcher::new(ini.clone());
    CONFIG_ENABLED.store(watcher.current.enabled, Ordering::Release);
    AIRCRAFT_ENABLED.store(watcher.current.aircraft_enabled, Ordering::Release);
    DRIVECAM_ACTIVE.store(true, Ordering::Release); // amertune
    let first_person = effective(watcher.current).first_person_enabled;
    let _ = RUNTIME.set(Mutex::new(Runtime {
        config: watcher,
        physics: DriveCamState::default(),
        eye: EyeOffsetState::default(),
        last_eye_frame: None,
        fov: FovState::default(),
        last_fov_frame: None,
        start: Instant::now(),
        last_frame: None,
        last_game_ms: None,
        last_log: None,
        trace_path: dir.join("fp-drivecam-trace.csv"),
        trace_out: None,
        trace_rows: 0,
    }));
    log_line(&format!("fp-drivecam: loaded (config: {})", ini.display()));

    // amertune: the native program knows where the game is; nothing is searched for.
    let base = MAPPED.load(Ordering::Acquire);
    if base == 0 {
        log_line("fp-drivecam: the game's program is not mapped");
        return;
    }

    if !probe::install() {
        log_line("fp-drivecam: fault handler registration failed");
        return;
    }
    TITLE_BASE.store(base, Ordering::Release);
    let site = base + game::CAM_FINALIZE_CALL_SITE;
    let target = base + game::CAM_FINALIZE_CALL_TARGET;
    match unsafe { hook::install_call_hook(site, target, &game::CAM_FINALIZE_CALL_BYTES, on_cam_finalize) } {
        Ok(()) => log_line(&format!(
            "fp-drivecam: hooked camFirstPerson::Finalize at {site:#x} (base {base:#x})"
        )),
        Err(e) => {
            log_line(&format!("fp-drivecam: hook failed: {e}"));
            return;
        }
    }

    // amertune: no view-button toggle (its three hooks); the option switches the mod.
    unsafe {
        let anchor_slot = base + game::CAM_FP_ANCHOR_UPDATE_SLOT;
        let anchor_orig = base + game::CAM_FP_ANCHOR_UPDATE_ORIG;
        ORIG_FP_ANCHOR_UPDATE.store(anchor_orig, Ordering::Release);
        match hook::install_vtable_hook(anchor_slot, anchor_orig, on_fp_anchor_update as *const () as usize) {
            Ok(_) => log_line("fp-drivecam: 1P seat eye offset hook enabled"),
            Err(e) => log_line(&format!("fp-drivecam: 1P seat eye offset hook failed: {e}")),
        }
    }
    firstperson::set_enabled(base, first_person);
    watch_ini(&ini, base);
}

