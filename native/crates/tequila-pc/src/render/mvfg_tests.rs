use std::sync::Arc;

use super::super::fsrfg::tests::{fill, half, middle_row};
use super::super::generate::{Copies, Inputs, tests::*};
use super::super::passes::texture;
use super::super::testgpu::Gpu;
use super::*;

#[test]
fn the_pyramid_is_as_the_shader_has_it() {
    for render in [[1920, 1080], [1280, 720], [1025, 577], [1, 1]] {
        let mut size = render;
        for level in 0..=LEVELS {
            assert_eq!(level_size(render, level), size, "{render:?} {level}");
            size = size.map(|n: u32| n.div_ceil(2));
        }
    }
}

#[test]
fn a_fast_turn_has_nothing_made_for_it() {
    let far = |degrees: f32, most| turned_too_far(&view_turned(0.1), &view_turned(0.1 + degrees.to_radians()), most);
    assert!(!far(0.0, 8.0) && !far(7.5, 8.0) && far(8.5, 8.0) && far(-90.0, 8.0));
    assert!(!far(90.0, 0.0));
    assert_eq!([None, Some("5"), Some("0"), Some("?"), Some("-1")].map(degrees_of), [8.0, 5.0, 0.0, 8.0, 8.0]);
}

/// What moves is seen where it is at each picture's time, the pictures are as many as were asked for, and Direct3D has nothing to say.
#[test]
fn pictures_are_made_at_even_steps() {
    let Some(gpu) = Gpu::get() else { return };
    let size = [1280, 720];
    let format = DXGI_FORMAT_R8G8B8A8_UNORM;
    let of = |format| texture(&gpu.device, size, format).unwrap();
    let copies = Arc::new(Copies::for_tests(of(DXGI_FORMAT_R32_FLOAT), of(DXGI_FORMAT_R16G16_FLOAT)));
    let picture = of(format);
    // A bar that goes sixty points to the right each frame; what moves says so, and is nearer.
    const STEP: u32 = 60;
    let there = |x: u32| move |px: u32| (x..x + 80).contains(&px);
    for count in [1usize, 2, 5] {
        let mut context = Context::new(&gpu.device, For::of(size, format, &SAID_LARGE, &copies.depth, &copies.vectors)).expect("a context");
        let into: Vec<_> = (0..count).map(|_| of(format)).collect();
        for n in 0..4u32 {
            let x = 200 + STEP * n;
            let bar = there(x);
            fill(&gpu, &picture, format, move |px, _| if bar(px) { 0xffff_ffff } else { 0xff20_2020 });
            fill(&gpu, &copies.vectors, DXGI_FORMAT_R16G16_FLOAT, move |px, _| if bar(px) { half(-(STEP as f32)) } else { 0 });
            fill(&gpu, &copies.depth, DXGI_FORMAT_R32_FLOAT, move |px, _| if bar(px) { 0.5f32.to_bits() } else { 0.1f32.to_bits() });
            let inputs = Inputs { copies: copies.clone(), moves: true, said: SAID_LARGE, view: None, consumed: Default::default() };
            let view = view_at(0.0);
            let work = Work { picture: &picture, into: &into, inputs: &inputs, view: &view, earlier: &view, reset: n == 0, bright: false, field: None };
            let mut done = Err(String::new());
            // SAFETY: an open list; all live until it has run.
            gpu.run(|l| unsafe {
                let reads = [&picture, &copies.depth, &copies.vectors];
                let writes: Vec<_> = into.iter().collect();
                generate::turn(l, &reads, Lie::Home, Lie::Read);
                generate::turn(l, &writes, Lie::Home, Lie::Written);
                done = context.record(l, &work);
                generate::turn(l, &writes, Lie::Written, Lie::Home);
                generate::turn(l, &reads, Lie::Read, Lie::Home);
            });
            done.expect("pictures");
            for (k, made) in into.iter().enumerate() {
                let row = middle_row(&gpu, made, format);
                let white: Vec<usize> = (0..1280).filter(|&px| row[4 * px] > 128).collect();
                let (first, last) = (*white.first().expect("a bar") as f32, *white.last().unwrap() as f32);
                // (The first frame has none before it: it is shown as it is.)
                let back = if n == 0 { 0.0 } else { STEP as f32 * (1.0 - (k + 1) as f32 / (count + 1) as f32) };
                let at = x as f32 - back;
                assert!((first - at).abs() <= 3.0 && (last - at - 79.0).abs() <= 3.0, "{count} pictures, frame {n}, {k}: {first} to {last}, and not from {at}");
            }
        }
    }
    let said: Vec<_> = gpu.complaints().into_iter().filter(|s| !s.contains("only Barrier commands")).collect();
    assert!(said.is_empty(), "{}", said.join(" | "));
}
