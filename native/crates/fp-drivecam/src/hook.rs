// Copyright (c) 2026 reqlay
// SPDX-License-Identifier: MIT

use std::sync::atomic::{AtomicU64, Ordering};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, CONTEXT_CONTROL_AMD64, FlushInstructionCache, GetThreadContext};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_READWRITE,
    VirtualAlloc, VirtualProtect,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, OpenThread, ResumeThread, Sleep, SuspendThread,
    THREAD_GET_CONTEXT, THREAD_SUSPEND_RESUME,
};

pub type CamFinalizeCallback = unsafe extern "C" fn(cam: *mut u8, xmm0: *mut f32);

fn alloc_near(near: usize) -> Option<*mut u8> {
    const GRANULARITY: usize = 0x1_0000;
    const MAX_DIST: usize = 0x7000_0000;
    let base = near & !(GRANULARITY - 1);
    for step in 1..(MAX_DIST / GRANULARITY) {
        let delta = step * GRANULARITY;
        for cand in [base.checked_sub(delta), base.checked_add(delta)] {
            let Some(addr) = cand else { continue };
            if !(0x1000_0000..0x0000_7fff_f000_0000).contains(&addr) {
                continue;
            }
            let p = unsafe { VirtualAlloc(addr as *const _, 4096, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) };
            if !p.is_null() {
                return Some(p.cast::<u8>());
            }
        }
    }
    None
}

#[repr(C)]
pub struct Regs {
    pub xmm: [[u64; 2]; 6],
    _pad: u64,
    pub r11: u64,
    pub r10: u64,
    pub r9: u64,
    pub r8: u64,
    pub rdx: u64,
    pub rcx: u64,
    pub rax: u64,
    pub rflags: u64,
    pub ret: u64,
}

pub type RegsCallback = unsafe extern "C" fn(regs: *mut Regs);

pub type ReturnCallback = unsafe extern "C" fn(rax: u64, slot: *mut u64);

const ARG_RSI: [u8; 3] = [0x48, 0x89, 0xf1];
const ARG_REGS: [u8; 5] = [0x48, 0x8d, 0x4c, 0x24, 0x20];

fn build_thunk(callback: usize, resume: usize) -> Vec<u8> {
    build_thunk_with(&ARG_RSI, callback, &[], resume)
}

fn build_thunk_with(first_arg: &[u8], callback: usize, stolen: &[u8], resume: usize) -> Vec<u8> {
    let mut c = Vec::with_capacity(192);
    // pushfq; push rax, rcx, rdx, r8..r11
    c.extend([0x9c, 0x50, 0x51, 0x52, 0x41, 0x50, 0x41, 0x51, 0x41, 0x52, 0x41, 0x53]);
    // sub rsp, 0x88 (0x20 shadow + 6*0x10 xmm0..5 + 8 align)
    c.extend([0x48, 0x81, 0xec, 0x88, 0x00, 0x00, 0x00]);
    for x in 0..6u8 {
        // movdqu [rsp + 0x20 + 0x10*x], xmmN
        c.extend([0xf3, 0x0f, 0x7f, 0x44 | (x << 3), 0x24, 0x20 + 0x10 * x]);
    }
    c.extend_from_slice(first_arg);
    // lea rdx, [rsp + 0x20]
    c.extend([0x48, 0x8d, 0x54, 0x24, 0x20]);
    // mov rax, callback; call rax
    c.extend([0x48, 0xb8]);
    c.extend((callback as u64).to_le_bytes());
    c.extend([0xff, 0xd0]);
    for x in 0..6u8 {
        // movdqu xmmN, [rsp + 0x20 + 0x10*x]
        c.extend([0xf3, 0x0f, 0x6f, 0x44 | (x << 3), 0x24, 0x20 + 0x10 * x]);
    }
    // add rsp, 0x88
    c.extend([0x48, 0x81, 0xc4, 0x88, 0x00, 0x00, 0x00]);
    // pop r11..r8, rdx, rcx, rax; popfq
    c.extend([0x41, 0x5b, 0x41, 0x5a, 0x41, 0x59, 0x41, 0x58, 0x5a, 0x59, 0x58, 0x9d]);
    c.extend_from_slice(stolen);
    // jmp qword ptr [rip + 0]; dq resume
    c.extend([0xff, 0x25, 0x00, 0x00, 0x00, 0x00]);
    c.extend((resume as u64).to_le_bytes());
    c
}

pub unsafe fn install_call_hook(
    site: usize,
    target: usize,
    expected: &[u8; 5],
    callback: CamFinalizeCallback,
) -> Result<(), String> {
    let current = unsafe { std::slice::from_raw_parts(site as *const u8, 5) };
    if current != expected {
        return Err(format!("bytes at {site:#x} are {current:02x?}, expected {expected:02x?}"));
    }

    unsafe { branch_to_thunk(site, 0xe8, &build_thunk(callback as usize, target)) }
}

