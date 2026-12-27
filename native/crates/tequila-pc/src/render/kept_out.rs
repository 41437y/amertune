//! A part of the picture that AMD's frame generation leaves as it is, while the player is in a vehicle.
//!
//! It makes its pictures from the engine's movements alone. At the wheel those under and behind the vehicle follow the vehicle while the road goes
//! by, and the pictures between show a ghost of its back on the road (seen on an AMD card, 2026-12-22). DLSS's looks at the pictures too and shows
//! none. So the library is given a picture "without the interface" that differs from the real one in a rectangle: it takes what differs for
//! interface, and lays the real picture's pixels there. That part moves at the engine's own rate.
//!
//! From amertune's classic version (`larp-gpu/src/fgmask.rs`, `larp-hle/src/fg_vehicle_mask.rs`). `LARP_FG_VEHICLE_MASK`: `0` turns it off;
//! `x0,y0,x1,y1` (left, top, right, bottom, of 1) is another rectangle for all of the engine's cameras in a vehicle, `camera:x0,y0,x1,y1;...` one for
//! some of them. The large one stays the usual one: its edge has to lie where nobody looks.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;

use super::generate::{self, Lie};

type Part = [f32; 4];

const USUAL: Part = [0.18, 0.40, 0.82, 1.0];

struct Asked {
    on: bool,
    all: Part,
    cameras: Vec<(u32, Part)>,
}

fn part(text: &str) -> Option<Part> {
    let v: Vec<f32> = text.split(',').map(|p| p.trim().parse::<f32>()).collect::<Result<_, _>>().ok()?;
    let r: Part = v.try_into().ok()?;
    (r.iter().all(|x| (0.0..=1.0).contains(x)) && r[2] > r[0] && r[3] > r[1]).then_some(r)
}

impl Asked {
    fn read(text: &str) -> Asked {
        let mut asked = Asked { on: true, all: USUAL, cameras: Vec::new() };
        let text = text.trim().to_ascii_lowercase();
        if matches!(text.as_str(), "0" | "off" | "false" | "no") {
            asked.on = false;
            return asked;
        }
        for one in text.split(';') {
            match one.split_once(':') {
                Some((camera, r)) => asked.cameras.extend(camera.trim().parse().ok().zip(part(r))),
                None => asked.all = part(one).unwrap_or(asked.all),
            }
        }
        asked
    }

    fn of(&self, camera: u32) -> Part {
        self.cameras.iter().find(|(c, _)| *c == camera).map_or(self.all, |c| c.1)
    }
}

/// In thousandths, ten bits each, and the highest bit; 0: nothing is kept out.
static PART: AtomicU64 = AtomicU64::new(0);

fn packed(r: Part) -> u64 {
    r.iter().enumerate().fold(1 << 63, |all, (i, v)| all | ((v.clamp(0.0, 1.0) * 1000.0).round() as u64) << (10 * i))
}

fn unpacked(v: u64) -> Option<Part> {
    (v != 0).then(|| [0, 10, 20, 30].map(|by| (v >> by & 0x3ff) as f32 / 1000.0))
}

/// The engine chose its camera. (On its thread, each frame.)
pub(crate) fn chosen(camera: u32, through_the_eyes: bool) {
    static ASKED: OnceLock<Asked> = OnceLock::new();
    static LAST: AtomicU32 = AtomicU32::new(u32::MAX);
    let asked = ASKED.get_or_init(|| Asked::read(&std::env::var("LARP_FG_VEHICLE_MASK").unwrap_or_default()));
    let there = asked.on && !through_the_eyes && tequila_input::seated() && !tequila_input::camera_of_a_scene();
    PART.store(if there { packed(asked.of(camera)) } else { 0 }, Relaxed);
    let now = if there { camera } else { u32::MAX };
    if LAST.swap(now, Relaxed) != now && there {
        tracing::debug!(camera, part = ?asked.of(camera), "FSR's generated pictures: a camera in a vehicle (LARP_FG_VEHICLE_MASK)");
    }
}

