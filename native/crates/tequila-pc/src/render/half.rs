//! The interface's own picture and its depth at half their size, on a card short of memory whose output and screen are no larger than 1920x1080.
//!
//! The engine draws its interface into pictures of 3840x2160 whatever the output is, and the present lays them over the picture, stretched
//! (`shaders/screen.hlsl`). With an output of 1920x1080 every second row and column of them is lost there. So those textures are made at 1920x1080
//! here, and the viewports and scissors of what is drawn into them are halved. After `ui_half.rs` of amertune's classic version (GPL-3.0-or-later),
//! as its launcher
//! sets it: by itself on cards of 6 GB only. `LARP_UI_HALF=1`: on any card of under 10 GB; `=0`: all are made as the engine has them.
use std::sync::{Once, OnceLock};

use super::textures::{DEPTH, Shape, TARGET, UNORDERED};

const FULL: (u64, u32) = (3840, 2160);
const FITS: [u32; 2] = [1920, 1080];
/// Cards with this much and more keep all of it, whatever is asked.
const PLENTY: u64 = 10 << 30;
/// Up to here the classic version's launcher takes a card for one of 6 GB.
const SIX: u64 = 6800 << 20;

/// What decides, beside the texture itself.
#[derive(Clone, Copy, Debug)]
struct Here {
    /// The card's memory.
    memory: u64,
    /// What `LARP_UI_HALF` says, if anything.
    asked: Option<bool>,
    /// The size of the engine's output, and of the screen the window is on.
    output: Option<[u32; 2]>,
    screen: Option<[u32; 2]>,
}

fn is_of_interface(t: &Shape) -> bool {
    (t.width, t.height) == FULL
        && t.slices() == 1
        && !t.volume()
        && t.mips == 1
        && t.samples == 1
        && match t.format {
            28 => t.flags & (TARGET | DEPTH | UNORDERED) == TARGET | UNORDERED,
            19 | 20 => t.flags & (TARGET | DEPTH | UNORDERED) == DEPTH,
            _ => false,
        }
}

fn wanted(t: &Shape, here: Here) -> bool {
    let fits = |size: Option<[u32; 2]>| size.is_some_and(|[w, h]| w <= FITS[0] && h <= FITS[1]);
    let short = here.memory < PLENTY && here.asked.unwrap_or(here.memory <= SIX);
    is_of_interface(t) && short && fits(here.output) && fits(here.screen)
}

/// Whether the engine's texture is made at half its size. (What its output and its screen are is settled when the first one is asked for.)
pub(super) fn is(t: &Shape) -> bool {
    static HERE: OnceLock<Option<Here>> = OnceLock::new();
    if !is_of_interface(t) {
        return false;
    }
    let here = HERE.get_or_init(|| {
        let asked = std::env::var("LARP_UI_HALF").ok().map(|v| !matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"));
        let memory = super::card::memory_there()?;
        Some(Here { memory, asked, output: crate::engine::budget::output(), screen: crate::system::window::screen_size() })
    });
    let half = here.is_some_and(|here| wanted(t, here));
    if half {
        static SAID: Once = Once::new();
        SAID.call_once(|| tracing::info!("PC renderer: the interface's own pictures are made at 1920x1080, for a card short of memory and an output of that size (LARP_UI_HALF=0: at 3840x2160)"));
    }
    half
}

/// A viewport (left, top, width, height, nearest, farthest) of the whole texture on the half one. One that lies within the half one is left: it was
/// not meant for the whole.
pub(super) fn viewport(v: [f32; 6]) -> [f32; 6] {
    let [x, y, w, h, near, far] = v;
    if reaches_past(v) { [x * 0.5, y * 0.5, w * 0.5, h * 0.5, near, far] } else { v }
}

/// The scissor of a draw with viewport `v`: whatever pixel it touched is still touched.
pub(super) fn scissor(v: [f32; 6], s: [i32; 4]) -> [i32; 4] {
    let [left, top, right, bottom] = s;
    if reaches_past(v) { [left.div_euclid(2), top.div_euclid(2), (right + 1).div_euclid(2), (bottom + 1).div_euclid(2)] } else { s }
}

fn reaches_past([x, y, w, h, ..]: [f32; 6]) -> bool {
    x + w > FITS[0] as f32 || y + h > FITS[1] as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    const UI: Shape = Shape { dimension: 3, width: 3840, height: 2160, depth: 1, mips: 1, format: 28, samples: 1, flags: 5 };
    const SMALL: Here = Here { memory: 6 << 30, asked: None, output: Some([1920, 1080]), screen: Some([1920, 1080]) };

    #[test]
    fn only_a_small_card_with_a_small_output_and_screen_halves_it() {
        assert!(wanted(&UI, SMALL));
        assert!(!wanted(&UI, Here { memory: 8 << 30, ..SMALL }), "as with the classic version's launcher");
        assert!(wanted(&UI, Here { memory: 8 << 30, asked: Some(true), ..SMALL }) && !wanted(&UI, Here { asked: Some(false), ..SMALL }));
        assert!(!wanted(&UI, Here { memory: 12 << 30, asked: Some(true), ..SMALL }));
        assert!(!wanted(&UI, Here { output: Some([2560, 1440]), ..SMALL }));
        assert!(!wanted(&UI, Here { screen: Some([2560, 1440]), ..SMALL }), "the interface would be seen stretched");
        assert!(!wanted(&UI, Here { output: None, ..SMALL }) && !wanted(&UI, Here { screen: None, ..SMALL }));
    }

    #[test]
    fn nothing_but_the_interfaces_textures_is_halved() {
        assert!(is_of_interface(&Shape { format: 20, flags: 2, ..UI }) && is_of_interface(&Shape { format: 19, flags: 2, ..UI }));
        let others = [
            Shape { width: 1920, height: 1080, ..UI },
            Shape { flags: 1, ..UI },
            Shape { flags: 4, ..UI },
            Shape { format: 29, ..UI },
            Shape { mips: 2, ..UI },
            Shape { depth: 2, ..UI },
            Shape { samples: 4, ..UI },
            Shape { format: 20, flags: 6, ..UI },
            Shape { format: 53, flags: 2, ..UI },
        ];
        assert!(others.iter().all(|t| !is_of_interface(t)));
    }

    #[test]
    fn what_is_drawn_lands_on_the_half_one() {
        let whole = [0.0, 0.0, 3840.0, 2160.0, 0.0, 1.0];
        assert_eq!(viewport(whole), [0.0, 0.0, 1920.0, 1080.0, 0.0, 1.0]);
        assert_eq!(scissor(whole, [101, 7, 3001, 2160]), [50, 3, 1501, 1080]);
        let within = [0.0, 0.0, 1920.0, 1080.0, 0.0, 1.0];
        assert_eq!((viewport(within), scissor(within, [1, 1, 9, 9])), (within, [1, 1, 9, 9]));
    }
}
