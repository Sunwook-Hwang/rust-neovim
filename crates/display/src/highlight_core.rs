//! Attribute ID tables, composition caches, inspection and UI publication.
//! Storage remains Native owned; table slots never survive a publishing callback.
use crate::{
    allocation::{self, Arena},
    decoration::{ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiPair, ApiString},
    garray::{self},
    maps::{self, Map, Set},
};
use ::core::{
    ffi::c_void,
    mem, ptr,
    sync::atomic::{AtomicU64, Ordering},
};
use reovim_state::highlight::{HlAttrs, combine, reovim_hl_blend, reovim_hl_force_colors};

/// Monotonic counter bumped whenever `clear_hl_tables` resets/recycles attr IDs.
/// Starts at 1 so default-initialized caches (`epoch = 0`) miss on first lookup.
static HL_TABLE_EPOCH: AtomicU64 = AtomicU64::new(1);

#[inline]
pub fn hl_table_epoch() -> u64 {
    HL_TABLE_EPOCH.load(Ordering::Relaxed)
}
pub mod abi;
pub mod dictionary;
pub mod namespace;
pub mod retired;
pub use reovim_state::highlight::core::{ColorItem, ColorKey, Entry};
#[inline(always)]
pub(crate) fn entries() -> *mut Set {
    retired::attr_entries.get()
}
#[inline(always)]
pub(crate) fn combine_map() -> *mut Map {
    retired::combine_attr_entries.get()
}
#[inline(always)]
pub(crate) fn blend() -> *mut Map {
    retired::blend_attr_entries.get()
}
#[inline(always)]
pub(crate) fn through() -> *mut Map {
    retired::blendthrough_attr_entries.get()
}
#[inline(always)]
pub(crate) fn urls() -> *mut Set {
    retired::urls.get()
}
#[inline(always)]
pub(crate) fn namespace_colors() -> *mut Map {
    retired::ns_hls.get()
}
#[inline(always)]
pub(crate) fn namespace_attrs() -> *mut Map {
    retired::ns_hl_attr.get()
}
#[inline(always)]
pub(crate) fn active() -> *mut bool {
    retired::hlstate_active.get()
}
#[inline(always)]
pub(crate) fn recursive() -> *mut bool {
    retired::reovim_attribute_recursive.get()
}
#[inline(always)]
pub(crate) fn namespace_recursive() -> *mut i32 {
    retired::reovim_namespace_recursive.get()
}
#[inline(always)]
pub fn attributes() -> *mut i32 {
    crate::startup::globals_retired::highlight_attr.get().cast()
}
#[inline(always)]
pub(crate) fn last_attributes() -> *mut i32 {
    crate::startup::globals_retired::highlight_attr_last
        .get()
        .cast()
}
#[inline(always)]
pub fn active_attributes() -> *mut *mut i32 {
    crate::startup::globals_retired::hl_attr_active.get().cast()
}
#[inline(always)]
pub(crate) fn names() -> *const *const u8 {
    (&raw const crate::startup::globals_retired::hlf_names).cast()
}
#[inline(always)]
pub(crate) fn constants() -> [i32; 6] {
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
pub fn ns_fast() -> *const i32 {
    crate::startup::globals_retired::ns_hl_fast
        .get()
        .cast_const()
        .cast()
}
#[inline(always)]
pub(crate) fn ns_win() -> *mut i32 {
    crate::startup::globals_retired::ns_hl_win.get().cast()
}
#[inline(always)]
pub fn ns_global() -> *const i32 {
    crate::startup::globals_retired::ns_hl_global
        .get()
        .cast_const()
        .cast()
}
#[inline(always)]
pub(crate) fn ns_active() -> *mut i32 {
    crate::startup::globals_retired::ns_hl_active.get().cast()
}
#[inline(always)]
pub(crate) fn need_changed() -> *mut bool {
    crate::startup::globals_retired::need_highlight_changed
        .get()
        .cast()
}
#[inline(always)]
pub(crate) fn current_window() -> *mut *mut c_void {
    (&raw mut crate::startup::globals_retired::curwin).cast()
}
#[inline(always)]
pub(crate) fn popup_blend() -> *const i64 {
    crate::startup::globals_retired::p_pb
        .get()
        .cast_const()
        .cast()
}
#[inline(always)]
pub(crate) fn redraw_popup() -> *mut bool {
    crate::startup::globals_retired::must_redraw_pum
        .get()
        .cast()
}
#[inline(always)]
pub fn window_offsets() -> [usize; 13] {
    retired::WINDOW_OFFSETS
}
#[inline(always)]
pub(crate) fn too_many_text() -> *const u8 {
    c"E424: Too many different highlighting attributes in use"
        .as_ptr()
        .cast()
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
unsafe fn read_entry(id: i32) -> Entry {
    unsafe { *(*self::entries()).keys.cast::<Entry>().add(id as usize) }
}
unsafe fn field<T>(w: *mut c_void, off: usize) -> *mut T {
    unsafe { w.cast::<u8>().add(off).cast() }
}
unsafe fn clear_map(map: *mut Map) {
    unsafe {
        maps::reovim_mh_clear(ptr::addr_of_mut!((*map).set.hash));
    }
}
unsafe fn map_get<T: Copy>(map: *mut Map, key: *const u8, size: usize, kind: u32, initial: T) -> T {
    unsafe {
        *maps::reovim_map_get(
            map,
            key,
            size,
            kind,
            mem::size_of::<T>(),
            ptr::addr_of!(initial).cast(),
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
unsafe fn map_put<T: Copy>(map: *mut Map, key: *const u8, size: usize, kind: u32, value: T) {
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
        )
        .cast::<T>() = value;
    }
}
unsafe fn alloc_array(arena: *mut Arena, capacity: usize) -> ApiArray {
    unsafe {
        ApiArray {
            size: 0,
            capacity,
            items: allocation::reovim_arena_alloc(
                arena,
                capacity * mem::size_of::<ApiObject>(),
                true,
            )
            .cast(),
        }
    }
}
unsafe fn alloc_dict(arena: *mut Arena, capacity: usize) -> ApiDict {
    unsafe {
        ApiDict {
            size: 0,
            capacity,
            items: allocation::reovim_arena_alloc(
                arena,
                capacity * mem::size_of::<ApiPair>(),
                true,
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
pub unsafe extern "C" fn highlight_init() {
    unsafe {
        let key = entry(empty_attrs(), 7, 0, 0);
        let mut status = 0;
        maps::reovim_mh_put(
            self::entries(),
            ptr::addr_of!(key).cast(),
            mem::size_of::<Entry>(),
            4,
            &mut status,
        );
    }
}
/// # Safety
/// Host remains valid through highlight rebuild callbacks.
pub unsafe extern "C" fn highlight_use_hlstate() -> bool {
    unsafe {
        if *self::active() {
            return false;
        }
        *self::active() = true;
        clear_hl_tables(true);
        true
    }
}
/// # Safety
/// Attribute/URL/maps and rebuild callbacks obey Native table ownership.
pub unsafe extern "C" fn clear_hl_tables(reinit: bool) {
    HL_TABLE_EPOCH.fetch_add(1, Ordering::Relaxed);
    unsafe {
        for i in 0..(*self::urls()).hash.keys {
            let text = *(*self::urls()).keys.cast::<*mut u8>().add(i as usize);
            allocation::reovim_xfree(text.cast());
        }
        if reinit {
            maps::reovim_mh_clear(ptr::addr_of_mut!((*self::entries()).hash));
            highlight_init();
            clear_map(self::combine_map());
            clear_map(self::blend());
            clear_map(self::through());
            maps::reovim_mh_clear(ptr::addr_of_mut!((*self::urls()).hash));
            ptr::write_bytes(self::last_attributes(), 0xff, retired::HLF_COUNT as usize);
            crate::upcalls_l4_display::reovim_upcall_l4d_hg_attr_set_all();
            crate::upcalls_l4_display::reovim_upcall_l4d_hg_changed();
            crate::upcalls_l6_screen::reovim_upcall_l6s_screen_invalidate_highlights();
        } else {
            maps::reovim_set_destroy(self::entries());
            maps::reovim_map_destroy(self::combine_map());
            maps::reovim_map_destroy(self::blend());
            maps::reovim_map_destroy(self::through());
            maps::reovim_map_destroy(self::namespace_colors());
            maps::reovim_set_destroy(self::urls());
        }
    }
}
/// # Safety
/// Entry is initialized in every byte; host remains live across recursive rebuild/UI events.
pub unsafe extern "C" fn get_attr_entry(mut value: Entry) -> i32 {
    unsafe {
        if !*self::active() {
            value.kind = 0;
            value.id1 = 0;
            value.id2 = 0;
        }
        let mut retried = false;
        loop {
            let mut status = 0;
            let index = maps::reovim_mh_put(
                self::entries(),
                ptr::addr_of!(value).cast(),
                mem::size_of::<Entry>(),
                4,
                &mut status,
            );
            if status == 0 {
                return index as i32;
            }
            if (*self::entries()).hash.keys > retired::MAX_TYPENR as u32 {
                if *self::recursive() || retried {
                    crate::message::reovim_emsg(self::too_many_text());
                    return 0;
                }
                *self::recursive() = true;
                clear_hl_tables(true);
                *self::recursive() = false;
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
                hl_inspect(index as i32, &mut arena)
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
            let memory = allocation::reovim_arena_finish(&mut arena);
            allocation::reovim_arena_mem_free(memory);
            return index as i32;
        }
    }
}
/// # Safety
/// UI and host remain alive during each synchronous attribute event.
pub unsafe extern "C" fn ui_send_all_hls(ui: *mut c_void) {
    unsafe {
        let mut index = 1;
        while index < (*self::entries()).hash.keys {
            let mut arena = Arena {
                block: ptr::null_mut(),
                position: 0,
                size: 0,
            };
            let inspect =
                if crate::upcalls_l6_ui::reovim_upcall_l6u_remote_ui_has_hlstate(ui.cast()) {
                    hl_inspect(index as i32, &mut arena)
                } else {
                    ApiArray {
                        size: 0,
                        capacity: 0,
                        items: ptr::null_mut(),
                    }
                };
            let attrs = read_entry(index as i32).attr;
            crate::highlight::core::retired::hl_remote_define(
                ui,
                index as i64,
                attrs,
                attrs,
                inspect,
            );
            let memory = allocation::reovim_arena_finish(&mut arena);
            allocation::reovim_arena_mem_free(memory);
            index += 1;
        }
        for i in 0..retired::HLF_COUNT as usize {
            let object = string(*self::names().add(i));
            crate::highlight::core::retired::reovim_hl_remote_group(
                ui,
                object.data.string,
                *self::attributes().add(i) as i64,
            );
        }
    }
}
/// # Safety
/// Namespace/group ID and host follow Native highlight registration rules.
pub unsafe extern "C" fn hl_get_syn_attr(ns: i32, id: i32, attrs: HlAttrs) -> i32 {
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
            get_attr_entry(entry(attrs, 2, id, ns))
        } else {
            0
        }
    }
}
/// # Safety
/// Attribute pointer references initialized Native attributes.
pub unsafe extern "C" fn hl_get_term_attr(attrs: *mut HlAttrs) -> i32 {
    unsafe { get_attr_entry(entry(*attrs, 3, 0, 0)) }
}
/// # Safety
/// Host owns the entry table; invalid IDs return the Native default attributes.
#[inline]
pub unsafe extern "C" fn syn_attr2entry(id: i32) -> HlAttrs {
    unsafe {
        if id <= 0 || id >= (*self::entries()).hash.keys as i32 {
            empty_attrs()
        } else {
            read_entry(id).attr
        }
    }
}
/// # Safety
/// Arena/error are caller owned and remain valid for returned dictionary storage.
pub unsafe extern "C" fn hl_get_attr_by_id(
    id: i64,
    rgb: bool,
    arena: *mut Arena,
    error: *mut ApiError,
) -> ApiDict {
    unsafe {
        if id == 0 {
            return empty_dict();
        }
        if id < 0 || id >= (*self::entries()).hash.keys as i64 {
            crate::highlight::core::retired::hl_invalid_attribute(error, id);
            return empty_dict();
        }
        let mut dict = alloc_dict(arena, 24);
        dictionary::hlattrs2dict(
            &mut dict,
            ptr::null_mut(),
            syn_attr2entry(id as i32),
            rgb,
            false,
        );
        dict
    }
}
/// # Safety
/// Namespace lookup and publication services may update tables but remain live.
pub unsafe extern "C" fn hl_get_ui_attr(
    ns: i32,
    index: i32,
    final_id: i32,
    mut optional: bool,
) -> i32 {
    unsafe {
        let mut attrs = empty_attrs();
        let available =
            final_id > 0 && namespace::hl_ns_get_attrs(ns, final_id, &mut optional, &mut attrs);
        if self::constants()[2] <= index && index <= self::constants()[3] {
            if attrs.hl_blend == -1 && *self::popup_blend() > 0 {
                attrs.hl_blend = *self::popup_blend() as i32;
            }
            if crate::upcalls_l6_grid::reovim_upcall_l6g_pum_drawn() {
                *self::redraw_popup() = true;
            }
        }
        if optional && !available {
            return 0;
        }
        get_attr_entry(entry(attrs, 1, index, final_id))
    }
}
#[inline]
fn combine_attr_cache_tag(low: i32, high: i32) -> u64 {
    ((low as u32 as u64) << 32) | (high as u32 as u64)
}

#[inline]
fn apply_winblend_attrs(mut attrs: HlAttrs, blend: i32) -> Option<HlAttrs> {
    if attrs.hl_blend == -1 && blend > 0 {
        attrs.hl_blend = blend;
        Some(attrs)
    } else {
        None
    }
}

/// # Safety
/// ID selects an existing Native entry and host owns mutable ID storage.
pub unsafe extern "C" fn hl_apply_winblend(blend: i32, id: i32) -> i32 {
    // SAFETY: Caller passes a valid highlight entry ID while highlight tables are live.
    unsafe {
        let mut value = read_entry(id);
        if let Some(updated) = apply_winblend_attrs(value.attr, blend) {
            value.attr = updated;
            get_attr_entry(value)
        } else {
            id
        }
    }
}
// Only a read-only cache hit can be reused without invoking Native callbacks.
#[inline(always)]
pub unsafe fn cached_combination(low: i32, high: i32) -> i32 {
    // SAFETY: Caller queries the process-lifetime combine map on the main thread.
    unsafe {
        if low == 0 {
            return high;
        }
        if high == 0 {
            return low;
        }
        cached_attribute(self::combine_map(), combine_attr_cache_tag(low, high))
    }
}
#[cold]
#[inline(never)]
unsafe fn hl_combine_attr_miss(low: i32, high: i32, tag: u64) -> i32 {
    unsafe {
        let attrs = combine(syn_attr2entry(low), syn_attr2entry(high));
        let id = get_attr_entry(entry(attrs, 4, low, high));
        if id > 0 {
            map_put(self::combine_map(), ptr::addr_of!(tag).cast(), 8, 1, id);
        }
        id
    }
}
/// # Safety
/// Host owns attribute IDs and their composition cache.
#[inline(always)]
pub unsafe extern "C" fn hl_combine_attr(low: i32, high: i32) -> i32 {
    unsafe {
        if low == 0 {
            return high;
        }
        if high == 0 {
            return low;
        }
        let tag = combine_attr_cache_tag(low, high);
        let cached = cached_attribute(self::combine_map(), tag);
        if cached > 0 {
            return cached;
        }
        hl_combine_attr_miss(low, high, tag)
    }
}
/// # Safety
/// Normal-color pointers and background option obey Native option lifetimes.
pub unsafe extern "C" fn get_colors_force(mut attrs: HlAttrs) -> HlAttrs {
    unsafe {
        reovim_hl_force_colors(
            &mut attrs,
            *crate::startup::globals_retired::normal_fg
                .get()
                .cast_const()
                .cast::<i32>(),
            *crate::startup::globals_retired::normal_bg
                .get()
                .cast_const()
                .cast::<i32>(),
            *crate::startup::globals_retired::normal_sp
                .get()
                .cast_const()
                .cast::<i32>(),
            **crate::startup::globals_retired::p_bg
                .get()
                .cast_const()
                .cast::<*mut u8>()
                == b'd',
        );
        attrs
    }
}
/// # Safety
/// IDs, through flag and cache storage are live; callbacks may rebuild the table.
pub unsafe extern "C" fn hl_blend_attrs(back: i32, front: i32, through: *mut bool) -> i32 {
    unsafe {
        if front < 0 || back < 0 {
            return front;
        }
        let raw_front = syn_attr2entry(front);
        // Color forcing does not change blend strength. Neither a disabled blend
        // nor an existing cache entry needs normal-color reads or conversions.
        if raw_front.hl_blend <= 0 {
            *through = false;
            return front;
        }
        let tag = combine_attr_cache_tag(back, front);
        let map = if *through {
            self::through()
        } else {
            self::blend()
        };
        let cached = cached_attribute(map, tag);
        if cached > 0 {
            return cached;
        }
        let forced_front = get_colors_force(raw_front);
        let raw_back = syn_attr2entry(back);
        let forced_back = get_colors_force(raw_back);
        let mut attrs = empty_attrs();
        reovim_hl_blend(
            &raw_back,
            &raw_front,
            &forced_back,
            &forced_front,
            *through,
            &mut attrs,
        );
        let id = get_attr_entry(entry(attrs, if *through { 6 } else { 5 }, back, front));
        if id > 0 {
            map_put(map, ptr::addr_of!(tag).cast(), 8, 1, id);
        }
        id
    }
}
/// # Safety
/// Host references mutable Native attribute IDs.
pub unsafe extern "C" fn hl_get_underline() -> i32 {
    unsafe {
        let mut attrs = empty_attrs();
        attrs.rgb_ae_attr = 8;
        attrs.cterm_ae_attr = 8;
        get_attr_entry(entry(attrs, 1, 0, 0))
    }
}
/// # Safety
/// URL is NUL-terminated; host owns the URL set and attribute caches.
pub unsafe extern "C" fn hl_add_url(id: i32, url: *const u8) -> i32 {
    unsafe {
        let mut status = 0;
        let index = maps::reovim_mh_put(
            self::urls(),
            ptr::addr_of!(url).cast(),
            mem::size_of::<*const u8>(),
            2,
            &mut status,
        );
        if status != 0 {
            *(*self::urls()).keys.cast::<*mut u8>().add(index as usize) =
                allocation::reovim_xstrdup(url);
        }
        let mut attrs = empty_attrs();
        attrs.url = index as i32;
        let added = get_attr_entry(entry(attrs, 1, 0, 0));
        hl_combine_attr(id, added)
    }
}
/// # Safety
/// Index is a live URL-table entry.
pub unsafe extern "C" fn hl_get_url(index: u32) -> *const u8 {
    unsafe {
        debug_assert!(!(*self::urls()).keys.is_null());
        *(*self::urls()).keys.cast::<*const u8>().add(index as usize)
    }
}
/// # Safety
/// ID table is live; composite entries form the Native acyclic composition history.
pub unsafe extern "C" fn hl_inspect_size(id: i32) -> usize {
    unsafe {
        if id <= 0 || id >= (*self::entries()).hash.keys as i32 {
            return 0;
        }
        let value = read_entry(id);
        if matches!(value.kind, 4..=6) {
            hl_inspect_size(value.id1) + hl_inspect_size(value.id2)
        } else {
            1
        }
    }
}
/// # Safety
/// Array and arena have sufficient caller-owned capacity for the entry history.
pub unsafe extern "C" fn hl_inspect_impl(array: *mut ApiArray, id: i32, arena: *mut Arena) {
    unsafe {
        if id <= 0 || id >= (*self::entries()).hash.keys as i32 {
            return;
        }
        let value = read_entry(id);
        let mut dict = match value.kind {
            2 => {
                let mut d = alloc_dict(arena, 3);
                put(
                    &mut d,
                    c"kind".as_ptr().cast(),
                    string(c"syntax".as_ptr().cast()),
                );
                put(
                    &mut d,
                    c"hi_name".as_ptr().cast(),
                    string(crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_id2name(
                        value.id1,
                    )),
                );
                d
            }
            1 => {
                let mut d = alloc_dict(arena, 4);
                put(
                    &mut d,
                    c"kind".as_ptr().cast(),
                    string(c"ui".as_ptr().cast()),
                );
                let name = if value.id1 == -1 {
                    c"Normal".as_ptr().cast()
                } else {
                    *self::names().add(value.id1 as usize)
                };
                put(&mut d, c"ui_name".as_ptr().cast(), string(name));
                put(
                    &mut d,
                    c"hi_name".as_ptr().cast(),
                    string(crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_id2name(
                        value.id2,
                    )),
                );
                d
            }
            3 => {
                let mut d = alloc_dict(arena, 2);
                put(
                    &mut d,
                    c"kind".as_ptr().cast(),
                    string(c"term".as_ptr().cast()),
                );
                d
            }
            4..=6 => {
                hl_inspect_impl(array, value.id1, arena);
                hl_inspect_impl(array, value.id2, arena);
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
pub unsafe extern "C" fn hl_inspect(id: i32, arena: *mut Arena) -> ApiArray {
    unsafe {
        HL_INSPECT_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut array = alloc_array(arena, hl_inspect_size(id));
        hl_inspect_impl(&mut array, id, arena);
        array
    }
}
/// # Safety
/// Host and current window remain live through highlight callbacks.
pub unsafe extern "C" fn hl_invalidate_blends() {
    unsafe {
        clear_map(self::blend());
        clear_map(self::through());
        crate::upcalls_l4_display::reovim_upcall_l4d_hg_changed();
        namespace::update_window_hl(*self::current_window(), true);
    }
}

unsafe fn call_definition(reference: i32, args: ApiArray, error: *mut ApiError) -> ApiObject {
    unsafe {
        crate::upcalls::reovim_lua_call_ref(
            reference,
            c"hl_def".as_ptr().cast(),
            args,
            0,
            core::ptr::null_mut(),
            error,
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

    #[test]
    fn combine_attr_cache_tag_packs_low_high_without_sign_extension() {
        assert_eq!(combine_attr_cache_tag(1, 2), (1u64 << 32) | 2);
        assert_eq!(
            combine_attr_cache_tag(-1, 5),
            (u64::from(u32::MAX) << 32) | 5
        );
        assert_eq!(
            combine_attr_cache_tag(5, -1),
            (5u64 << 32) | u64::from(u32::MAX)
        );
    }

    #[test]
    fn apply_winblend_attrs_sets_blend_only_when_unset_and_positive() {
        let mut base = empty_attrs();
        assert_eq!(base.hl_blend, -1);
        assert!(apply_winblend_attrs(base, 0).is_none());
        assert!(apply_winblend_attrs(base, -5).is_none());
        let blended = apply_winblend_attrs(base, 30).unwrap();
        assert_eq!(blended.hl_blend, 30);
        base.hl_blend = 10;
        assert!(apply_winblend_attrs(base, 30).is_none());
    }
}