pub unsafe fn install_regs_call_hook(site: usize, target: usize, callback: RegsCallback) -> Result<(), String> {
    let current = unsafe { std::slice::from_raw_parts(site as *const u8, 5) };
    let dest = (site as i64 + 5 + i64::from(i32::from_le_bytes([current[1], current[2], current[3], current[4]]))) as usize;
    if current[0] != 0xe8 || dest != target {
        return Err(format!("bytes at {site:#x} are {current:02x?}, expected a call to {target:#x}"));
    }
    let thunk = build_thunk_with(&ARG_REGS, callback as usize, &[], target);
    unsafe { branch_to_thunk(site, 0xe8, &thunk) }
}

/// Hooks the function at func, whose first instructions are entry (position-independent, at least 5 bytes).
pub unsafe fn install_entry_hook(func: usize, entry: &[u8], callback: RegsCallback) -> Result<(), String> {
    let current = unsafe { std::slice::from_raw_parts(func as *const u8, entry.len()) };
    if entry.len() < 5 || current != entry {
        return Err(format!("bytes at {func:#x} are {current:02x?}, expected {entry:02x?}"));
    }
    let thunk = build_thunk_with(&ARG_REGS, callback as usize, entry, func + entry.len());
    unsafe { branch_to_thunk(func, 0xe9, &thunk) }
}

pub fn return_stub(callback: ReturnCallback) -> Result<usize, String> {
    let mut c = Vec::with_capacity(64);
    // sub rsp, 8 (return slot); push rax; push rdx; sub rsp, 0x38; movdqu [rsp + 0x20], xmm0
    c.extend([0x48, 0x83, 0xec, 0x08, 0x50, 0x52, 0x48, 0x83, 0xec, 0x38, 0xf3, 0x0f, 0x7f, 0x44, 0x24, 0x20]);
    // mov rcx, rax; lea rdx, [rsp + 0x48]; mov rax, callback; call rax
    c.extend([0x48, 0x89, 0xc1, 0x48, 0x8d, 0x54, 0x24, 0x48, 0x48, 0xb8]);
    c.extend((callback as usize as u64).to_le_bytes());
    c.extend([0xff, 0xd0]);
    // movdqu xmm0, [rsp + 0x20]; add rsp, 0x38; pop rdx; pop rax; ret
    c.extend([0xf3, 0x0f, 0x6f, 0x44, 0x24, 0x20, 0x48, 0x83, 0xc4, 0x38, 0x5a, 0x58, 0xc3]);
    unsafe { place_code(None, &c) }
}

pub unsafe fn patch_bytes(at: usize, old: &[u8], new: &[u8]) -> Result<(), String> {
    let current = unsafe { std::slice::from_raw_parts(at as *const u8, old.len()) };
    if current == new {
        return Ok(());
    }
    if current != old {
        return Err(format!("bytes at {at:#x} are {current:02x?}, expected {old:02x?}"));
    }
    unsafe { write_code(at, new) }
}

unsafe fn place_code(near: Option<usize>, bytes: &[u8]) -> Result<usize, String> {
    let page = match near {
        Some(at) => alloc_near(at).ok_or_else(|| "failed to allocate near thunk page".to_owned())?,
        None => {
            let p = unsafe { VirtualAlloc(std::ptr::null(), 4096, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) };
            if p.is_null() {
                return Err("failed to allocate stub page".to_owned());
            }
            p.cast::<u8>()
        }
    };
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), page, bytes.len());
        let mut old = 0u32;
        if VirtualProtect(page as *const _, 4096, PAGE_EXECUTE_READ, &mut old) == 0 {
            return Err("VirtualProtect(RX) on thunk page failed".to_owned());
        }
        FlushInstructionCache(GetCurrentProcess(), page as *const _, bytes.len());
    }
    Ok(page as usize)
}

unsafe fn branch_to_thunk(site: usize, opcode: u8, thunk: &[u8]) -> Result<(), String> {
    let thunk_addr = unsafe { place_code(Some(site), thunk)? };
    let rel = (thunk_addr as i64) - ((site + 5) as i64);
    let rel32 = i32::try_from(rel).map_err(|_| "thunk out of rel32 range".to_owned())?;
    let mut patch = [0u8; 5];
    patch[0] = opcode;
    patch[1..5].copy_from_slice(&rel32.to_le_bytes());
    unsafe { write_code(site, &patch) }
}

