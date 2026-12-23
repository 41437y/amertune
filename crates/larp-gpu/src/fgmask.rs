//! amertune (2026-12-22): a part of the screen kept out of frame generation
//! while the player is in a vehicle, for AMD's (and DittoSR's) generator.
//!
//! FSR's frame generation makes its frames from the title's motion vectors
//! alone. At the wheel, under and behind the player's vehicle, the title's
//! vectors there follow the vehicle while the road goes by, and the
//! generated frames paste a ghost of the vehicle's back on the road (seen on
//! an AMD card, 2026-12-22). DLSS's generator, which also looks at the
//! pictures, does not show it, and is left alone.
//!
//! The way out: in the colour without the interface (`crate::hudless`) the
//! rectangle is made to differ from the picture ([`apply`]). The generator takes what differs between that
//! colour and the presented frame for interface, and lays the real frame's
//! pixels there over each frame it makes: that part of the screen moves at
//! the title's own rate, without the ghost.
//!
//! `larp_hle` sets the rectangle ([`set`]) from the camera thread: the
//! player in a vehicle, a gameplay camera, not first person; one rectangle
//! for each of the title's vehicle cameras. `None` everywhere else.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use windows::Win32::Graphics::Direct3D12::{
    D3D12_BOX, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_TEXTURE_COPY_LOCATION,
    D3D12_TEXTURE_COPY_LOCATION_0, D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX, ID3D12GraphicsCommandList,
    ID3D12Resource,
};

/// The rectangle, in thousandths of the screen (x0, y0, x1, y1, 10 bits
/// each from bit 0); 0: none.
static RECT: AtomicU64 = AtomicU64::new(0);

fn pack(r: [f32; 4]) -> u64 {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 1000.0).round() as u64 & 0x3ff;
    1 << 63 | q(r[0]) | q(r[1]) << 10 | q(r[2]) << 20 | q(r[3]) << 30
}

fn unpack(v: u64) -> Option<[f32; 4]> {
    if v == 0 {
        return None;
    }
    let f = |s: u32| ((v >> s) & 0x3ff) as f32 / 1000.0;
    let r = [f(0), f(10), f(20), f(30)];
    (r[2] > r[0] && r[3] > r[1]).then_some(r)
}

/// The rectangle to keep out (fractions of the screen: left, top, right,
/// bottom), or `None`.
pub fn set(rect: Option<[f32; 4]>) {
    RECT.store(rect.map_or(0, pack), Ordering::Relaxed);
}

/// The rectangle now, while a generator that reads motion vectors only runs.
pub(crate) fn now() -> Option<[f32; 4]> {
    use crate::dlssfg::Generator;
    // DittoSR shows the colour without the interface as its picture: a
    // changed rectangle there would be seen. AMD's own generator only.
    if crate::dlssfg::running() != Some(Generator::Fsr) {
        return None;
    }
    unpack(RECT.load(Ordering::Relaxed))
}

/// Textures of ours replaced after a change of size, kept for good: a list
/// still in flight may name them (a change of size is rare).
static RETIRED: Mutex<Vec<ID3D12Resource>> = Mutex::new(Vec::new());

fn retire(t: Option<ID3D12Resource>) {
    if let Some(t) = t {
        RETIRED.lock().unwrap_or_else(|e| e.into_inner()).push(t);
    }
}

/// How far (pixels, up and to the left) the picture is moved, from the
/// rectangle's edge inwards: a soft edge in [`BANDS`] bands, then the core.
///
/// AMD's generator lays the real frame over its own by how much the two
/// colours differ: in full from a tenth apart, in part below
/// (`CalculateStaticContentFactor`, FidelityFX SDK frameinterpolation). A
/// picture moved by one pixel differs a little from the real one, by ten a
/// lot: the bands fade the real frame in over the edge.
const SHIFTS: [u32; 4] = [1, 2, 4, 10];
/// The soft edge's bands; their width all together, a fraction of the
/// screen's height.
const BANDS: usize = 3;
const EDGE: f32 = 0.10;

