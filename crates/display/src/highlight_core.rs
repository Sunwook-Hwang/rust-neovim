//! Attribute ID tables, composition caches, inspection and UI publication.
//! Storage remains Native owned; table slots never survive a publishing callback.
use crate::{
    allocation::{self, Arena},
    decoration::{ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiPair, ApiString},
    garray::{self},
    maps::{self, Set},
    options::field,
};
use ::core::{
    ffi::c_void,
    hash::{BuildHasherDefault, Hasher},
    mem, ptr,
    sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering},
};
use reovim_state::highlight::{HlAttrs, combine, reovim_hl_blend, reovim_hl_force_colors};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
};

/// Monotonic counter bumped whenever `clear_hl_tables` resets/recycles attr IDs.
/// Starts at 1 so default-initialized caches (`epoch = 0`) miss on first lookup.
static HL_TABLE_EPOCH: AtomicU64 = AtomicU64::new(1);

#[inline]
pub fn hl_table_epoch() -> u64 {
    HL_TABLE_EPOCH.load(Ordering::Relaxed)
}

#[derive(Default)]
struct FastU64Hasher(u64);

impl Hasher for FastU64Hasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        for &b in bytes {
            h = h
                .wrapping_mul(0x9e37_79b9_7f4a_7c15)
                .wrapping_add(u64::from(b));
        }
        self.0 = h;
    }
    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.0 = (i >> 33) ^ i ^ (i << 11);
    }
}

type FastU64Map<V> = HashMap<u64, V, BuildHasherDefault<FastU64Hasher>>;

/// Value-equality key for deduplicating highlight `Entry` records without padding-byte UB.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct AttrEntryKey {
    rgb_ae_attr: i32,
    cterm_ae_attr: i32,
    rgb_fg_color: i32,
    rgb_bg_color: i32,
    rgb_sp_color: i32,
    cterm_fg_color: i16,
    cterm_bg_color: i16,
    hl_blend: i32,
    url: i32,
    kind: i32,
    id1: i32,
    id2: i32,
    window: i32,
}

