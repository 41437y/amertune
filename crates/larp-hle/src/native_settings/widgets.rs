//! The game's Settings screen with the F10 menu's tabs and rows: its
//! widgets and hooks, from rdtg's Native Settings 0.2.1 (GPL-3.0), adapted
//! from CNF's Graphics menu and fxceless/bbc-mods at
//! 9108854f6254a2a5c5243adb77928286bdcb8805. The rows are the F10 menu's
//! (`super::catalog`), changed as it changes them.

use super::catalog::{GRAPHICS, Kind as RowKind, View};
use super::toggles;
use std::collections::{HashMap, HashSet};
use std::ffi::{CString, c_char, c_void};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

const TAB_CALL: usize = 0x23A_551C;
const TAB_CALL_BYTES: [u8; 5] = [0xE8, 0x6F, 0, 0, 0];
const FILL_TABS: usize = 0x23A_5590;
const FILL_ROWS: usize = 0x239_D470;
const UPDATE: usize = 0x23A_5BF0;
const TAB_TYPE: usize = 0x324_A400;
const TEXT: usize = 0x375_D280;
const ROW_BYTES: &[u8] = &[
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0xB8,
    0x01, 0x00, 0x00,
];
const UPDATE_BYTES: &[u8] = &[
    0x56, 0x48, 0x83, 0xEC, 0x20, 0x80, 0xB9, 0x8C, 0x1B, 0x00, 0x00, 0x01, 0x48, 0x89, 0xCE,
];
const TEXT_BYTES: &[u8] = &[
    0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x40, 0x45, 0x31, 0xC9, 0x31, 0xF6,
];
const TAB_TYPE_BYTES: &[u8] = &[0x56, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x89, 0xCE];

// Use separate text IDs for tabs, headers, and rows.
const HEADER: u32 = 0xBF1D_0000;
pub(super) const LABEL: u32 = 0xBF1C_0000;
pub(super) const GENERATION_BIT: u32 = 0x8000;

const GRAPHICS_TITLE: u32 = 0x9A46_CDB1;
pub(super) static BASE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_ROWS: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_UPDATE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_TAB_TYPE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_TEXT: AtomicUsize = AtomicUsize::new(0);
static ENABLED: AtomicBool = AtomicBool::new(false);
static DIRTY: AtomicBool = AtomicBool::new(false);
pub(super) static GENERATION: AtomicU32 = AtomicU32::new(0);
static VTABLES: OnceLock<Vtables> = OnceLock::new();
static REGISTRY: OnceLock<Mutex<Registry>> = OnceLock::new();
static STRINGS: OnceLock<Mutex<HashSet<CString>>> = OnceLock::new();

const fn title_token(category: u32) -> u32 {
    if category == GRAPHICS {
        GRAPHICS_TITLE
    } else {
        category + 0x100
    }
}

fn enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

#[allow(dead_code)]
pub(crate) fn disable() {
    ENABLED.store(false, Ordering::Release);
}

#[derive(Default)]
struct Registry {
    rows: HashMap<usize, Row>,
    header_slots: HashMap<String, u32>,
    headers: Vec<usize>,
}

#[derive(Clone, Copy)]
pub(super) struct Row {
    pub(super) current: i32,
    pub(super) max: i32,
    pub(super) default: Option<i32>,
    pub(super) locked: bool,
    pub(super) kind: RowKind,
    pub(super) label: usize,
    pub(super) description: usize,
}

impl Row {
    pub(super) fn modified(self) -> u8 {
        u8::from(!self.locked && self.default.is_some_and(|default| self.current != default))
    }
}

const EMPTY: Row = Row {
    current: 0,
    max: 0,
    default: None,
    locked: true,
    kind: RowKind::Choice,
    label: 0,
    description: 0,
};

fn text_address(text: String) -> usize {
    let Ok(text) = CString::new(text) else {
        return 0;
    };
    let mut strings = STRINGS
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = strings.get(&text) {
        return existing.as_ptr() as usize;
    }
    let address = text.as_ptr() as usize;
    strings.insert(text);
    address
}

fn registry() -> std::sync::MutexGuard<'static, Registry> {
    REGISTRY
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

pub(super) fn row(slot: usize) -> Row {
    registry().rows.get(&slot).copied().unwrap_or(EMPTY)
}

