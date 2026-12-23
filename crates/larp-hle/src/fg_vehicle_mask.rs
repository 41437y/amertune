//! amertune (2026-12-22): the part of the screen kept out of FSR's frame
//! generation while the player is in a vehicle (`larp_gpu::fgmask`): one
//! rectangle for each of the title's vehicle cameras, none on foot, in first
//! person, in a cinematic camera or out of play.
//!
//! `LARP_FG_VEHICLE_MASK`: `0` / `off` turns it off. Otherwise rectangles
//! in fractions of the screen (left, top, right, bottom): `x0,y0,x1,y1` for
//! every camera, or `camera:x0,y0,x1,y1;camera:...` for the title's vehicle
//! cameras one by one (a camera not named keeps the default). The title's
//! view mode stays the same for its three vehicle cameras (seen 2026-12-22);
//! the camera is the one its camera list shows, logged when it changes in a
//! vehicle, to name them.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

/// Under and behind the vehicle, wide: the ghost seen on an AMD card at the
/// title's first vehicle camera, with room for the others.
const DEFAULT: [f32; 4] = [0.18, 0.40, 0.82, 1.0];
/// The title's first-person view mode (`crate::firstperson`).
const FIRST_PERSON: u32 = 2;

struct Config {
    on: bool,
    all: [f32; 4],
    modes: Vec<(u32, [f32; 4])>,
}

fn rect(text: &str) -> Option<[f32; 4]> {
    let v: Vec<f32> = text.split(',').map(|p| p.trim().parse::<f32>()).collect::<Result<_, _>>().ok()?;
    let r: [f32; 4] = v.try_into().ok()?;
    (r.iter().all(|x| (0.0..=1.0).contains(x)) && r[2] > r[0] && r[3] > r[1]).then_some(r)
}

fn parse(value: Option<&str>) -> Config {
    let mut c = Config { on: true, all: DEFAULT, modes: Vec::new() };
    let Some(v) = value.map(str::trim).filter(|v| !v.is_empty()) else { return c };
    if matches!(v.to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no") {
        c.on = false;
        return c;
    }
    if matches!(v.to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes") {
        return c;
    }
    for part in v.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        match part.split_once(':') {
            Some((m, r)) => {
                if let (Ok(m), Some(r)) = (m.trim().parse::<u32>(), rect(r)) {
                    c.modes.push((m, r));
                }
            }
            None => {
                if let Some(r) = rect(part) {
                    c.all = r;
                }
            }
        }
    }
    c
}

fn config() -> &'static Config {
    static C: OnceLock<Config> = OnceLock::new();
    C.get_or_init(|| parse(std::env::var("LARP_FG_VEHICLE_MASK").ok().as_deref()))
}

fn for_mode(c: &Config, mode: u32) -> [f32; 4] {
    c.modes.iter().find(|(m, _)| *m == mode).map_or(c.all, |(_, r)| *r)
}

/// From the camera selector (`crate::firstperson::selecting`), with the
/// title's view mode as it stands.
pub fn update(mode: u32, camera: u32) {
    let c = config();
    let in_vehicle = c.on
        && mode != FIRST_PERSON
        && crate::vehicle::seat() != crate::vehicle::Seat::None
        && !crate::vehicle::is_cinematic_camera_active();
    static LAST: AtomicU32 = AtomicU32::new(u32::MAX);
    let key = if in_vehicle { camera.min(0xffff) | mode.min(0xffff) << 16 } else { u32::MAX };
    if LAST.swap(key, Ordering::Relaxed) != key && in_vehicle {
        tracing::info!(mode, camera, rect = ?for_mode(c, camera), "frame generation: vehicle camera (LARP_FG_VEHICLE_MASK)");
    }
    larp_gpu::fgmask::set(in_vehicle.then(|| for_mode(c, camera)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangles_are_read_for_every_camera_or_one_by_one() {
        assert!(!parse(Some("0")).on);
        let c = parse(None);
        assert!(c.on && c.all == DEFAULT);
        let c = parse(Some("0.2,0.4,0.8,1"));
        assert_eq!(c.all, [0.2, 0.4, 0.8, 1.0]);
        let c = parse(Some("0:0.3,0.5,0.7,1; 3:0.35,0.55,0.65,0.95; 1:bad"));
        assert_eq!(for_mode(&c, 0), [0.3, 0.5, 0.7, 1.0]);
        assert_eq!(for_mode(&c, 3), [0.35, 0.55, 0.65, 0.95]);
        assert_eq!(for_mode(&c, 1), DEFAULT);
        assert!(rect("0.7,0.5,0.3,1").is_none());
    }
}