#[cfg(test)]
pub(super) fn keep(part: Option<Part>) {
    PART.store(part.map_or(0, packed), Relaxed);
}

pub(super) fn now() -> Option<Part> {
    unpacked(PART.load(Relaxed))
}

/// How far, in pixels, the picture is moved from the rectangle's edge inwards. The library lays the real picture over its own by how much the two
/// differ: in full from a tenth apart, in part below. One pixel makes a small difference and ten a large one, so the edge is a soft one.
const EDGE: [u32; 3] = [1, 2, 4];
const INSIDE: u32 = 10;
/// How wide the soft edge is, of the picture's height.
const WIDE: f32 = 0.10;

/// What the rectangle (left, top, right, bottom, in pixels) is filled with: parts beside each other, and how far each is moved. A side of it that is
/// the picture's own has no soft edge.
fn moved(r: [u32; 4], size: [u32; 2]) -> Vec<([u32; 4], u32)> {
    let step = ((size[1] as f32 * WIDE) as u32 / EDGE.len() as u32).max(1);
    let mut all = Vec::new();
    let [mut l, mut t, mut rr, mut b] = r;
    let soft = [l > INSIDE, t > INSIDE, rr < size[0], b < size[1]].map(|soft| if soft { step } else { 0 });
    for by in EDGE {
        let [nl, nt, nr, nb] = [l + soft[0], t + soft[1], rr.saturating_sub(soft[2]), b.saturating_sub(soft[3])];
        if nr <= nl || nb <= nt {
            break;
        }
        let around = [[l, t, rr, nt], [l, nb, rr, b], [l, nt, nl, nb], [nr, nt, rr, nb]];
        all.extend(around.into_iter().filter(|p| p[2] > p[0] && p[3] > p[1]).map(|p| (p, by)));
        [l, t, rr, b] = [nl, nt, nr, nb];
    }
    all.push(([l, t, rr, b], INSIDE));
    all
}

/// The rectangle in pixels: far enough from the left and the top for what is moved into it to come from the picture.
fn pixels(r: Part, size: [u32; 2]) -> Option<[u32; 4]> {
    let at = |of: f32, n: u32| ((of * n as f32).round() as u32).min(n);
    let p = [at(r[0], size[0]).max(INSIDE), at(r[1], size[1]).max(INSIDE), at(r[2], size[0]), at(r[3], size[1])];
    (p[2] > p[0] && p[3] > p[1]).then_some(p)
}

