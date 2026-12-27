//! amertune's own frame generation, from the engine's movements and depth: one to five pictures between two of the engine's, on any card and with
//! nobody's library.
//!
//! The newer picture's texels are carried to the time that is made (the nearest wins a place), the gaps get their movement from a pyramid that is
//! checked against the older picture's own, and each pixel is taken from both pictures where both see it, from the one that does where only one
//! does, and from the same place in both where the movements do not say what is seen. (`shaders/mvfg.hlsl`; its rules were tuned against real frames.)
//!
//! From amertune's classic version (`larp-gpu/src/mvfg.rs`, GPL-3.0-or-later), which has it from the frame generator written for the PS5 version of
//! the game. It keeps the frame before itself. Unlike there its programs are compiled ahead, and the interface is no part of its pictures.
use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

use super::dlssg::Work;
use super::generate::{self, Lie, Said, View};
use super::passes::plain;
use crate::d3d::err;

/// The most pictures to each of the engine's frames.
pub(super) const MOST: u32 = 5;

const CLEAR: usize = 0;
const PREP: usize = 1;
const KEYS: usize = 2;
const SCATTER: usize = 3;
const DOWN: usize = 4;
const UP: usize = 5;
const RESOLVE: usize = 6;
const PASSES: [&[u8]; 7] = [
    include_bytes!("../../shaders/mvfg_0.dxil"),
    include_bytes!("../../shaders/mvfg_1.dxil"),
    include_bytes!("../../shaders/mvfg_2.dxil"),
    include_bytes!("../../shaders/mvfg_3.dxil"),
    include_bytes!("../../shaders/mvfg_4.dxil"),
    include_bytes!("../../shaders/mvfg_5.dxil"),
    include_bytes!("../../shaders/mvfg_6.dxil"),
];

/// Steps of the pyramid below the size of the movements.
const LEVELS: usize = 6;
/// What one picture's programs read (the older picture, the newer, its depth and movements, the older ones') and write (the movements spread, who
/// comes to a place, the pyramid, the picture).
const READS: u32 = 6;
const TABLE: u32 = 16;
/// The tables go round: each lasts until its list has run.
const TABLES: u32 = 32;

const DEPTH_INVERTED: u32 = 1;
const IS_LIGHT: u32 = 2;
/// There is no older picture: the engine's is shown.
const AS_IT_IS: u32 = 4;

/// `LARP_MVFG_OFF`: rules of it left out, to compare.
fn left_out() -> u32 {
    static FLAGS: OnceLock<u32> = OnceLock::new();
    *FLAGS.get_or_init(|| {
        std::env::var("LARP_MVFG_OFF").map_or(0, |list| {
            list.split(',').map(str::trim).fold(0, |all, name| {
                all | match name {
                    "nogap" => 8,
                    "noedge" => 16,
                    "noshade" => 32,
                    "nocore" => 64,
                    "noboth" => 128,
                    "mvflip" => 256,
                    "nofringe" => 0x8000_0000,
                    _ => 0,
                }
            })
        })
    })
}

/// A turn of the camera past this many degrees in a frame has nothing made for it: it would show as smears. `LARP_FG_TURN_RESET`: another number, or
/// `0` for none. (amertune's launcher asks for 8 with this generator.)
fn most_degrees() -> f32 {
    static MOST: OnceLock<f32> = OnceLock::new();
    *MOST.get_or_init(|| degrees_of(std::env::var("LARP_FG_TURN_RESET").ok().as_deref()))
}

fn degrees_of(said: Option<&str>) -> f32 {
    said.and_then(|v| v.trim().parse::<f32>().ok()).filter(|d| d.is_finite() && *d >= 0.0).unwrap_or(8.0)
}

fn turned_too_far(earlier: &View, view: &View, most: f32) -> bool {
    let ([.., a, _], [.., b, _]) = (earlier.axes(), view.axes());
    let dot: f32 = (0..3).map(|i| a[i] * b[i]).sum();
    most > 0.0 && dot.clamp(-1.0, 1.0).acos().to_degrees() > most
}

/// `Constants` of the shader.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Constants {
    drawn: [u32; 2],
    drawn_before: [u32; 2],
    shown: [u32; 2],
    scale: [f32; 2],
    scale_before: [f32; 2],
    time: f32,
    level: u32,
    flags: u32,
    near: f32,
    far: f32,
    pad: u32,
}
const CONSTANTS: u32 = 16;
const _: () = assert!(size_of::<Constants>() == CONSTANTS as usize * 4);

