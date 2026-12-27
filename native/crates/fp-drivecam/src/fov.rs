// Copyright (c) 2026 reqlay
// SPDX-License-Identifier: MIT

use crate::config::DriveCamConfig;

const HALF_SENSOR_MM: f32 = 12.0;
pub const FOOT_VERTICAL_DEG: f32 = 54.0;
pub const VEHICLE_VERTICAL_DEG: f32 = 43.0;
const ZOOMED_VERTICAL_DEG: f32 = 20.0;
const WIDEST_VERTICAL_DEG: f32 = 130.0;
const EASE_SECS: f32 = 0.15;
const CUT_GAP_SECS: f32 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    OnFoot,
    Vehicle,
}

fn half_tan(vertical_deg: f32) -> f32 {
    (vertical_deg.to_radians() * 0.5).tan()
}

fn from_half_tan(t: f32) -> f32 {
    (2.0 * t.atan()).to_degrees()
}

pub fn vertical_of_focal(focal: f32) -> f32 {
    from_half_tan(HALF_SENSOR_MM / focal)
}

pub fn within_widest(focal: f32) -> f32 {
    focal.max(HALF_SENSOR_MM / half_tan(WIDEST_VERTICAL_DEG))
}

pub fn widen_factor(horizontal_deg: f32, base_deg: f32) -> f32 {
    let wanted = (horizontal_deg.to_radians() * 0.5).tan() * 9.0 / 16.0;
    (wanted / half_tan(base_deg)).max(1.0)
}

fn seat_change_factor(raw_deg: f32, vehicle: f32, on_foot: f32) -> f32 {
    let (from, to) = (half_tan(VEHICLE_VERTICAL_DEG), half_tan(FOOT_VERTICAL_DEG));
    let raw = half_tan(raw_deg);
    let part = (raw - from) / (to - from);
    if part <= 0.0 {
        vehicle
    } else if part >= 1.0 {
        on_foot
    } else {
        (vehicle * from + (on_foot * to - vehicle * from) * part) / raw
    }
}

fn widened(raw_deg: f32, base_deg: f32, factor: f32) -> f32 {
    if factor <= 1.0 || !(1.0..WIDEST_VERTICAL_DEG).contains(&raw_deg) {
        return raw_deg;
    }
    let weight = ((raw_deg - ZOOMED_VERTICAL_DEG) / (base_deg - ZOOMED_VERTICAL_DEG)).clamp(0.0, 1.0);
    let factor = 1.0 + (factor - 1.0) * weight;
    from_half_tan(half_tan(raw_deg) * factor).min(WIDEST_VERTICAL_DEG)
}

#[derive(Clone, Copy, Debug)]
pub struct FovState {
    factor: f32,
    view: Option<View>,
}

impl Default for FovState {
    fn default() -> Self {
        Self { factor: 1.0, view: None }
    }
}

