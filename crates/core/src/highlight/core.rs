//! Attribute ID tables, composition caches, inspection and UI publication.
//! Storage remains Native owned; table slots never survive a publishing callback.
use super::*;
use crate::{
    allocation::{self, AllocationHost, Arena},
    decoration::{
        ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiPair, ApiString, ProviderHost,
    },
    garray::{self, ArrayHost},
    highlight_group::{self, GroupHost, boundary},
    maps::{self, Map, Set},
};
use ::core::{
    ffi::c_void,
    mem, ptr,
    sync::atomic::{AtomicU64, Ordering},
};

/// Monotonic counter bumped whenever `clear_hl_tables` resets/recycles attr IDs.
/// Starts at 1 so default-initialized caches (`epoch = 0`) miss on first lookup.
static HL_TABLE_EPOCH: AtomicU64 = AtomicU64::new(1);

#[inline]
pub(crate) fn hl_table_epoch() -> u64 {
    HL_TABLE_EPOCH.load(Ordering::Relaxed)
}
pub mod abi;
pub mod dictionary;
pub mod namespace;
pub(crate) mod retired;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Entry {
    pub attr: HlAttrs,
    pub kind: i32,
    pub id1: i32,
    pub id2: i32,
    pub window: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ColorKey {
    pub namespace: i32,
    pub group: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ColorItem {
    pub attr: i32,
    pub link: i32,
    pub version: i32,
    pub default: bool,
    pub global: bool,
}
#[repr(C)]
pub struct Host(pub u8);

impl Host {
    #[inline(always)]
    pub(crate) fn allocation(&self) -> *const AllocationHost {
        (&raw const crate::foundations::memory_retired::reovim_allocation_host).cast()
    }
    #[inline(always)]
    pub(crate) fn arrays(&self) -> *const ArrayHost {
        (&raw const crate::profile_retired::reovim_array_host).cast()
    }
    #[inline(always)]
    pub(crate) fn groups(&self) -> *const GroupHost {
        (&raw const crate::highlight_group::retired::reovim_highlight_group_host).cast()
    }
    #[inline(always)]
    pub(crate) fn providers(&self) -> *const ProviderHost {
        (&raw const crate::decoration_provider::REOVIM_DECOR_PROVIDER_HOST).cast()
    }
    #[inline(always)]
    pub(crate) fn entries(&self) -> *mut Set {
        &raw mut retired::attr_entries
    }
    #[inline(always)]
    pub(crate) fn combine(&self) -> *mut Map {
        &raw mut retired::combine_attr_entries
    }
    #[inline(always)]
    pub(crate) fn blend(&self) -> *mut Map {
        &raw mut retired::blend_attr_entries
    }
    #[inline(always)]
    pub(crate) fn through(&self) -> *mut Map {
        &raw mut retired::blendthrough_attr_entries
    }
    #[inline(always)]
    pub(crate) fn urls(&self) -> *mut Set {
        &raw mut retired::urls
    }
    #[inline(always)]
    pub(crate) fn namespace_colors(&self) -> *mut Map {
        &raw mut retired::ns_hls
    }
    #[inline(always)]
    pub(crate) fn namespace_attrs(&self) -> *mut Map {
        &raw mut retired::ns_hl_attr
    }
    #[inline(always)]
    pub(crate) fn active(&self) -> *mut bool {
        &raw mut retired::hlstate_active
    }
    #[inline(always)]
    pub(crate) fn recursive(&self) -> *mut bool {
        &raw mut retired::reovim_attribute_recursive
    }
    #[inline(always)]
    pub(crate) fn namespace_recursive(&self) -> *mut i32 {
        &raw mut retired::reovim_namespace_recursive
    }
    #[inline(always)]
    pub(crate) fn attributes(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::highlight_attr).cast()
    }
    #[inline(always)]
    pub(crate) fn last_attributes(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::highlight_attr_last).cast()
    }
    #[inline(always)]
    pub(crate) fn active_attributes(&self) -> *mut *mut i32 {
        (&raw mut crate::startup::globals_retired::hl_attr_active).cast()
    }
    #[inline(always)]
    pub(crate) fn names(&self) -> *const *const u8 {
        (&raw const crate::startup::globals_retired::hlf_names).cast()
    }
    #[inline(always)]
    pub(crate) fn constants(&self) -> [i32; 6] {
        [
            retired::HLF_INACTIVE,
            retired::HLF_NFLOAT,
            retired::HLF_PNI,
            retired::HLF_PST,
            retired::HLF_BORDER,
            0,
        ]
    }
    #[inline(always)]
    pub(crate) fn ns_fast(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::ns_hl_fast).cast()
    }
    #[inline(always)]
    pub(crate) fn ns_win(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::ns_hl_win).cast()
    }
    #[inline(always)]
    pub(crate) fn ns_global(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::ns_hl_global).cast()
    }
    #[inline(always)]
    pub(crate) fn ns_active(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::ns_hl_active).cast()
    }
    #[inline(always)]
    pub(crate) fn need_changed(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::need_highlight_changed).cast()
    }
    #[inline(always)]
    pub(crate) fn current_window(&self) -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::curwin).cast()
    }
    #[inline(always)]
    pub(crate) fn popup_blend(&self) -> *const i64 {
        (&raw const crate::startup::globals_retired::p_pb).cast()
    }
    #[inline(always)]
    pub(crate) fn redraw_popup(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::must_redraw_pum).cast()
    }
    #[inline(always)]
    pub(crate) fn window_offsets(&self) -> [usize; 13] {
        retired::WINDOW_OFFSETS
    }
    #[inline(always)]
    pub(crate) fn too_many_text(&self) -> *const u8 {
        c"E424: Too many different highlighting attributes in use"
            .as_ptr()
            .cast()
    }
}
pub fn empty_attrs() -> HlAttrs {
    HlAttrs {
        rgb_ae_attr: 0,
        cterm_ae_attr: 0,
        rgb_fg_color: -1,
        rgb_bg_color: -1,
        rgb_sp_color: -1,
        cterm_fg_color: 0,
        cterm_bg_color: 0,
        hl_blend: -1,
        url: -1,
    }
}
fn entry(attrs: HlAttrs, kind: i32, id1: i32, id2: i32) -> Entry {
    Entry {
        attr: attrs,
        kind,
        id1,
        id2,
        window: 0,
    }
}
unsafe fn read_entry(h: &Host, id: i32) -> Entry {
    unsafe { *(*h.entries()).keys.cast::<Entry>().add(id as usize) }
}
unsafe fn field<T>(w: *mut c_void, off: usize) -> *mut T {
    unsafe { w.cast::<u8>().add(off).cast() }
}
unsafe fn clear_map(map: *mut Map, h: &Host) {
    unsafe {
        maps::reovim_mh_clear(ptr::addr_of_mut!((*map).set.hash), h.arrays());
    }
}
unsafe fn map_get<T: Copy>(
    map: *mut Map,
    key: *const u8,
    size: usize,
    kind: u32,
    initial: T,
    h: &Host,
) -> T {
    unsafe {
        *maps::reovim_map_get(
            map,
            key,
            size,
            kind,
            mem::size_of::<T>(),
            ptr::addr_of!(initial).cast(),
            h.arrays(),
        )
        .cast::<T>()
    }
}
// These three caches have Native uint64_t keys and int values. Keep insertion,
// ownership and invalidation in the shared map implementation.
#[inline(always)]
unsafe fn cached_attribute(map: *mut Map, tag: u64) -> i32 {
    unsafe {
        let set = &(*map).set;
        if set.hash.buckets == 0 {
            return 0;
        }
        let mask = set.hash.buckets - 1;
        let mut index = ((tag >> 33) ^ tag ^ (tag << 11)) as u32 & mask;
        let start = index;
        let mut step = 0u32;
        loop {
            let entry = *set.hash.hash.add(index as usize);
            if entry == 0 {
                return 0;
            }
            if entry != u32::MAX {
                let position = (entry - 1) as usize;
                if ptr::read_unaligned(set.keys.cast::<u64>().add(position)) == tag {
                    return ptr::read_unaligned((*map).values.cast::<i32>().add(position));
                }
            }
            step = step.wrapping_add(1);
            index = index.wrapping_add(step) & mask;
            // Native probing aborts on a corrupt/full table as well.
            if index == start {
                std::process::abort();
            }
        }
    }
}
unsafe fn map_put<T: Copy>(
    map: *mut Map,
    key: *const u8,
    size: usize,
    kind: u32,
    value: T,
    h: &Host,
) {
    unsafe {
        *maps::reovim_map_put_ref(
            map,
            key,
            size,
            kind,
            mem::size_of::<T>(),
            ptr::addr_of!(value).cast(),
            ptr::null_mut(),
            ptr::null_mut(),
            h.arrays(),
        )
        .cast::<T>() = value;
    }
}
unsafe fn alloc_array(arena: *mut Arena, capacity: usize, h: &Host) -> ApiArray {
    unsafe {
        ApiArray {
            size: 0,
            capacity,
            items: allocation::reovim_arena_alloc(
                arena,
                capacity * mem::size_of::<ApiObject>(),
                true,
                h.allocation(),
            )
            .cast(),
        }
    }
}
unsafe fn alloc_dict(arena: *mut Arena, capacity: usize, h: &Host) -> ApiDict {
    unsafe {
        ApiDict {
            size: 0,
            capacity,
            items: allocation::reovim_arena_alloc(
                arena,
                capacity * mem::size_of::<ApiPair>(),
                true,
                h.allocation(),
            )
            .cast(),
        }
    }
}
fn empty_dict() -> ApiDict {
    ApiDict {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    }
}
fn integer(value: i64) -> ApiObject {
    ApiObject {
        kind: 2,
        data: ApiData { integer: value },
    }
}
fn boolean(value: bool) -> ApiObject {
    ApiObject {
        kind: 1,
        data: ApiData { boolean: value },
    }
}
unsafe fn string(text: *const u8) -> ApiObject {
    unsafe {
        ApiObject {
            kind: 4,
            data: ApiData {
                string: ApiString {
                    data: text.cast_mut(),
                    size: if text.is_null() {
                        0
                    } else {
                        garray::string_len(text)
                    },
                },
            },
        }
    }
}
unsafe fn put(dict: *mut ApiDict, name: *const u8, value: ApiObject) {
    unsafe {
        debug_assert!((*dict).size < (*dict).capacity);
        (*dict).items.add((*dict).size).write(ApiPair {
            key: ApiString {
                data: name.cast_mut(),
                size: garray::string_len(name),
            },
            value,
        });
        (*dict).size += 1;
    }
}
/// # Safety
/// Host points to exclusively updated Native attribute storage and event services.
pub unsafe fn highlight_init(h: &Host) {
    unsafe {
        let key = entry(empty_attrs(), 7, 0, 0);
        let mut status = 0;
        maps::reovim_mh_put(
            h.entries(),
            ptr::addr_of!(key).cast(),
            mem::size_of::<Entry>(),
            4,
            &mut status,
            h.arrays(),
        );
    }
}
/// # Safety
/// Host remains valid through highlight rebuild callbacks.
pub unsafe fn highlight_use_hlstate(h: &Host) -> bool {
    unsafe {
        if *h.active() {
            return false;
        }
        *h.active() = true;
        clear_hl_tables(true, h);
        true
    }
}
/// # Safety
/// Attribute/URL/maps and rebuild callbacks obey Native table ownership.
pub unsafe fn clear_hl_tables(reinit: bool, h: &Host) {
    HL_TABLE_EPOCH.fetch_add(1, Ordering::Relaxed);
    unsafe {
        for i in 0..(*h.urls()).hash.keys {
            let text = *(*h.urls()).keys.cast::<*mut u8>().add(i as usize);
            allocation::reovim_xfree(text.cast(), h.allocation());
        }
        if reinit {
            maps::reovim_mh_clear(ptr::addr_of_mut!((*h.entries()).hash), h.arrays());
            highlight_init(h);
            clear_map(h.combine(), h);
            clear_map(h.blend(), h);
            clear_map(h.through(), h);
            maps::reovim_mh_clear(ptr::addr_of_mut!((*h.urls()).hash), h.arrays());
            ptr::write_bytes(h.last_attributes(), 0xff, retired::HLF_COUNT as usize);
            highlight_group::reovim_highlight_attr_set_all(h.groups());
            highlight_group::reovim_highlight_changed(h.groups());
            crate::upcalls_l6_screen::reovim_upcall_l6s_screen_invalidate_highlights();
        } else {
            maps::reovim_set_destroy(h.entries(), h.arrays());
            maps::reovim_map_destroy(h.combine(), h.arrays());
            maps::reovim_map_destroy(h.blend(), h.arrays());
            maps::reovim_map_destroy(h.through(), h.arrays());
            maps::reovim_map_destroy(h.namespace_colors(), h.arrays());
            maps::reovim_set_destroy(h.urls(), h.arrays());
        }
    }
}
/// # Safety
/// Entry is initialized in every byte; host remains live across recursive rebuild/UI events.
pub unsafe fn get_attr_entry(mut value: Entry, h: &Host) -> i32 {
    unsafe {
        if !*h.active() {
            value.kind = 0;
            value.id1 = 0;
            value.id2 = 0;
        }
        let mut retried = false;
        loop {
            let mut status = 0;
            let index = maps::reovim_mh_put(
                h.entries(),
                ptr::addr_of!(value).cast(),
                mem::size_of::<Entry>(),
                4,
                &mut status,
                h.arrays(),
            );
            if status == 0 {
                return index as i32;
            }
            if (*h.entries()).hash.keys > retired::MAX_TYPENR as u32 {
                if *h.recursive() || retried {
                    {
                        let messages = &*(*h.groups()).messages();
                        crate::message::reovim_emsg(
                            (crate::input::prompt::prompt_hf::translate)(h.too_many_text()),
                            messages,
                        );
                    };
                    return 0;
                }
                *h.recursive() = true;
                clear_hl_tables(true, h);
                *h.recursive() = false;
                if value.kind == 4 {
                    return 0;
                }
                retried = true;
                continue;
            }
            let mut arena = Arena {
                block: ptr::null_mut(),
                position: 0,
                size: 0,
            };
            let inspect = if crate::upcalls_l6_ui::reovim_upcall_l6u_any_ui_has_hlstate() {
                hl_inspect(index as i32, &mut arena, h)
            } else {
                ApiArray {
                    size: 0,
                    capacity: 0,
                    items: ptr::null_mut(),
                }
            };
            crate::highlight::core::retired::reovim_hl_define(
                index as i32,
                value.attr,
                value.attr,
                inspect,
            );
            let memory = allocation::reovim_arena_finish(&mut arena, h.allocation());
            allocation::reovim_arena_mem_free(memory, h.allocation());
            return index as i32;
        }
    }
}
/// # Safety
/// UI and host remain alive during each synchronous attribute event.
pub unsafe fn ui_send_all_hls(ui: *mut c_void, h: &Host) {
    unsafe {
        let mut index = 1;
        while index < (*h.entries()).hash.keys {
            let mut arena = Arena {
                block: ptr::null_mut(),
                position: 0,
                size: 0,
            };
            let inspect =
                if crate::upcalls_l6_ui::reovim_upcall_l6u_remote_ui_has_hlstate(ui.cast()) {
                    hl_inspect(index as i32, &mut arena, h)
                } else {
                    ApiArray {
                        size: 0,
                        capacity: 0,
                        items: ptr::null_mut(),
                    }
                };
            let attrs = read_entry(h, index as i32).attr;
            crate::highlight::core::retired::hl_remote_define(
                ui,
                index as i64,
                attrs,
                attrs,
                inspect,
            );
            let memory = allocation::reovim_arena_finish(&mut arena, h.allocation());
            allocation::reovim_arena_mem_free(memory, h.allocation());
            index += 1;
        }
        for i in 0..retired::HLF_COUNT as usize {
            let object = string(*h.names().add(i));
            crate::highlight::core::retired::reovim_hl_remote_group(
                ui,
                object.data.string,
                *h.attributes().add(i) as i64,
            );
        }
    }
}
/// # Safety
/// Namespace/group ID and host follow Native highlight registration rules.
pub unsafe fn hl_get_syn_attr(ns: i32, id: i32, attrs: HlAttrs, h: &Host) -> i32 {
    unsafe {
        if attrs.cterm_fg_color != 0
            || attrs.cterm_bg_color != 0
            || attrs.rgb_fg_color != -1
            || attrs.rgb_bg_color != -1
            || attrs.rgb_sp_color != -1
            || attrs.cterm_ae_attr != 0
            || attrs.rgb_ae_attr != 0
            || ns != 0
        {
            get_attr_entry(entry(attrs, 2, id, ns), h)
        } else {
            0
        }
    }
}
/// # Safety
/// Attribute pointer references initialized Native attributes.
pub unsafe fn hl_get_term_attr(attrs: *const HlAttrs, h: &Host) -> i32 {
    unsafe { get_attr_entry(entry(*attrs, 3, 0, 0), h) }
}
/// # Safety
/// Host owns the entry table; invalid IDs return the Native default attributes.
#[inline]
pub unsafe fn syn_attr2entry(id: i32, h: &Host) -> HlAttrs {
    unsafe {
        if id <= 0 || id >= (*h.entries()).hash.keys as i32 {
            empty_attrs()
        } else {
            read_entry(h, id).attr
        }
    }
}
/// # Safety
/// Arena/error are caller owned and remain valid for returned dictionary storage.
pub unsafe fn hl_get_attr_by_id(
    id: i64,
    rgb: bool,
    arena: *mut Arena,
    error: *mut ApiError,
    h: &Host,
) -> ApiDict {
    unsafe {
        if id == 0 {
            return empty_dict();
        }
        if id < 0 || id >= (*h.entries()).hash.keys as i64 {
            crate::highlight::core::retired::hl_invalid_attribute(error, id);
            return empty_dict();
        }
        let mut dict = alloc_dict(arena, 24, h);
        dictionary::hlattrs2dict(
            &mut dict,
            ptr::null_mut(),
            syn_attr2entry(id as i32, h),
            rgb,
            false,
            h,
        );
        dict
    }
}
/// # Safety
/// Namespace lookup and publication services may update tables but remain live.
pub unsafe fn hl_get_ui_attr(
    ns: i32,
    index: i32,
    final_id: i32,
    mut optional: bool,
    h: &Host,
) -> i32 {
    unsafe {
        let mut attrs = empty_attrs();
        let available =
            final_id > 0 && namespace::hl_ns_get_attrs(ns, final_id, &mut optional, &mut attrs, h);
        if h.constants()[2] <= index && index <= h.constants()[3] {
            if attrs.hl_blend == -1 && *h.popup_blend() > 0 {
                attrs.hl_blend = *h.popup_blend() as i32;
            }
            if crate::upcalls_l6_grid::reovim_upcall_l6g_pum_drawn() {
                *h.redraw_popup() = true;
            }
        }
        if optional && !available {
            return 0;
        }
        get_attr_entry(entry(attrs, 1, index, final_id), h)
    }
}
/// # Safety
/// ID selects an existing Native entry and host owns mutable ID storage.
pub unsafe fn hl_apply_winblend(blend: i32, id: i32, h: &Host) -> i32 {
    unsafe {
        let mut value = read_entry(h, id);
        if value.attr.hl_blend == -1 && blend > 0 {
            value.attr.hl_blend = blend;
            get_attr_entry(value, h)
        } else {
            id
        }
    }
}
// Only a read-only cache hit can be reused without invoking Native callbacks.
#[inline(always)]
pub(crate) unsafe fn cached_combination(low: i32, high: i32, h: &Host) -> i32 {
    unsafe {
        if low == 0 {
            return high;
        }
        if high == 0 {
            return low;
        }
        let tag = ((low as u32 as u64) << 32) | (high as u32 as u64);
        cached_attribute(h.combine(), tag)
    }
}
#[cold]
#[inline(never)]
unsafe fn hl_combine_attr_miss(low: i32, high: i32, tag: u64, h: &Host) -> i32 {
    unsafe {
        let attrs = combine(syn_attr2entry(low, h), syn_attr2entry(high, h));
        let id = get_attr_entry(entry(attrs, 4, low, high), h);
        if id > 0 {
            map_put(h.combine(), ptr::addr_of!(tag).cast(), 8, 1, id, h);
        }
        id
    }
}
/// # Safety
/// Host owns attribute IDs and their composition cache.
#[inline(always)]
pub unsafe fn hl_combine_attr(low: i32, high: i32, h: &Host) -> i32 {
    unsafe {
        if low == 0 {
            return high;
        }
        if high == 0 {
            return low;
        }
        let tag = ((low as u32 as u64) << 32) | (high as u32 as u64);
        let cached = cached_attribute(h.combine(), tag);
        if cached > 0 {
            return cached;
        }
        hl_combine_attr_miss(low, high, tag, h)
    }
}
/// # Safety
/// Normal-color pointers and background option obey Native option lifetimes.
pub unsafe fn get_colors_force(mut attrs: HlAttrs, h: &Host) -> HlAttrs {
    unsafe {
        let group = &*h.groups();
        reovim_hl_force_colors(
            &mut attrs,
            *group.normal_fg(),
            *group.normal_bg(),
            *group.normal_sp(),
            **group.background() == b'd',
        );
        attrs
    }
}
/// # Safety
/// IDs, through flag and cache storage are live; callbacks may rebuild the table.
pub unsafe fn hl_blend_attrs(back: i32, front: i32, through: *mut bool, h: &Host) -> i32 {
    unsafe {
        if front < 0 || back < 0 {
            return front;
        }
        let raw_front = syn_attr2entry(front, h);
        // Color forcing does not change blend strength. Neither a disabled blend
        // nor an existing cache entry needs normal-color reads or conversions.
        if raw_front.hl_blend <= 0 {
            *through = false;
            return front;
        }
        let tag = ((back as u32 as u64) << 32) | (front as u32 as u64);
        let map = if *through { h.through() } else { h.blend() };
        let cached = cached_attribute(map, tag);
        if cached > 0 {
            return cached;
        }
        let forced_front = get_colors_force(raw_front, h);
        let raw_back = syn_attr2entry(back, h);
        let forced_back = get_colors_force(raw_back, h);
        let mut attrs = empty_attrs();
        reovim_hl_blend(
            &raw_back,
            &raw_front,
            &forced_back,
            &forced_front,
            *through,
            &mut attrs,
        );
        let id = get_attr_entry(entry(attrs, if *through { 6 } else { 5 }, back, front), h);
        if id > 0 {
            map_put(map, ptr::addr_of!(tag).cast(), 8, 1, id, h);
        }
        id
    }
}
/// # Safety
/// Host references mutable Native attribute IDs.
pub unsafe fn hl_get_underline(h: &Host) -> i32 {
    unsafe {
        let mut attrs = empty_attrs();
        attrs.rgb_ae_attr = 8;
        attrs.cterm_ae_attr = 8;
        get_attr_entry(entry(attrs, 1, 0, 0), h)
    }
}
/// # Safety
/// URL is NUL-terminated; host owns the URL set and attribute caches.
pub unsafe fn hl_add_url(id: i32, url: *const u8, h: &Host) -> i32 {
    unsafe {
        let mut status = 0;
        let index = maps::reovim_mh_put(
            h.urls(),
            ptr::addr_of!(url).cast(),
            mem::size_of::<*const u8>(),
            2,
            &mut status,
            h.arrays(),
        );
        if status != 0 {
            *(*h.urls()).keys.cast::<*mut u8>().add(index as usize) =
                allocation::reovim_xstrdup(url, h.allocation());
        }
        let mut attrs = empty_attrs();
        attrs.url = index as i32;
        let added = get_attr_entry(entry(attrs, 1, 0, 0), h);
        hl_combine_attr(id, added, h)
    }
}
/// # Safety
/// Index is a live URL-table entry.
pub unsafe fn hl_get_url(index: u32, h: &Host) -> *const u8 {
    unsafe {
        debug_assert!(!(*h.urls()).keys.is_null());
        *(*h.urls()).keys.cast::<*const u8>().add(index as usize)
    }
}
/// # Safety
/// ID table is live; composite entries form the Native acyclic composition history.
pub unsafe fn hl_inspect_size(id: i32, h: &Host) -> usize {
    unsafe {
        if id <= 0 || id >= (*h.entries()).hash.keys as i32 {
            return 0;
        }
        let value = read_entry(h, id);
        if matches!(value.kind, 4..=6) {
            hl_inspect_size(value.id1, h) + hl_inspect_size(value.id2, h)
        } else {
            1
        }
    }
}
/// # Safety
/// Array and arena have sufficient caller-owned capacity for the entry history.
pub unsafe fn hl_inspect_impl(array: *mut ApiArray, id: i32, arena: *mut Arena, h: &Host) {
    unsafe {
        if id <= 0 || id >= (*h.entries()).hash.keys as i32 {
            return;
        }
        let value = read_entry(h, id);
        let mut dict = match value.kind {
            2 => {
                let mut d = alloc_dict(arena, 3, h);
                put(
                    &mut d,
                    c"kind".as_ptr().cast(),
                    string(c"syntax".as_ptr().cast()),
                );
                put(
                    &mut d,
                    c"hi_name".as_ptr().cast(),
                    string(boundary::reovim_group_syn_id2name(value.id1)),
                );
                d
            }
            1 => {
                let mut d = alloc_dict(arena, 4, h);
                put(
                    &mut d,
                    c"kind".as_ptr().cast(),
                    string(c"ui".as_ptr().cast()),
                );
                let name = if value.id1 == -1 {
                    c"Normal".as_ptr().cast()
                } else {
                    *h.names().add(value.id1 as usize)
                };
                put(&mut d, c"ui_name".as_ptr().cast(), string(name));
                put(
                    &mut d,
                    c"hi_name".as_ptr().cast(),
                    string(boundary::reovim_group_syn_id2name(value.id2)),
                );
                d
            }
            3 => {
                let mut d = alloc_dict(arena, 2, h);
                put(
                    &mut d,
                    c"kind".as_ptr().cast(),
                    string(c"term".as_ptr().cast()),
                );
                d
            }
            4..=6 => {
                hl_inspect_impl(array, value.id1, arena, h);
                hl_inspect_impl(array, value.id2, arena, h);
                return;
            }
            _ => return,
        };
        put(&mut dict, c"id".as_ptr().cast(), integer(id as i64));
        debug_assert!((*array).size < (*array).capacity);
        (*array).items.add((*array).size).write(ApiObject {
            kind: 6,
            data: ApiData { dict },
        });
        (*array).size += 1;
    }
}
static HL_INSPECT_CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Dump the `hl_inspect` array count if `RVI_HL_INSPECT_STATS_PATH` is set.
pub fn dump_hl_inspect_stats() {
    if let Ok(path) = std::env::var("RVI_HL_INSPECT_STATS_PATH")
        && !path.is_empty()
    {
        let count = HL_INSPECT_CALLS.load(std::sync::atomic::Ordering::Relaxed);
        let _ = std::fs::write(&path, format!("{{\"inspect_calls\":{count}}}\n"));
    }
}

