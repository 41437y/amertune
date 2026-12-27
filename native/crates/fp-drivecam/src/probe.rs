// Copyright (c) 2026 reqlay
// SPDX-License-Identifier: MIT

use std::mem::MaybeUninit;

use windows_sys::Win32::Foundation::{EXCEPTION_ACCESS_VIOLATION, STATUS_GUARD_PAGE_VIOLATION};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, EXCEPTION_CONTINUE_EXECUTION, EXCEPTION_POINTERS,
};

const EXCEPTION_CONTINUE_SEARCH: i32 = 0;

// Leaf routine touching only volatile registers, so redirecting RIP on a fault needs no unwinding
std::arch::global_asm!(
    ".globl fp_probe_copy",
    "fp_probe_copy:",
    "    test r8, r8",
    "    jz fp_probe_copy_done",
    "fp_probe_copy_load:",
    "    mov al, byte ptr [rdx]",
    "    mov byte ptr [rcx], al",
    "    inc rdx",
    "    inc rcx",
    "    dec r8",
    "    jnz fp_probe_copy_load",
    "fp_probe_copy_done:",
    "    mov eax, 1",
    "    ret",
    "fp_probe_copy_fail:",
    "    xor eax, eax",
    "    ret",
    ".globl fp_probe_copy_load",
    ".globl fp_probe_copy_fail",
);

unsafe extern "C" {
    fn fp_probe_copy(dst: *mut u8, src: *const u8, len: usize) -> u32;
    static fp_probe_copy_load: u8;
    static fp_probe_copy_fail: u8;
}

unsafe extern "system" fn on_fault(info: *mut EXCEPTION_POINTERS) -> i32 {
    unsafe {
        let code = (*(*info).ExceptionRecord).ExceptionCode;
        let ctx = (*info).ContextRecord;
        if (code == EXCEPTION_ACCESS_VIOLATION || code == STATUS_GUARD_PAGE_VIOLATION)
            && (*ctx).Rip == &raw const fp_probe_copy_load as u64
        {
            (*ctx).Rip = &raw const fp_probe_copy_fail as u64;
            return EXCEPTION_CONTINUE_EXECUTION;
        }
    }
    EXCEPTION_CONTINUE_SEARCH
}

pub fn install() -> bool {
    unsafe { !AddVectoredExceptionHandler(1, Some(on_fault)).is_null() }
}

/// T must be valid for every bit pattern.
pub unsafe fn read<T: Copy>(at: u64) -> Option<T> {
    let mut out = MaybeUninit::<T>::uninit();
    let ok = unsafe { fp_probe_copy(out.as_mut_ptr().cast(), at as *const u8, size_of::<T>()) };
    (ok != 0).then(|| unsafe { out.assume_init() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_returns_value_from_mapped_memory_and_none_from_unmapped() {
        assert!(install());
        let value: [u32; 2] = [0xdead_beef, 0x0123_4567];
        let at = value.as_ptr() as u64;
        assert_eq!(unsafe { read::<u32>(at) }, Some(0xdead_beef));
        assert_eq!(unsafe { read::<[u32; 2]>(at) }, Some(value));
        assert_eq!(unsafe { read::<u64>(0x10) }, None);
        assert_eq!(unsafe { read::<u8>(0x0000_7fff_ffff_0000) }, None);
    }
}
