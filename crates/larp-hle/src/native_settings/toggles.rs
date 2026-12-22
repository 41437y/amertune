//! The Settings screen's switches, from rdtg's Native Settings 0.2.1 (GPL-3.0), adapted from BBC Mods.
//! https://github.com/fxceless/bbc-mods/blob/9108854f6254a2a5c5243adb77928286bdcb8805/src/native_screen.rs

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

use super::widgets::{BASE, GENERATION, GENERATION_BIT, LABEL, PushBool, PushU32, Vtables, apply, row};

static SYNCING: AtomicBool = AtomicBool::new(false);

// The game reads the first 0x58 bytes. The plugin owns the last two fields.
#[repr(C)]
struct Toggle {
    main: *const [usize; 10],
    name: *const [usize; 5],
    help: *const [usize; 9],
    order: u32,
    label: u32,
    description: u32,
    _hashes: [u32; 4],
    widget: u32,
    visibility: u8,
    enabled: u8,
    modified: u8,
    _reserved: [u8; 13],
    iface: *const [usize; 2],
    tag: u32,
    value: u8,
    _pad: [u8; 3],
    slot: usize,
    generation: u32,
}

const _: () = {
    assert!(std::mem::offset_of!(Toggle, iface) == 0x48);
    assert!(std::mem::offset_of!(Toggle, value) == 0x54);
    assert!(std::mem::offset_of!(Toggle, slot) == 0x58);
};

pub(super) struct ToggleVtables {
    main: [usize; 10],
    name: [usize; 5],
    help: [usize; 9],
    iface: [usize; 2],
}

impl ToggleVtables {
    pub(super) fn new(base: usize) -> Self {
        Self {
            main: [
                destroy::<0> as *const () as usize,
                base + 0x239_F880,
                base + 0x238_1F50,
                base + 0x239_EE10,
                base + 0x239_EE40,
                base + 0x18_AB70,
                base + 0x224_D620,
                base + 0x4380,
                visibility as *const () as usize,
                sync as *const () as usize,
            ],
            name: [
                destroy::<8> as *const () as usize,
                base + 0x239_ECA0,
                base + 0x42_6320,
                base + 0x1_CEF0,
                base + 0x239_ECB0,
            ],
            help: [
                destroy::<16> as *const () as usize,
                base + 0x239_EB80,
                base + 0x222_1120,
                base + 0x239_EB90,
                base + 0x222_1120,
                base + 0x4810,
                base + 0x4380,
                base + 0x4810,
                base + 0x4380,
            ],
            iface: [
                destroy::<0x48> as *const () as usize,
                changed as *const () as usize,
            ],
        }
    }
}

unsafe extern "system" fn destroy<const OFFSET: usize>(sub: *mut u8, flags: u32) -> *mut c_void {
    if sub.is_null() {
        return std::ptr::null_mut();
    }
    let item = unsafe { sub.sub(OFFSET).cast::<Toggle>() };
    if flags & 1 != 0 {
        unsafe { drop(Box::from_raw(item)) };
    }
    item.cast()
}

unsafe extern "system" fn visibility(item: *mut Toggle) -> u8 {
    if item.is_null() {
        return 0;
    }
    unsafe { (*item).visibility = u8::from(row((*item).slot).locked) };
    1
}

unsafe extern "system" fn changed(iface: *mut u8, _arg2: usize, _arg3: usize, field: *mut u8) {
    if iface.is_null() || SYNCING.load(Ordering::Acquire) || field != unsafe { iface.add(0xC) } {
        return;
    }
    let item = unsafe { iface.sub(0x48).cast::<Toggle>() };
    unsafe { apply((*item).slot, usize::from((*item).value != 0)) };
}

unsafe extern "system" fn sync(item: *mut Toggle, binding: *mut c_void) {
    if item.is_null() {
        return;
    }
    let base = BASE.load(Ordering::Relaxed);
    let push_hash: PushU32 = unsafe { std::mem::transmute(base + 0x23A_38E0) };
    let push_bool: PushBool = unsafe { std::mem::transmute(base + 0x239_EEE0) };
    let set_bool: unsafe extern "system" fn(*mut u8, u8, u32) =
        unsafe { std::mem::transmute(base + 0x22D_A9F0) };
    let stock_sync: unsafe extern "system" fn(*mut Toggle, *mut c_void) =
        unsafe { std::mem::transmute(base + 0x239_EEC0) };
    unsafe {
        let current = row((*item).slot);
        let generation = GENERATION.load(Ordering::Acquire);
        if (*item).generation != generation {
            (*item).generation = generation;
            let label = (*item).label ^ GENERATION_BIT;
            let description = (*item).description ^ GENERATION_BIT;
            if !binding.is_null() {
                push_hash(&raw mut (*item).label, label, binding, 0xACEC_22BE);
                push_hash(
                    &raw mut (*item).description,
                    description,
                    binding,
                    0x2A6B_6DFE,
                );
            }
            (*item).label = label;
            (*item).description = description;
        }
        let desired = u8::from(current.current != 0);
        if (*item).value != desired {
            let previous = SYNCING.swap(true, Ordering::AcqRel);
            set_bool(&raw mut (*item).value, desired, 0);
            SYNCING.store(previous, Ordering::Release);
        }
        stock_sync(item, binding);
        push_bool(
            &raw mut (*item).enabled,
            u8::from(!current.locked),
            binding,
            0x769B_5CD3,
        );
        push_bool(&raw mut (*item).modified, current.modified(), binding, 0x654F_7DF1);
    }
}

pub(super) fn make(vtables: &'static Vtables, slot: usize, order: u32) -> *mut c_void {
    let native = &vtables.toggle;
    let current = row(slot);
    let label = LABEL + 2 * slot as u32;
    Box::into_raw(Box::new(Toggle {
        main: &native.main,
        name: &native.name,
        help: &native.help,
        order,
        label,
        description: label + 1,
        _hashes: [0; 4],
        widget: 0x21FD_55A2,
        visibility: u8::from(current.locked),
        enabled: u8::from(!current.locked),
        modified: current.modified(),
        _reserved: [0; 13],
        iface: &native.iface,
        tag: 0x471B_54F1,
        value: u8::from(current.current != 0),
        _pad: [0; 3],
        slot,
        generation: GENERATION.load(Ordering::Acquire),
    }))
    .cast()
}