fn publish(category: u32) -> (Vec<(u32, Vec<usize>)>, bool) {
    let sections = super::catalog::sections(category);
    let mut registry = registry();
    let mut published = Vec::with_capacity(sections.len());
    let mut changed_widget = false;
    for (label, rows) in sections {
        let slots: Vec<_> = rows.iter().map(|(slot, _)| *slot).collect();
        let header = if let Some(&existing) = registry.header_slots.get(&label) {
            existing
        } else {
            let header = HEADER + registry.headers.len() as u32;
            registry.headers.push(text_address(label.clone()));
            registry.header_slots.insert(label.clone(), header);
            header
        };
        for (slot, view) in rows {
            let View { title, help, current, max, default, kind, locked } = view;
            let fresh = Row {
                current, max, default, locked, kind,
                label: text_address(title),
                description: text_address(help),
            };
            if let Some(previous) = registry.rows.insert(slot, fresh) {
                // The title owns the widgets already there: a row that
                // now needs another one makes the page again.
                changed_widget |= (previous.kind == RowKind::Toggle) != (fresh.kind == RowKind::Toggle);
            }
        }
        published.push((header, slots));
    }
    GENERATION.fetch_add(1, Ordering::Release);
    (published, changed_widget)
}

/// A row given its value, as the F10 menu gives it; every page shown is
/// made again at the next update.
pub(super) fn apply(index: usize, choice: usize) {
    if !enabled() {
        return;
    }
    if index >= super::keys::FIRST {
        if !row(index).locked {
            super::keys::set(index, choice);
        }
    } else if !row(index).locked && !crate::settings::native_set(index, choice) {
        tracing::warn!("game settings menu: a change before the settings were read is left out");
    }
    DIRTY.store(true, Ordering::Release);
}

/// Something changed the F10 menu's values: the page shown is made again.
pub fn changed_elsewhere() {
    DIRTY.store(true, Ordering::Release);
}

#[repr(C)]
struct SectionInfo {
    header: u32,
    order: u32,
}

#[repr(C)]
struct Section {
    capacity: u32,
    count: u32,
    items: *mut *mut c_void,
    header: u32,
    order: u32,
    _tail: [u8; 8],
}

// Native slider layout. The last two fields belong to the plugin.
#[repr(C)]
struct Slider {
    vtable0: *const [usize; 10],
    vtable1: *const [usize; 5],
    vtable2: *const [usize; 9],
    order: u32,
    label: u32,
    description: u32,
    _other_hashes: [u32; 4],
    widget: u32,
    visibility: u8,
    enabled: u8,
    modified: u8,
    _reserved: [u8; 0x1d],
    slider_style: u32,
    _reserved_style: u32,
    iface: *const [usize; 2],
    value: i32,
    min: i32,
    max: i32,
    step: i32,
    value_from_min: i32,
    range: i32,
    row: usize,
    generation: u32,
}

const _: () = {
    assert!(size_of::<SectionInfo>() == 8);
    assert!(size_of::<Section>() == 0x20);
    assert!(std::mem::offset_of!(Section, items) == 8);
    assert!(std::mem::offset_of!(Slider, label) == 0x1C);
    assert!(std::mem::offset_of!(Slider, widget) == 0x34);
    assert!(std::mem::offset_of!(Slider, visibility) == 0x38);
    assert!(std::mem::offset_of!(Slider, slider_style) == 0x58);
    assert!(std::mem::offset_of!(Slider, iface) == 0x60);
    assert!(std::mem::offset_of!(Slider, value) == 0x68);
    assert!(std::mem::offset_of!(Slider, row) == 0x80);
};

pub(super) struct Vtables {
    main: [usize; 10],
    name: [usize; 5],
    help: [usize; 9],
    iface: [usize; 2],
    pub(super) toggle: toggles::ToggleVtables,
}

impl Vtables {
    fn new(base: usize) -> Self {
        Self {
            toggle: toggles::ToggleVtables::new(base),
            main: [
                destroy::<0> as *const () as usize,
                base + 0x23A_34A0,
                base + 0x238_1C20,
                base + 0x23A_34D0,
                base + 0x23A_3510,
                base + 0x23A_3530,
                base + 0x22F_BBA0,
                init_slider as *const () as usize,
                slider_visibility as *const () as usize,
                sync_slider as *const () as usize,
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
                destroy::<0x60> as *const () as usize,
                slider_apply as *const () as usize,
            ],
        }
    }
}

unsafe extern "system" fn destroy<const OFFSET: usize>(
    subobject: *mut u8,
    flags: u32,
) -> *mut c_void {
    if subobject.is_null() {
        return std::ptr::null_mut();
    }
    let slider = unsafe { subobject.sub(OFFSET).cast::<Slider>() };
    if flags & 1 != 0 {
        unsafe { drop(Box::from_raw(slider)) };
    }
    slider.cast()
}