unsafe fn write_code(at: usize, bytes: &[u8]) -> Result<(), String> {
    unsafe {
        // Threads stop first so nothing can undo the unprotect
        let frozen = Frozen::outside(at..at + bytes.len());
        let mut old = 0u32;
        if VirtualProtect(at as *const _, bytes.len(), PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            drop(frozen);
            return Err(format!("VirtualProtect(RWX) at {at:#x} failed"));
        }
        let qword = at & !7;
        if at - qword + bytes.len() <= 8 {
            let cell = &*(qword as *const AtomicU64);
            let mut v = cell.load(Ordering::Acquire).to_le_bytes();
            v[at - qword..at - qword + bytes.len()].copy_from_slice(bytes);
            cell.store(u64::from_le_bytes(v), Ordering::Release);
        } else {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len());
        }
        VirtualProtect(at as *const _, bytes.len(), old, &mut old);
        FlushInstructionCache(GetCurrentProcess(), at as *const _, bytes.len());
    }
    Ok(())
}

struct Frozen(Vec<HANDLE>);

impl Frozen {
    fn outside(range: std::ops::Range<usize>) -> Self {
        let ids = other_thread_ids();
        for _ in 0..50 {
            let frozen = Self::suspend(&ids);
            if !frozen.any_inside(&range) {
                return frozen;
            }
            drop(frozen);
            unsafe { Sleep(1) };
        }
        Self::suspend(&ids)
    }

    /// Never allocates once a thread is suspended, as a suspended thread may hold the heap lock.
    fn suspend(ids: &[u32]) -> Self {
        let mut held = Vec::with_capacity(ids.len());
        for &id in ids {
            unsafe {
                let h = OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT, 0, id);
                if h.is_null() {
                    continue;
                }
                if SuspendThread(h) == u32::MAX {
                    CloseHandle(h);
                } else {
                    held.push(h);
                }
            }
        }
        Self(held)
    }

    /// Reading the context also waits for each suspension to take effect.
    fn any_inside(&self, range: &std::ops::Range<usize>) -> bool {
        self.0.iter().any(|&h| unsafe {
            let mut ctx: CONTEXT = std::mem::zeroed();
            ctx.ContextFlags = CONTEXT_CONTROL_AMD64;
            GetThreadContext(h, &mut ctx) != 0 && range.contains(&(ctx.Rip as usize))
        })
    }
}

impl Drop for Frozen {
    fn drop(&mut self) {
        for &h in &self.0 {
            unsafe {
                ResumeThread(h);
                CloseHandle(h);
            }
        }
    }
}

fn other_thread_ids() -> Vec<u32> {
    let mut ids = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snap == INVALID_HANDLE_VALUE {
            return ids;
        }
        let (pid, me) = (GetCurrentProcessId(), GetCurrentThreadId());
        let mut te: THREADENTRY32 = std::mem::zeroed();
        te.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
        let mut more = Thread32First(snap, &mut te) != 0;
        while more {
            if te.th32OwnerProcessID == pid && te.th32ThreadID != me {
                ids.push(te.th32ThreadID);
            }
            more = Thread32Next(snap, &mut te) != 0;
        }
        CloseHandle(snap);
    }
    ids
}

pub unsafe fn install_vtable_hook(
    slot: usize,
    expected_target: usize,
    replacement: usize,
) -> Result<usize, String> {
    let current = unsafe { (slot as *const usize).read_unaligned() };
    if current != expected_target {
        return Err(format!(
            "vtable slot {slot:#x} holds {current:#x}, expected {expected_target:#x}"
        ));
    }
    unsafe {
        let frozen = Frozen::outside(slot..slot + 8);
        let mut old = 0u32;
        if VirtualProtect(slot as *const _, 8, PAGE_READWRITE, &mut old) == 0 {
            drop(frozen);
            return Err("VirtualProtect(RW) on vtable slot failed".to_owned());
        }
        (slot as *mut usize).write_unaligned(replacement);
        VirtualProtect(slot as *const _, 8, old, &mut old);
    }
    Ok(current)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn patch_survives_another_thread_reprotecting_the_page() {
        let page = unsafe { VirtualAlloc(std::ptr::null(), 4096, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) } as usize;
        let stop = AtomicBool::new(false);
        std::thread::scope(|s| {
            s.spawn(|| {
                let mut old = 0u32;
                while !stop.load(Ordering::Relaxed) {
                    unsafe { VirtualProtect(page as *const _, 4096, PAGE_EXECUTE_READ, &mut old) };
                }
            });
            for i in 0..200u8 {
                unsafe { write_code(page + 6, &[i; 4]).unwrap() };
            }
            stop.store(true, Ordering::Relaxed);
        });
    }
}