impl FovState {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn step(
        &mut self,
        focal: f32,
        view: View,
        changing_seat: bool,
        gap_secs: Option<f32>,
        cfg: &DriveCamConfig,
    ) -> f32 {
        if !cfg.fov_enabled || !focal.is_finite() || focal.abs() <= 1e-3 {
            self.reset();
            return focal;
        }
        let raw_deg = vertical_of_focal(focal);
        let on_foot = widen_factor(cfg.fov_on_foot_deg, FOOT_VERTICAL_DEG);
        let vehicle = widen_factor(cfg.fov_vehicle_deg, VEHICLE_VERTICAL_DEG);
        let following = view == View::Vehicle && changing_seat;
        let (base_deg, wanted) = match view {
            View::OnFoot => (FOOT_VERTICAL_DEG, on_foot),
            View::Vehicle if following => (VEHICLE_VERTICAL_DEG, seat_change_factor(raw_deg, vehicle, on_foot)),
            View::Vehicle => (VEHICLE_VERTICAL_DEG, vehicle),
        };
        let cut = self.view.is_none() || gap_secs.is_none_or(|g| g > CUT_GAP_SECS);
        let part = if cut || following {
            1.0
        } else {
            1.0 - (-gap_secs.unwrap_or(0.0).max(0.0) / EASE_SECS).exp()
        };
        self.factor += (wanted - self.factor) * part;
        if (self.factor - wanted).abs() < 1e-3 {
            self.factor = wanted;
        }
        self.view = Some(view);

        let made_deg = widened(raw_deg, base_deg, self.factor);
        if made_deg == raw_deg {
            return focal;
        }
        HALF_SENSOR_MM / half_tan(made_deg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn focal_of(vertical_deg: f32) -> f32 {
        HALF_SENSOR_MM / half_tan(vertical_deg)
    }

    fn horizontal_at_16_9(vertical_deg: f32) -> f32 {
        from_half_tan(half_tan(vertical_deg) * 16.0 / 9.0)
    }

    #[test]
    fn a_later_scale_stays_within_the_widest_view() {
        let widest = focal_of(WIDEST_VERTICAL_DEG);
        let pushed = focal_of(129.0) / 1.1;
        assert!(vertical_of_focal(pushed) > WIDEST_VERTICAL_DEG);
        assert_eq!(within_widest(pushed), widest);
        assert_eq!(within_widest(focal_of(54.0)), focal_of(54.0));
    }

    fn cfg(on_foot: f32, vehicle: f32) -> DriveCamConfig {
        DriveCamConfig { fov_enabled: true, fov_on_foot_deg: on_foot, fov_vehicle_deg: vehicle, ..Default::default() }
    }

    fn made(state: &mut FovState, raw_deg: f32, view: View, changing: bool, cfg: &DriveCamConfig) -> f32 {
        horizontal_at_16_9(vertical_of_focal(state.step(focal_of(raw_deg), view, changing, Some(0.016), cfg)))
    }

    #[test]
    fn off_by_default_and_leaves_the_lens_alone() {
        let def = DriveCamConfig::default();
        assert!(!def.fov_enabled);
        let mut s = FovState::default();
        let focal = focal_of(FOOT_VERTICAL_DEG);
        assert_eq!(s.step(focal, View::OnFoot, false, None, &def), focal);
        let wide = DriveCamConfig { fov_enabled: false, ..cfg(120.0, 120.0) };
        assert_eq!(s.step(focal, View::OnFoot, false, None, &wide), focal);
    }

    #[test]
    fn the_defaults_match_the_titles_own_views() {
        let def = DriveCamConfig { fov_enabled: true, ..Default::default() };
        let mut s = FovState::default();
        for (raw, view) in [(FOOT_VERTICAL_DEG, View::OnFoot), (VEHICLE_VERTICAL_DEG, View::Vehicle)] {
            let out = vertical_of_focal(s.step(focal_of(raw), view, false, None, &def));
            assert!((out - raw).abs() < 0.1, "{view:?}: {out}");
        }
    }

    #[test]
    fn each_view_reaches_its_chosen_width() {
        let c = cfg(110.0, 120.0);
        let mut s = FovState::default();
        assert!((made(&mut s, FOOT_VERTICAL_DEG, View::OnFoot, false, &c) - 110.0).abs() < 0.05);
        s.reset();
        assert!((made(&mut s, VEHICLE_VERTICAL_DEG, View::Vehicle, false, &c) - 120.0).abs() < 0.05);
    }

    #[test]
    fn never_narrows_the_title() {
        let c = cfg(70.0, 60.0);
        let mut s = FovState::default();
        let focal = focal_of(FOOT_VERTICAL_DEG);
        assert_eq!(s.step(focal, View::OnFoot, false, None, &c), focal);
    }

    #[test]
    fn aiming_is_widened_less_and_a_scope_not_at_all() {
        let c = cfg(120.0, 120.0);
        let mut s = FovState::default();
        let hip = vertical_of_focal(s.step(focal_of(FOOT_VERTICAL_DEG), View::OnFoot, false, None, &c));
        let aim = vertical_of_focal(s.step(focal_of(40.0), View::OnFoot, false, Some(0.016), &c));
        assert!(aim > 40.0 && aim < hip, "{aim}");
        let scope = focal_of(12.0);
        assert_eq!(s.step(scope, View::OnFoot, false, Some(0.016), &c), scope);
    }

    #[test]
    fn a_sprint_kick_stays_proportional() {
        let c = cfg(110.0, 120.0);
        let mut s = FovState::default();
        let rest = vertical_of_focal(s.step(focal_of(FOOT_VERTICAL_DEG), View::OnFoot, false, None, &c));
        let kick = vertical_of_focal(s.step(focal_of(58.0), View::OnFoot, false, Some(0.016), &c));
        let made_ratio = half_tan(kick) / half_tan(rest);
        let title_ratio = half_tan(58.0) / half_tan(FOOT_VERTICAL_DEG);
        assert!((made_ratio - title_ratio).abs() < 1e-3, "{made_ratio} vs {title_ratio}");
    }

    #[test]
    fn getting_in_and_out_follows_the_titles_blend_between_the_two_widths() {
        let c = cfg(105.0, 120.0);
        let mut s = FovState::default();
        assert!((made(&mut s, FOOT_VERTICAL_DEG, View::Vehicle, true, &c) - 105.0).abs() < 0.05);
        assert!((made(&mut s, VEHICLE_VERTICAL_DEG, View::Vehicle, true, &c) - 120.0).abs() < 0.05);
        let mut prev = made(&mut s, FOOT_VERTICAL_DEG, View::Vehicle, true, &c);
        for step in 1..=22 {
            let width = made(&mut s, FOOT_VERTICAL_DEG - step as f32 * 0.5, View::Vehicle, true, &c);
            assert!(width >= prev - 1e-3 && width <= 120.05, "{step}: {width}");
            prev = width;
        }
    }

    #[test]
    fn equal_widths_hold_steady_through_a_seat_change() {
        let c = cfg(120.0, 120.0);
        let mut s = FovState::default();
        for step in 0..=22 {
            let width = made(&mut s, VEHICLE_VERTICAL_DEG + step as f32 * 0.5, View::Vehicle, true, &c);
            assert!((width - 120.0).abs() < 0.05, "{step}: {width}");
        }
    }

    #[test]
    fn seated_a_wider_title_view_stays_wider() {
        let c = cfg(105.0, 120.0);
        let mut s = FovState::default();
        made(&mut s, VEHICLE_VERTICAL_DEG, View::Vehicle, false, &c);
        let mut prev = 0.0;
        for raw in [43.0, 45.0, 48.0, 51.0] {
            let width = made(&mut s, raw, View::Vehicle, false, &c);
            assert!(width > prev, "{raw}: {width}");
            prev = width;
        }
    }

    #[test]
    fn switching_views_eases_and_a_camera_gap_cuts() {
        let c = cfg(110.0, 120.0);
        let mut s = FovState::default();
        made(&mut s, FOOT_VERTICAL_DEG, View::OnFoot, false, &c);
        let eased = made(&mut s, VEHICLE_VERTICAL_DEG, View::Vehicle, false, &c);
        assert!(eased < 119.0, "{eased}");
        let after_gap = s.step(focal_of(VEHICLE_VERTICAL_DEG), View::Vehicle, false, Some(1.0), &c);
        assert!((horizontal_at_16_9(vertical_of_focal(after_gap)) - 120.0).abs() < 0.05);
    }
}