unsafe extern "system" fn init_slider(slider: *mut Slider) {
    let current = row(unsafe { (*slider).row });
    unsafe {
        (*slider).value = current.current;
        (*slider).value_from_min = current.current;
        (*slider).enabled = u8::from(!current.locked);
        (*slider).modified = current.modified();
    }
}

unsafe extern "system" fn slider_visibility(slider: *mut Slider) -> u8 {
    let current = row(unsafe { (*slider).row });
    unsafe { (*slider).visibility = u8::from(current.locked) };
    1
}

unsafe extern "system" fn slider_apply(iface: *mut u8) {
    if iface.is_null() {
        return;
    }
    let slider = unsafe { iface.sub(0x60).cast::<Slider>() };
    let (index, value) = unsafe { ((*slider).row, (*slider).value) };
    if let Ok(choice) = usize::try_from(value) {
        apply(index, choice);
    }
}

pub(super) type PushI32 = unsafe extern "system" fn(*mut i32, i32, *mut c_void, u32);
pub(super) type PushU32 = unsafe extern "system" fn(*mut u32, u32, *mut c_void, u32);
pub(super) type PushBool = unsafe extern "system" fn(*mut u8, u8, *mut c_void, u32);

unsafe extern "system" fn sync_slider(slider: *mut Slider, binding: *mut c_void) {
    let current = row(unsafe { (*slider).row });
    let base = BASE.load(Ordering::Relaxed);
    let generation = GENERATION.load(Ordering::Acquire);
    let push_number: PushI32 = unsafe { std::mem::transmute(base + 0x23A_38E0) };
    let push_hash: PushU32 = unsafe { std::mem::transmute(base + 0x23A_38E0) };
    let push_bool: PushBool = unsafe { std::mem::transmute(base + 0x239_EEE0) };

    unsafe {
        let changed = (*slider).generation != generation;
        if changed {
            (*slider).generation = generation;
            let label = (*slider).label ^ GENERATION_BIT;
            let description = (*slider).description ^ GENERATION_BIT;
            if !binding.is_null() {
                push_hash(&raw mut (*slider).label, label, binding, 0xACEC_22BE);
                push_hash(
                    &raw mut (*slider).description,
                    description,
                    binding,
                    0x2A6B_6DFE,
                );
            }
            (*slider).label = label;
            (*slider).description = description;
        }
        push_bool(
            &raw mut (*slider).enabled,
            u8::from(!current.locked),
            binding,
            0x769B_5CD3,
        );
        push_bool(
            &raw mut (*slider).modified,
            current.modified(),
            binding,
            0x654F_7DF1,
        );
        push_number(&raw mut (*slider).max, current.max, binding, 0x2463_6400);
        // The game can set Value silently. Notify the binding manager after an edit.
        for (field, key) in [
            (&raw mut (*slider).value, 0xF4E5_3011),
            (&raw mut (*slider).value_from_min, 0x3DBC_F2F4),
        ] {
            if changed && *field == current.current {
                *field = current.current.wrapping_sub(1);
            }
            push_number(field, current.current, binding, key);
            *field = current.current;
        }
        push_number(
            &raw mut (*slider).range,
            current.max.max(1),
            binding,
            0x3790_F4F2,
        );
    }
}

fn slider(vtables: &'static Vtables, index: usize, order: u32) -> Box<Slider> {
    let current = row(index);
    let label = LABEL + 2 * index as u32;
    let (widget, slider_style) = if current.kind == RowKind::Slider {
        // The title supplies this style when Slider metadata omits one.
        (0x80F3_187A, 0x0D2A_5170)
    } else {
        (0xE870_16BD, 0)
    };
    Box::new(Slider {
        vtable0: &vtables.main,
        vtable1: &vtables.name,
        vtable2: &vtables.help,
        order,
        label,
        description: label + 1,
        _other_hashes: [0; 4],
        widget,
        visibility: u8::from(current.locked),
        enabled: u8::from(!current.locked),
        modified: current.modified(),
        _reserved: [0; 0x1d],
        slider_style,
        _reserved_style: 0,
        iface: &vtables.iface,
        value: current.current,
        min: 0,
        max: current.max,
        step: 1,
        value_from_min: current.current,
        range: current.max.max(1),
        row: index,
        generation: GENERATION.load(Ordering::Acquire),
    })
}