impl From<Entry> for AttrEntryKey {
    #[inline]
    fn from(e: Entry) -> Self {
        Self {
            rgb_ae_attr: e.attr.rgb_ae_attr,
            cterm_ae_attr: e.attr.cterm_ae_attr,
            rgb_fg_color: e.attr.rgb_fg_color,
            rgb_bg_color: e.attr.rgb_bg_color,
            rgb_sp_color: e.attr.rgb_sp_color,
            cterm_fg_color: e.attr.cterm_fg_color,
            cterm_bg_color: e.attr.cterm_bg_color,
            hl_blend: e.attr.hl_blend,
            url: e.attr.url,
            kind: e.kind,
            id1: e.id1,
            id2: e.id2,
            window: e.window,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InsertOutcome {
    Existing(i32),
    Inserted(i32),
    Overflow,
}

/// Owned, `Send + Sync` highlight attribute table and composition caches replacing the C
/// `Set(HlEntry)` and `Map(uint64_t, int)` tables.
struct AttrTable {
    entries: Vec<Entry>,
    index: HashMap<AttrEntryKey, i32>,
    combine_cache: FastU64Map<i32>,
    blend_cache: FastU64Map<i32>,
    blendthrough_cache: FastU64Map<i32>,
}

impl AttrTable {
    fn new() -> Self {
        Self {
            entries: Vec::new(),
            index: HashMap::new(),
            combine_cache: FastU64Map::default(),
            blend_cache: FastU64Map::default(),
            blendthrough_cache: FastU64Map::default(),
        }
    }

    fn init(&mut self) {
        let key = entry(empty_attrs(), 7, 0, 0);
        let _ = self.get_or_insert(key, usize::MAX);
    }

    #[inline]
    fn len(&self) -> usize {
        self.entries.len()
    }

    #[inline]
    fn read(&self, id: i32) -> Entry {
        self.entries
            .get(id as usize)
            .copied()
            .unwrap_or_else(|| entry(empty_attrs(), 0, 0, 0))
    }

    #[inline]
    fn get_attrs(&self, id: i32) -> HlAttrs {
        if id <= 0 || id as usize >= self.entries.len() {
            empty_attrs()
        } else {
            self.entries[id as usize].attr
        }
    }

    fn get_or_insert(&mut self, value: Entry, max_entries: usize) -> InsertOutcome {
        let key = AttrEntryKey::from(value);
        if let Some(&existing) = self.index.get(&key) {
            return InsertOutcome::Existing(existing);
        }
        if self.entries.len() >= max_entries {
            return InsertOutcome::Overflow;
        }
        let id = self.entries.len() as i32;
        self.entries.push(value);
        self.index.insert(key, id);
        InsertOutcome::Inserted(id)
    }

    #[inline]
    fn cached_combine(&self, tag: u64) -> i32 {
        self.combine_cache.get(&tag).copied().unwrap_or(0)
    }

    #[inline]
    fn put_combine(&mut self, tag: u64, id: i32) {
        self.combine_cache.insert(tag, id);
    }

    #[inline]
    fn cached_blend(&self, through: bool, tag: u64) -> i32 {
        let map = if through {
            &self.blendthrough_cache
        } else {
            &self.blend_cache
        };
        map.get(&tag).copied().unwrap_or(0)
    }

    #[inline]
    fn put_blend(&mut self, through: bool, tag: u64, id: i32) {
        let map = if through {
            &mut self.blendthrough_cache
        } else {
            &mut self.blend_cache
        };
        map.insert(tag, id);
    }

    fn clear_blends(&mut self) {
        self.blend_cache.clear();
        self.blendthrough_cache.clear();
    }

    fn clear_all(&mut self, reinit: bool) {
        self.entries.clear();
        self.index.clear();
        self.combine_cache.clear();
        self.blend_cache.clear();
        self.blendthrough_cache.clear();
        if reinit {
            self.init();
        }
    }

    fn inspect_size(&self, id: i32) -> usize {
        if id <= 0 || id as usize >= self.entries.len() {
            return 0;
        }
        let value = self.entries[id as usize];
        if matches!(value.kind, 4..=6) {
            self.inspect_size(value.id1) + self.inspect_size(value.id2)
        } else {
            1
        }
    }
}

/// Owned, `Send + Sync` namespace highlight tables replacing `ns_hls` and `ns_hl_attr`.
///
/// Each entry in `attrs` owns a heap-allocated `Box<[i32]>` whose address remains stable for
/// the lifetime of the entry, replacing raw `xmalloc` allocations in `update_ns_hl`.
struct NamespaceTable {
    colors: HashMap<(i32, i32), ColorItem>,
    attrs: HashMap<i32, Box<[i32]>>,
}

impl NamespaceTable {
    fn new() -> Self {
        Self {
            colors: HashMap::new(),
            attrs: HashMap::new(),
        }
    }

    fn contains_color(&self, ns: i32, group: i32) -> bool {
        self.colors.contains_key(&(ns, group))
    }

    fn get_color(&self, ns: i32, group: i32, default: ColorItem) -> ColorItem {
        self.colors.get(&(ns, group)).copied().unwrap_or(default)
    }

    fn put_color(&mut self, ns: i32, group: i32, item: ColorItem) {
        self.colors.insert((ns, group), item);
    }

    fn clear_colors(&mut self) {
        self.colors.clear();
    }

    fn get_attrs_ptr(&self, ns: i32) -> *mut i32 {
        self.attrs
            .get(&ns)
            .map_or(ptr::null_mut(), |buf| buf.as_ptr().cast_mut())
    }

    fn get_or_alloc_attrs_ptr(&mut self, ns: i32, count: usize) -> *mut i32 {
        self.attrs
            .entry(ns)
            .or_insert_with(|| vec![0i32; count].into_boxed_slice())
            .as_mut_ptr()
    }
}

static ATTR_TABLE: LazyLock<Mutex<AttrTable>> = LazyLock::new(|| Mutex::new(AttrTable::new()));
static NS_TABLE: LazyLock<Mutex<NamespaceTable>> =
    LazyLock::new(|| Mutex::new(NamespaceTable::new()));
static HLSTATE_ACTIVE: AtomicBool = AtomicBool::new(false);
static ATTRIBUTE_RECURSIVE: AtomicBool = AtomicBool::new(false);
static NAMESPACE_RECURSIVE: AtomicI32 = AtomicI32::new(0);

#[inline]
pub(crate) fn ns_contains_color(ns: i32, group: i32) -> bool {
    NS_TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains_color(ns, group)
}

#[inline]
pub(crate) fn ns_get_color(ns: i32, group: i32, default: ColorItem) -> ColorItem {
    NS_TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_color(ns, group, default)
}

#[inline]
pub(crate) fn ns_put_color(ns: i32, group: i32, item: ColorItem) {
    NS_TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .put_color(ns, group, item);
}

#[inline]
pub(crate) fn ns_get_attrs_ptr(ns: i32) -> *mut i32 {
    NS_TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_attrs_ptr(ns)
}

#[inline]
pub(crate) fn ns_get_or_alloc_attrs_ptr(ns: i32, count: usize) -> *mut i32 {
    NS_TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_alloc_attrs_ptr(ns, count)
}

#[inline]
pub(crate) fn namespace_recursive_load() -> i32 {
    NAMESPACE_RECURSIVE.load(Ordering::Relaxed)
}

/// RAII guard incrementing `NAMESPACE_RECURSIVE` on entry and decrementing on drop.
pub(crate) struct NamespaceRecursiveGuard;

impl NamespaceRecursiveGuard {
    #[inline]
    pub(crate) fn enter() -> Self {
        NAMESPACE_RECURSIVE.fetch_add(1, Ordering::Relaxed);
        Self
    }
}

impl Drop for NamespaceRecursiveGuard {
    #[inline]
    fn drop(&mut self) {
        NAMESPACE_RECURSIVE.fetch_sub(1, Ordering::Relaxed);
    }
}

pub mod abi;
pub mod dictionary;
pub mod namespace;
pub mod retired;
pub use reovim_state::highlight::core::{ColorItem, ColorKey, Entry};
/// Safe Rust URL interner backing `hl_add_url` / `hl_get_url`.
/// Each interned URL is stored as a heap-allocated `CString` so `*const u8` pointers
/// remain valid across `Vec` reallocations until `clear()`.
struct UrlInterner {
    by_bytes: HashMap<Box<[u8]>, u32>,
    entries: Vec<std::ffi::CString>,
}

impl UrlInterner {
    fn new() -> Self {
        Self {
            by_bytes: HashMap::new(),
            entries: Vec::new(),
        }
    }

    fn intern(&mut self, bytes: &[u8]) -> u32 {
        if let Some(&idx) = self.by_bytes.get(bytes) {
            return idx;
        }
        let idx = self.entries.len() as u32;
        let cstr = std::ffi::CString::new(bytes).expect("URL CStr contains no interior NUL");
        self.entries.push(cstr);
        self.by_bytes.insert(bytes.into(), idx);
        idx
    }

    fn get_ptr(&self, index: u32) -> *const u8 {
        self.entries
            .get(index as usize)
            .map_or(ptr::null(), |s| s.as_ptr().cast())
    }

    fn clear(&mut self) {
        self.by_bytes.clear();
        self.entries.clear();
    }
}

static URL_TABLE: LazyLock<Mutex<UrlInterner>> = LazyLock::new(|| Mutex::new(UrlInterner::new()));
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
/// Built-in highlight group names (`hlf_names[]`) indexed by `HLF_*`;
/// `HLF_NONE` (index 0) has no group.
pub(crate) const HLF_NAMES: [Option<&::core::ffi::CStr>; retired::HLF_COUNT as usize] = [
    None,
    Some(c"SpecialKey"),
    Some(c"EndOfBuffer"),
    Some(c"TermCursor"),
    Some(c"NonText"),
    Some(c"Directory"),
    Some(c"ErrorMsg"),
    Some(c"IncSearch"),
    Some(c"Search"),
    Some(c"CurSearch"),
    Some(c"MoreMsg"),
    Some(c"ModeMsg"),
    Some(c"LineNr"),
    Some(c"LineNrAbove"),
    Some(c"LineNrBelow"),
    Some(c"CursorLineNr"),
    Some(c"CursorLineSign"),
    Some(c"CursorLineFold"),
    Some(c"Question"),
    Some(c"StatusLine"),
    Some(c"StatusLineNC"),
    Some(c"WinSeparator"),
    Some(c"VertSplit"),
    Some(c"Title"),
    Some(c"Visual"),
    Some(c"VisualNC"),
    Some(c"WarningMsg"),
    Some(c"WildMenu"),
    Some(c"Folded"),
    Some(c"FoldColumn"),
    Some(c"DiffAdd"),
    Some(c"DiffChange"),
    Some(c"DiffDelete"),
    Some(c"DiffText"),
    Some(c"DiffTextAdd"),
    Some(c"SignColumn"),
    Some(c"Conceal"),
    Some(c"SpellBad"),
    Some(c"SpellCap"),
    Some(c"SpellRare"),
    Some(c"SpellLocal"),
    Some(c"Pmenu"),
    Some(c"PmenuSel"),
    Some(c"PmenuMatch"),
    Some(c"PmenuMatchSel"),
    Some(c"PmenuKind"),
    Some(c"PmenuKindSel"),
    Some(c"PmenuExtra"),
    Some(c"PmenuExtraSel"),
    Some(c"PmenuSbar"),
    Some(c"PmenuThumb"),
    Some(c"PmenuBorder"),
    Some(c"TabLine"),
    Some(c"TabLineSel"),
    Some(c"TabLineFill"),
    Some(c"CursorColumn"),
    Some(c"CursorLine"),
    Some(c"ColorColumn"),
    Some(c"QuickFixLine"),
    Some(c"Whitespace"),
    Some(c"NormalNC"),
    Some(c"MsgSeparator"),
    Some(c"NormalFloat"),
    Some(c"MsgArea"),
    Some(c"FloatBorder"),
    Some(c"WinBar"),
    Some(c"WinBarNC"),
    Some(c"Cursor"),
    Some(c"FloatTitle"),
    Some(c"FloatFooter"),
    Some(c"StatusLineTerm"),
    Some(c"StatusLineTermNC"),
    Some(c"StderrMsg"),
    Some(c"StdoutMsg"),
    Some(c"OkMsg"),
    Some(c"PreInsert"),
];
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
pub(crate) fn current_window() -> *mut *mut c_void {
    crate::startup::globals_retired::curwin.get().cast()
}
#[inline(always)]
pub(crate) fn popup_blend() -> *const i64 {
    crate::startup::globals_retired::p_pb
        .get()
        .cast_const()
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
fn read_entry(id: i32) -> Entry {
    ATTR_TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .read(id)
}
fn attr_table_len() -> usize {
    ATTR_TABLE.lock().unwrap_or_else(|e| e.into_inner()).len()
}
/// Allocates an `ApiArray` in `arena` (the editor heap when `None`) holding a copy of `items`.
fn arena_array_of(arena: Option<&mut Arena>, items: &[ApiObject]) -> ApiArray {
    let arena_ptr = arena.map_or(ptr::null_mut(), ptr::from_mut);
    // SAFETY: `arena_ptr` is null (heap fallback) or an exclusively borrowed live `Arena`; the
    // allocation is aligned and holds `items.len()` objects, and cannot overlap `items`.
    let dst = unsafe {
        let dst = allocation::reovim_arena_alloc(arena_ptr, mem::size_of_val(items), true)
            .cast::<ApiObject>();
        if !items.is_empty() {
            assert!(!dst.is_null());
            ptr::copy_nonoverlapping(items.as_ptr(), dst, items.len());
        }
        dst
    };
    ApiArray {
        size: items.len(),
        capacity: items.len(),
        items: dst,
    }
}
/// Allocates an `ApiDict` in `arena` (the editor heap when `None`) with room for `capacity`
/// pairs, holding a copy of `pairs`.
fn arena_dict_of(arena: Option<&mut Arena>, capacity: usize, pairs: &[ApiPair]) -> ApiDict {
    assert!(pairs.len() <= capacity);
    let arena_ptr = arena.map_or(ptr::null_mut(), ptr::from_mut);
    // SAFETY: `arena_ptr` is null (heap fallback) or an exclusively borrowed live `Arena`; the
    // zeroed allocation is aligned, holds `capacity >= pairs.len()` pairs and cannot overlap `pairs`.
    let items = unsafe {
        let items =
            allocation::reovim_arena_alloc(arena_ptr, capacity * mem::size_of::<ApiPair>(), true)
                .cast::<ApiPair>();
        if !pairs.is_empty() {
            assert!(!items.is_null());
            ptr::copy_nonoverlapping(pairs.as_ptr(), items, pairs.len());
        }
        items
    };
    ApiDict {
        size: pairs.len(),
        capacity,
        items,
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
/// A string object borrowing `text`'s bytes (`text` must outlive every copy of the object).
fn borrowed_string(text: &::core::ffi::CStr) -> ApiObject {
    ApiObject {
        kind: 4,
        data: ApiData {
            string: ApiString {
                data: text.as_ptr().cast_mut().cast(),
                size: text.count_bytes(),
            },
        },
    }
}
/// A string object borrowing the name of highlight group `id` (`""` for an invalid id) from the
/// group table, which keeps every name until exit.
pub(crate) fn group_name_object(id: i32) -> ApiObject {
    // SAFETY: `reovim_group_syn_id2name` returns a static `""` or a NUL-terminated name owned by
    // the group table.
    let name = unsafe {
        ::core::ffi::CStr::from_ptr(
            crate::highlight_group::boundary::reovim_group_syn_id2name(id).cast(),
        )
    };
    borrowed_string(name)
}
/// A string object borrowing the `HLF_*` group name at `index` (an empty null string for the
/// unused slot 0).
fn hlf_name_object(index: usize) -> ApiObject {
    HLF_NAMES[index].map_or(
        ApiObject {
            kind: 4,
            data: ApiData {
                string: ApiString {
                    data: ptr::null_mut(),
                    size: 0,
                },
            },
        },
        borrowed_string,
    )
}
const fn pair(name: &'static ::core::ffi::CStr, value: ApiObject) -> ApiPair {
    ApiPair {
        key: ApiString {
            data: name.as_ptr().cast_mut().cast(),
            size: name.count_bytes(),
        },
        value,
    }
}
/// Appends `pair` to `dict`.
///
/// # Safety
/// `dict` is a live `ApiDict` with spare capacity.
unsafe fn push_pair(dict: *mut ApiDict, pair: ApiPair) {
    // SAFETY: Caller passes a live `dict` with spare capacity.
    unsafe {
        debug_assert!((*dict).size < (*dict).capacity);
        (*dict).items.add((*dict).size).write(pair);
        (*dict).size += 1;
    }
}
/// # Safety
/// Host points to exclusively updated Native attribute storage and event services.
pub unsafe extern "C" fn highlight_init() {
    ATTR_TABLE.lock().unwrap_or_else(|e| e.into_inner()).init();
}
/// Safe implementation of `highlight_use_hlstate`.
pub fn highlight_use_hlstate_safe() -> bool {
    if HLSTATE_ACTIVE.swap(true, Ordering::Relaxed) {
        return false;
    }
    clear_hl_tables_safe(true);
    true
}
/// # Safety
/// Host remains valid through highlight rebuild callbacks.
pub unsafe extern "C" fn highlight_use_hlstate() -> bool {
    highlight_use_hlstate_safe()
}
/// Safe implementation of `clear_hl_tables`.
pub fn clear_hl_tables_safe(reinit: bool) {
    HL_TABLE_EPOCH.fetch_add(1, Ordering::Relaxed);
    ATTR_TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear_all(reinit);
    if !reinit {
        NS_TABLE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear_colors();
    }
    URL_TABLE.lock().unwrap_or_else(|e| e.into_inner()).clear();
    if reinit {
        // SAFETY: Main-thread highlight invalidation hooks and `last_attributes` reset.
        unsafe {
            ptr::write_bytes(self::last_attributes(), 0xff, retired::HLF_COUNT as usize);
            crate::highlight_group::retired::highlight_attr_set_all();
            crate::upcalls_l4_display::reovim_upcall_l4d_hg_changed();
            crate::upcalls_l6_screen::reovim_upcall_l6s_screen_invalidate_highlights();
        }
    }
}
/// # Safety
/// Attribute/URL/maps and rebuild callbacks obey Native table ownership.
pub unsafe extern "C" fn clear_hl_tables(reinit: bool) {
    clear_hl_tables_safe(reinit);
}
/// Safe implementation of `get_attr_entry`.
pub fn get_attr_entry_safe(mut value: Entry) -> i32 {
    if !HLSTATE_ACTIVE.load(Ordering::Relaxed) {
        value.kind = 0;
        value.id1 = 0;
        value.id2 = 0;
    }
    let mut retried = false;
    loop {
        let outcome = ATTR_TABLE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert(value, retired::MAX_TYPENR as usize);
        match outcome {
            InsertOutcome::Existing(id) => return id,
            InsertOutcome::Overflow => {
                if ATTRIBUTE_RECURSIVE.load(Ordering::Relaxed) || retried {
                    // SAFETY: `too_many_text()` is a static NUL-terminated error message.
                    unsafe { crate::message::reovim_emsg(self::too_many_text()) };
                    return 0;
                }
                ATTRIBUTE_RECURSIVE.store(true, Ordering::Relaxed);
                clear_hl_tables_safe(true);
                ATTRIBUTE_RECURSIVE.store(false, Ordering::Relaxed);
                if value.kind == 4 {
                    return 0;
                }
                retried = true;
            }
            InsertOutcome::Inserted(id) => {
                // SAFETY: Main-thread UI attribute publication with temporary arena storage.
                unsafe {
                    let mut arena = Arena {
                        block: ptr::null_mut(),
                        position: 0,
                        size: 0,
                    };
                    let inspect = if crate::upcalls_l6_ui::reovim_upcall_l6u_any_ui_has_hlstate() {
                        hl_inspect(id, &mut arena)
                    } else {
                        ApiArray {
                            size: 0,
                            capacity: 0,
                            items: ptr::null_mut(),
                        }
                    };
                    crate::highlight::core::retired::reovim_hl_define(
                        id, value.attr, value.attr, inspect,
                    );
                    let memory = allocation::reovim_arena_finish(&mut arena);
                    allocation::reovim_arena_mem_free(memory);
                }
                return id;
            }
        }
    }
}
/// # Safety
/// Entry is initialized in every byte; host remains live across recursive rebuild/UI events.
pub unsafe extern "C" fn get_attr_entry(value: Entry) -> i32 {
    get_attr_entry_safe(value)
}
/// # Safety
/// UI and host remain alive during each synchronous attribute event.
pub unsafe extern "C" fn ui_send_all_hls(ui: *mut c_void) {
    // SAFETY: Main-thread UI publication while `ui` and global highlight tables are live.
    unsafe {
        let mut index = 1usize;
        while index < attr_table_len() {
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
            let object = hlf_name_object(i);
            crate::highlight::core::retired::reovim_hl_remote_group(
                ui,
                object.data.string,
                *self::attributes().add(i) as i64,
            );
        }
    }
}
#[inline]
fn has_syn_attrs(ns: i32, attrs: &HlAttrs) -> bool {
    attrs.cterm_fg_color != 0
        || attrs.cterm_bg_color != 0
        || attrs.rgb_fg_color != -1
        || attrs.rgb_bg_color != -1
        || attrs.rgb_sp_color != -1
        || attrs.cterm_ae_attr != 0
        || attrs.rgb_ae_attr != 0
        || ns != 0
}

/// Safe implementation of `hl_get_syn_attr`.
pub fn hl_get_syn_attr_safe(ns: i32, id: i32, attrs: HlAttrs) -> i32 {
    if has_syn_attrs(ns, &attrs) {
        get_attr_entry_safe(entry(attrs, 2, id, ns))
    } else {
        0
    }
}
/// # Safety
/// Namespace/group ID and host follow Native highlight registration rules.
pub unsafe extern "C" fn hl_get_syn_attr(ns: i32, id: i32, attrs: HlAttrs) -> i32 {
    hl_get_syn_attr_safe(ns, id, attrs)
}
/// # Safety
/// Attribute pointer references initialized Native attributes.
pub unsafe extern "C" fn hl_get_term_attr(attrs: *mut HlAttrs) -> i32 {
    // SAFETY: Caller guarantees `attrs` points to an initialized `HlAttrs`.
    let value = unsafe { *attrs };
    get_attr_entry_safe(entry(value, 3, 0, 0))
}
/// Safe lookup of `HlAttrs` for a highlight ID.
#[inline]
pub fn syn_attr2entry_safe(id: i32) -> HlAttrs {
    ATTR_TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_attrs(id)
}
/// # Safety
/// Host owns the entry table; invalid IDs return the Native default attributes.
#[inline]
pub unsafe extern "C" fn syn_attr2entry(id: i32) -> HlAttrs {
    syn_attr2entry_safe(id)
}
/// # Safety
/// `arena` is null or a live `Arena` owning the returned dictionary; `error` is a live `ApiError`.
pub unsafe extern "C" fn hl_get_attr_by_id(
    id: i64,
    rgb: bool,
    arena: *mut Arena,
    error: *mut ApiError,
) -> ApiDict {
    // SAFETY: Caller passes null or a live `arena` and a live `error`.
    let (arena, error) = unsafe { (arena.as_mut(), &mut *error) };
    hl_get_attr_by_id_safe(id, rgb, arena, error)
}
/// The attribute dictionary of attribute `id`, allocated in `arena` (the editor heap when `None`).
pub fn hl_get_attr_by_id_safe(
    id: i64,
    rgb: bool,
    arena: Option<&mut Arena>,
    error: &mut ApiError,
) -> ApiDict {
    if id == 0 {
        return empty_dict();
    }
    if id < 0 || id as usize >= attr_table_len() {
        // SAFETY: `error` is a live, exclusively borrowed `ApiError`.
        unsafe { crate::highlight::core::retired::hl_invalid_attribute(error, id) };
        return empty_dict();
    }
    let pairs: Vec<ApiPair> =
        dictionary::hlattrs_pairs(syn_attr2entry_safe(id as i32), rgb, false).collect();
    arena_dict_of(arena, 24, &pairs)
}
/// # Safety
/// Namespace lookup and publication services may update tables but remain live.
pub unsafe extern "C" fn hl_get_ui_attr(
    ns: i32,
    index: i32,
    final_id: i32,
    mut optional: bool,
) -> i32 {
    // SAFETY: `popup_blend`/`redraw_popup` are live editor globals; `hl_ns_get_attrs` checks `ns`.
    unsafe {
        let mut attrs = empty_attrs();
        let available =
            final_id > 0 && namespace::hl_ns_get_attrs(ns, final_id, &mut optional, &mut attrs);
        if self::constants()[2] <= index && index <= self::constants()[3] {
            if attrs.hl_blend == -1 && *self::popup_blend() > 0 {
                attrs.hl_blend = *self::popup_blend() as i32;
            }
            if crate::upcalls_l6_grid::reovim_upcall_l6g_pum_drawn() {
                reovim_base::editor_globals::set_must_redraw_pum(true);
            }
        }
        if optional && !available {
            return 0;
        }
        get_attr_entry_safe(entry(attrs, 1, index, final_id))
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

/// Safe implementation of `hl_apply_winblend`.
pub fn hl_apply_winblend_safe(blend: i32, id: i32) -> i32 {
    let mut value = read_entry(id);
    if let Some(updated) = apply_winblend_attrs(value.attr, blend) {
        value.attr = updated;
        get_attr_entry_safe(value)
    } else {
        id
    }
}
/// # Safety
/// ID selects an existing Native entry and host owns mutable ID storage.
pub unsafe extern "C" fn hl_apply_winblend(blend: i32, id: i32) -> i32 {
    hl_apply_winblend_safe(blend, id)
}
// Only a read-only cache hit can be reused without invoking Native callbacks.
#[inline(always)]
pub unsafe fn cached_combination(low: i32, high: i32) -> i32 {
    if low == 0 {
        return high;
    }
    if high == 0 {
        return low;
    }
    ATTR_TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .cached_combine(combine_attr_cache_tag(low, high))
}
#[cold]
#[inline(never)]
fn hl_combine_attr_miss(low: i32, high: i32, tag: u64) -> i32 {
    let attrs = combine(syn_attr2entry_safe(low), syn_attr2entry_safe(high));
    let id = get_attr_entry_safe(entry(attrs, 4, low, high));
    if id > 0 {
        ATTR_TABLE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .put_combine(tag, id);
    }
    id
}
/// Safe implementation of `hl_combine_attr`.
#[inline(always)]
pub fn hl_combine_attr_safe(low: i32, high: i32) -> i32 {
    if low == 0 {
        return high;
    }
    if high == 0 {
        return low;
    }
    let tag = combine_attr_cache_tag(low, high);
    let cached = ATTR_TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .cached_combine(tag);
    if cached > 0 {
        return cached;
    }
    hl_combine_attr_miss(low, high, tag)
}
/// # Safety
/// Host owns attribute IDs and their composition cache.
#[inline(always)]
pub unsafe extern "C" fn hl_combine_attr(low: i32, high: i32) -> i32 {
    hl_combine_attr_safe(low, high)
}
/// Safe implementation of `get_colors_force`.
pub fn get_colors_force_safe(mut attrs: HlAttrs) -> HlAttrs {
    let normal_fg = reovim_base::editor_globals::normal_fg();
    let normal_bg = reovim_base::editor_globals::normal_bg();
    // SAFETY: Main-thread read of initialized global `p_bg` option.
    let dark_bg = unsafe {
        **crate::startup::globals_retired::p_bg
            .get()
            .cast_const()
            .cast::<*mut u8>()
            == b'd'
    };
    // SAFETY: `attrs` is a valid mutable `HlAttrs` reference and colors are plain integers.
    unsafe {
        reovim_hl_force_colors(
            &mut attrs,
            normal_fg,
            normal_bg,
            reovim_base::editor_globals::normal_sp(),
            dark_bg,
        );
    }
    attrs
}
/// # Safety
/// Normal-color pointers and background option obey Native option lifetimes.
pub unsafe extern "C" fn get_colors_force(attrs: HlAttrs) -> HlAttrs {
    get_colors_force_safe(attrs)
}
/// Safe implementation of `hl_blend_attrs`.
pub fn hl_blend_attrs_safe(back: i32, front: i32, through: &mut bool) -> i32 {
    if front < 0 || back < 0 {
        return front;
    }
    let raw_front = syn_attr2entry_safe(front);
    // Color forcing does not change blend strength. Neither a disabled blend
    // nor an existing cache entry needs normal-color reads or conversions.
    if raw_front.hl_blend <= 0 {
        *through = false;
        return front;
    }
    let tag = combine_attr_cache_tag(back, front);
    let is_through = *through;
    let cached = ATTR_TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .cached_blend(is_through, tag);
    if cached > 0 {
        return cached;
    }
    let forced_front = get_colors_force_safe(raw_front);
    let raw_back = syn_attr2entry_safe(back);
    let forced_back = get_colors_force_safe(raw_back);
    let mut attrs = empty_attrs();
    // SAFETY: All `HlAttrs` references are live local stack variables.
    unsafe {
        reovim_hl_blend(
            &raw_back,
            &raw_front,
            &forced_back,
            &forced_front,
            is_through,
            &mut attrs,
        );
    }
    let id = get_attr_entry_safe(entry(attrs, if is_through { 6 } else { 5 }, back, front));
    if id > 0 {
        ATTR_TABLE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .put_blend(is_through, tag, id);
    }
    id
}
/// # Safety
/// IDs, through flag and cache storage are live; callbacks may rebuild the table.
pub unsafe extern "C" fn hl_blend_attrs(back: i32, front: i32, through: *mut bool) -> i32 {
    // SAFETY: Caller passes a valid mutable `through` pointer.
    let through_ref = unsafe { &mut *through };
    hl_blend_attrs_safe(back, front, through_ref)
}
/// Safe implementation of `hl_get_underline`.
pub fn hl_get_underline_safe() -> i32 {
    let mut attrs = empty_attrs();
    attrs.rgb_ae_attr = 8;
    attrs.cterm_ae_attr = 8;
    get_attr_entry_safe(entry(attrs, 1, 0, 0))
}
/// # Safety
/// Host references mutable Native attribute IDs.
pub unsafe extern "C" fn hl_get_underline() -> i32 {
    hl_get_underline_safe()
}
/// Safe implementation of `hl_add_url` operating on a byte slice.
pub fn hl_add_url_bytes(id: i32, bytes: &[u8]) -> i32 {
    let index = URL_TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .intern(bytes);
    let mut attrs = empty_attrs();
    attrs.url = index as i32;
    let added = get_attr_entry_safe(entry(attrs, 1, 0, 0));
    hl_combine_attr_safe(id, added)
}
/// # Safety
/// URL is NUL-terminated; host owns the URL set and attribute caches.
pub unsafe extern "C" fn hl_add_url(id: i32, url: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated URL C string.
    let bytes = unsafe { core::ffi::CStr::from_ptr(url.cast()) }.to_bytes();
    hl_add_url_bytes(id, bytes)
}
/// # Safety
/// Index is a live URL-table entry.
pub unsafe extern "C" fn hl_get_url(index: u32) -> *const u8 {
    URL_TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_ptr(index)
}
/// Safe implementation of `hl_inspect_size`.
pub fn hl_inspect_size_safe(id: i32) -> usize {
    ATTR_TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .inspect_size(id)
}
/// # Safety
/// ID table is live; composite entries form the Native acyclic composition history.
pub unsafe extern "C" fn hl_inspect_size(id: i32) -> usize {
    hl_inspect_size_safe(id)
}
/// Appends the inspection dictionaries of attribute `id` (its composition history, oldest
/// component first) to `out`, allocating them in `arena` (the editor heap when `None`).
fn inspect_entries(id: i32, arena: &mut Option<&mut Arena>, out: &mut Vec<ApiObject>) {
    if id <= 0 || id as usize >= attr_table_len() {
        return;
    }
    let value = read_entry(id);
    let id_pair = pair(c"id", integer(i64::from(id)));
    let syntax;
    let ui;
    let term;
    let pairs: &[ApiPair] = match value.kind {
        2 => {
            syntax = [
                pair(c"kind", borrowed_string(c"syntax")),
                pair(c"hi_name", group_name_object(value.id1)),
                id_pair,
            ];
            &syntax
        }
        1 => {
            let ui_name = if value.id1 == -1 {
                borrowed_string(c"Normal")
            } else {
                hlf_name_object(value.id1 as usize)
            };
            ui = [
                pair(c"kind", borrowed_string(c"ui")),
                pair(c"ui_name", ui_name),
                pair(c"hi_name", group_name_object(value.id2)),
                id_pair,
            ];
            &ui
        }
        3 => {
            term = [pair(c"kind", borrowed_string(c"term")), id_pair];
            &term
        }
        4..=6 => {
            inspect_entries(value.id1, arena, out);
            inspect_entries(value.id2, arena, out);
            return;
        }
        _ => return,
    };
    out.push(ApiObject {
        kind: 6,
        data: ApiData {
            dict: arena_dict_of(arena.as_deref_mut(), pairs.len(), pairs),
        },
    });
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
/// `arena` is null or a live `Arena` that outlives the returned inspection array.
pub unsafe extern "C" fn hl_inspect(id: i32, arena: *mut Arena) -> ApiArray {
    // SAFETY: Caller passes null or a live, exclusively borrowed `arena`.
    hl_inspect_safe(id, unsafe { arena.as_mut() })
}
/// The inspection array of attribute `id`, allocated in `arena` (the editor heap when `None`).
pub fn hl_inspect_safe(id: i32, mut arena: Option<&mut Arena>) -> ApiArray {
    HL_INSPECT_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut entries = Vec::with_capacity(hl_inspect_size_safe(id));
    inspect_entries(id, &mut arena, &mut entries);
    arena_array_of(arena, &entries)
}
/// # Safety
/// Host and current window remain live through highlight callbacks.
pub unsafe extern "C" fn hl_invalidate_blends() {
    ATTR_TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear_blends();
    // SAFETY: Main-thread highlight invalidation and current-window update.
    unsafe {
        crate::upcalls_l4_display::reovim_upcall_l4d_hg_changed();
        namespace::update_window_hl(*self::current_window(), true);
    }
}

fn call_definition(reference: i32, args: ApiArray, error: *mut ApiError) -> ApiObject {
    // SAFETY: Caller passes a valid Lua reference, `args` array, and writable `error` pointer.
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

    #[test]
    fn attr_table_init_dedup_overflow_and_clear() {
        let mut table = AttrTable::new();
        table.init();
        assert_eq!(table.len(), 1);
        assert_eq!(table.get_attrs(0).rgb_fg_color, -1);

        let mut a = empty_attrs();
        a.rgb_fg_color = 0x112233;
        let e1 = entry(a, 2, 10, 0);
        assert_eq!(table.get_or_insert(e1, 4), InsertOutcome::Inserted(1));
        assert_eq!(table.get_or_insert(e1, 4), InsertOutcome::Existing(1));
        assert_eq!(table.get_attrs(1).rgb_fg_color, 0x112233);
        assert_eq!(table.get_attrs(99).rgb_fg_color, -1);

        let mut b = empty_attrs();
        b.rgb_bg_color = 0x445566;
        let e2 = entry(b, 2, 11, 0);
        assert_eq!(table.get_or_insert(e2, 4), InsertOutcome::Inserted(2));

        let combined = entry(empty_attrs(), 4, 1, 2);
        assert_eq!(table.get_or_insert(combined, 4), InsertOutcome::Inserted(3));
        assert_eq!(table.inspect_size(1), 1);
        assert_eq!(table.inspect_size(3), 2);
        assert_eq!(table.inspect_size(0), 0);

        // Overflow once len reaches max_entries.
        let mut c = empty_attrs();
        c.rgb_sp_color = 0x778899;
        assert_eq!(
            table.get_or_insert(entry(c, 2, 12, 0), 4),
            InsertOutcome::Overflow
        );

        // Caches store and clear independently.
        let tag = combine_attr_cache_tag(1, 2);
        table.put_combine(tag, 3);
        table.put_blend(false, tag, 1);
        table.put_blend(true, tag, 2);
        assert_eq!(table.cached_combine(tag), 3);
        assert_eq!(table.cached_blend(false, tag), 1);
        assert_eq!(table.cached_blend(true, tag), 2);

        table.clear_blends();
        assert_eq!(table.cached_combine(tag), 3);
        assert_eq!(table.cached_blend(false, tag), 0);
        assert_eq!(table.cached_blend(true, tag), 0);

        table.clear_all(true);
        assert_eq!(table.len(), 1);
        assert_eq!(table.cached_combine(tag), 0);
    }

    #[test]
    fn namespace_table_colors_and_stable_attrs_allocation() {
        let mut ns = NamespaceTable::new();
        assert!(!ns.contains_color(1, 5));
        let default = ColorItem {
            attr: -1,
            link: -1,
            version: -1,
            default: false,
            global: false,
        };
        assert_eq!(ns.get_color(1, 5, default).attr, -1);

        let item = ColorItem {
            attr: 42,
            link: -1,
            version: 3,
            default: true,
            global: false,
        };
        ns.put_color(1, 5, item);
        assert!(ns.contains_color(1, 5));
        assert_eq!(ns.get_color(1, 5, default).attr, 42);

        assert!(ns.get_attrs_ptr(1).is_null());
        let ptr1 = ns.get_or_alloc_attrs_ptr(1, 76);
        assert!(!ptr1.is_null());
        assert_eq!(ns.get_attrs_ptr(1), ptr1);
        // Inserting other namespaces does not move the heap allocation for namespace 1.
        for other in 2..40 {
            let p = ns.get_or_alloc_attrs_ptr(other, 76);
            assert!(!p.is_null());
        }
        assert_eq!(ns.get_attrs_ptr(1), ptr1);

        ns.clear_colors();
        assert!(!ns.contains_color(1, 5));
        assert_eq!(ns.get_attrs_ptr(1), ptr1);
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

    #[test]
    fn has_syn_attrs_detects_non_default_fields_and_namespace() {
        let base = empty_attrs();
        assert!(!has_syn_attrs(0, &base));
        assert!(has_syn_attrs(1, &base));
        assert_eq!(hl_get_syn_attr_safe(0, 0, base), 0);

        let mut fg = base;
        fg.rgb_fg_color = 0xff0000;
        assert!(has_syn_attrs(0, &fg));

        let mut cterm = base;
        cterm.cterm_ae_attr = 1;
        assert!(has_syn_attrs(0, &cterm));
    }

    #[test]
    fn url_interner_dedups_preserves_addresses_and_clears() {
        let mut urls = UrlInterner::new();
        let i0 = urls.intern(b"https://example.com");
        let i1 = urls.intern(b"https://neovim.io");
        assert_eq!(i0, 0);
        assert_eq!(i1, 1);
        assert_eq!(urls.intern(b"https://example.com"), 0);
        let p0 = urls.get_ptr(i0);
        assert!(!p0.is_null());
        for k in 0..32 {
            let _ = urls.intern(format!("https://example.com/{k}").as_bytes());
        }
        assert_eq!(urls.get_ptr(i0), p0);
        assert!(urls.get_ptr(999).is_null());
        urls.clear();
        assert!(urls.get_ptr(0).is_null());
    }
}