/// Records into `ours` the picture with `part` of it moved. Not black, which the library carried past the rectangle's edges with the movements.
///
/// # Safety
/// An open list; two textures alike, of `size`, at home before and after; both live until it has run.
pub(super) unsafe fn differ(list: &ID3D12GraphicsCommandList7, picture: &ID3D12Resource, ours: &ID3D12Resource, part: Part, size: [u32; 2]) {
    let whole = |r: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: a borrowed pointer nobody releases.
        pResource: unsafe { std::mem::transmute_copy(r) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    };
    let ([w, h], within) = (size, pixels(part, size));
    let l_to_r = |[l, t, r, b]: [u32; 4]| D3D12_BOX { left: l, top: t, front: 0, right: r, bottom: b, back: 1 };
    let put = |[l, t, r, b]: [u32; 4], by: u32| {
        // SAFETY: the caller's; the boxes lie in the picture, and nothing is written twice.
        unsafe { list.CopyTextureRegion(&whole(ours), l, t, 0, &whole(picture), Some(&l_to_r([l - by, t - by, r - by, b - by]))) }
    };
    // SAFETY: the caller's.
    unsafe {
        generate::turn(list, &[ours], Lie::Home, Lie::CopiedInto);
        match within {
            None => put([0, 0, w, h], 0),
            Some(p) => {
                let around = [[0, 0, w, p[1]], [0, p[3], w, h], [0, p[1], p[0], p[3]], [p[2], p[1], w, p[3]]];
                around.into_iter().filter(|a| a[2] > a[0] && a[3] > a[1]).for_each(|a| put(a, 0));
                moved(p, size).into_iter().for_each(|(a, by)| put(a, by));
            }
        }
        generate::turn(list, &[ours], Lie::CopiedInto, Lie::Home);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_read_for_all_cameras_or_for_one() {
        assert!(!Asked::read("0").on && !Asked::read(" Off ").on);
        for usual in ["", "1", "on", "0.7,0.5,0.3,1"] {
            let asked = Asked::read(usual);
            assert!(asked.on && asked.of(1) == USUAL, "{usual}");
        }
        assert_eq!(Asked::read("0.2,0.4,0.8,1").of(3), [0.2, 0.4, 0.8, 1.0]);
        let some = Asked::read("0:0.3,0.5,0.7,1; 3:0.35,0.55,0.65,0.95; 1:bad");
        assert_eq!([0, 3, 1].map(|c| some.of(c)), [[0.3, 0.5, 0.7, 1.0], [0.35, 0.55, 0.65, 0.95], USUAL]);
    }

    #[test]
    fn it_comes_back_as_it_was_told() {
        assert_eq!(unpacked(packed(USUAL)), Some(USUAL));
        assert_eq!(unpacked(0), None);
    }

    #[test]
    fn the_part_is_filled_once_and_the_pictures_own_edge_is_not_soft() {
        let size = [2560, 1440];
        let r = pixels(USUAL, size).unwrap();
        let all = moved(r, size);
        let area = |p: &[u32; 4]| u64::from(p[2] - p[0]) * u64::from(p[3] - p[1]);
        assert_eq!(all.iter().map(|(p, _)| area(p)).sum::<u64>(), area(&r));
        for (i, (a, _)) in all.iter().enumerate() {
            assert!(all[i + 1..].iter().all(|(b, _)| a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1]), "{a:?}");
        }
        assert!(all.iter().any(|(p, by)| *by == INSIDE && p[3] == size[1]));
        assert!(all.iter().all(|(p, by)| p[0] >= *by && p[1] >= *by));
        assert_eq!(pixels([0.0, 0.0, 0.001, 0.001], size), None);
    }

    /// On the card: the picture is itself around the part, and moved within it.
    #[test]
    fn what_the_library_is_given_differs_there_and_nowhere_else() {
        use super::super::fsrfg::tests::{fill, middle_row};
        use super::super::{passes::texture, testgpu::Gpu};
        let Some(gpu) = Gpu::get() else { return };
        let (size, format) = ([1280, 720], windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM);
        let [picture, ours] = [(); 2].map(|()| texture(&gpu.device, size, format).unwrap());
        let texel = |x: u32| x * 40_503 & 0x00ff_ffff | 0xff00_0000;
        fill(&gpu, &picture, format, move |x, _| texel(x));
        // SAFETY: an open list; both live until it has run.
        gpu.run(|l| unsafe { differ(l, &picture, &ours, [0.25, 0.1, 0.75, 1.0], size) });
        let row = middle_row(&gpu, &ours, format);
        let is = |x: u32, by: u32| row[4 * x as usize..][..4] == texel(x - by).to_le_bytes();
        // (The soft edge is 24 points for each of its three steps.)
        assert!((0..320).chain(960..1280).all(|x| is(x, 0)));
        for (from, to, by) in [(320, 344, 1), (344, 368, 2), (368, 392, 4), (392, 888, 10), (888, 912, 4), (912, 936, 2), (936, 960, 1)] {
            assert!((from..to).all(|x| is(x, by)), "{from} to {to}");
        }
        let said: Vec<_> = gpu.complaints().into_iter().filter(|s| !s.contains("only Barrier commands")).collect();
        assert!(said.is_empty(), "{}", said.join(" | "));
    }
}
