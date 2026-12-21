//! AMD's shader compiler (`amdxc64.dll`) sometimes reads near a null pointer while it
//! makes a pipeline and takes the whole game down. The title's pipelines are made here
//! inside a structured exception frame (`d3d12ma/seh_guard.c`): such a fault in the
//! compiler's own code becomes a failed creation, as if the driver had refused the
//! pipeline, and its draws are dropped like those of any refused one. Writes, other
//! modules' faults and every other exception go on to Windows as before.
//!
//! From VODKA 0.8 (skuza-oss/vodka, `pipeline/compiler_guard.rs`, GPL-3.0), adapted from
//! iceboerg00/larp-amd fdfe2bd via VGLALALA/vodka-rdna bbd26617. `LARP_COMPILER_GUARD=0`
//! calls the driver directly.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use windows::Win32::Graphics::Direct3D12::{
    D3D12_COMPUTE_PIPELINE_STATE_DESC, D3D12_GRAPHICS_PIPELINE_STATE_DESC, D3D12_PIPELINE_STATE_STREAM_DESC,
    ID3D12Device, ID3D12Device2, ID3D12PipelineState,
};
use windows::core::Result;

/// Faults caught since the start.
static CAUGHT: AtomicU64 = AtomicU64::new(0);

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = !matches!(
            std::env::var("LARP_COMPILER_GUARD").as_deref().map(str::trim),
            Ok("0" | "off" | "false")
        );
        tracing::info!(on, "pipelines: AMD compiler guard (LARP_COMPILER_GUARD; a read fault in amdxc64.dll fails the pipeline instead of the game)");
        on
    })
}

#[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
mod seh {
    use std::ffi::c_void;

    use windows::Win32::Graphics::Direct3D12::*;
    use windows::core::{GUID, HRESULT, Interface, Result};

    #[repr(C)]
    #[derive(Default)]
    pub(super) struct Fault {
        pub instruction: usize,
        pub module_base: usize,
        pub read_address: usize,
    }

    unsafe extern "C" {
        fn larp_guard_compute(
            device: *mut c_void,
            desc: *const D3D12_COMPUTE_PIPELINE_STATE_DESC,
            iid: *const GUID,
            out: *mut *mut c_void,
            fault: *mut Fault,
        ) -> HRESULT;
        fn larp_guard_graphics(
            device: *mut c_void,
            desc: *const D3D12_GRAPHICS_PIPELINE_STATE_DESC,
            iid: *const GUID,
            out: *mut *mut c_void,
            fault: *mut Fault,
        ) -> HRESULT;
        fn larp_guard_stream(
            device: *mut c_void,
            desc: *const D3D12_PIPELINE_STATE_STREAM_DESC,
            iid: *const GUID,
            out: *mut *mut c_void,
            fault: *mut Fault,
        ) -> HRESULT;
    }

    pub(super) enum Desc<'a> {
        Compute(&'a ID3D12Device, &'a D3D12_COMPUTE_PIPELINE_STATE_DESC),
        Graphics(&'a ID3D12Device, &'a D3D12_GRAPHICS_PIPELINE_STATE_DESC),
        Stream(&'a ID3D12Device2, &'a D3D12_PIPELINE_STATE_STREAM_DESC),
    }

    /// One guarded creation; `fault` says what was caught, if anything.
    pub(super) unsafe fn create(desc: Desc<'_>, fault: &mut Fault) -> Result<ID3D12PipelineState> {
        let mut out = std::ptr::null_mut();
        let iid = &ID3D12PipelineState::IID;
        // SAFETY: each arm pairs a description with the device method made for it; the
        // C shim makes one synchronous call and never calls back into Rust.
        let hr = unsafe {
            match desc {
                Desc::Compute(device, d) => larp_guard_compute(device.as_raw(), d, iid, &mut out, fault),
                Desc::Graphics(device, d) => larp_guard_graphics(device.as_raw(), d, iid, &mut out, fault),
                Desc::Stream(device, d) => larp_guard_stream(device.as_raw(), d, iid, &mut out, fault),
            }
        };
        hr.ok()?;
        // SAFETY: a successful call returned the ID3D12PipelineState it was asked for.
        Ok(unsafe { ID3D12PipelineState::from_raw(out) })
    }
}

#[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
fn guarded(kind: &str, desc: seh::Desc<'_>) -> Result<ID3D12PipelineState> {
    let mut fault = seh::Fault::default();
    // SAFETY: the caller's description points at live data for the call.
    let made = unsafe { seh::create(desc, &mut fault) };
    if fault.module_base != 0 {
        let n = CAUGHT.fetch_add(1, Ordering::Relaxed) + 1;
        tracing::error!(
            kind,
            caught = n,
            at = %format_args!("amdxc64.dll+{:#x}", fault.instruction - fault.module_base),
            read = %format_args!("{:#x}", fault.read_address),
            "pipelines: AMD's shader compiler faulted (0xc0000005); this pipeline is refused and its draws dropped, the game goes on"
        );
    }
    made
}

/// `CreateComputePipelineState`, guarded on AMD's compiler.
pub(super) unsafe fn compute(device: &ID3D12Device, desc: &D3D12_COMPUTE_PIPELINE_STATE_DESC) -> Result<ID3D12PipelineState> {
    #[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
    if enabled() {
        return guarded("compute", seh::Desc::Compute(device, desc));
    }
    // SAFETY: the caller's description points at live data for the call.
    unsafe { device.CreateComputePipelineState(desc) }
}

/// `CreateGraphicsPipelineState`, guarded on AMD's compiler.
pub(super) unsafe fn graphics(device: &ID3D12Device, desc: &D3D12_GRAPHICS_PIPELINE_STATE_DESC) -> Result<ID3D12PipelineState> {
    #[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
    if enabled() {
        return guarded("graphics", seh::Desc::Graphics(device, desc));
    }
    // SAFETY: as above.
    unsafe { device.CreateGraphicsPipelineState(desc) }
}

/// `CreatePipelineState` (a stream), guarded on AMD's compiler.
pub(super) unsafe fn stream(device: &ID3D12Device2, desc: &D3D12_PIPELINE_STATE_STREAM_DESC) -> Result<ID3D12PipelineState> {
    #[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
    if enabled() {
        return guarded("stream", seh::Desc::Stream(device, desc));
    }
    // SAFETY: as above.
    unsafe { device.CreatePipelineState(desc) }
}

/// Faults the guard has caught since the start.
#[allow(dead_code)]
pub(crate) fn caught() -> u64 {
    CAUGHT.load(Ordering::Relaxed)
}