unsafe extern "system" fn fill_tabs(menu: *mut c_void) {
    let base = BASE.load(Ordering::Relaxed);
    let stock: unsafe extern "system" fn(*mut c_void) =
        unsafe { std::mem::transmute(base + FILL_TABS) };
    unsafe { stock(menu) };
    if menu.is_null() || !enabled() {
        return;
    }
    let add: unsafe extern "system" fn(*mut c_void, *const u32, u32, u32, u32) =
        unsafe { std::mem::transmute(base + 0x23A_5790) };
    for tab in super::catalog::TABS.iter().filter(|tab| tab.custom) {
        unsafe { add(menu, &tab.id, tab.id, title_token(tab.id), tab.id) };
    }
}
unsafe extern "system" fn fill_rows(page: *mut u8, category: *const u32) {
    let original: unsafe extern "system" fn(*mut u8, *const u32) =
        unsafe { std::mem::transmute(ORIGINAL_ROWS.load(Ordering::Acquire)) };
    if !enabled() || page.is_null() || category.is_null() {
        unsafe { original(page, category) };
        return;
    }
    let category_id = unsafe { *category };
    let Some(tab) = super::catalog::tab(category_id) else {
        unsafe { original(page, category) };
        return;
    };

    let base = BASE.load(Ordering::Relaxed);
    let add_section: unsafe extern "system" fn(*mut u8, *const SectionInfo) -> *mut Section =
        unsafe { std::mem::transmute(base + 0x239_E120) };
    let grow: unsafe extern "system" fn(*mut Section, u32) =
        unsafe { std::mem::transmute(base + 0x22B_E480) };
    let sort: unsafe extern "system" fn(*mut u8, *mut u32) -> u32 =
        unsafe { std::mem::transmute(base + 0x239_E0A0) };
    let set_rows: unsafe extern "system" fn(*mut u8, u32) =
        unsafe { std::mem::transmute(base + 0x230_F020) };
    let set_visible: unsafe extern "system" fn(*mut u8, u32, u32) =
        unsafe { std::mem::transmute(base + 0x5A0_ECA0) };
    let Some(vtables) = VTABLES.get() else { return };
    let (sections, _) = publish(category_id);

    unsafe {
        if tab.custom {
            // Category zero clears the old sections.
            original(page, &0);
            page.add(0x22C).cast::<u32>().write(category_id);
        } else {
            original(page, category);
        }
        let stock_count = page.add(0x21C).cast::<u32>().read() as usize;
        let stock_sections = page.add(0x220).cast::<*mut Section>().read();
        let added_count = sections.len() as u32;
        if !stock_sections.is_null() && stock_count <= 128 {
            // Reserve the lowest sort keys for the added sections.
            for section in std::slice::from_raw_parts_mut(stock_sections, stock_count) {
                section.order = section.order.saturating_add(added_count);
            }
        }
        let mut order = added_count;

        for (header, slots) in sections {
            order -= 1;
            let section = add_section(page, &SectionInfo { header, order });
            if section.is_null() {
                continue;
            }
            let count = (*section).count;
            let required = count.saturating_add(slots.len() as u32);
            if (*section).capacity < required {
                grow(section, required.max(8));
            }
            if (*section).items.is_null() || (*section).capacity < required {
                continue;
            }
            // Higher keys appear first.
            let last = slots.len().saturating_sub(1);
            for (position, slot) in slots.into_iter().enumerate() {
                let sort_order = (last - position) as u32;
                let item = if row(slot).kind == RowKind::Toggle {
                    toggles::make(vtables, slot, sort_order)
                } else {
                    Box::into_raw(slider(vtables, slot, sort_order)).cast()
                };
                (*section).items.add((*section).count as usize).write(item);
                (*section).count += 1;
            }
        }
        let mut visible = 0;
        let total = sort(page, &mut visible);
        set_rows(page, if total >= 2 { total - 1 } else { total });
        set_visible(page.add(0x228), visible, 0);
    }
}

unsafe extern "system" fn update(menu: *mut u8) {
    let stock: unsafe extern "system" fn(*mut u8) =
        unsafe { std::mem::transmute(ORIGINAL_UPDATE.load(Ordering::Acquire)) };
    if !enabled() || menu.is_null() || !DIRTY.swap(false, Ordering::AcqRel) {
        unsafe { stock(menu) };
        return;
    }
    let page = unsafe { menu.add(0x1008) };
    let category = unsafe { page.add(0x22C).cast::<u32>().read() };
    if super::catalog::tab(category).is_none() {
        unsafe { stock(menu) };
        return;
    }
    let (_, changed_widget) = publish(category);
    unsafe {
        if changed_widget {
            fill_rows(page, &category);
        }
        page.add(0x230).write(1);
        menu.add(0x1B8C).write(1);
        stock(menu);
        let describe: unsafe extern "system" fn(*mut u8) =
            std::mem::transmute(BASE.load(Ordering::Relaxed) + 0x239_B480);
        describe(menu);
    }
}