/// # Safety
/// Arena outlives all returned inspection dictionary storage.
pub unsafe fn hl_inspect(id: i32, arena: *mut Arena, h: &Host) -> ApiArray {
    unsafe {
        HL_INSPECT_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut array = alloc_array(arena, hl_inspect_size(id, h), h);
        hl_inspect_impl(&mut array, id, arena, h);
        array
    }
}
/// # Safety
/// Host and current window remain live through highlight callbacks.
pub unsafe fn hl_invalidate_blends(h: &Host) {
    unsafe {
        clear_map(h.blend(), h);
        clear_map(h.through(), h);
        highlight_group::reovim_highlight_changed(h.groups());
        namespace::update_window_hl(*h.current_window(), true, h);
    }
}

unsafe fn call_definition(
    reference: i32,
    args: ApiArray,
    error: *mut ApiError,
    _h: &Host,
) -> ApiObject {
    unsafe {
        crate::upcalls::reovim_lua_call_ref(
            reference,
            c"hl_def".as_ptr().cast(),
            args,
            0,
            core::ptr::null_mut(),
            error,
            crate::host_tables::lua_runtime(),
        )
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;
    use crate::maps::{MapHash, Set};

    #[test]
    fn fixed_cache_preserves_collisions_tombstones_and_misses() {
        // Keys 1 and 17 collide in a 16-bucket table. The second lives at
        // the next quadratic-probe slot, behind a tombstone.
        let mut keys = [1u64, 17];
        let mut values = [23i32, 47];
        let mut buckets = [0u32; 16];
        buckets[1] = 1;
        buckets[2] = 2;
        let mut map = Map {
            set: Set {
                hash: MapHash {
                    buckets: 16,
                    size: 2,
                    occupied: 2,
                    upper: 12,
                    keys: 2,
                    capacity: 2,
                    hash: buckets.as_mut_ptr(),
                },
                keys: keys.as_mut_ptr().cast(),
            },
            values: values.as_mut_ptr().cast(),
        };
        unsafe {
            assert_eq!(cached_attribute(&mut map, 1), 23);
            assert_eq!(cached_attribute(&mut map, 17), 47);
            assert_eq!(cached_attribute(&mut map, 33), 0);
            buckets[1] = u32::MAX;
            assert_eq!(cached_attribute(&mut map, 1), 0);
            assert_eq!(cached_attribute(&mut map, 17), 47);
            buckets.fill(0);
            assert_eq!(cached_attribute(&mut map, 17), 0);
            map.set.hash.buckets = 0;
            assert_eq!(cached_attribute(&mut map, 17), 0);
        }
    }
}