/// What a context is made for. `render`: the most that is drawn; `copies`: how large the depth's and the movements' textures are, and their kinds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct For {
    size: [u32; 2],
    format: DXGI_FORMAT,
    render: [u32; 2],
    copies: [([u32; 2], DXGI_FORMAT); 2],
}

fn like(texture: &ID3D12Resource) -> ([u32; 2], DXGI_FORMAT) {
    // SAFETY: a plain query.
    let desc = unsafe { texture.GetDesc() };
    ([desc.Width as u32, desc.Height], desc.Format)
}

impl For {
    pub(super) fn of(size: [u32; 2], format: DXGI_FORMAT, said: &Said, depth: &ID3D12Resource, vectors: &ID3D12Resource) -> For {
        For { size, format, render: said.render, copies: [like(depth), like(vectors)] }
    }

    fn unfit(&self) -> Option<String> {
        let inside = |of: [u32; 2]| self.render[0] <= of[0] && self.render[1] <= of[1];
        if self.size.contains(&0) || self.render.contains(&0) {
            return Some("a size of nothing".into());
        }
        (!self.copies.iter().all(|c| inside(c.0))).then(|| "its depth or movements are smaller than what is drawn".into())
    }
}

/// How large step `level` of the pyramid is.
fn level_size(render: [u32; 2], level: usize) -> [u32; 2] {
    render.map(|n| n.max(1).div_ceil(1 << level))
}

/// One for all: what the programs are, whatever the pictures are like.
struct Programs {
    root: ID3D12RootSignature,
    all: Vec<ID3D12PipelineState>,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Programs {}
// SAFETY: as above.
unsafe impl Sync for Programs {}

impl Programs {
    fn get(device: &ID3D12Device) -> Result<&'static Programs, String> {
        static MADE: OnceLock<Result<Programs, String>> = OnceLock::new();
        MADE.get_or_init(|| Programs::new(device)).as_ref().map_err(Clone::clone)
    }

    fn new(device: &ID3D12Device) -> Result<Programs, String> {
        let range = |kind, count, at| D3D12_DESCRIPTOR_RANGE { RangeType: kind, NumDescriptors: count, OffsetInDescriptorsFromTableStart: at, ..Default::default() };
        let ranges = [range(D3D12_DESCRIPTOR_RANGE_TYPE_SRV, READS, 0), range(D3D12_DESCRIPTOR_RANGE_TYPE_UAV, TABLE - READS, READS)];
        let params = [
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER_0 { Constants: D3D12_ROOT_CONSTANTS { Num32BitValues: CONSTANTS, ..Default::default() } },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE { NumDescriptorRanges: ranges.len() as u32, pDescriptorRanges: ranges.as_ptr() },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
        ];
        let sampler = D3D12_STATIC_SAMPLER_DESC {
            Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
            MaxLOD: f32::MAX,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            ..Default::default()
        };
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: params.len() as u32,
            pParameters: params.as_ptr(),
            NumStaticSamplers: 1,
            pStaticSamplers: &sampler,
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        // SAFETY: the descriptions point at what is alive for the calls; the blob's bytes are used before it goes.
        unsafe {
            let mut blob = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None).map_err(err("our generator's root signature"))?;
            let blob = blob.ok_or("our generator's root signature: nothing came back")?;
            let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes).map_err(err("our generator's root signature"))?;
            let make = |code: &&[u8]| {
                device
                    .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                        pRootSignature: std::mem::transmute_copy(&root),
                        CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                        ..Default::default()
                    })
                    .map_err(err("a program of our generator"))
            };
            let all = PASSES.iter().map(make).collect::<Result<_, String>>()?;
            Ok(Programs { root, all })
        }
    }
}

/// The frame before.
struct Before {
    picture: ID3D12Resource,
    depth: ID3D12Resource,
    vectors: ID3D12Resource,
    drawn: [u32; 2],
    scale: [f32; 2],
    there: bool,
}