/// The parts of the rectangle `[left, top, right, bottom]` (pixels) to fill
/// and the move of each, none overlapping: rings from the edge in, sides on
/// the screen's own edge left out of the rings.
fn regions(r: [u32; 4], size: [u32; 2]) -> Vec<([u32; 4], u32)> {
    let edge = ((size[1] as f32 * EDGE) as u32 / BANDS as u32).max(1);
    let max = *SHIFTS.iter().max().unwrap_or(&0);
    let mut out = Vec::new();
    let [mut l, mut t, mut rr, mut b] = r;
    // Sides that are the screen's own edge are not faded.
    let (fl, ft, fr, fb) = (l > max, t > max, rr < size[0], b < size[1]);
    for &shift in &SHIFTS[..BANDS] {
        let (nl, nt) = (if fl { l + edge } else { l }, if ft { t + edge } else { t });
        let (nr, nb) = (if fr { rr.saturating_sub(edge) } else { rr }, if fb { b.saturating_sub(edge) } else { b });
        if nr <= nl || nb <= nt {
            break;
        }
        // Top and bottom strips across, then the left and right ones between.
        if nt > t {
            out.push(([l, t, rr, nt], shift));
        }
        if b > nb {
            out.push(([l, nb, rr, b], shift));
        }
        if nl > l {
            out.push(([l, nt, nl, nb], shift));
        }
        if rr > nr {
            out.push(([nr, nt, rr, nb], shift));
        }
        (l, t, rr, b) = (nl, nt, nr, nb);
    }
    if rr > l && b > t {
        out.push(([l, t, rr, b], SHIFTS[BANDS]));
    }
    out
}

/// Into `copy` (the colour without the interface, a copy destination in
/// `list`), the rectangle filled with `source` (the same picture, a copy
/// source in `list`, same size and format) moved by a few pixels
/// ([`SHIFTS`]), when there is one; true if recorded.
///
/// Not black (the first try, 2026-12-22): the generator moves the colour
/// without the interface with the motion vectors before it lays the real
/// frame's pixels over it, and black carried past the rectangle's edges
/// showed as black blocks at the bottom of the screen. The moved picture,
/// carried past the edges, looks like the road around.
pub(crate) fn apply(list: &ID3D12GraphicsCommandList, copy: &ID3D12Resource, source: &ID3D12Resource) -> bool {
    let Some(r) = now() else { return false };
    // SAFETY: a live texture.
    let desc = unsafe { copy.GetDesc() };
    let (w, h) = (desc.Width as f32, desc.Height as f32);
    let max = *SHIFTS.iter().max().unwrap_or(&0);
    let px = |v: f32, size: f32| ((v * size).round() as u32).min(size as u32);
    let rect = [px(r[0], w).max(max), px(r[1], h).max(max), px(r[2], w), px(r[3], h)];
    if rect[2] <= rect[0] || rect[3] <= rect[1] {
        return false;
    }
    let from = D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: a borrowed pointer the location never releases.
        pResource: unsafe { std::mem::transmute_copy(source) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    };
    let to = D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: as above.
        pResource: unsafe { std::mem::transmute_copy(copy) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    };
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, Ordering::Relaxed) {
        tracing::info!(
            width = desc.Width,
            height = desc.Height,
            "frame generation: the part of the screen kept out at the wheel is in use (FSR; LARP_FG_VEHICLE_MASK)"
        );
    }
    for ([l, t, r, b], shift) in regions(rect, [desc.Width as u32, desc.Height]) {
        let from_box = D3D12_BOX { left: l - shift, top: t - shift, front: 0, right: r - shift, bottom: b - shift, back: 1 };
        // SAFETY: an open list; ours a copy destination, `source` a copy
        // source of the same size and format, two resources; the boxes lie
        // in both (the rectangle starts past the largest move) and the
        // destinations do not overlap.
        unsafe { list.CopyTextureRegion(&to, l, t, 0, &from, Some(&from_box)) };
    }
    true
}

