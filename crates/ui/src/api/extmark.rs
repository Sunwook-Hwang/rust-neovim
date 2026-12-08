//! Public extmark APIs compose canonical Rust marktree, decoration and API owners.
#![allow(clippy::too_many_arguments)]
use super::{helpers, keydict_masks::set_extmark as set_bits};
use crate::{
    allocation::{self, Arena},
    decoration::{
        self, ApiArray as Array, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiString as String, InlineData, InlineDecoration, NativeVec, Provider, VirtChunk,
    },
    decoration_lifecycle, extmark as marks,
    maps::{self, Map, Set},
    marktree::{self, Pair},
    screen::field,
    script::api_object::{boolean, dictionary, integer, string as string_object},
    startup::globals_retired::{namespace_localscope, next_namespace_id},
};
use core::{
    cell::RefCell,
    ffi::{CStr, c_void},
    mem, ptr,
};
use reovim_state::typed_refs::{LiveBuffer, LiveWindow, buf as buf_fields, win as win_fields};
use std::collections::{HashMap, HashSet};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GetOne {
    pub present: u64,
    pub details: bool,
    pub hl_name: bool,
}
impl GetOne {
    #[inline]
    fn wants_hl_name(&self) -> bool {
        self.present & ONE_HL_NAME_BIT == 0 || self.hl_name
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct GetMany {
    pub present: u64,
    pub limit: i64,
    pub details: bool,
    pub hl_name: bool,
    pub overlap: bool,
    pub filter: String,
}
impl GetMany {
    #[inline]
    fn wants_hl_name(&self) -> bool {
        self.present & MANY_HL_NAME_BIT == 0 || self.hl_name
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NamespaceOptions {
    pub present: u64,
    pub wins: Array,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SetOptions {
    pub present: u64,
    pub id: i64,
    pub end_line: i64,
    pub end_row: i64,
    pub end_col: i64,
    pub hl_group: Object,
    pub virt_text: Array,
    pub virt_text_pos: String,
    pub virt_text_win_col: i64,
    pub virt_text_hide: bool,
    pub virt_text_repeat_linebreak: bool,
    pub hl_eol: bool,
    pub hl_mode: String,
    pub invalidate: bool,
    pub ephemeral: bool,
    pub priority: i64,
    pub right_gravity: bool,
    pub end_right_gravity: bool,
    pub virt_lines: Array,
    pub virt_lines_above: bool,
    pub virt_lines_leftcol: bool,
    pub virt_lines_overflow: String,
    pub strict: bool,
    pub sign_text: String,
    pub sign_hl_group: i64,
    pub number_hl_group: i64,
    pub line_hl_group: i64,
    pub cursorline_hl_group: i64,
    pub conceal: String,
    pub conceal_lines: String,
    pub spell: bool,
    pub ui_watched: bool,
    pub undo_restore: bool,
    pub url: String,
    pub scoped: bool,
    pub _subpriority: i64,
}
impl SetOptions {
    #[inline]
    fn has(&self, bit: u64) -> bool {
        self.present & bit != 0
    }
}
impl Default for SetOptions {
    fn default() -> Self {
        Self {
            present: 0,
            id: 0,
            end_line: 0,
            end_row: 0,
            end_col: 0,
            hl_group: helpers::nil(),
            virt_text: helpers::empty_array(),
            virt_text_pos: helpers::empty_string(),
            virt_text_win_col: 0,
            virt_text_hide: false,
            virt_text_repeat_linebreak: false,
            hl_eol: false,
            hl_mode: helpers::empty_string(),
            invalidate: false,
            ephemeral: false,
            priority: 0,
            right_gravity: false,
            end_right_gravity: false,
            virt_lines: helpers::empty_array(),
            virt_lines_above: false,
            virt_lines_leftcol: false,
            virt_lines_overflow: helpers::empty_string(),
            strict: false,
            sign_text: helpers::empty_string(),
            sign_hl_group: 0,
            number_hl_group: 0,
            line_hl_group: 0,
            cursorline_hl_group: 0,
            conceal: helpers::empty_string(),
            conceal_lines: helpers::empty_string(),
            spell: false,
            ui_watched: false,
            undo_restore: false,
            url: helpers::empty_string(),
            scoped: false,
            _subpriority: 0,
        }
    }
}

const fn empty_virt_text() -> decoration::VirtText {
    decoration::VirtText {
        flags: 0,
        hl_mode: 0,
        priority: 0,
        width: 0,
        col: 0,
        position: 0,
        data: decoration::VirtData {
            text: NativeVec {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            },
        },
        next: ptr::null_mut(),
    }
}

#[repr(C)]
pub struct ProviderOptions {
    pub present: u64,
    pub refs: [i32; 9],
}

fn sync_next_namespace_id(next_id: i32) {
    // SAFETY: `next_namespace_id` is the exported 4-byte ABI global read by LuaJIT FFI plugins.
    unsafe {
        ptr::write(next_namespace_id.get().cast::<u32>(), next_id as u32);
    }
}

/// Owned Safe Rust namespace registry replacing the C `namespace_ids` `Map`
/// and `next_namespace_id` global.
///
/// Each named namespace stores a heap-allocated NUL-terminated `Box<[u8]>` so
/// pointers returned by `describe_ns` and `nvim_get_namespaces` stay stable
/// across table growth until `clear()` at process shutdown.
struct NamespaceTable {
    next_id: i32,
    entries: Vec<(Box<[u8]>, i32)>,
    by_name: HashMap<Box<[u8]>, i32>,
    by_id: HashMap<i32, usize>,
}

impl NamespaceTable {
    fn new() -> Self {
        Self {
            next_id: 1,
            entries: Vec::new(),
            by_name: HashMap::new(),
            by_id: HashMap::new(),
        }
    }

    fn is_valid(&self, ns: u32) -> bool {
        ns >= 1 && ns < self.next_id as u32
    }

    fn lookup_by_name(&self, name: &[u8]) -> Option<i32> {
        self.by_name.get(name).copied().filter(|&id| id > 0)
    }

    fn create(&mut self, name: &[u8]) -> i64 {
        if let Some(existing) = self.lookup_by_name(name) {
            return i64::from(existing);
        }
        let id = self.next_id;
        self.next_id = id.wrapping_add(1);
        if !name.is_empty() {
            let mut nul_terminated = Vec::with_capacity(name.len() + 1);
            nul_terminated.extend_from_slice(name);
            nul_terminated.push(0);
            let nul_box = nul_terminated.into_boxed_slice();
            let key_box: Box<[u8]> = name.into();
            let idx = self.entries.len();
            self.entries.push((nul_box, id));
            self.by_name.insert(key_box, id);
            self.by_id.insert(id, idx);
        }
        i64::from(id)
    }

    fn describe_ptr(&self, ns: i32) -> Option<*const u8> {
        let &idx = self.by_id.get(&ns)?;
        let (name_nul, _) = &self.entries[idx];
        (name_nul.len() > 1).then_some(name_nul.as_ptr())
    }

    fn entries(&self) -> &[(Box<[u8]>, i32)] {
        &self.entries
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.by_name.clear();
        self.by_id.clear();
    }
}

thread_local! {
    static NAMESPACES: RefCell<NamespaceTable> = RefCell::new(NamespaceTable::new());
}

pub(crate) fn lookup_namespace_id(name: &[u8]) -> Option<i32> {
    NAMESPACES.with(|table| table.borrow().lookup_by_name(name))
}

const ONE_HL_NAME_BIT: u64 = 1 << 2;
const MANY_LIMIT_BIT: u64 = 1 << 2;
const MANY_HL_NAME_BIT: u64 = 1 << 4;
const MANY_FILTER_BIT: u64 = 1 << 1;
const NS_WINS_BIT: u64 = 1 << 1;

const MARK_FLAG_NO_UNDO: u16 = 1 << 4;
const MARK_FLAG_INVALIDATE: u16 = 1 << 5;
const MARK_FLAG_EXT: u16 = 1 << 7;

const DECOR_FLAG_HL: u16 = 1 << 8;
const DECOR_FLAG_SIGN_TEXT: u16 = 1 << 9;
const DECOR_FLAG_SIGN_HL: u16 = 1 << 10;
const DECOR_FLAG_VIRT_LINES: u16 = 1 << 11;
const DECOR_FLAG_VIRT_INLINE: u16 = 1 << 12;
const DECOR_FLAG_CONCEAL_LINES: u16 = 1 << 13;

const HL_FLAG_EOL: u16 = 2;
const HL_FLAG_UI_WATCHED: u16 = 4;
const HL_FLAG_UI_WATCHED_OVERLAY: u16 = 8;
const HL_FLAG_SPELL_ENABLE: u16 = 16;
const HL_FLAG_SPELL_DISABLE: u16 = 32;
const HL_FLAG_CONCEAL: u16 = 64;
const HL_FLAG_CONCEAL_LINES: u16 = 128;

const SIGN_FLAG_HAS_SIGN: u16 = 1;

const VT_FLAG_HIDE: u8 = 2;
const VT_FLAG_REPEAT_LINEBREAK: u8 = 8;
const VL_FLAG_LINES: u8 = 1;
const VL_FLAG_ABOVE: u8 = 4;

const VIRT_POS_INLINE: i32 = 2;
const VIRT_POS_OVERLAY: i32 = 3;
const VIRT_POS_WIN_COL: i32 = 5;

fn array(a: Array) -> Object {
    Object {
        kind: 5,
        data: crate::decoration::ApiData { array: a },
    }
}

/// RAII owner for an API `Error` that frees any allocated error message on drop.
struct OwnedError(Error);

impl OwnedError {
    fn new() -> Self {
        Self(Error {
            kind: -1,
            message: ptr::null_mut(),
        })
    }

    fn as_mut(&mut self) -> &mut Error {
        &mut self.0
    }
}

impl Drop for OwnedError {
    fn drop(&mut self) {
        helpers::clear_error_ref(&mut self.0);
    }
}

// --- Safe Rust FFI/ABI Boundary Wrappers ---

/// Safe algebraic view over a tagged Neovim `ApiObject`.
enum ApiValue {
    Integer(i64),
    String(String),
    Array(Array),
    Window(i64),
    Other,
}

fn decode_object(obj: Object) -> ApiValue {
    // SAFETY: `obj.kind` selects the active field of the `#[repr(C)]` `ApiData` union.
    unsafe {
        match obj.kind {
            2 => ApiValue::Integer(obj.data.integer),
            4 => ApiValue::String(obj.data.string),
            5 => ApiValue::Array(obj.data.array),
            9 => ApiValue::Window(obj.data.integer),
            _ => ApiValue::Other,
        }
    }
}

fn api_str_bytes<'a>(s: &String) -> &'a [u8] {
    if s.size == 0 || s.data.is_null() {
        return &[];
    }
    // SAFETY: Non-empty `ApiString` owns/borrows `s.size` readable bytes at `s.data`.
    unsafe { core::slice::from_raw_parts(s.data, s.size) }
}

fn api_array_slice<'a>(arr: &Array) -> &'a [Object] {
    if arr.size == 0 || arr.items.is_null() {
        return &[];
    }
    // SAFETY: Non-empty `ApiArray` holds `arr.size` initialized `Object`s at `arr.items`.
    unsafe { core::slice::from_raw_parts(arr.items, arr.size) }
}

fn native_vec_slice<'a, T>(vec: &NativeVec<T>) -> &'a [T] {
    if vec.size == 0 || vec.items.is_null() {
        return &[];
    }
    // SAFETY: Non-empty `NativeVec<T>` holds `vec.size` initialized `T` elements at `vec.items`.
    unsafe { core::slice::from_raw_parts(vec.items, vec.size) }
}

fn arena_array_from_slice(arena: *mut Arena, items: &[Object]) -> Array {
    // SAFETY: `arena` is caller-owned and `items` is a valid Rust slice.
    unsafe { helpers::arena_array_from_slice(arena, items) }
}

fn arena_dict_from_pairs(arena: *mut Arena, capacity: usize, pairs: &[(&CStr, Object)]) -> Dict {
    assert!(pairs.len() <= capacity);
    // SAFETY: `arena` is caller-owned and `arena_dict` allocates `capacity` writable `ApiPair` slots.
    unsafe {
        let mut dict = helpers::arena_dict(arena, capacity);
        if !pairs.is_empty() && !dict.items.is_null() {
            let dst = core::slice::from_raw_parts_mut(dict.items, pairs.len());
            for (slot, &(name, value)) in dst.iter_mut().zip(pairs.iter()) {
                *slot = crate::decoration::ApiPair {
                    key: String {
                        data: name.as_ptr().cast_mut().cast(),
                        size: name.to_bytes().len(),
                    },
                    value,
                };
            }
            dict.size = pairs.len();
        }
        dict
    }
}

fn empty_native_vec<T>() -> NativeVec<T> {
    NativeVec {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    }
}

/// Transfers ownership of a Safe Rust `Vec<T>` into a Neovim `xmalloc`-backed `NativeVec<T>`
/// at the C-ABI boundary in a single allocation (no manual `reovim_xrealloc` growth loops).
fn vec_into_native_vec<T>(mut items: Vec<T>) -> NativeVec<T> {
    let len = items.len();
    if len == 0 {
        return empty_native_vec();
    }
    let byte_size = len
        .checked_mul(mem::size_of::<T>())
        .expect("NativeVec byte size overflow");
    // SAFETY: `reovim_xmalloc` allocates `byte_size` writable bytes; `items` owns `len`
    // initialized `T` values which are moved bitwise into `dst`, then `items.set_len(0)`
    // relinquishes element ownership while still freeing `items`'s Rust Vec buffer on drop.
    unsafe {
        let dst = allocation::reovim_xmalloc(byte_size).cast::<T>();
        ptr::copy_nonoverlapping(items.as_ptr(), dst, len);
        items.set_len(0);
        NativeVec {
            size: len,
            capacity: len,
            items: dst,
        }
    }
}

fn has(set: *mut Set, key: u32) -> bool {
    // SAFETY: `set` is a live main-thread `Set` and `key` is a 4-byte stack key.
    unsafe { maps::reovim_set_has(set, ptr::addr_of!(key).cast(), 4, 0) }
}
fn insert(set: *mut Set, key: u32) {
    // SAFETY: `set` is a live main-thread `Set` and `key` is a 4-byte stack key.
    unsafe {
        maps::reovim_set_put(set, ptr::addr_of!(key).cast(), 4, 0, ptr::null_mut());
    }
}
fn delete(set: *mut Set, mut key: u32) {
    // SAFETY: `set` is a live main-thread `Set` and `key` is a 4-byte stack key.
    unsafe {
        maps::reovim_mh_delete(set, ptr::addr_of_mut!(key).cast(), 4, 0);
    }
}

fn buf_extmark_from_id(buf: LiveBuffer<'_>, ns: u32, id: u32) -> Pair {
    // SAFETY: `buf` is a live buffer on the main editor thread.
    unsafe { marks::extmark_from_id(buf.as_ptr(), ns, id) }
}

fn buf_extmark_get(
    buf: LiveBuffer<'_>,
    ns: u32,
    lrow: i32,
    lcol: i32,
    urow: i32,
    ucol: i32,
    amount: i64,
    filter: i32,
    overlap: bool,
    reverse: bool,
) -> Vec<Pair> {
    // SAFETY: `buf` is a live buffer on the main thread; the returned `NativeVec<Pair>` is
    // copied into a Rust `Vec` and immediately freed.
    unsafe {
        let marks = marks::extmark_get(
            buf.as_ptr(),
            ns,
            lrow,
            lcol,
            urow,
            ucol,
            amount,
            filter,
            overlap,
            reverse,
        );
        let owned = native_vec_slice(&marks).to_vec();
        allocation::reovim_xfree(marks.items.cast());
        owned
    }
}

fn buf_extmark_clear(buf: LiveBuffer<'_>, ns: u32, lrow: i32, lcol: i32, urow: i32, ucol: i32) {
    // SAFETY: `buf` is a live buffer on the main editor thread.
    unsafe {
        marks::extmark_clear(buf.as_ptr(), ns, lrow, lcol, urow, ucol);
    }
}

fn buf_extmark_set(
    buf: LiveBuffer<'_>,
    ns: u32,
    id: &mut u32,
    row: i32,
    col: i32,
    end_row: i32,
    end_col: i32,
    decor: InlineDecoration,
    decor_flags: u16,
    right: bool,
    end_right: bool,
    no_undo: bool,
    invalidate: bool,
    err: &mut Error,
) -> bool {
    // SAFETY: `buf` is a live buffer and `err` is caller-owned on the main editor thread.
    // Any allocated `decor` is immediately freed via `reovim_decor_free` if insertion fails.
    unsafe {
        marks::extmark_set(
            buf.as_ptr(),
            ns,
            id,
            row,
            col,
            end_row,
            end_col,
            decor,
            decor_flags,
            right,
            end_right,
            no_undo,
            invalidate,
            ptr::from_mut(err).cast(),
        );
        if err.kind != -1 {
            decoration::reovim_decor_free(decor);
            return false;
        }
        true
    }
}

/// Scopes a borrowed memline line slice to a single lookup so subsequent `ml_get`
/// calls cannot invalidate the cached pointer while the slice is live.
fn with_buf_line_bytes<R>(
    buf: LiveBuffer<'_>,
    line_count: i32,
    row: i32,
    f: impl FnOnce(&[u8]) -> R,
) -> R {
    if row < 0 || row >= line_count {
        return f(&[]);
    }
    // SAFETY: `buf` is a live buffer on the main editor thread and `row` is within `0..line_count`;
    // the slice does not outlive this call.
    let bytes = unsafe {
        let (line_ptr, line_len) =
            crate::storage::memline::ml_get_with_length(buf.as_ptr(), row + 1);
        if line_ptr.is_null() || line_len <= 0 {
            &[]
        } else {
            core::slice::from_raw_parts(line_ptr, line_len as usize)
        }
    };
    f(bytes)
}

fn buf_line_len(buf: LiveBuffer<'_>, line_count: i32, row: i32) -> i32 {
    with_buf_line_bytes(buf, line_count, row, |bytes| bytes.len() as i32)
}

fn decor_put_sh(item: decoration::SignHighlight) -> u32 {
    // SAFETY: Decoration pool mutation runs on the main editor thread.
    unsafe { decoration::reovim_decor_put_sh(item) }
}

fn init_sign_text_cbytes(bytes: &[u8], out: &mut [u32; 2]) -> bool {
    let mut nul_buf;
    let ptr = if bytes.contains(&0) {
        bytes.as_ptr()
    } else {
        nul_buf = Vec::with_capacity(bytes.len() + 1);
        nul_buf.extend_from_slice(bytes);
        nul_buf.push(0);
        nul_buf.as_ptr()
    };
    // SAFETY: `out` is a writable `[u32; 2]`, `ptr` is NUL-terminated, and `definition`
    // is null so `ptr` is never mutated.
    unsafe {
        crate::signs::abi::reovim_sign_init_sign_text(
            ptr::null_mut(),
            out.as_mut_ptr(),
            ptr.cast_mut(),
        ) != 0
    }
}

fn active_decor_state_for_buf(buf: LiveBuffer<'_>) -> Option<*mut decoration::DecorState> {
    let state = crate::startup::globals_retired::decor_state
        .get()
        .cast::<decoration::DecorState>();
    // SAFETY: `decor_state` is a live main-thread global; we read its `window` pointer
    // and check liveness via `LiveWindow::from_raw`.
    unsafe { LiveWindow::from_raw((*state).window) }
        .filter(|w| w.buffer() == Some(buf))
        .map(|_| state)
}

// --- Pure Safe Rust Helpers ---

pub(crate) fn valid(ns: u32) -> bool {
    NAMESPACES.with(|table| table.borrow().is_valid(ns))
}

fn validate_namespace(ns: i64, err: &mut Error) -> bool {
    if valid(ns as u32) {
        true
    } else {
        helpers::set_invalid_num(err, c"ns_id", ns);
        false
    }
}

fn resolve_live_buf<'a>(buf: i32) -> Option<LiveBuffer<'a>> {
    let mut err = OwnedError::new();
    helpers::find_buffer_live(buf, err.as_mut())
}

fn resolve_live_buf_and_ns<'a>(buf: i32, ns: i64) -> Option<LiveBuffer<'a>> {
    let mut err = OwnedError::new();
    let b = helpers::find_buffer_live(buf, err.as_mut())?;
    validate_namespace(ns, err.as_mut()).then_some(b)
}

fn parse_extmark_filter(bytes: &[u8]) -> Option<i32> {
    match bytes {
        b"sign" => Some(2),
        b"virt_text" => Some(8),
        b"virt_lines" => Some(16),
        b"highlight" => Some(32),
        _ => None,
    }
}

fn parse_virt_text_pos(bytes: &[u8]) -> Option<i32> {
    match bytes {
        b"eol" => Some(0),
        b"eol_right_align" => Some(1),
        b"inline" => Some(VIRT_POS_INLINE),
        b"overlay" => Some(VIRT_POS_OVERLAY),
        b"right_align" => Some(4),
        _ => None,
    }
}

fn parse_hl_mode(bytes: &[u8]) -> Option<u8> {
    match bytes {
        b"replace" => Some(1),
        b"combine" => Some(2),
        b"blend" => Some(3),
        _ => None,
    }
}

fn parse_virt_lines_overflow(bytes: &[u8]) -> Option<i32> {
    match bytes {
        b"scroll" => Some(2),
        b"trunc" => Some(0),
        _ => None,
    }
}

fn sign_from_inline(item: decoration::InlineHighlight) -> decoration::SignHighlight {
    debug_assert_eq!(item.flags & SIGN_FLAG_HAS_SIGN, 0);
    decoration::SignHighlight {
        flags: item.flags,
        priority: item.priority,
        highlight: item.highlight,
        text: [item.conceal_char, 0],
        sign_name: ptr::null_mut(),
        sign_add_id: 0,
        number_highlight: 0,
        line_highlight: 0,
        cursorline_highlight: 0,
        next: u32::MAX,
        url: ptr::null(),
    }
}

pub(crate) fn free_all() {
    NAMESPACES.with(|table| table.borrow_mut().clear());
    // SAFETY: Process-shutdown teardown of the global localscope set.
    unsafe {
        maps::reovim_set_destroy(namespace_localscope.get().cast::<crate::maps::Set>());
    }
}

pub(crate) fn create_namespace(name: String) -> i64 {
    let bytes = api_str_bytes(&name);
    let (id, next_id) = NAMESPACES.with(|table| {
        let mut table = table.borrow_mut();
        (table.create(bytes), table.next_id)
    });
    sync_next_namespace_id(next_id);
    id
}

pub(crate) fn create_anonymous_namespace() -> i32 {
    let (id, next_id) = NAMESPACES.with(|table| {
        let mut table = table.borrow_mut();
        (table.create(&[]) as i32, table.next_id)
    });
    sync_next_namespace_id(next_id);
    id
}

fn namespaces(arena: *mut Arena) -> Dict {
    NAMESPACES.with(|table| {
        let table = table.borrow();
        let entries = table.entries();
        let mut pairs = Vec::with_capacity(entries.len());
        for (name_nul, id) in entries {
            if let Ok(cstr) = CStr::from_bytes_until_nul(name_nul) {
                pairs.push((cstr, integer(i64::from(*id))));
            }
        }
        arena_dict_from_pairs(arena, entries.len(), &pairs)
    })
}

pub(crate) fn describe(ns: i32, unknown: *const u8) -> *const u8 {
    NAMESPACES.with(|table| table.borrow().describe_ptr(ns).unwrap_or(unknown))
}

fn hl_name_or_id(id: i32, hl_name: bool) -> Object {
    if !hl_name {
        return integer(i64::from(id));
    }
    // SAFETY: Highlight name lookup runs on the main editor thread.
    unsafe { decoration_lifecycle::reovim_hl_group_name(id, true) }
}

pub(crate) fn virtual_to_array(
    vt: NativeVec<VirtChunk>,
    hl_name: bool,
    arena: *mut Arena,
) -> Array {
    let chunks = native_vec_slice(&vt);
    let mut out = Vec::with_capacity(chunks.len());
    let mut i = 0usize;
    while i < chunks.len() {
        let mut j = i;
        while j < chunks.len() && chunks[j].text.is_null() {
            j += 1;
        }
        let mut groups = Vec::with_capacity(if i < j { j - i + 1 } else { 0 });
        for c in &chunks[i..j] {
            if c.highlight >= 0 {
                groups.push(hl_name_or_id(c.highlight, hl_name));
            }
        }
        i = j;
        if i >= chunks.len() {
            break;
        }
        let chunk = chunks[i];
        let mut value = Vec::with_capacity(2);
        // SAFETY: `chunk.text` is a valid NUL-terminated C string from a live virt-text chunk.
        let text = unsafe { helpers::borrowed(chunk.text) };
        value.push(string_object(text));
        if !groups.is_empty() {
            if chunk.highlight >= 0 {
                groups.push(hl_name_or_id(chunk.highlight, hl_name));
            }
            value.push(array(arena_array_from_slice(arena, &groups)));
        } else if chunk.highlight >= 0 {
            value.push(hl_name_or_id(chunk.highlight, hl_name));
        }
        out.push(array(arena_array_from_slice(arena, &value)));
        i += 1;
    }
    arena_array_from_slice(arena, &out)
}

fn mark_to_array(mark: Pair, id: bool, details: bool, hl_name: bool, arena: *mut Arena) -> Array {
    let start = mark.start;
    let mut out = Vec::with_capacity(4);
    if id {
        out.push(integer(start.id as i64));
    }
    out.push(integer(start.pos.row as i64));
    out.push(integer(start.pos.col as i64));
    if details {
        let mut pairs = Vec::with_capacity(8);
        pairs.push((c"ns_id", integer(start.namespace as i64)));
        pairs.push((
            c"right_gravity",
            boolean(start.flags & marktree::RIGHT != 0),
        ));
        if start.flags & marktree::PAIRED != 0 {
            pairs.push((c"end_row", integer(mark.end.row as i64)));
            pairs.push((c"end_col", integer(mark.end.col as i64)));
            pairs.push((c"end_right_gravity", boolean(mark.end_right)));
        }
        if start.flags & MARK_FLAG_NO_UNDO != 0 {
            pairs.push((c"undo_restore", boolean(false)));
        }
        if start.flags & MARK_FLAG_INVALIDATE != 0 {
            pairs.push((c"invalidate", boolean(true)));
        }
        if start.flags & marktree::INVALID != 0 {
            pairs.push((c"invalid", boolean(true)));
        }
        let mut dict = arena_dict_from_pairs(arena, 36usize, &pairs);
        // SAFETY: `marktree::DecorData` and `InlineData` share identical `#[repr(C)]` layout;
        // `dict` has capacity 36 and `arena` is caller-owned on the main editor thread.
        unsafe {
            let decor = InlineDecoration {
                ext: start.flags & MARK_FLAG_EXT != 0,
                data: mem::transmute::<marktree::DecorData, InlineData>(start.decor),
            };
            decoration::reovim_decor_to_dict_legacy(&mut dict, decor, hl_name, arena.cast());
        }
        out.push(dictionary(dict));
    }
    arena_array_from_slice(arena, &out)
}

fn get_one(buf: i32, ns: i64, id: i64, opts: &GetOne, arena: *mut Arena, err: &mut Error) -> Array {
    let Some(b) = helpers::find_buffer_live(buf, err) else {
        return helpers::empty_array();
    };
    if !validate_namespace(ns, err) {
        return helpers::empty_array();
    }
    let mark = buf_extmark_from_id(b, ns as u32, id as u32);
    if mark.start.pos.row < 0 {
        return helpers::empty_array();
    }
    mark_to_array(mark, false, opts.details, opts.wants_hl_name(), arena)
}

fn get_index(
    b: LiveBuffer<'_>,
    ns: i64,
    obj: Object,
    row: &mut i32,
    col: &mut i32,
    err: &mut Error,
) -> bool {
    match decode_object(obj) {
        ApiValue::Integer(id) => {
            if id == 0 {
                *row = 0;
                *col = 0;
                return true;
            }
            if id == -1 {
                *row = crate::api::helpers::helpers_hf::max_line() as i32;
                *col = crate::api::helpers::helpers_hf::max_column() as i32;
                return true;
            }
            if id < 0 {
                helpers::set_invalid_num(err, c"mark id", id);
                return false;
            }
            let m = buf_extmark_from_id(b, ns as u32, id as u32);
            if m.start.pos.row < 0 {
                helpers::set_invalid_num(err, c"mark id (not found)", id);
                return false;
            }
            *row = m.start.pos.row;
            *col = m.start.pos.col;
            true
        }
        ApiValue::Array(p) => {
            let items = api_array_slice(&p);
            if items.len() != 2 {
                helpers::expect_cstr_bytes(err, c"mark position", b"2 Integer items", None);
                return false;
            }
            let (ApiValue::Integer(r), ApiValue::Integer(c)) =
                (decode_object(items[0]), decode_object(items[1]))
            else {
                helpers::expect_cstr_bytes(err, c"mark position", b"2 Integer items", None);
                return false;
            };
            *row = if r >= 0 {
                r as i32
            } else {
                crate::api::helpers::helpers_hf::max_line() as i32
            };
            *col = if c >= 0 {
                c as i32
            } else {
                crate::api::helpers::helpers_hf::max_column() as i32
            };
            true
        }
        _ => {
            helpers::expect_cstr_bytes(
                err,
                c"mark position",
                b"mark id Integer or 2-item Array",
                None,
            );
            false
        }
    }
}

fn get_many(
    buf: i32,
    ns: i64,
    start: Object,
    end: Object,
    opts: &GetMany,
    arena: *mut Arena,
    err: &mut Error,
) -> Array {
    let empty = helpers::empty_array();
    let Some(b) = helpers::find_buffer_live(buf, err) else {
        return empty;
    };
    if ns != -1 && !validate_namespace(ns, err) {
        return empty;
    }
    let hl_name = opts.wants_hl_name();
    let mut limit = if opts.present & MANY_LIMIT_BIT != 0 {
        opts.limit
    } else {
        -1
    };
    if limit == 0 {
        return empty;
    }
    if limit < 0 {
        limit = i64::MAX;
    }
    let mut filter = 1;
    if opts.present & MANY_FILTER_BIT != 0 {
        let filter_bytes = helpers::truncate_at_nul(api_str_bytes(&opts.filter));
        let Some(f) = parse_extmark_filter(filter_bytes) else {
            helpers::set_expected_bytes(
                err,
                b"type",
                b"sign, virt_text, virt_lines or highlight",
                Some(filter_bytes),
            );
            return empty;
        };
        filter = f;
    }
    let (mut lr, mut lc, mut ur, mut uc) = (0, 0, 0, 0);
    if !get_index(b, ns, start, &mut lr, &mut lc, err)
        || !get_index(b, ns, end, &mut ur, &mut uc, err)
    {
        return empty;
    }
    let rv_limit = limit as usize;
    let reverse = lr > ur || (lr == ur && lc > uc);
    let backwards = reverse && !opts.overlap && limit < i64::MAX;
    if reverse {
        if !backwards {
            limit = i64::MAX;
        }
        mem::swap(&mut lr, &mut ur);
        mem::swap(&mut lc, &mut uc);
    }
    let marks = buf_extmark_get(
        b,
        ns as u32,
        lr,
        lc,
        ur,
        uc,
        limit,
        filter,
        opts.overlap,
        backwards,
    );
    let to_entry = |mark: Pair| array(mark_to_array(mark, true, opts.details, hl_name, arena));
    let out: Vec<Object> = if reverse && !backwards {
        marks.iter().copied().rev().take(rv_limit).map(to_entry).collect()
    } else {
        marks.iter().copied().map(to_entry).collect()
    };
    arena_array_from_slice(arena, &out)
}

fn del(buf: i32, ns: i64, id: i64, err: &mut Error) -> bool {
    let Some(b) = helpers::find_buffer_live(buf, err) else {
        return false;
    };
    if !validate_namespace(ns, err) {
        return false;
    }
    // SAFETY: `b` is a live buffer on the main thread.
    unsafe { marks::extmark_del_id(b.as_ptr(), ns as u32, id as u32) }
}

pub(crate) fn clear(buf: i32, ns: i64, start: i64, mut end: i64, err: &mut Error) {
    let Some(b) = helpers::find_buffer_live(buf, err) else {
        return;
    };
    if start < 0 || start >= crate::api::helpers::helpers_hf::max_line() {
        helpers::set_out_of_range(err, c"line number");
        return;
    }
    if end < 0 || end > crate::api::helpers::helpers_hf::max_line() {
        end = crate::api::helpers::helpers_hf::max_line();
    }
    buf_extmark_clear(
        b,
        if ns < 0 { 0 } else { ns as u32 },
        start as i32,
        0,
        end as i32 - 1,
        crate::api::helpers::helpers_hf::max_column() as i32,
    );
}

fn provider(ns: i64, opts: &mut ProviderOptions, _err: &mut Error) {
    // SAFETY: Decoration provider registry access runs on the main thread and returns a non-null `Provider`.
    let p = unsafe {
        let p = decoration::reovim_get_decor_provider(ns as i32, true);
        assert!(!p.is_null());
        decoration::reovim_decor_provider_clear(p);
        &mut *p
    };
    crate::screen::reovim_redraw_all_later(40);
    let targets = [
        &mut p.start,
        &mut p.buffer,
        &mut p.window,
        &mut p.line,
        &mut p.range,
        &mut p.end,
        &mut p.highlight,
        &mut p.spell,
        &mut p.conceal,
    ];
    for (slot, target) in opts.refs.iter_mut().zip(targets) {
        if *slot != 0 && *slot != -2 {
            *target = *slot;
            *slot = -2;
        }
    }
    p.state = 1;
    p.hl_valid += 1;
    p.hl_cached = false;
}

/// Validated virt_text chunk waiting to be translated into a `NativeVec<VirtChunk>`.
#[derive(Clone, Copy)]
struct ParsedChunk {
    text: Option<String>,
    highlight: i32,
}

fn parse_chunks(chunks: Array, err: &mut Error) -> Option<Vec<ParsedChunk>> {
    let chunk_objs = api_array_slice(&chunks);
    let mut parsed = Vec::with_capacity(chunk_objs.len());
    for &obj in chunk_objs {
        let ApiValue::Array(chunk) = decode_object(obj) else {
            helpers::expect_cstr_kind(err, c"chunk", helpers::ApiObjectKind::Array, obj.kind);
            return None;
        };
        let chunk_items = api_array_slice(&chunk);
        let Some((&first, rest)) = chunk_items.split_first() else {
            helpers::set_error(err, 1, b"Invalid chunk: expected Array with 1 or 2 Strings");
            return None;
        };
        let ApiValue::String(s) = decode_object(first) else {
            helpers::set_error(err, 1, b"Invalid chunk: expected Array with 1 or 2 Strings");
            return None;
        };
        if rest.len() > 1 {
            helpers::set_error(err, 1, b"Invalid chunk: expected Array with 1 or 2 Strings");
            return None;
        }
        let mut id = -1;
        if let Some(&hl_obj) = rest.first() {
            if let ApiValue::Array(a) = decode_object(hl_obj) {
                let hl_items = api_array_slice(&a);
                for (j, &item) in hl_items.iter().enumerate() {
                    id = helpers::hl_id(item, b"virt_text highlight", err);
                    if err.kind != -1 {
                        return None;
                    }
                    if j + 1 < hl_items.len() {
                        parsed.push(ParsedChunk {
                            text: None,
                            highlight: id,
                        });
                    }
                }
            } else {
                id = helpers::hl_id(hl_obj, b"virt_text highlight", err);
                if err.kind != -1 {
                    return None;
                }
            }
        }
        parsed.push(ParsedChunk {
            text: Some(s),
            highlight: id,
        });
    }
    Some(parsed)
}

fn translate_api_str(s: String) -> *mut u8 {
    let src = if s.size > 0 && !s.data.is_null() {
        s.data
    } else {
        c"".as_ptr().cast()
    };
    // SAFETY: `src` is a valid NUL-terminated string pointer on the main editor thread.
    unsafe { crate::value::expression::text::reovim_transstr(src, false) }
}

fn materialize_virt_text(parsed: &[ParsedChunk], width: Option<&mut i32>) -> NativeVec<VirtChunk> {
    let mut chunks = Vec::with_capacity(parsed.len());
    let mut w = 0i32;
    for &c in parsed {
        match c.text {
            None => chunks.push(VirtChunk {
                text: ptr::null_mut(),
                highlight: c.highlight,
            }),
            Some(s) => {
                let text = translate_api_str(s);
                w = w.wrapping_add(text_width(text) as i32);
                chunks.push(VirtChunk {
                    text,
                    highlight: c.highlight,
                });
            }
        }
    }
    if let Some(out_w) = width {
        *out_w = w;
    }
    vec_into_native_vec(chunks)
}

pub(crate) fn parse_text(
    chunks: Array,
    err: &mut Error,
    width: Option<&mut i32>,
) -> NativeVec<VirtChunk> {
    let Some(parsed) = parse_chunks(chunks, err) else {
        return empty_native_vec();
    };
    materialize_virt_text(&parsed, width)
}

fn debug(buf: i32, keys: bool, dot: bool, err: &mut Error) -> String {
    let Some(b) = helpers::find_buffer_live(buf, err) else {
        return helpers::empty_string();
    };
    let tree = b.field_ptr(buf_fields::MARKTREE).cast::<marktree::Tree>();
    // SAFETY: `b` is a live buffer on the main thread and `tree` points to its `MarkTree`.
    unsafe { marktree::inspection::mt_inspect(tree, keys, dot) }
}

fn each_window(mut visit: impl FnMut(LiveWindow<'_>)) {
    let curtab = crate::value::window::host::curtab_live();
    for tab in crate::value::window::host::tabpages_live_iter() {
        let mut win = if curtab == Some(tab) {
            crate::value::window::host::firstwin_live()
        } else {
            tab.first_win()
        };
        while let Some(w) = win {
            visit(w);
            win = w.next();
        }
    }
}

use crate::cursor::viewport::reovim_changed_window_setting as changed_window;

fn notify_window_if_has_namespace(win: LiveWindow<'_>, ns: u32) {
    let Some(buf) = win.buffer() else {
        return;
    };
    // SAFETY: `buf` and `win` are live main-thread handles with initialized extmark namespace maps.
    unsafe {
        let map = field::<Map>(buf.as_ptr(), crate::extmark::NAMESPACE);
        if !maps::reovim_map_ref(map, ptr::addr_of!(ns).cast(), 4, 0, 4, ptr::null_mut()).is_null()
        {
            changed_window(win.as_ptr());
        }
    }
}

fn ns_set(ns: i64, opts: &NamespaceOptions, err: &mut Error) {
    if !validate_namespace(ns, err) {
        return;
    }
    let ns = ns as u32;
    let mut scoped = true;
    if opts.present & NS_WINS_BIT != 0 {
        let win_objs = api_array_slice(&opts.wins);
        scoped = !win_objs.is_empty();
        let mut windows = HashSet::with_capacity(win_objs.len());
        for &obj in win_objs {
            let id = match decode_object(obj) {
                ApiValue::Integer(id) | ApiValue::Window(id) => id as i32,
                _ => return,
            };
            let Some(win) = helpers::find_window_live(id, err) else {
                return;
            };
            windows.insert(win.as_ptr() as usize);
        }
        each_window(|win| {
            let wanted = windows.contains(&(win.as_ptr() as usize));
            let set = win.field_ptr(win_fields::NS_SET).cast::<Set>();
            let present = has(set, ns);
            if wanted && !present {
                insert(set, ns);
                notify_window_if_has_namespace(win, ns);
            } else if !wanted && present {
                delete(set, ns);
                notify_window_if_has_namespace(win, ns);
            }
        });
    }
    let localscope = namespace_localscope.get().cast::<crate::maps::Set>();
    let present = has(localscope, ns);
    if scoped && !present {
        insert(localscope, ns);
        each_window(|win| notify_window_if_has_namespace(win, ns));
    } else if !scoped && present {
        delete(localscope, ns);
        each_window(|win| notify_window_if_has_namespace(win, ns));
    }
}

fn ns_get(ns: i64, arena: *mut Arena, err: &mut Error) -> NamespaceOptions {
    let mut opts = NamespaceOptions {
        present: NS_WINS_BIT,
        wins: helpers::empty_array(),
    };
    if !validate_namespace(ns, err)
        || !has(
            namespace_localscope.get().cast::<crate::maps::Set>(),
            ns as u32,
        )
    {
        return opts;
    }
    let mut wins = Vec::new();
    each_window(|win| {
        if has(win.field_ptr(win_fields::NS_SET).cast::<Set>(), ns as u32) {
            wins.push(integer(win.handle() as i64));
        }
    });
    opts.wins = arena_array_from_slice(arena, &wins);
    opts
}

fn range(err: &mut Error, name: &CStr) -> bool {
    helpers::set_out_of_range(err, name);
    false
}

fn inline_highlight() -> decoration::InlineHighlight {
    decoration::InlineHighlight {
        flags: 0,
        priority: 0x1000,
        highlight: 0,
        conceal_char: 0,
    }
}

fn sign_highlight() -> decoration::SignHighlight {
    decoration::SignHighlight {
        flags: 0,
        priority: 0x1000,
        highlight: 0,
        text: [0; 2],
        sign_name: ptr::null_mut(),
        sign_add_id: 0,
        number_highlight: 0,
        line_highlight: 0,
        cursorline_highlight: 0,
        next: u32::MAX,
        url: ptr::null(),
    }
}

fn resolve_conceal_char(conceal: String) -> Option<u32> {
    if conceal.size == 0 || conceal.data.is_null() {
        return Some(0);
    }
    // SAFETY: Non-empty `ApiString` points to NUL-terminated text; grid and chartab globals are live.
    unsafe {
        let mut ch = 0;
        let sc = crate::grid::controller::api_schar(
            conceal.data,
            &mut ch,
            crate::decoration::Decorations.grids(),
        );
        if sc == 0 || !crate::unicode::reovim_isprint(ch, crate::value::expression::text::chartab())
        {
            None
        } else {
            Some(sc)
        }
    }
}

/// Materializes parsed `virt_text` and `virt_lines` chunks in Safe Rust, returning `Some`
/// only when the corresponding decoration is non-empty so callers never inspect `VirtData` unions.
fn materialize_virt_decorations(
    mut vt: decoration::VirtText,
    parsed_vt: Option<Vec<ParsedChunk>>,
    mut vl: decoration::VirtText,
    parsed_vl: Option<(Vec<Vec<ParsedChunk>>, i32)>,
) -> (Option<decoration::VirtText>, Option<decoration::VirtText>) {
    let active_vt = parsed_vt.and_then(|chunks| {
        if chunks.is_empty() {
            None
        } else {
            vt.data.text = materialize_virt_text(&chunks, Some(&mut vt.width));
            Some(vt)
        }
    });
    let active_vl = parsed_vl.and_then(|(lines, flags)| {
        if lines.is_empty() {
            None
        } else {
            let built: Vec<decoration::VirtLine> = lines
                .into_iter()
                .map(|line_chunks| decoration::VirtLine {
                    line: materialize_virt_text(&line_chunks, None),
                    flags,
                })
                .collect();
            vl.data.lines = vec_into_native_vec(built);
            Some(vl)
        }
    });
    (active_vt, active_vl)
}

/// Parsed extmark decoration options ready to be materialized for ephemeral or persistent marks.
struct ExtmarkDecorSpec {
    hl: decoration::InlineHighlight,
    has_hl: bool,
    extra_hl_ids: Vec<i32>,
    sign: decoration::SignHighlight,
    vt: decoration::VirtText,
    parsed_vt: Option<Vec<ParsedChunk>>,
    vl: decoration::VirtText,
    parsed_vl: Option<(Vec<Vec<ParsedChunk>>, i32)>,
    url_str: Option<String>,
}

impl ExtmarkDecorSpec {
    fn new() -> Self {
        let mut vt = empty_virt_text();
        vt.priority = 0x1000;
        let mut vl = vt;
        vl.flags = VL_FLAG_LINES;
        Self {
            hl: inline_highlight(),
            has_hl: false,
            extra_hl_ids: Vec::new(),
            sign: sign_highlight(),
            vt,
            parsed_vt: None,
            vl,
            parsed_vl: None,
            url_str: None,
        }
    }
}

fn commit_ephemeral_mark(
    state: *mut decoration::DecorState,
    ns: u32,
    id: u32,
    sub: u16,
    row: i32,
    col: i32,
    end_row: i32,
    end_col: i32,
    spec: ExtmarkDecorSpec,
) {
    let (active_vt, active_vl) =
        materialize_virt_decorations(spec.vt, spec.parsed_vt, spec.vl, spec.parsed_vl);
    // SAFETY: `state` is the active `DecorState` for the current buffer on the main thread;
    // any `vt`/`vl`/`url` allocations are transferred directly into `state`'s decoration pools.
    unsafe {
        if let Some(vt) = active_vt {
            let p = decoration_lifecycle::reovim_decor_put_vt(vt, ptr::null_mut());
            decoration::reovim_decor_range_add_virt(state, row, col, end_row, end_col, p, true);
        }
        if let Some(vl) = active_vl {
            let p = decoration_lifecycle::reovim_decor_put_vt(vl, ptr::null_mut());
            decoration::reovim_decor_range_add_virt(state, row, col, end_row, end_col, p, true);
        }
        if spec.has_hl {
            let mut sh = sign_from_inline(spec.hl);
            if let Some(u) = spec.url_str {
                sh.url = helpers::string_cstr(u);
            }
            decoration::reovim_decor_range_add_sh(
                state, row, col, end_row, end_col, &mut sh, true, ns, id, sub,
            );
        }
    }
}

fn commit_persistent_mark(
    b: LiveBuffer<'_>,
    ns: u32,
    mut id: u32,
    row: i32,
    col: i32,
    end_row: i32,
    end_col: i32,
    mut spec: ExtmarkDecorSpec,
    hl_eol: bool,
    right: bool,
    end_right: bool,
    undo_restore: bool,
    invalidate: bool,
    err: &mut Error,
) -> u32 {
    let (active_vt, active_vl) =
        materialize_virt_decorations(spec.vt, spec.parsed_vt, spec.vl, spec.parsed_vl);
    let mut decor_flags = 0u16;
    if let Some(ref vt) = active_vt
        && vt.position == VIRT_POS_INLINE
    {
        decor_flags |= DECOR_FLAG_VIRT_INLINE;
    }
    if active_vl.is_some() {
        decor_flags |= DECOR_FLAG_VIRT_LINES;
    }
    // SAFETY: Virtual text/lines and `url` allocation transfer ownership into `decor` on the main thread.
    let (allocated, url) = unsafe {
        let mut allocated = ptr::null_mut();
        if let Some(vt) = active_vt {
            allocated = decoration_lifecycle::reovim_decor_put_vt(vt, allocated);
        }
        if let Some(vl) = active_vl {
            allocated = decoration_lifecycle::reovim_decor_put_vt(vl, allocated);
        }
        let url = match spec.url_str {
            Some(u) => helpers::string_cstr(u),
            None => ptr::null_mut(),
        };
        (allocated, url)
    };

    let mut indexed = u32::MAX;
    if spec.sign.flags & SIGN_FLAG_HAS_SIGN != 0 {
        spec.sign.next = indexed;
        indexed = decor_put_sh(spec.sign);
        if spec.sign.text[0] != 0 {
            decor_flags |= DECOR_FLAG_SIGN_TEXT;
        }
        if spec.sign.number_highlight != 0
            || spec.sign.line_highlight != 0
            || spec.sign.cursorline_highlight != 0
        {
            decor_flags |= DECOR_FLAG_SIGN_HL;
        }
    }
    for &extra_id in spec.extra_hl_ids.iter().rev() {
        let mut sh = sign_highlight();
        sh.highlight = extra_id;
        sh.flags = if hl_eol { HL_FLAG_EOL } else { 0 };
        sh.next = indexed;
        indexed = decor_put_sh(sh);
        decor_flags |= DECOR_FLAG_HL;
    }
    if spec.hl.flags & HL_FLAG_CONCEAL_LINES != 0 {
        decor_flags |= DECOR_FLAG_CONCEAL_LINES;
    }
    let mut decor = InlineDecoration {
        ext: false,
        data: InlineData {
            highlight: inline_highlight(),
        },
    };
    if !allocated.is_null()
        || indexed != u32::MAX
        || !url.is_null()
        || crate::grid::controller::abi::reovim_grid_schar_high(spec.hl.conceal_char)
    {
        if spec.has_hl {
            let mut sh = sign_from_inline(spec.hl);
            sh.url = url;
            sh.next = indexed;
            indexed = decor_put_sh(sh);
        }
        decor.ext = true;
        decor.data.ext = decoration::ExtDecoration {
            sign_index: indexed,
            virtual_text: allocated,
        };
    } else {
        decor.data.highlight = spec.hl;
    }
    if spec.has_hl {
        decor_flags |= DECOR_FLAG_HL;
    }
    if !buf_extmark_set(
        b,
        ns,
        &mut id,
        row,
        col,
        end_row,
        end_col,
        decor,
        decor_flags,
        right,
        end_right,
        undo_restore,
        invalidate,
        err,
    ) {
        return 0;
    }
    id
}

fn parse_end_pos(
    o: &SetOptions,
    count_i64: i64,
    strict: bool,
    err: &mut Error,
) -> Option<(i32, i32)> {
    let mut line2 = -1;
    let has_end_line = o.has(set_bits::BIT_END_LINE);
    let has_end_row = o.has(set_bits::BIT_END_ROW);
    if has_end_line && has_end_row {
        helpers::set_error(err, 1, b"cannot use both 'end_row' and 'end_line'");
        return None;
    }
    if has_end_row || has_end_line {
        let val = if has_end_line { o.end_line } else { o.end_row };
        if val < 0 || (val > count_i64 && strict) {
            range(err, c"end_row");
            return None;
        }
        line2 = val as i32;
    }
    let mut col2 = -1;
    if o.has(set_bits::BIT_END_COL) {
        let v = o.end_col;
        let max_col = crate::api::helpers::helpers_hf::max_column();
        if v < -1 || v > max_col {
            range(err, c"end_col");
            return None;
        }
        col2 = if v == -1 { max_col as i32 } else { v as i32 };
    }
    Some((line2, col2))
}

fn parse_hl_group(
    hl_group: Object,
    hl: &mut decoration::InlineHighlight,
    extra_hl_ids: &mut Vec<i32>,
    err: &mut Error,
) -> bool {
    if let ApiValue::Array(arr) = decode_object(hl_group) {
        if let Some((&first, rest)) = api_array_slice(&arr).split_first() {
            hl.highlight = helpers::hl_id(first, b"hl_group item", err);
            if err.kind != -1 {
                return false;
            }
            for &item in rest {
                let extra_id = helpers::hl_id(item, b"hl_group item", err);
                if err.kind != -1 {
                    return false;
                }
                if extra_id > 0 {
                    extra_hl_ids.push(extra_id);
                }
            }
        }
    } else {
        hl.highlight = helpers::hl_id(hl_group, b"hl_group", err);
        if err.kind != -1 {
            return false;
        }
    }
    true
}

fn parse_virt_lines_array(
    virt_lines: Array,
    flags: i32,
    err: &mut Error,
) -> Option<(Vec<Vec<ParsedChunk>>, i32)> {
    let line_objs = api_array_slice(&virt_lines);
    let mut lines = Vec::with_capacity(line_objs.len());
    for &obj in line_objs {
        let ApiValue::Array(line_arr) = decode_object(obj) else {
            helpers::expect_cstr_kind(
                err,
                c"virt_text_line",
                helpers::ApiObjectKind::Array,
                obj.kind,
            );
            return None;
        };
        lines.push(parse_chunks(line_arr, err)?);
    }
    Some((lines, flags))
}

fn clamp_set_mark_coords(
    mut line: i64,
    mut col: i64,
    mut line2: i32,
    mut col2: i32,
    count: i32,
    strict: bool,
    ephemeral: bool,
    max_col: i32,
    mut line_len_at: impl FnMut(i32) -> i32,
) -> Result<(i32, i32, i32, i32), &'static CStr> {
    let count_i64 = i64::from(count);
    let mut len = 0;
    if line < 0 {
        return Err(c"line");
    }
    if line > count_i64 {
        if strict {
            return Err(c"line");
        }
        line = count_i64;
    } else if line < count_i64 {
        len = if ephemeral {
            max_col
        } else {
            line_len_at(line as i32)
        };
    }
    if col == -1 {
        col = i64::from(len);
    } else if col > i64::from(len) {
        if strict {
            return Err(c"col");
        }
        col = i64::from(len);
    } else if col < -1 {
        return Err(c"col");
    }
    if col2 >= 0 {
        if line2 >= 0 && line2 < count {
            len = if ephemeral {
                max_col
            } else {
                line_len_at(line2)
            };
        } else if line2 == count {
            len = 0;
        } else {
            line2 = line as i32;
        }
        if col2 > len {
            if strict {
                return Err(c"end_col");
            }
            col2 = len;
        }
    } else if line2 >= 0 {
        col2 = 0;
    }
    Ok((line as i32, col as i32, line2, col2))
}

fn set_mark(
    buf: i32,
    ns: i64,
    line: i64,
    col: i64,
    o: &SetOptions,
    err: &mut Error,
) -> i64 {
    let mut spec = ExtmarkDecorSpec::new();

    let result = (|| -> Result<u32, ()> {
        let Some(b) = helpers::find_buffer_live(buf, err) else {
            return Err(());
        };
        if !validate_namespace(ns, err) {
            return Err(());
        }
        let mut id = 0;
        if o.has(set_bits::BIT_ID) {
            if o.id <= 0 {
                helpers::expect_cstr_bytes(err, c"id", b"positive Integer", None);
                return Err(());
            }
            id = o.id as u32;
        }
        let strict = !o.has(set_bits::BIT_STRICT) || o.strict;
        let count = b.line_count();
        let Some((mut line2, mut col2)) = parse_end_pos(o, i64::from(count), strict, err) else {
            return Err(());
        };
        if o.has(set_bits::BIT_HL_GROUP) {
            if !parse_hl_group(o.hl_group, &mut spec.hl, &mut spec.extra_hl_ids, err) {
                return Err(());
            }
            spec.has_hl = spec.hl.highlight > 0;
        }
        spec.sign.highlight = o.sign_hl_group as i32;
        spec.sign.cursorline_highlight = o.cursorline_hl_group as i32;
        spec.sign.number_highlight = o.number_hl_group as i32;
        spec.sign.line_highlight = o.line_hl_group as i32;
        if spec.sign.highlight != 0
            || spec.sign.cursorline_highlight != 0
            || spec.sign.number_highlight != 0
            || spec.sign.line_highlight != 0
        {
            spec.sign.flags |= SIGN_FLAG_HAS_SIGN;
        }
        if o.has(set_bits::BIT_CONCEAL) {
            spec.hl.flags |= HL_FLAG_CONCEAL;
            spec.has_hl = true;
            if o.conceal.size > 0 {
                let Some(sc) = resolve_conceal_char(o.conceal) else {
                    helpers::set_error(err, 1, b"conceal char has to be printable");
                    return Err(());
                };
                spec.hl.conceal_char = sc;
            }
        }
        if o.has(set_bits::BIT_CONCEAL_LINES) {
            spec.hl.flags |= HL_FLAG_CONCEAL_LINES;
            spec.has_hl = true;
            let cl_bytes = api_str_bytes(&o.conceal_lines);
            if !cl_bytes.is_empty() && cl_bytes[0] != 0 {
                helpers::set_error(err, 1, b"conceal_lines has to be an empty string");
                return Err(());
            }
        }
        if o.has(set_bits::BIT_VIRT_TEXT) {
            spec.parsed_vt = Some(parse_chunks(o.virt_text, err).ok_or(())?);
        }
        if o.has(set_bits::BIT_VIRT_TEXT_POS) {
            let pos_bytes = helpers::truncate_at_nul(api_str_bytes(&o.virt_text_pos));
            let Some(pos) = parse_virt_text_pos(pos_bytes) else {
                helpers::invalid_cstr(err, c"virt_text_pos", Some(pos_bytes), 0, true);
                return Err(());
            };
            spec.vt.position = pos;
        }
        if o.has(set_bits::BIT_VIRT_TEXT_WIN_COL) {
            spec.vt.col = o.virt_text_win_col as i32;
            spec.vt.position = VIRT_POS_WIN_COL;
        }
        if o.hl_eol {
            spec.hl.flags |= HL_FLAG_EOL;
        }
        if o.virt_text_hide {
            spec.vt.flags |= VT_FLAG_HIDE;
        }
        if o.virt_text_repeat_linebreak {
            spec.vt.flags |= VT_FLAG_REPEAT_LINEBREAK;
        }
        if o.has(set_bits::BIT_HL_MODE) {
            let mode_bytes = helpers::truncate_at_nul(api_str_bytes(&o.hl_mode));
            let Some(mode) = parse_hl_mode(mode_bytes) else {
                helpers::invalid_cstr(err, c"hl_mode", Some(mode_bytes), 0, true);
                return Err(());
            };
            if mode == 3 && spec.vt.position == VIRT_POS_INLINE {
                helpers::set_error(
                    err,
                    1,
                    b"cannot use 'blend' hl_mode with inline virtual text",
                );
                return Err(());
            }
            spec.vt.hl_mode = mode;
        }
        let mut vl_flags = i32::from(o.virt_lines_leftcol);
        if o.has(set_bits::BIT_VIRT_LINES_OVERFLOW) {
            let overflow_bytes = helpers::truncate_at_nul(api_str_bytes(&o.virt_lines_overflow));
            let Some(extra) = parse_virt_lines_overflow(overflow_bytes) else {
                helpers::invalid_cstr(
                    err,
                    c"virt_lines_overflow",
                    Some(overflow_bytes),
                    0,
                    true,
                );
                return Err(());
            };
            vl_flags |= extra;
        }
        if o.has(set_bits::BIT_VIRT_LINES) {
            spec.parsed_vl = Some(parse_virt_lines_array(o.virt_lines, vl_flags, err).ok_or(())?);
        }
        if o.virt_lines_above {
            spec.vl.flags |= VL_FLAG_ABOVE;
        }
        if o.has(set_bits::BIT_PRIORITY) {
            if o.priority < 0 || o.priority > i64::from(u16::MAX) {
                range(err, c"priority");
                return Err(());
            }
            let prio = o.priority as u16;
            spec.hl.priority = prio;
            spec.sign.priority = prio;
            spec.vt.priority = prio;
            spec.vl.priority = prio;
        }
        if o.has(set_bits::BIT_SIGN_TEXT) {
            spec.sign.text[0] = 0;
            if !init_sign_text_cbytes(api_str_bytes(&o.sign_text), &mut spec.sign.text) {
                helpers::invalid_cstr(err, c"sign_text", Some(b""), 0, true);
                return Err(());
            }
            spec.sign.flags |= SIGN_FLAG_HAS_SIGN;
        }
        let right = !o.has(set_bits::BIT_RIGHT_GRAVITY) || o.right_gravity;
        if line2 == -1 && col2 == -1 && o.has(set_bits::BIT_END_RIGHT_GRAVITY) {
            helpers::set_error(
                err,
                1,
                b"cannot set end_right_gravity without end_row or end_col",
            );
            return Err(());
        }
        if o.has(set_bits::BIT_SPELL) {
            spec.hl.flags |= if o.spell {
                HL_FLAG_SPELL_ENABLE
            } else {
                HL_FLAG_SPELL_DISABLE
            };
            spec.has_hl = true;
        }
        if o.has(set_bits::BIT_URL) {
            spec.url_str = Some(o.url);
            spec.has_hl = true;
        }
        if o.ui_watched {
            spec.hl.flags |= HL_FLAG_UI_WATCHED;
            if spec.vt.position == VIRT_POS_OVERLAY {
                spec.hl.flags |= HL_FLAG_UI_WATCHED_OVERLAY;
            }
            spec.has_hl = true;
        }
        let max_col = crate::api::helpers::helpers_hf::max_column() as i32;
        let (r, c, resolved_line2, resolved_col2) = clamp_set_mark_coords(
            line,
            col,
            line2,
            col2,
            count,
            strict,
            o.ephemeral,
            max_col,
            |row| buf_line_len(b, count, row),
        )
        .map_err(|field| {
            range(err, field);
        })?;
        line2 = resolved_line2;
        col2 = resolved_col2;

        if o.ephemeral {
            let Some(state) = active_decor_state_for_buf(b) else {
                helpers::set_error(
                    err,
                    0,
                    b"cannot set emphemeral mark outside of a decoration provider",
                );
                return Err(());
            };
            if line2 == -1 {
                line2 = r;
                col2 = c;
            }
            let mut sub = 0;
            if o.has(set_bits::BIT__SUBPRIORITY) {
                if o._subpriority < 0 || o._subpriority > i64::from(u16::MAX) {
                    range(err, c"_subpriority");
                    return Err(());
                }
                sub = o._subpriority as u16;
            }
            commit_ephemeral_mark(state, ns as u32, id, sub, r, c, line2, col2, spec);
            Ok(id)
        } else {
            Ok(commit_persistent_mark(
                b,
                ns as u32,
                id,
                r,
                c,
                line2,
                col2,
                spec,
                o.hl_eol,
                right,
                o.end_right_gravity,
                !(!o.has(set_bits::BIT_UNDO_RESTORE) || o.undo_restore),
                o.invalidate,
                err,
            ))
        }
    })();

    match result {
        Ok(id) => {
            crate::screen::RenderPlan::end();
            i64::from(id)
        }
        Err(()) => 0,
    }
}

fn text_width(p: *const u8) -> usize {
    // SAFETY: `p` is a NUL-terminated translated string and width query runs on the main thread.
    unsafe {
        // Empty translated text has no cell or option-dependent width.
        if *p == 0 {
            return 0;
        }
        let g = &crate::grid::controller::GridCtl;
        let widths = crate::value::mbyte::retired::reovim_width_options();
        crate::unicode::reovim_string_cells(
            p,
            0,
            false,
            &widths,
            crate::options::host::unicode_property(),
            crate::grapheme::utf8proc_grapheme_break_stateful,
            *g.arabic() != 0 && *g.bidi() == 0,
        )
    }
}

// Retired `api/extmark.c`: the host table and the C entry points now live here.
// SAFETY: the table is immutable; its pointers name process-lifetime Native objects.
/// `reovim_api_extmark_host` from the retired `api/extmark.c`; every scalar is the
/// value of the original C initializer (checked by `tests/api_retired_buffer_verify.py`).
macro_rules! entry {
    ($c:literal,$name:ident,safe,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `api/extmark.c`.
        pub unsafe extern "C" fn $name($($arg:$ty),*) -> $ret {
            $body
        }
    };
    ($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `api/extmark.c`.
        pub unsafe extern "C" fn $name($($arg:$ty),*) -> $ret {
            // SAFETY: C API caller satisfies Neovim's `api/extmark.c` entry-point contract.
            unsafe { $body }
        }
    };
}
macro_rules! entry_export {
    ($c:literal,$name:ident,safe,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `api/extmark.c`.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg:$ty),*) -> $ret {
            $body
        }
    };
}
entry!("api_extmark_free_all_mem",entry_api_extmark_free_all_mem,safe,()->(),free_all());
entry_export!("nvim_create_namespace",entry_nvim_create_namespace,safe,(name:String)->i64,create_namespace(name));
entry!("nvim_get_namespaces",entry_nvim_get_namespaces,safe,(arena:*mut Arena)->Dict,namespaces(arena));
/// # Safety
/// Retains the C entry point of the retired `api/extmark.c`.
pub unsafe extern "C" fn entry_describe_ns(ns: i32, unknown: *const u8) -> *const u8 {
    describe(ns, unknown)
}
/// # Safety
/// Retains the C entry point of the retired `api/extmark.c`.
pub unsafe extern "C" fn entry_ns_initialized(ns: u32) -> bool {
    valid(ns)
}
entry!("virt_text_to_array",entry_virt_text_to_array,safe,(vt:NativeVec<VirtChunk>,hl_name:bool,arena:*mut Arena)->Array,virtual_to_array(vt,hl_name,arena));
entry!("nvim_buf_get_extmark_by_id",entry_nvim_buf_get_extmark_by_id,(buf:i32,ns:i64,id:i64,opts:*const GetOne,arena:*mut Arena,err:*mut Error)->Array,get_one(buf,ns,id,&*opts,arena,&mut *err));
entry!("nvim_buf_get_extmarks",entry_nvim_buf_get_extmarks,(buf:i32,ns:i64,start:Object,end:Object,opts:*const GetMany,arena:*mut Arena,err:*mut Error)->Array,get_many(buf,ns,start,end,&*opts,arena,&mut *err));
entry!("nvim_buf_set_extmark",entry_nvim_buf_set_extmark,(buf:i32,ns:i64,line:i64,col:i64,opts:*mut SetOptions,err:*mut Error)->i64,set_mark(buf,ns,line,col,&*opts,&mut *err));
entry!("nvim_buf_del_extmark",entry_nvim_buf_del_extmark,(buf:i32,ns:i64,id:i64,err:*mut Error)->bool,del(buf,ns,id,&mut *err));
entry!("nvim_buf_clear_namespace",entry_nvim_buf_clear_namespace,(buf:i32,ns:i64,start:i64,end:i64,err:*mut Error)->(),clear(buf,ns,start,end,&mut *err));
entry!("nvim_set_decoration_provider",entry_nvim_set_decoration_provider,(ns:i64,opts:*mut ProviderOptions,err:*mut Error)->(),provider(ns,&mut *opts,&mut *err));
entry!("parse_virt_text",entry_parse_virt_text,(chunks:Array,err:*mut Error,width:*mut i32)->NativeVec<VirtChunk>,parse_text(chunks,&mut *err,width.as_mut()));
entry!("nvim__buf_debug_extmarks",entry_nvim_buf_debug_extmarks,(buf:i32,keys:bool,dot:bool,err:*mut Error)->String,debug(buf,keys,dot,&mut *err));
entry!("nvim__ns_set",entry_nvim_ns_set,(ns:i64,opts:*const NamespaceOptions,err:*mut Error)->(),ns_set(ns,&*opts,&mut *err));
entry!("nvim__ns_get",entry_nvim_ns_get,(ns:i64,arena:*mut Arena,err:*mut Error)->NamespaceOptions,ns_get(ns,arena,&mut *err));

fn resolve_diag_location_coords(
    items: &[(i32, i32, Option<i32>, Option<i32>)],
    count: i32,
    mut line_len_at: impl FnMut(i32) -> i32,
) -> Option<Vec<(i32, i32, i32, i32)>> {
    let last_row = count - 1;
    let mut resolved = Vec::with_capacity(items.len());
    for &(lnum, col_in, end_lnum_in, end_col_in) in items {
        let row = lnum.clamp(0, last_row);
        let row_len = line_len_at(row);
        let col = col_in.min(row_len - 1).max(0);

        let mut end_row = end_lnum_in.unwrap_or(row).clamp(0, last_row);
        let end_row_len = if end_row == row {
            row_len
        } else {
            line_len_at(end_row)
        };
        let mut end_col = end_col_in.unwrap_or(col).min(end_row_len).max(0);

        if end_row == row {
            if end_col == col {
                end_col = (end_col + 1).min(end_row_len);
            }
        } else if end_col == 0 {
            end_row -= 1;
            if end_row < 0 {
                return None;
            }
            end_col = line_len_at(end_row);
        }

        if end_row < row || (end_row == row && end_col < col) {
            return None;
        }
        resolved.push((row, col, end_row, end_col));
    }
    Some(resolved)
}

/// Bulk-sets diagnostic location extmarks (`invalidate = true`, default gravity) for `buf`/`ns`.
///
/// Mirrors `vim.diagnostic.set()`'s clamping and multiline `end_col == 0` adjustment logic while
/// querying line lengths directly from memline instead of materializing all lines in Lua.
/// Returns `false` (leaving no API error leaked) if any coordinate or buffer state requires the
/// Lua fallback path.
///
/// Must be called on the main editor thread with live Neovim state.
pub fn set_diag_location_extmarks(
    buf: i32,
    ns: i64,
    items: &[(i32, i32, Option<i32>, Option<i32>)],
    out_ids: &mut Vec<u32>,
) -> bool {
    let Some(b) = resolve_live_buf_and_ns(buf, ns) else {
        return false;
    };
    let count = b.line_count();
    if count <= 0 {
        return false;
    }
    // Pass 1: resolve and validate all coordinates before mutating the marktree or ID counter.
    let Some(resolved) =
        resolve_diag_location_coords(items, count, |row| buf_line_len(b, count, row))
    else {
        return false;
    };

    // Pass 2: insert all validated extmarks.
    let decor = InlineDecoration {
        ext: false,
        data: InlineData {
            highlight: inline_highlight(),
        },
    };
    let mut err = OwnedError::new();
    out_ids.clear();
    out_ids.reserve(resolved.len());
    for (row, col, end_row, end_col) in resolved {
        let mut id = 0u32;
        if !buf_extmark_set(
            b,
            ns as u32,
            &mut id,
            row,
            col,
            end_row,
            end_col,
            decor,
            0,
            true,
            false,
            false,
            true,
            err.as_mut(),
        ) {
            return false;
        }
        out_ids.push(id);
    }
    true
}

/// Position encoding used by LSP diagnostic and semantic token protocols.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum OffsetEncoding {
    Utf8,
    Utf16,
    Utf32,
}

#[inline]
fn utf8_char_step(lead: u8, enc: OffsetEncoding) -> (usize, usize) {
    if lead < 0x80 {
        return (1, 1);
    }
    let ch_len = if lead < 0xE0 {
        2
    } else if lead < 0xF0 {
        3
    } else if lead < 0xF8 {
        4
    } else {
        1
    };
    let units = if matches!(enc, OffsetEncoding::Utf16) && ch_len == 4 {
        2
    } else {
        1
    };
    (ch_len, units)
}

fn str_utfindex(line: &[u8], enc: OffsetEncoding) -> usize {
    match enc {
        OffsetEncoding::Utf8 => line.len(),
        OffsetEncoding::Utf16 | OffsetEncoding::Utf32 => {
            let mut i = 0usize;
            let mut units = 0usize;
            let len = line.len();
            while i < len {
                let (ch_len, step_units) = utf8_char_step(line[i], enc);
                i = (i + ch_len).min(len);
                units += step_units;
            }
            units
        }
    }
}

fn str_byteindex(line: &[u8], enc: OffsetEncoding, target: i32) -> usize {
    if target < 0 {
        return line.len();
    }
    if target == 0 {
        return 0;
    }
    let target = target as usize;
    match enc {
        OffsetEncoding::Utf8 => target.min(line.len()),
        OffsetEncoding::Utf16 | OffsetEncoding::Utf32 => {
            let mut byte_idx = 0usize;
            let mut units = 0usize;
            let len = line.len();
            while byte_idx < len && units < target {
                let (ch_len, step_units) = utf8_char_step(line[byte_idx], enc);
                byte_idx = (byte_idx + ch_len).min(len);
                units += step_units;
            }
            byte_idx
        }
    }
}

/// Live resolved position of a diagnostic location extmark.
#[derive(Clone, Copy)]
pub struct LiveDiagPos {
    pub lnum: i32,
    pub col: i32,
    pub end_lnum: i32,
    pub end_col: i32,
    pub collapsed: bool,
}

/// Resolves live `(lnum, col, end_lnum, end_col)` for diagnostic location extmarks in
/// `location_ns`; invalidated marks report their collapsed position.
///
/// For any entry with `id == 0` or whose extmark is missing, pushes `None` so callers keep the
/// stored diagnostic coordinates with `valid = true`.
///
/// Must be called on the main editor thread with live Neovim state.
pub fn resolve_diag_location_extmarks(
    buf: i32,
    location_ns: i64,
    extmark_ids: &[u32],
    out: &mut Vec<Option<LiveDiagPos>>,
) -> bool {
    let Some(b) = resolve_live_buf_and_ns(buf, location_ns) else {
        return false;
    };
    out.clear();
    out.reserve(extmark_ids.len());
    let ns_u32 = location_ns as u32;
    for &id in extmark_ids {
        if id == 0 {
            out.push(None);
            continue;
        }
        let mark = buf_extmark_from_id(b, ns_u32, id);
        if mark.start.pos.row < 0 {
            out.push(None);
            continue;
        }
        let collapsed = mark.start.flags & marktree::INVALID != 0;
        let row = mark.start.pos.row;
        let col = mark.start.pos.col;
        let (end_row, end_col) = if mark.start.flags & marktree::PAIRED != 0 {
            (mark.end.row, mark.end.col)
        } else {
            (row, col)
        };
        out.push(Some(LiveDiagPos {
            lnum: row,
            col,
            end_lnum: end_row,
            end_col,
            collapsed,
        }));
    }
    true
}

/// Returns the line count of `buf` if it exists and is loaded, or `None` otherwise.
///
/// Must be called on the main editor thread with live Neovim state.
pub fn buf_loaded_line_count(buf: i32) -> Option<i32> {
    let b = resolve_live_buf(buf)?;
    b.is_loaded().then(|| b.line_count())
}

/// Converts LSP `(start_line, start_char, end_line, end_char)` ranges into byte columns
/// `(start_col, end_col)` directly from memline for a loaded buffer.
///
/// Returns `false` if the buffer does not exist or is not loaded.
///
/// Must be called on the main editor thread with live Neovim state.
pub fn resolve_lsp_ranges(
    buf: i32,
    encoding: OffsetEncoding,
    ranges: &[(i32, i32, i32, i32)],
    out_cols: &mut Vec<(i32, i32)>,
) -> bool {
    let Some(b) = resolve_live_buf(buf) else {
        return false;
    };
    if !b.is_loaded() {
        return false;
    }
    let count = b.line_count();
    out_cols.clear();
    out_cols.reserve(ranges.len());

    for &(start_line, start_char, end_line, end_char) in ranges {
        let cols = if end_line == start_line {
            with_buf_line_bytes(b, count, start_line, |bytes| {
                (
                    str_byteindex(bytes, encoding, start_char) as i32,
                    str_byteindex(bytes, encoding, end_char) as i32,
                )
            })
        } else {
            let start_col = with_buf_line_bytes(b, count, start_line, |bytes| {
                str_byteindex(bytes, encoding, start_char) as i32
            });
            let end_col = with_buf_line_bytes(b, count, end_line, |bytes| {
                str_byteindex(bytes, encoding, end_char) as i32
            });
            (start_col, end_col)
        };
        out_cols.push(cols);
    }
    true
}

fn resolve_hl_group_name(name: &str, err: &mut Error) -> Option<i32> {
    let obj = string_object(String {
        data: name.as_ptr().cast_mut(),
        size: name.len(),
    });
    let id = helpers::hl_id(obj, b"hl_group", err);
    if err.kind != -1 {
        helpers::clear_error_ref(err);
        return None;
    }
    Some(id)
}

fn resolve_cached_lsp_hl(
    cache: &mut [i32],
    idx: usize,
    name_buf: &mut std::string::String,
    build_name: impl FnOnce(&mut std::string::String),
    err: &mut Error,
) -> Option<i32> {
    let cached = cache[idx];
    if cached >= 0 {
        return Some(cached);
    }
    name_buf.clear();
    build_name(name_buf);
    let resolved = resolve_hl_group_name(name_buf, err)?;
    cache[idx] = resolved;
    Some(resolved)
}

fn set_inline_hl_extmark(
    b: LiveBuffer<'_>,
    ns: u32,
    row: i32,
    col: i32,
    end_row: i32,
    end_col: i32,
    hl_id: i32,
    priority: u16,
    decor_flags: u16,
    err: &mut Error,
) -> bool {
    let mut hl = inline_highlight();
    hl.highlight = hl_id;
    hl.priority = priority;
    let decor = InlineDecoration {
        ext: false,
        data: InlineData { highlight: hl },
    };
    let mut id = 0u32;
    if !buf_extmark_set(
        b,
        ns,
        &mut id,
        row,
        col,
        end_row,
        end_col,
        decor,
        decor_flags,
        true,
        false,
        false,
        false,
        err,
    ) {
        helpers::clear_error_ref(err);
        return false;
    }
    true
}

fn clamp_semantic_token_coords(
    line: i32,
    start_col: i32,
    end_line: i32,
    end_col: i32,
    count: i32,
    mut line_len_at: impl FnMut(i32) -> i32,
) -> Option<(i32, i32, i32, i32)> {
    if line < 0 || start_col < 0 || end_line < 0 || end_col < 0 {
        return None;
    }
    let row = line.min(count);
    let row_len = if row < count { line_len_at(row) } else { 0 };
    let col = start_col.min(row_len);
    let mut erow = end_line.min(count);
    let erow_len = if erow < count {
        if erow == row {
            row_len
        } else {
            line_len_at(erow)
        }
    } else {
        0
    };
    let mut ecol = end_col.min(erow_len);
    if erow < row || (erow == row && ecol < col) {
        erow = row;
        ecol = col;
    }
    Some((row, col, erow, ecol))
}

/// Decodes LSP delta-encoded semantic tokens and applies all highlight extmarks directly
/// in Rust in one pass (mirroring `vim.lsp.semantic_tokens` when no `LspTokenUpdate`
/// autocmd is active and `nvim_buf_set_extmark` is unpatched).
///
/// Returns `false` if any argument or buffer state requires the Lua fallback path.
///
/// Must be called on the main editor thread with live Neovim state.
pub fn apply_semantic_tokens_batch(
    buf: i32,
    ns: i64,
    data: &[i32],
    token_types: &[&str],
    token_modifiers: &[&str],
    encoding: OffsetEncoding,
    ft: &str,
    base_priority: u16,
    eol_offset: i32,
    topline: i32,
    botline: i32,
    is_line_marked: Option<&dyn Fn(i32) -> bool>,
) -> bool {
    let Some(b) = resolve_live_buf_and_ns(buf, ns) else {
        return false;
    };
    if !b.is_loaded() {
        return false;
    }
    let count = b.line_count();
    if count <= 0 {
        return false;
    }
    let mut err = OwnedError::new();
    let num_types = token_types.len();
    let num_mods = token_modifiers.len();

    // Lazy hl_id caches (-1 = unresolved).
    let mut type_hl_ids = vec![-1i32; num_types];
    let mut mod_hl_ids = vec![-1i32; num_mods];
    let mut typemod_hl_ids = vec![-1i32; num_types.saturating_mul(num_mods)];
    let mut name_buf = std::string::String::with_capacity(64);

    let mut line: i32 = 0;
    let mut has_line = false;
    let mut start_char: i32 = 0;
    let mut i = 0usize;

    while i + 4 < data.len() {
        let delta_line = data[i];
        let delta_start = data[i + 1];
        let length = data[i + 2];
        let type_idx_raw = data[i + 3];
        let mod_mask = data[i + 4] as u32;
        i += 5;

        line = if has_line {
            line.saturating_add(delta_line)
        } else {
            has_line = true;
            delta_line
        };
        start_char = if delta_line == 0 {
            start_char.saturating_add(delta_start)
        } else {
            delta_start
        };

        if line > botline {
            break;
        }
        if type_idx_raw < 0 || (type_idx_raw as usize) >= num_types {
            continue;
        }
        let type_idx = type_idx_raw as usize;

        let mut end_char = start_char.saturating_add(length);
        let mut end_line = line;
        let (start_col, first_utf_len, same_line_end_col) =
            with_buf_line_bytes(b, count, line, |buf_line| {
                let sc = str_byteindex(buf_line, encoding, start_char) as i32;
                let utf_len = str_utfindex(buf_line, encoding) as i32;
                let new_end = end_char - utf_len - eol_offset;
                let same_ec = if new_end <= 0 || line >= count - 1 {
                    Some(str_byteindex(buf_line, encoding, end_char) as i32)
                } else {
                    None
                };
                (sc, utf_len, same_ec)
            });

        let mut new_end_char = end_char - first_utf_len - eol_offset;
        while new_end_char > 0 && end_line < count - 1 {
            end_char = new_end_char;
            end_line += 1;
            let utf_len = with_buf_line_bytes(b, count, end_line, |line_bytes| {
                str_utfindex(line_bytes, encoding) as i32
            });
            new_end_char -= utf_len + eol_offset;
        }
        if end_line < topline {
            continue;
        }
        if end_line > line
            && let Some(is_marked) = is_line_marked
            && (line..=end_line).any(is_marked)
        {
            continue;
        }
        let end_col = if end_line == line {
            same_line_end_col.unwrap_or_else(|| {
                with_buf_line_bytes(b, count, end_line, |bytes| {
                    str_byteindex(bytes, encoding, end_char) as i32
                })
            })
        } else {
            with_buf_line_bytes(b, count, end_line, |bytes| {
                str_byteindex(bytes, encoding, end_char) as i32
            })
        };

        let Some((row, col, erow, ecol)) =
            clamp_semantic_token_coords(line, start_col, end_line, end_col, count, |r| {
                buf_line_len(b, count, r)
            })
        else {
            return false;
        };

        let place_hl = |hl_id: i32, priority: u16, err: &mut Error| -> bool {
            let decor_flags = if hl_id > 0 { DECOR_FLAG_HL } else { 0 };
            set_inline_hl_extmark(
                b,
                ns as u32,
                row,
                col,
                erow,
                ecol,
                hl_id,
                priority,
                decor_flags,
                err,
            )
        };

        let Some(type_hl) = resolve_cached_lsp_hl(
            &mut type_hl_ids,
            type_idx,
            &mut name_buf,
            |buf| {
                buf.push_str("@lsp.type.");
                buf.push_str(token_types[type_idx]);
                buf.push('.');
                buf.push_str(ft);
            },
            err.as_mut(),
        ) else {
            return false;
        };
        if !place_hl(type_hl, base_priority, err.as_mut()) {
            return false;
        }

        let mut mask = mod_mask;
        while mask != 0 {
            let bit_idx = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            if bit_idx >= num_mods {
                return false;
            }
            let Some(mod_hl) = resolve_cached_lsp_hl(
                &mut mod_hl_ids,
                bit_idx,
                &mut name_buf,
                |buf| {
                    buf.push_str("@lsp.mod.");
                    buf.push_str(token_modifiers[bit_idx]);
                    buf.push('.');
                    buf.push_str(ft);
                },
                err.as_mut(),
            ) else {
                return false;
            };
            if !place_hl(mod_hl, base_priority.saturating_add(1), err.as_mut()) {
                return false;
            }

            let tm_idx = type_idx * num_mods + bit_idx;
            let Some(tm_hl) = resolve_cached_lsp_hl(
                &mut typemod_hl_ids,
                tm_idx,
                &mut name_buf,
                |buf| {
                    buf.push_str("@lsp.typemod.");
                    buf.push_str(token_types[type_idx]);
                    buf.push('.');
                    buf.push_str(token_modifiers[bit_idx]);
                    buf.push('.');
                    buf.push_str(ft);
                },
                err.as_mut(),
            ) else {
                return false;
            };
            if !place_hl(tm_hl, base_priority.saturating_add(2), err.as_mut()) {
                return false;
            }
        }
    }
    true
}

/// Validates that `decor_state` has an active decoration provider window matching `buf`
/// and that `ns` is initialized, returning `(buf_ptr, line_count)` for ephemeral highlight insertion.
///
/// # Safety
/// Must be called on the main editor thread with live Neovim state.
pub unsafe fn ephemeral_decor_context(buf: i32, ns: i64) -> Option<(*mut c_void, i32)> {
    let b = resolve_live_buf_and_ns(buf, ns)?;
    active_decor_state_for_buf(b)?;
    Some((b.as_ptr(), b.line_count()))
}

/// Inserts a single ephemeral tree-sitter highlight/spell range directly into `decor_state`.
///
/// # Safety
/// Must be called on the main editor thread while `ephemeral_decor_context` holds for the
/// current decoration provider callback.
pub unsafe fn add_ephemeral_ts_highlight(
    ns: u32,
    start_row: i32,
    start_col: i32,
    end_row: i32,
    end_col: i32,
    hl_id: i32,
    priority: u16,
    spell: i8,
    subpriority: u16,
) {
    let mut hl = inline_highlight();
    hl.highlight = hl_id;
    hl.priority = priority;
    if spell > 0 {
        hl.flags |= HL_FLAG_SPELL_ENABLE;
    } else if spell < 0 {
        hl.flags |= HL_FLAG_SPELL_DISABLE;
    }
    if hl.highlight <= 0 && spell == 0 {
        return;
    }
    let state = crate::startup::globals_retired::decor_state
        .get()
        .cast::<decoration::DecorState>();
    let mut sh = sign_from_inline(hl);
    // SAFETY: Caller holds an active decoration provider context on the main editor thread;
    // `decor_state` is live for this callback.
    unsafe {
        decoration::reovim_decor_range_add_sh(
            state,
            start_row,
            start_col,
            end_row,
            end_col,
            &mut sh,
            true,
            ns,
            0,
            subpriority,
        );
    }
}

/// Compact diagnostic descriptor passed from `DIAG_STORE` to `apply_diag_show_batch`.
#[derive(Clone, Copy)]
pub struct DiagShowItem {
    pub lnum: i32,
    pub col: i32,
    pub end_lnum: i32,
    pub end_col: i32,
    pub severity: i32,
    /// Bit 0 = deprecated, Bit 1 = unnecessary.
    pub tags: u8,
    /// True for a collapsed zero-width range resolved from an invalidated live extmark.
    pub allow_empty_ul: bool,
}

/// Underline handler configuration for `apply_diag_show_batch`.
pub struct DiagUnderlineSpec {
    pub ns: i64,
    pub sev_mask: u8,
    pub hl_ids: [i32; 5],
    pub deprecated_hl_id: i32,
    pub unnecessary_hl_id: i32,
    pub priorities: [u16; 5],
}

/// Signs handler configuration for `apply_diag_show_batch`.
pub struct DiagSignSpec {
    pub ns: i64,
    pub sev_mask: u8,
    pub priorities: [u16; 5],
    /// NUL-terminated UTF-8 sign text per severity (index 1..=4).
    pub texts: [Vec<u8>; 5],
    pub sign_hl_ids: [i32; 5],
    pub num_hl_ids: [i32; 5],
    pub line_hl_ids: [i32; 5],
}

/// Resolve a highlight group name to its Neovim highlight ID on the main editor thread.
///
/// Must be called on the main editor thread with live Neovim state.
pub fn resolve_hl_group_by_name(name: &str) -> Option<i32> {
    let mut err = OwnedError::new();
    resolve_hl_group_name(name, err.as_mut())
}

/// Clear extmarks in namespace `ns` for inclusive 0-based line range `[start_row, end_row]`
/// (pass `end_row < 0` to clear through the end of the buffer).
///
/// Must be called on the main editor thread with live Neovim state.
pub fn clear_diag_ns_range(buf: i32, ns: i64, start_row: i32, end_row: i32) -> bool {
    let Some(b) = resolve_live_buf_and_ns(buf, ns) else {
        return false;
    };
    let max_l = crate::api::helpers::helpers_hf::max_line() as i32;
    let max_c = crate::api::helpers::helpers_hf::max_column() as i32;
    let lo = start_row.max(0);
    let hi = if end_row < 0 || end_row >= max_l {
        max_l - 1
    } else {
        end_row
    };
    if hi < lo {
        return true;
    }
    buf_extmark_clear(b, ns as u32, lo, 0, hi, max_c);
    true
}

fn validate_underline_bounds(
    line_bytes: &[u8],
    col: i32,
    end_col: i32,
    allow_empty_ul: bool,
) -> bool {
    if line_bytes.is_empty() {
        return false;
    }
    let line_len = line_bytes.len() as i32;
    let start_col = col.max(0).min(line_len - 1);
    let end_col = end_col.max(0);
    if start_col < 0
        || end_col < start_col
        || (end_col == start_col && !allow_empty_ul)
        || end_col > line_len
    {
        return false;
    }
    line_bytes[start_col as usize] < 128
        && (end_col == line_len || line_bytes[end_col as usize] < 128)
}

/// Batch-apply diagnostic `underline` and/or `signs` extmarks directly into `marktree`.
///
/// Returns `false` if the buffer/namespace is invalid or if any underline entry requires
/// `vim.hl.range` fallback (multi-line, empty line, or non-ASCII boundary), leaving the
/// caller free to fall back to Lua with 100% parity.
///
/// Must be called on the main editor thread with live Neovim state.
pub fn apply_diag_show_batch(
    buf: i32,
    items: &[DiagShowItem],
    ul: Option<&DiagUnderlineSpec>,
    signs: Option<&DiagSignSpec>,
) -> bool {
    if items.is_empty() || (ul.is_none() && signs.is_none()) {
        return true;
    }
    let mut err = OwnedError::new();
    let Some(b) = helpers::find_buffer_live(buf, err.as_mut()) else {
        return false;
    };
    if let Some(u) = ul
        && !validate_namespace(u.ns, err.as_mut())
    {
        return false;
    }
    if let Some(s) = signs
        && !validate_namespace(s.ns, err.as_mut())
    {
        return false;
    }
    let count = b.line_count();
    if count <= 0 {
        return false;
    }
    let last_row = count - 1;

    // Pre-initialize per-severity DecorSignHighlight templates once for the batch.
    let mut sign_templates: [Option<crate::decoration::SignHighlight>; 5] =
        [None, None, None, None, None];
    if let Some(sc) = signs {
        for sev in 1..=4usize {
            if sc.sev_mask & (1u8 << sev) == 0 {
                continue;
            }
            let mut sh = sign_highlight();
            sh.priority = sc.priorities[sev];
            sh.highlight = sc.sign_hl_ids[sev];
            sh.number_highlight = sc.num_hl_ids[sev];
            sh.line_highlight = sc.line_hl_ids[sev];
            sh.text[0] = 0;
            let txt = &sc.texts[sev];
            if txt.len() > 1 && txt[0] != 0 {
                if !init_sign_text_cbytes(txt, &mut sh.text) {
                    return false;
                }
                sh.flags |= SIGN_FLAG_HAS_SIGN;
            }
            if sh.text[0] != 0 || sh.number_highlight != 0 || sh.line_highlight != 0 {
                sh.flags |= SIGN_FLAG_HAS_SIGN;
                sign_templates[sev] = Some(sh);
            }
        }
    }

    // v0.4.1 #20 + v0.5.0 #25: Custom severities outside 1..=4 (e.g. 0 or 5) still receive
    // default 'U' signs and `_tags` underlines (DiagnosticDeprecated / DiagnosticUnnecessary)
    // in Lua; fall back to Lua so they are never silently dropped.
    if (signs.is_some() && items.iter().any(|item| !(1..=4).contains(&item.severity)))
        || (ul.is_some()
            && items
                .iter()
                .any(|item| !(1..=4).contains(&item.severity) && item.tags != 0))
    {
        return false;
    }

    // Pre-validate underline entries so a fallback never leaves partial extmarks.
    if let Some(uc) = ul {
        for item in items {
            let sev = item.severity;
            if !(1..=4).contains(&sev) || (uc.sev_mask & (1u8 << sev)) == 0 {
                continue;
            }
            let lnum = item.lnum.clamp(0, last_row);
            let end_lnum = item.end_lnum.clamp(0, last_row);
            if lnum != end_lnum {
                return false;
            }
            let valid_bounds = with_buf_line_bytes(b, count, lnum, |line_bytes| {
                validate_underline_bounds(line_bytes, item.col, item.end_col, item.allow_empty_ul)
            });
            if !valid_bounds {
                return false;
            }
        }
    }

    // Apply all extmarks in one pass.
    for item in items {
        let sev = item.severity;
        if !(1..=4).contains(&sev) {
            continue;
        }
        let sev_idx = sev as usize;
        let bit = 1u8 << sev_idx;
        let lnum = item.lnum.clamp(0, last_row);

        if let Some(uc) = ul
            && (uc.sev_mask & bit) != 0
        {
            let line_len = buf_line_len(b, count, lnum);
            let start_col = item.col.max(0).min(line_len - 1);
            let end_col = item.end_col.max(0);
            let prio = uc.priorities[sev_idx];
            let mut place_ul = |hl_id: i32| -> bool {
                hl_id <= 0
                    || set_inline_hl_extmark(
                        b,
                        uc.ns as u32,
                        lnum,
                        start_col,
                        lnum,
                        end_col,
                        hl_id,
                        prio,
                        DECOR_FLAG_HL,
                        err.as_mut(),
                    )
            };
            if !place_ul(uc.hl_ids[sev_idx]) {
                return false;
            }
            if (item.tags & 2) != 0 && !place_ul(uc.unnecessary_hl_id) {
                return false;
            }
            if (item.tags & 1) != 0 && !place_ul(uc.deprecated_hl_id) {
                return false;
            }
        }

        if let Some(sc) = signs
            && (sc.sev_mask & bit) != 0
            && let Some(mut sh) = sign_templates[sev_idx]
        {
            sh.next = u32::MAX;
            let indexed = decor_put_sh(sh);
            let mut decor_flags = 0u16;
            if sh.text[0] != 0 {
                decor_flags |= DECOR_FLAG_SIGN_TEXT;
            }
            if sh.number_highlight != 0 || sh.line_highlight != 0 {
                decor_flags |= DECOR_FLAG_SIGN_HL;
            }
            let decor = InlineDecoration {
                ext: true,
                data: InlineData {
                    ext: decoration::ExtDecoration {
                        sign_index: indexed,
                        virtual_text: ptr::null_mut(),
                    },
                },
            };
            let mut id = 0u32;
            if !buf_extmark_set(
                b,
                sc.ns as u32,
                &mut id,
                lnum,
                0,
                -1,
                -1,
                decor,
                decor_flags,
                true,
                false,
                false,
                false,
                err.as_mut(),
            ) {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{
        GetMany, GetOne, MANY_HL_NAME_BIT, NamespaceTable, ONE_HL_NAME_BIT, OffsetEncoding,
        OwnedError, clamp_semantic_token_coords, clamp_set_mark_coords, empty_virt_text,
        helpers, inline_highlight, materialize_virt_decorations, parse_extmark_filter,
        parse_hl_mode, parse_virt_lines_overflow, parse_virt_text_pos,
        resolve_diag_location_coords, set_bits, sign_from_inline, str_byteindex, str_utfindex,
        validate_underline_bounds,
    };
    use core::ffi::CStr;

    #[test]
    fn namespace_table_named_dedup_and_anonymous_ids() {
        let mut table = NamespaceTable::new();
        assert!(!table.is_valid(0));
        assert!(!table.is_valid(1));
        assert_eq!(table.lookup_by_name(b"lsp"), None);

        let id1 = table.create(b"lsp");
        assert_eq!(id1, 1);
        assert!(table.is_valid(1));
        assert!(!table.is_valid(2));
        assert_eq!(table.create(b"lsp"), 1);
        assert_eq!(table.lookup_by_name(b"lsp"), Some(1));

        let anon1 = table.create(b"");
        let anon2 = table.create(b"");
        assert_eq!(anon1, 2);
        assert_eq!(anon2, 3);
        assert!(table.is_valid(2));
        assert!(table.is_valid(3));
        assert_eq!(table.describe_ptr(2), None);
        assert_eq!(table.describe_ptr(3), None);

        let id4 = table.create(b"diag");
        assert_eq!(id4, 4);
        assert_eq!(table.entries().len(), 2);
        assert_eq!(
            CStr::from_bytes_until_nul(&table.entries()[0].0)
                .unwrap()
                .to_bytes(),
            b"lsp"
        );
        assert_eq!(table.entries()[0].1, 1);
        assert_eq!(
            CStr::from_bytes_until_nul(&table.entries()[1].0)
                .unwrap()
                .to_bytes(),
            b"diag"
        );
        assert_eq!(table.entries()[1].1, 4);
    }

    #[test]
    fn namespace_table_describe_ptr_stability_and_clear() {
        let mut table = NamespaceTable::new();
        let id = table.create(b"stable_ns") as i32;
        let ptr_before = table.describe_ptr(id).expect("named namespace has ptr");
        for i in 0..64 {
            let name = format!("ns_{i}");
            table.create(name.as_bytes());
        }
        let ptr_after = table.describe_ptr(id).expect("still present after growth");
        assert_eq!(ptr_before, ptr_after);

        table.clear();
        assert!(table.entries().is_empty());
        assert_eq!(table.lookup_by_name(b"stable_ns"), None);
        assert_eq!(table.describe_ptr(id), None);
    }

    #[test]
    fn set_options_default_and_empty_virt_text_without_unsafe() {
        let opts = super::SetOptions::default();
        assert_eq!(opts.present, 0);
        assert!(!opts.invalidate && !opts.ephemeral && !opts.scoped);
        assert_eq!(opts.hl_group.kind, 0);
        assert!(opts.virt_text.items.is_null());
        assert!(opts.url.data.is_null());

        let vt = super::empty_virt_text();
        assert_eq!(vt.flags, 0);
        assert_eq!(vt.priority, 0);
        assert!(vt.next.is_null());
    }

    #[test]
    fn option_string_parsers_match_expected_variants() {
        assert_eq!(parse_extmark_filter(b"sign"), Some(2));
        assert_eq!(parse_extmark_filter(b"virt_text"), Some(8));
        assert_eq!(parse_extmark_filter(b"virt_lines"), Some(16));
        assert_eq!(parse_extmark_filter(b"highlight"), Some(32));
        assert_eq!(parse_extmark_filter(b"unknown"), None);

        assert_eq!(parse_virt_text_pos(b"eol"), Some(0));
        assert_eq!(parse_virt_text_pos(b"eol_right_align"), Some(1));
        assert_eq!(parse_virt_text_pos(b"inline"), Some(2));
        assert_eq!(parse_virt_text_pos(b"overlay"), Some(3));
        assert_eq!(parse_virt_text_pos(b"right_align"), Some(4));
        assert_eq!(parse_virt_text_pos(b"win_col"), None);

        assert_eq!(parse_hl_mode(b"replace"), Some(1));
        assert_eq!(parse_hl_mode(b"combine"), Some(2));
        assert_eq!(parse_hl_mode(b"blend"), Some(3));
        assert_eq!(parse_hl_mode(b"other"), None);
    }

    #[test]
    fn utfindex_and_byteindex_handle_multibyte_and_surrogates() {
        // "a" (1B) + "é" (2B, U+00E9) + "😀" (4B, U+1F600, 2 UTF-16 units) + "b" (1B)
        let line = "aé😀b".as_bytes();
        assert_eq!(str_utfindex(line, OffsetEncoding::Utf8), 8);
        assert_eq!(str_utfindex(line, OffsetEncoding::Utf16), 5);
        assert_eq!(str_utfindex(line, OffsetEncoding::Utf32), 4);

        assert_eq!(str_byteindex(line, OffsetEncoding::Utf16, 0), 0);
        assert_eq!(str_byteindex(line, OffsetEncoding::Utf16, 1), 1);
        assert_eq!(str_byteindex(line, OffsetEncoding::Utf16, 2), 3);
        assert_eq!(str_byteindex(line, OffsetEncoding::Utf16, 4), 7);
        assert_eq!(str_byteindex(line, OffsetEncoding::Utf16, 5), 8);
        assert_eq!(str_byteindex(line, OffsetEncoding::Utf32, 3), 7);
        assert_eq!(str_byteindex(line, OffsetEncoding::Utf8, -1), 8);
    }

    #[test]
    fn sign_from_inline_preserves_attributes_and_sentinel() {
        let mut hl = inline_highlight();
        hl.flags = 16;
        hl.priority = 250;
        hl.highlight = 42;
        hl.conceal_char = b'x' as u32;
        let sh = sign_from_inline(hl);
        assert_eq!(sh.flags, 16);
        assert_eq!(sh.priority, 250);
        assert_eq!(sh.highlight, 42);
        assert_eq!(sh.text, [b'x' as u32, 0]);
        assert_eq!(sh.next, u32::MAX);
        assert!(sh.url.is_null());
    }

    #[test]
    fn validate_underline_bounds_enforces_ascii_and_range_invariants() {
        assert!(!validate_underline_bounds(b"", 0, 0, true));
        assert!(validate_underline_bounds(b"hello", 1, 4, false));
        assert!(!validate_underline_bounds(b"hello", 2, 2, false));
        assert!(validate_underline_bounds(b"hello", 2, 2, true));
        assert!(!validate_underline_bounds(b"hello", 4, 2, false));
        assert!(!validate_underline_bounds(b"hello", 1, 6, false));
        assert!(!validate_underline_bounds("aé".as_bytes(), 1, 3, false));
        assert!(validate_underline_bounds("aé".as_bytes(), 0, 3, false));
    }

    #[test]
    fn clamp_semantic_token_coords_clamps_and_rejects_negatives() {
        assert_eq!(clamp_semantic_token_coords(-1, 0, 0, 1, 5, |_| 10), None);
        assert_eq!(
            clamp_semantic_token_coords(1, 20, 1, 5, 5, |_| 8),
            Some((1, 8, 1, 8))
        );
        assert_eq!(
            clamp_semantic_token_coords(6, 3, 7, 4, 5, |_| 10),
            Some((5, 0, 5, 0))
        );
    }

    #[test]
    fn materialize_virt_decorations_skips_none_and_empty_inputs() {
        let vt = empty_virt_text();
        let mut vl = empty_virt_text();
        vl.flags = 1;

        let (out_vt, out_vl) = materialize_virt_decorations(vt, None, vl, None);
        assert!(out_vt.is_none());
        assert!(out_vl.is_none());

        let (out_vt_empty, out_vl_empty) =
            materialize_virt_decorations(vt, Some(Vec::new()), vl, Some((Vec::new(), 2)));
        assert!(out_vt_empty.is_none());
        assert!(out_vl_empty.is_none());
    }

    #[test]
    fn parse_virt_lines_overflow_and_option_helpers_are_safe() {
        assert_eq!(parse_virt_lines_overflow(b"scroll"), Some(2));
        assert_eq!(parse_virt_lines_overflow(b"trunc"), Some(0));
        assert_eq!(parse_virt_lines_overflow(b"invalid"), None);

        let one_default = GetOne {
            present: 0,
            details: false,
            hl_name: false,
        };
        assert!(one_default.wants_hl_name());
        let one_disabled = GetOne {
            present: ONE_HL_NAME_BIT,
            details: false,
            hl_name: false,
        };
        assert!(!one_disabled.wants_hl_name());

        let many_disabled = GetMany {
            present: MANY_HL_NAME_BIT,
            limit: 0,
            details: false,
            hl_name: false,
            overlap: false,
            filter: helpers::empty_string(),
        };
        assert!(!many_disabled.wants_hl_name());

        let opts = super::SetOptions {
            present: set_bits::BIT_ID | set_bits::BIT_URL,
            ..Default::default()
        };
        assert!(opts.has(set_bits::BIT_ID));
        assert!(opts.has(set_bits::BIT_URL));
        assert!(!opts.has(set_bits::BIT_CONCEAL));

        let mut err = OwnedError::new();
        assert_eq!(err.as_mut().kind, -1);
    }

    #[test]
    fn clamp_set_mark_coords_handles_strict_non_strict_and_ephemeral() {
        let lens = [5, 3, 0];
        assert_eq!(
            clamp_set_mark_coords(-1, 0, -1, -1, 3, true, false, 1000, |r| lens[r as usize]),
            Err(c"line")
        );
        assert_eq!(
            clamp_set_mark_coords(0, -1, 1, -1, 3, true, false, 1000, |r| lens[r as usize]),
            Ok((0, 5, 1, 0))
        );
        assert_eq!(
            clamp_set_mark_coords(5, 99, 1, 10, 3, false, false, 1000, |r| lens[r as usize]),
            Ok((3, 0, 1, 3))
        );
        assert_eq!(
            clamp_set_mark_coords(1, 20, -1, 50, 3, true, true, 1000, |_| 0),
            Ok((1, 20, 1, 50))
        );
    }

    #[test]
    fn resolve_diag_location_coords_handles_clamping_and_multiline_end_col_zero() {
        let lens = [4, 7, 2];
        let items = [
            (0, 2, Some(0), Some(2)),
            (1, 1, Some(2), Some(0)),
            (9, 99, None, None),
        ];
        assert_eq!(
            resolve_diag_location_coords(&items, 3, |r| lens[r as usize]),
            Some(vec![(0, 2, 0, 3), (1, 1, 1, 7), (2, 1, 2, 2)])
        );
        assert_eq!(
            resolve_diag_location_coords(&[(0, 0, Some(1), Some(0))], 3, |r| lens[r as usize]),
            Some(vec![(0, 0, 0, 4)])
        );
        assert_eq!(
            resolve_diag_location_coords(&[(1, 3, Some(1), Some(1))], 3, |r| lens[r as usize]),
            None
        );
    }
}
