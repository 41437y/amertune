//! The colours of amertune's F10, those of its classic menu (`crates/larp-hle/src/settings/look.rs`), by the names the painter ([`super::dmenu`]) has for
//! them. The panels keep their own ([`super::dfont::theme`]).
use super::dfont::Rgb;

/// The ground runs from the first to [`ROW_HI`] on the right.
pub(super) const BG: Rgb = (15, 7, 12);
pub(super) const ROW_HI: Rgb = (32, 14, 22);
pub(super) const BORDER: Rgb = (74, 38, 50);
pub(super) const DIVIDER: Rgb = (48, 24, 33);
pub(super) const GRAPH_BG: Rgb = (22, 10, 16);
pub(super) const MENU_BG: Rgb = (34, 15, 23);
/// The accent and its light form: every gradient runs from one to the other.
pub(super) const PINK: Rgb = (201, 72, 107);
pub(super) const CYAN: Rgb = (232, 140, 166);
/// The row picked, left to right.
pub(super) const PICKED: [Rgb; 2] = [(128, 30, 60), (44, 17, 29)];
/// What is on.
pub(super) const MINT: Rgb = (242, 217, 224);
pub(super) const AMBER: Rgb = (255, 184, 92);
pub(super) const CORAL: Rgb = (255, 110, 100);
pub(super) const TEXT: Rgb = (244, 240, 242);
pub(super) const LABEL: Rgb = (222, 206, 212);
pub(super) const MUTED: Rgb = (158, 138, 146);
pub(super) const WHITE: Rgb = (255, 255, 255);