/// The kept picture with the rectangle changed ([`apply`]), in a texture of ours,
/// in the state of a compute read: the colour without the interface for
/// AMD's generator where the title gave none (`crate::hudless` found no
/// interface composite to copy in front of, as on an AMD card with its
/// interface in a plane of its own, 2026-12-22). What differs from the
/// picture is only the rectangle: the generator lays the real frame there
/// and generates the rest as it did. `kept` is in the state of a compute
/// read in `list` and is left so.
pub(crate) fn masked_kept(list: &ID3D12GraphicsCommandList, kept: &ID3D12Resource) -> Option<ID3D12Resource> {
    now()?;
    use windows::Win32::Graphics::Direct3D12::{D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE};
    static MASKED: Mutex<Option<(u64, u32, i32, ID3D12Resource)>> = Mutex::new(None);
    // SAFETY: a live texture.
    let desc = unsafe { kept.GetDesc() };
    let ours = {
        let mut held = MASKED.lock().unwrap_or_else(|e| e.into_inner());
        match held.as_ref() {
            Some((w, h, f, t)) if *w == desc.Width && *h == desc.Height && *f == desc.Format.0 => t.clone(),
            _ => {
                let mut d = desc;
                d.Flags = D3D12_RESOURCE_FLAG_NONE;
                d.Alignment = 0;
                let t = crate::dlssfg::texture(&d, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)?;
                tracing::info!(
                    width = desc.Width,
                    height = desc.Height,
                    "frame generation: no colour without the interface from the title; the part of the screen \
                     kept out at the wheel goes by a copy of the picture (FSR; LARP_FG_VEHICLE_MASK)"
                );
                retire(held.replace((desc.Width, desc.Height, desc.Format.0, t.clone())).map(|h| h.3));
                t
            }
        }
    };
    use crate::host::transition;
    // SAFETY: an open list; `kept` in a compute read's state, ours at rest
    // in the same; both brought back to it.
    unsafe {
        list.ResourceBarrier(&[
            transition(kept, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_COPY_SOURCE),
            transition(&ours, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_COPY_DEST),
        ]);
        list.CopyResource(&ours, kept);
    }
    apply(list, &ours, kept);
    // SAFETY: as above.
    unsafe {
        list.ResourceBarrier(&[
            transition(kept, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
            transition(&ours, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
        ]);
    }
    Some(ours)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_regions_cover_the_rectangle_once_without_the_screens_edges_faded() {
        let size = [2560u32, 1440];
        let r = [717u32, 648, 1843, 1440];
        let parts = regions(r, size);
        let mut covered = 0u64;
        for (a, _) in &parts {
            covered += u64::from(a[2] - a[0]) * u64::from(a[3] - a[1]);
            for (b, _) in &parts {
                if a != b {
                    assert!(a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1], "{a:?} {b:?}");
                }
            }
        }
        assert_eq!(covered, u64::from(r[2] - r[0]) * u64::from(r[3] - r[1]));
        // The screen's bottom is not faded: the outer band reaches it.
        assert!(parts.iter().any(|(a, s)| a[3] == 1440 && *s == 1 && a[0] == 717));
    }

    #[test]
    fn a_rectangle_comes_back_as_it_went_within_a_thousandth() {
        let r = unpack(pack([0.3, 0.5, 0.7, 1.0])).unwrap();
        for (a, b) in r.iter().zip([0.3, 0.5, 0.7, 1.0]) {
            assert!((a - b).abs() < 0.001, "{r:?}");
        }
        assert!(unpack(0).is_none());
        assert!(unpack(pack([0.7, 0.5, 0.3, 1.0])).is_none());
    }
}