unsafe extern "system" fn lookup(ctx: *mut c_void, hash: u32, flag: u32) -> *const c_char {
    if let Some(name) = crate::radio::name(hash) {
        return name;
    }
    if enabled() {
        if let Some(tab) = super::catalog::TABS
            .iter()
            .find(|tab| tab.custom && (hash == tab.id || hash == title_token(tab.id)))
        {
            return text_address(super::catalog::tab_name(tab)) as *const c_char;
        }
        if matches!(hash >> 16, 0xBF1C | 0xBF1D) {
            let registry = registry();
            let slot = (hash & 0x7FFF) as usize;
            let address = if hash >> 16 == 0xBF1D {
                registry.headers.get(slot).copied()
            } else {
                registry.rows.get(&(slot / 2)).map(|r| {
                    if slot % 2 == 0 {
                        r.label
                    } else {
                        r.description
                    }
                })
            };
            if let Some(address) = address.filter(|&p| p != 0) {
                return address as *const c_char;
            }
        }
    }
    let stock: unsafe extern "system" fn(*mut c_void, u32, u32) -> *const c_char =
        unsafe { std::mem::transmute(ORIGINAL_TEXT.load(Ordering::Acquire)) };
    unsafe { stock(ctx, hash, flag) }
}

unsafe extern "system" fn tab_type(out: *mut u32, token: u32) -> u32 {
    let token = if enabled()
        && super::catalog::TABS.iter().any(|t| t.custom && title_token(t.id) == token)
    {
        GRAPHICS_TITLE
    } else {
        token
    };
    let stock: unsafe extern "system" fn(*mut u32, u32) -> u32 =
        unsafe { std::mem::transmute(ORIGINAL_TAB_TYPE.load(Ordering::Acquire)) };
    unsafe { stock(out, token) }
}

const SITES: [(usize, &[u8]); 5] = [
    (TAB_CALL, &TAB_CALL_BYTES),
    (FILL_ROWS, ROW_BYTES),
    (UPDATE, UPDATE_BYTES),
    (TAB_TYPE, TAB_TYPE_BYTES),
    (TEXT, TEXT_BYTES),
];

pub(crate) fn preflight(base: usize, size: usize) -> Result<(), String> {
    for (rva, expected) in SITES {
        if rva.checked_add(expected.len()).is_none_or(|end| end > size) {
            return Err(format!("Title function outside image at +{rva:#x}"));
        }
        let mut actual = [0_u8; 32];
        // SAFETY: inside the mapped image, checked above.
        actual[..expected.len()]
            .copy_from_slice(unsafe { std::slice::from_raw_parts((base + rva) as *const u8, expected.len()) });
        if &actual[..expected.len()] != expected {
            return Err(format!(
                "Unexpected title code at +{rva:#x}; another native menu provider may own it"
            ));
        }
    }
    Ok(())
}

pub(crate) unsafe fn install(base: usize, size: usize) -> Result<(), String> {
    preflight(base, size)?;
    BASE.store(base, Ordering::Relaxed);
    let _ = VTABLES.set(Vtables::new(base));
    unsafe {
        for (rva, expected, replacement, original) in [
            (
                FILL_ROWS,
                ROW_BYTES,
                fill_rows as *const () as usize,
                &ORIGINAL_ROWS,
            ),
            (
                UPDATE,
                UPDATE_BYTES,
                update as *const () as usize,
                &ORIGINAL_UPDATE,
            ),
            (
                TAB_TYPE,
                TAB_TYPE_BYTES,
                tab_type as *const () as usize,
                &ORIGINAL_TAB_TYPE,
            ),
            (
                TEXT,
                TEXT_BYTES,
                lookup as *const () as usize,
                &ORIGINAL_TEXT,
            ),
        ] {
            larp_loader::detour(base + rva, expected, &[], replacement, original)
                .map_err(|e| e.to_string())?;
        }
        larp_loader::call_site(
            base + TAB_CALL,
            &TAB_CALL_BYTES,
            fill_tabs as *const () as usize,
        )
        .map_err(|e| e.to_string())?;
    }
    ENABLED.store(true, Ordering::Release);
    Ok(())
}
