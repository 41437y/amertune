// SPDX-License-Identifier: GPL-3.0-or-later
// Original work Copyright (C) larpcity/larp contributors (GNU GPL v3.0).
// Modifications Copyright (C) 2026 Moriz Brasco (AMER — https://github.com/MorizBrasco/amer).
//! The profile of an instrumented build (`-C profile-generate` with `--cfg larp_pgo_gen`),
//! written before the process ends. Adapted from AMER 6.0 (`larp-hle`, `modules/lifecycle.rs`).
//! In every other build [`flush`] is empty.

/// Writes the profile now: `TerminateProcess` runs no `atexit` function, and the loader's own
/// (`detach_all`) ends the other threads before the profile's would run. Written once: the
/// `atexit` one then leaves the file alone.
#[allow(unexpected_cfgs)]
#[inline(always)]
pub fn flush() {
    #[cfg(larp_pgo_gen)]
    {
        unsafe extern "C" {
            fn __llvm_profile_dump() -> i32;
        }
        // SAFETY: from the profile runtime every `-C profile-generate` build links.
        let rc = unsafe { __llvm_profile_dump() };
        tracing::info!(rc, "pgo: profile written (0 is success)");
    }
}