/// Used by one thread at a time, whoever has the screen; whoever records with it keeps it until the list has run.
pub(super) struct Context {
    pub(super) of: For,
    device: ID3D12Device,
    heap: ID3D12DescriptorHeap,
    next: u32,
    /// Where programs write between them: these lie as that for good.
    spread: ID3D12Resource,
    keys: ID3D12Resource,
    levels: Vec<ID3D12Resource>,
    before: Before,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Context {}

impl Context {
    pub(super) fn new(device: &ID3D12Device, of: For) -> Result<Context, String> {
        if let Some(why) = of.unfit() {
            return Err(why);
        }
        Programs::get(device)?;
        let written = |size| -> Result<ID3D12Resource, String> {
            let device: ID3D12Device10 = device.cast().map_err(err("a device that knows layouts"))?;
            let desc = generate::plain(size, DXGI_FORMAT_R16G16B16A16_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
            let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            let mut made = None;
            // SAFETY: a plain creation.
            unsafe { device.CreateCommittedResource3(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_BARRIER_LAYOUT_UNORDERED_ACCESS, None, None, None, &mut made) }
                .map_err(err("a texture of our generator"))?;
            made.ok_or_else(|| "no texture".into())
        };
        let keys = {
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: u64::from(of.render[0]) * u64::from(of.render[1]) * 4,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                ..Default::default()
            };
            let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            let mut made: Option<ID3D12Resource> = None;
            // SAFETY: a plain creation.
            unsafe { device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut made) }
                .map_err(err("a buffer of our generator"))?;
            made.ok_or("no buffer")?
        };
        // SAFETY: a plain creation.
        let heap = unsafe {
            device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: TABLE * TABLES,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })
        }
        .map_err(err("our generator's heap"))?;
        let copy = |(size, format)| generate::texture(device, &generate::plain(size, format, D3D12_RESOURCE_FLAG_NONE));
        tracing::info!("frame generation: ours is made for {of:?}");
        Ok(Context {
            of,
            heap,
            next: 0,
            spread: written(of.render)?,
            keys,
            levels: (0..=LEVELS).map(|l| written(level_size(of.render, l))).collect::<Result<_, _>>()?,
            before: Before {
                picture: copy((of.size, of.format))?,
                depth: copy(of.copies[0])?,
                vectors: copy(of.copies[1])?,
                drawn: [0; 2],
                scale: [0.0; 2],
                there: false,
            },
            device: device.clone(),
        })
    }

    /// The descriptors of the picture that goes `into`; the table's place on the card.
    fn table(&mut self, work: &Work, into: &ID3D12Resource) -> D3D12_GPU_DESCRIPTOR_HANDLE {
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        let first = self.next % TABLES * TABLE;
        self.next = self.next.wrapping_add(1);
        // SAFETY: plain questions about a live heap.
        let (step, cpu, gpu) = unsafe {
            let step = self.device.GetDescriptorHandleIncrementSize(kind);
            (step, self.heap.GetCPUDescriptorHandleForHeapStart().ptr, self.heap.GetGPUDescriptorHandleForHeapStart().ptr)
        };
        let at = |n: u32| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu + ((first + n) * step) as usize };
        let copies = &work.inputs.copies;
        let read = [&self.before.picture, work.picture, &copies.depth, &copies.vectors, &self.before.depth, &self.before.vectors];
        let written: Vec<_> = std::iter::once((6, &self.spread)).chain((8..).zip(&self.levels)).chain([(15, into)]).collect();
        // SAFETY: views of live textures and of a live buffer, in places of our heap that no list uses any more.
        unsafe {
            for (n, texture) in (0..).zip(read) {
                let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: plain(like(texture).1),
                    ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
                };
                self.device.CreateShaderResourceView(texture, Some(&desc), at(n));
            }
            for (n, texture) in written {
                let desc = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                    Format: plain(like(texture).1),
                    ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
                    Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_UAV::default() },
                };
                self.device.CreateUnorderedAccessView(texture, None::<&ID3D12Resource>, Some(&desc), at(n));
            }
            let keys = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: DXGI_FORMAT_R32_UINT,
                ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_UAV { NumElements: self.of.render[0] * self.of.render[1], ..Default::default() },
                },
            };
            self.device.CreateUnorderedAccessView(&self.keys, None::<&ID3D12Resource>, Some(&keys), at(7));
        }
        D3D12_GPU_DESCRIPTOR_HANDLE { ptr: gpu + u64::from(first * step) }
    }

    /// Records the pictures between the last frame's and this one's, at even steps.
    ///
    /// # Safety
    /// As [`super::dlssg::Feature::record`]: what is read lies as what programs read, what is written as what they write, and stays so.
    pub(super) unsafe fn record(&mut self, list: &ID3D12GraphicsCommandList7, work: &Work) -> Result<(), String> {
        let (said, copies) = (&work.inputs.said, &work.inputs.copies);
        let inside = said.render[0] <= self.of.render[0] && said.render[1] <= self.of.render[1] && !said.render.contains(&0);
        let same = like(work.picture) == (self.of.size, self.of.format) && [like(&copies.depth), like(&copies.vectors)] == self.of.copies;
        if !inside || !same || work.into.len() > MOST as usize || work.into.iter().any(|t| like(t).0 != self.of.size) {
            return Err(format!("{:?} drawn does not fit {:?}", said.render, self.of));
        }
        let programs = Programs::get(&self.device)?;
        let or_one = |v: f32| if v == 0.0 { 1.0 } else { v };
        let scale = said.vectors_scale.map(or_one);
        let there = self.before.there && !work.reset && !turned_too_far(work.earlier, work.view, most_degrees());
        let mut flags = left_out() | if said.inverted { DEPTH_INVERTED } else { 0 };
        flags |= if plain(self.of.format) == DXGI_FORMAT_R16G16B16A16_FLOAT { IS_LIGHT } else { 0 };
        flags |= if there { 0 } else { AS_IT_IS };
        let base = Constants {
            drawn: said.render,
            drawn_before: if there { self.before.drawn } else { said.render },
            shown: self.of.size,
            scale,
            scale_before: if there { self.before.scale } else { scale },
            time: 0.5,
            flags,
            near: said.planes[0],
            far: said.planes[1],
            ..Default::default()
        };
        let tables: Vec<_> = work.into.iter().map(|into| self.table(work, into)).collect();
        let before = [&self.before.picture, &self.before.depth, &self.before.vectors];
        let run = |pass: usize, table: D3D12_GPU_DESCRIPTOR_HANDLE, c: &Constants, [w, h]: [u32; 2]| {
            // SAFETY: the caller's; our programs, constants on our stack and a table that was just filled.
            unsafe {
                list.SetPipelineState(&programs.all[pass]);
                list.SetComputeRoot32BitConstants(0, CONSTANTS, std::ptr::from_ref(c).cast(), 0);
                list.SetComputeRootDescriptorTable(1, table);
                list.Dispatch(w.div_ceil(8), h.div_ceil(8), 1);
            }
            behind(list);
        };
        // SAFETY: the caller's; all of ours lives as long as this, which whoever records keeps until the list has run.
        unsafe {
            generate::turn(list, &before, Lie::Home, Lie::Read);
            // (A list before this may have written them, and this one is behind it.)
            behind(list);
            list.SetDescriptorHeaps(&[Some(self.heap.clone())]);
            list.SetComputeRootSignature(&programs.root);
            if there && let Some(&table) = tables.first() {
                run(PREP, table, &base, said.render);
            }
            for (n, &table) in tables.iter().enumerate() {
                let c = Constants { time: (n + 1) as f32 / (tables.len() + 1) as f32, ..base };
                if there {
                    run(CLEAR, table, &c, said.render);
                    run(KEYS, table, &c, said.render);
                    run(SCATTER, table, &c, said.render);
                    (0..LEVELS).for_each(|l| run(DOWN, table, &Constants { level: l as u32, ..c }, level_size(said.render, l + 1)));
                    (0..LEVELS).rev().for_each(|l| run(UP, table, &Constants { level: l as u32, ..c }, level_size(said.render, l)));
                }
                run(RESOLVE, table, &c, self.of.size);
            }
            // This frame is the one before from here on.
            let now = [work.picture, &copies.depth, &copies.vectors];
            generate::turn(list, &before, Lie::Read, Lie::CopiedInto);
            generate::turn(list, &now, Lie::Read, Lie::Home);
            now.iter().zip(before).for_each(|(from, to)| list.CopyResource(to, *from));
            generate::turn(list, &now, Lie::Home, Lie::Read);
            generate::turn(list, &before, Lie::CopiedInto, Lie::Home);
        }
        (self.before.drawn, self.before.scale, self.before.there) = (said.render, scale, true);
        Ok(())
    }
}

/// What programs wrote is there for the next.
fn behind(list: &ID3D12GraphicsCommandList7) {
    let barrier = D3D12_GLOBAL_BARRIER {
        SyncBefore: D3D12_BARRIER_SYNC_COMPUTE_SHADING,
        SyncAfter: D3D12_BARRIER_SYNC_COMPUTE_SHADING,
        AccessBefore: D3D12_BARRIER_ACCESS_UNORDERED_ACCESS,
        AccessAfter: D3D12_BARRIER_ACCESS_UNORDERED_ACCESS,
    };
    let group = D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_GLOBAL, NumBarriers: 1, Anonymous: D3D12_BARRIER_GROUP_0 { pGlobalBarriers: &barrier } };
    // SAFETY: an open list of ours; the barrier is there for the call.
    unsafe { list.Barrier(&[group]) };
}

#[cfg(test)]
#[path = "mvfg_tests.rs"]
mod tests;
