//! Insert completion predicates and match ownership borrow the native completion state.
// Native callbacks can change the interrupt flag through raw host pointers.
#![allow(clippy::while_immutable_condition)]
use crate::{
    decoration::ApiString,
    value::{Callback, Dict, List, Value},
};
use core::sync::atomic::{AtomicBool, Ordering};
use core::{
    cmp::Reverse,
    ffi::c_void,
    hash::{BuildHasher, Hash, Hasher},
    ptr,
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
};

#[derive(Default)]
struct FnvHasher(u64);

impl Hasher for FnvHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut h = if self.0 == 0 {
            0xcbf2_9ce4_8422_2325
        } else {
            self.0
        };
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        self.0 = h;
    }
}

#[derive(Default, Clone, Copy)]
struct FnvBuildHasher;

impl BuildHasher for FnvBuildHasher {
    type Hasher = FnvHasher;
    #[inline]
    fn build_hasher(&self) -> FnvHasher {
        FnvHasher(0xcbf2_9ce4_8422_2325)
    }
}

#[derive(Clone, Copy)]
struct MatchTextKey {
    ptr: *const u8,
    len: usize,
}

impl MatchTextKey {
    #[inline]
    unsafe fn from_raw(ptr: *const u8, max_len: usize) -> Self {
        if ptr.is_null() || max_len == 0 {
            return Self {
                ptr: ptr::null(),
                len: 0,
            };
        }
        // SAFETY: caller guarantees `ptr` is readable for `max_len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, max_len) };
        let len = slice.iter().position(|&b| b == 0).unwrap_or(max_len);
        Self { ptr, len }
    }

    #[inline]
    fn as_bytes(&self) -> &[u8] {
        if self.ptr.is_null() || self.len == 0 {
            &[]
        } else {
            // SAFETY: stored keys borrow live `Match::text.data` allocations and are
            // cleared/rebuilt before any `Match` is freed.
            unsafe { core::slice::from_raw_parts(self.ptr, self.len) }
        }
    }
}

impl PartialEq for MatchTextKey {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.as_bytes() == other.as_bytes()
    }
}

impl Eq for MatchTextKey {}

impl Hash for MatchTextKey {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_bytes().hash(state);
    }
}

#[derive(Default)]
struct ComplIndex {
    by_text: HashMap<MatchTextKey, *mut Match, FnvBuildHasher>,
    fuzzy_tails: BTreeMap<Reverse<i32>, *mut Match>,
    fuzzy_valid: bool,
}

thread_local! {
    static COMPL_INDEX: RefCell<ComplIndex> = const {
        RefCell::new(ComplIndex {
            by_text: HashMap::with_hasher(FnvBuildHasher),
            fuzzy_tails: BTreeMap::new(),
            fuzzy_valid: true,
        })
    };
}

fn compl_index_clear() {
    COMPL_INDEX.with_borrow_mut(|idx| {
        idx.by_text.clear();
        idx.fuzzy_tails.clear();
        idx.fuzzy_valid = true;
    });
}

fn compl_index_invalidate_fuzzy() {
    COMPL_INDEX.with_borrow_mut(|idx| {
        if idx.fuzzy_valid {
            idx.fuzzy_tails.clear();
            idx.fuzzy_valid = false;
        }
    });
}

unsafe fn compl_index_rebuild(first: *mut Match) {
    COMPL_INDEX.with_borrow_mut(|idx| {
        idx.by_text.clear();
        idx.fuzzy_tails.clear();
        idx.fuzzy_valid = false;
        let mut cur = first;
        while !cur.is_null() {
            // SAFETY: `cur` is a live node in the completion list.
            unsafe {
                if (*cur).flags & 1 == 0 {
                    let key = MatchTextKey::from_raw((*cur).text.data, (*cur).text.size);
                    idx.by_text.entry(key).or_insert(cur);
                }
                cur = (*cur).next;
            }
            if cur == first {
                break;
            }
        }
    });
}

#[inline]
unsafe fn compl_index_find(text: *const u8, length: usize) -> Option<*mut Match> {
    // SAFETY: `entry` / `text` borrows a live completion node or caller-validated C string.
    let key = unsafe { MatchTextKey::from_raw(text, length) };
    COMPL_INDEX.with_borrow(|idx| idx.by_text.get(&key).copied())
}

#[inline]
unsafe fn compl_index_insert_text(entry: *mut Match) {
    // SAFETY: `entry` / `text` borrows a live completion node or caller-validated C string.
    let key = unsafe { MatchTextKey::from_raw((*entry).text.data, (*entry).text.size) };
    COMPL_INDEX.with_borrow_mut(|idx| {
        idx.by_text.entry(key).or_insert(entry);
    });
}

/// Returns the node after which `entry` (with `score`) should be inserted to keep
/// the list after `first` sorted in descending `score` order (ties in insertion order),
/// and records `entry` as the new tail for `score`.
unsafe fn compl_index_fuzzy_insert_after(
    first: *mut Match,
    score: i32,
    entry: *mut Match,
) -> *mut Match {
    COMPL_INDEX.with_borrow_mut(|idx| {
        if !idx.fuzzy_valid {
            idx.fuzzy_tails.clear();
            // SAFETY: `entry` / `text` borrows a live completion node or caller-validated C string.
            let mut cur = unsafe { (*first).next };
            while !cur.is_null() && cur != first {
                // SAFETY: `cur` is a live node in the completion list.
                let s = unsafe { (*cur).score };
                idx.fuzzy_tails.insert(Reverse(s), cur);
                // SAFETY: `entry` / `text` borrows a live completion node or caller-validated C string.
                cur = unsafe { (*cur).next };
            }
            idx.fuzzy_valid = true;
        }
        let after = idx
            .fuzzy_tails
            .range(..=Reverse(score))
            .next_back()
            .map_or(first, |(_, &node)| node);
        idx.fuzzy_tails.insert(Reverse(score), entry);
        after
    })
}

const INITIAL_BYTE_CHUNK: usize = 64 * 1024;
const MAX_BYTE_CHUNK: usize = 1024 * 1024;
const INITIAL_MATCH_CHUNK: usize = 256;
const MAX_MATCH_CHUNK: usize = 4096;

/// Pointer-stable chunked contiguous byte arena for insert-mode completion strings.
///
/// Each chunk is allocated once with a fixed capacity and never reallocated while live,
/// so `*mut u8` pointers handed to `Match` and `PopupItem` remain valid until `clear()`.
struct ByteArena {
    chunks: Vec<Vec<u8>>,
    active: usize,
}

impl ByteArena {
    const fn new() -> Self {
        Self {
            chunks: Vec::new(),
            active: 0,
        }
    }

    #[inline]
    fn alloc_cstr(&mut self, bytes: &[u8]) -> *mut u8 {
        let need = bytes.len() + 1;
        if let Some(chunk) = self.chunks.get_mut(self.active)
            && chunk.capacity() - chunk.len() >= need
        {
            let start = chunk.len();
            chunk.extend_from_slice(bytes);
            chunk.push(0);
            // SAFETY: `start < chunk.len() <= chunk.capacity()`, and chunks never reallocate.
            return unsafe { chunk.as_mut_ptr().add(start) };
        }
        self.alloc_cstr_slow(bytes)
    }

    #[cold]
    fn alloc_cstr_slow(&mut self, bytes: &[u8]) -> *mut u8 {
        let need = bytes.len() + 1;
        let next_cap = self
            .chunks
            .last()
            .map_or(INITIAL_BYTE_CHUNK, |c| {
                (c.capacity() * 2).min(MAX_BYTE_CHUNK)
            })
            .max(need);
        let mut chunk = Vec::with_capacity(next_cap);
        chunk.extend_from_slice(bytes);
        chunk.push(0);
        let ptr = chunk.as_mut_ptr();
        self.chunks.push(chunk);
        self.active = self.chunks.len() - 1;
        ptr
    }

    fn owns_ptr(&self, ptr: *const u8) -> bool {
        if ptr.is_null() {
            return false;
        }
        let addr = ptr as usize;
        self.chunks.iter().any(|chunk| {
            let start = chunk.as_ptr() as usize;
            let end = start + chunk.len();
            addr >= start && addr < end
        })
    }

    fn clear(&mut self) {
        if self
            .chunks
            .first()
            .is_some_and(|first| first.capacity() > INITIAL_BYTE_CHUNK)
        {
            self.chunks.clear();
        } else {
            if let Some(first) = self.chunks.first_mut() {
                first.clear();
            }
            if self.chunks.len() > 1 {
                self.chunks.truncate(1);
            }
        }
        self.active = 0;
    }
}

/// Pointer-stable chunked slab of `Match` items paired with `ByteArena`.
struct MatchArena {
    bytes: ByteArena,
    chunks: Vec<Vec<Match>>,
    active: usize,
    has_user_data: bool,
}

impl MatchArena {
    const fn new() -> Self {
        Self {
            bytes: ByteArena::new(),
            chunks: Vec::new(),
            active: 0,
            has_user_data: false,
        }
    }

    #[inline]
    fn alloc_cstr(&mut self, bytes: &[u8]) -> *mut u8 {
        self.bytes.alloc_cstr(bytes)
    }

    #[inline]
    fn alloc_match(&mut self, item: Match) -> *mut Match {
        if item.user_data.kind != 0 {
            self.has_user_data = true;
        }
        if let Some(chunk) = self.chunks.get_mut(self.active)
            && chunk.len() < chunk.capacity()
        {
            let idx = chunk.len();
            chunk.push(item);
            // SAFETY: `idx < chunk.len() <= chunk.capacity()`, and chunks never reallocate.
            return unsafe { chunk.as_mut_ptr().add(idx) };
        }
        self.alloc_match_slow(item)
    }

    #[cold]
    fn alloc_match_slow(&mut self, item: Match) -> *mut Match {
        let next_cap = self.chunks.last().map_or(INITIAL_MATCH_CHUNK, |c| {
            (c.capacity() * 2).min(MAX_MATCH_CHUNK)
        });
        let mut chunk = Vec::with_capacity(next_cap);
        chunk.push(item);
        let ptr = chunk.as_mut_ptr();
        self.chunks.push(chunk);
        self.active = self.chunks.len() - 1;
        ptr
    }

    fn owns_bytes(&self, ptr: *const u8) -> bool {
        self.bytes.owns_ptr(ptr)
    }

    fn owns_match(&self, ptr: *const Match) -> bool {
        let addr = ptr as usize;
        self.chunks.iter().any(|chunk| {
            let start = chunk.as_ptr() as usize;
            let end = start + chunk.len() * core::mem::size_of::<Match>();
            addr >= start && addr < end
        })
    }

    fn clear(&mut self) {
        self.clear_with(|value| {
            // SAFETY: `value` is an owned Vim `Value` stored in this arena.
            unsafe {
                crate::value::typval_retired::entry_tv_clear(ptr::addr_of_mut!(*value));
            }
        });
    }

    fn clear_with(&mut self, mut clear_value: impl FnMut(&mut Value)) {
        if self.has_user_data {
            for chunk in &mut self.chunks {
                for item in chunk.iter_mut() {
                    if item.user_data.kind != 0 {
                        clear_value(&mut item.user_data);
                    }
                }
            }
            self.has_user_data = false;
        }
        if self
            .chunks
            .first()
            .is_some_and(|first| first.capacity() > INITIAL_MATCH_CHUNK)
        {
            self.chunks.clear();
        } else {
            if let Some(first) = self.chunks.first_mut() {
                first.clear();
            }
            if self.chunks.len() > 1 {
                self.chunks.truncate(1);
            }
        }
        self.active = 0;
        self.bytes.clear();
    }
}

#[derive(Clone, Copy)]
struct MatchSortItem {
    entry: *mut Match,
    score: i32,
    orig_idx: u32,
}

thread_local! {
    static MATCH_ARENA: RefCell<MatchArena> = const { RefCell::new(MatchArena::new()) };
    static MATCH_SORT_BUF: RefCell<Vec<MatchSortItem>> = const { RefCell::new(Vec::new()) };
    static ADD_TV_SCRATCH: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

const MAX_RETAINED_SCRATCH_CAP: usize = 4096;

#[inline]
fn match_arena_clear() {
    MATCH_ARENA.with_borrow_mut(MatchArena::clear);
    MATCH_SORT_BUF.with_borrow_mut(|buf| {
        buf.clear();
        if buf.capacity() > MAX_RETAINED_SCRATCH_CAP {
            buf.shrink_to(MAX_RETAINED_SCRATCH_CAP);
        }
    });
    ADD_TV_SCRATCH.with_borrow_mut(|scratch| {
        scratch.clear();
        if scratch.capacity() > MAX_RETAINED_SCRATCH_CAP {
            scratch.shrink_to(MAX_RETAINED_SCRATCH_CAP);
        }
    });
}

#[inline]
fn match_arena_owns(ptr: *const Match) -> bool {
    MATCH_ARENA.with_borrow(|arena| arena.owns_match(ptr))
}

#[inline]
fn match_arena_owns_bytes(ptr: *const u8) -> bool {
    MATCH_ARENA.with_borrow(|arena| arena.owns_bytes(ptr))
}

#[inline]
fn match_arena_alloc_cstr(bytes: &[u8]) -> *mut u8 {
    MATCH_ARENA.with_borrow_mut(|arena| arena.alloc_cstr(bytes))
}

#[inline]
fn match_arena_alloc_match(item: Match) -> *mut Match {
    MATCH_ARENA.with_borrow_mut(|arena| arena.alloc_match(item))
}
#[repr(C)]
pub struct Match {
    pub next: *mut Match,
    pub previous: *mut Match,
    pub matched_next: *mut Match,
    pub text: ApiString,
    pub display: [*mut u8; 4],
    pub user_data: Value,
    pub filename: *mut u8,
    pub flags: i32,
    pub number: i32,
    pub score: i32,
    pub in_array: bool,
    pub abbreviation_highlight: i32,
    pub kind_highlight: i32,
    pub source_index: i32,
}
#[repr(C)]
pub struct PopupItem {
    pub text: *mut u8,
    pub kind: *mut u8,
    pub extra: *mut u8,
    pub info: *mut u8,
    pub source_index: i32,
    pub abbreviation_highlight: i32,
    pub kind_highlight: i32,
}
#[repr(C)]
pub struct NextState {
    pub source_copy: *mut u8,
    pub source: *mut u8,
    pub buffer: *mut c_void,
    pub current_position: *mut crate::value::mbyte::Position,
    pub previous_position: crate::value::mbyte::Position,
    pub set_position: bool,
    pub first_position: crate::value::mbyte::Position,
    pub last_position: crate::value::mbyte::Position,
    pub found_all: bool,
    pub dictionary: *mut u8,
    pub dictionary_flags: i32,
    pub callback: *mut Callback,
}
pub type Compare = unsafe extern "C" fn(*const c_void, *const c_void) -> i32;
#[repr(C)]
pub struct Source {
    pub refresh_always: bool,
    pub start_column: i32,
    pub maximum_matches: i32,
    pub started: u64,
    pub flag: i8,
}
pub(crate) use crate::value::abi_types::LINE_COUNT_OFFSET;
#[repr(C)]
pub struct CompleteHost(pub u8);
impl CompleteHost {
    #[inline]
    pub(crate) unsafe fn spell_start(&self, col: i32) -> i32 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::spell::incoming::reovim_spell_word_start_direct(col) }
    }
    #[inline]
    pub(crate) unsafe fn spell_capital(&self, col: i32) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::spell::incoming::reovim_spell_expand_cap_direct(col) }
    }
    #[inline]
    pub(crate) unsafe fn has_changed_event(&self) -> bool {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_has_event(
                self.completion_events()[0],
                crate::host_tables::autocmd_dispatch(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn display_popup(
        &self,
        items: *mut PopupItem,
        count: i32,
        selected: i32,
        changed: bool,
        cmdline: i32,
    ) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            let _scratch = core::mem::MaybeUninit::<[u64; 128]>::uninit();
            crate::upcalls_l6_grid::reovim_upcall_l6g_pum_display(
                items.cast(),
                count,
                selected,
                changed,
                cmdline,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn expand_dictionary(
        &self,
        mut name: *mut u8,
        count: *mut i32,
        files: *mut *mut *mut u8,
    ) -> i32 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::paths::native_paths().expand_wildcards(1, &mut name, count, files, 0x02 | 0x20)
        }
    }
    #[inline]
    pub(crate) unsafe fn spell_dump(&self, pat: *mut u8, ic: i32, dir: *mut i32, dumpflags: i32) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::spell::incoming::reovim_spell_dump_direct(pat, ic, dir, dumpflags) }
    }
    #[inline]
    pub(crate) unsafe fn open_dictionary(&self, path: *const u8, flags: *const u8) -> *mut c_void {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::filesystem::reovim_os_fopen(path, flags) }
    }
    #[inline]
    pub(crate) unsafe fn close_dictionary(&self, file: *mut c_void) -> i32 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { fclose(file) }
    }
    #[inline]
    pub(crate) unsafe fn clock(&self) -> u64 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::os_time::entry_os_hrtime() }
    }
    #[inline]
    pub(crate) unsafe fn spell_previous(&self, win: *mut c_void) -> usize {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::spell::incoming::reovim_spell_previous_direct(win) }
    }
    #[inline]
    pub(crate) unsafe fn cindent(&self) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::value::cindent::retired::native_do_c_expr_indent() }
    }
    #[inline]
    pub(crate) unsafe fn auto_format(&self, trailblank: bool, prev_line: bool) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::value::textformat::retired::entry_auto_format(trailblank, prev_line) }
    }
    #[inline]
    pub(crate) unsafe fn cinkeys(&self, keytyped: i32, when: i32, line_is_empty: bool) -> bool {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::value::cindent::retired::native_in_cinkeys(keytyped, when, line_is_empty) }
    }
    #[inline]
    pub(crate) unsafe fn delay(&self, ms: u64, ignore_input: bool) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::os_time::entry_os_delay(ms, ignore_input) }
    }
    #[inline]
    pub(crate) unsafe fn spelling_completion(
        &self,
        cap: i32,
        pat: *mut u8,
        matches: *mut *mut *mut u8,
    ) -> i32 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::spell::incoming::reovim_spell_expand_direct(cap, pat, matches) }
    }
    #[inline]
    pub(crate) unsafe fn expand_files(
        &self,
        mut pattern: *mut u8,
        count: *mut i32,
        matches: *mut *mut *mut u8,
    ) -> i32 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::paths::native_paths().expand_wildcards(
                1,
                &mut pattern,
                count,
                matches,
                0x02 | 0x01 | 0x08 | 0x20,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn merge_list(&self, head: *mut Match, compare: Compare) -> *mut Match {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            // Both C signatures use identical pointer arguments. Constness changes
            // the Rust view only; the comparator must not mutate list links.
            let compare: crate::allocation::Compare = core::mem::transmute(compare);
            crate::allocation::reovim_mergesort_list(
                head.cast(),
                completion_next,
                completion_set_next,
                completion_previous,
                completion_set_previous,
                compare,
                (*self.memline_owner()).allocation(),
            )
            .cast()
        }
    }
}
unsafe extern "C" fn completion_next(entry: *mut c_void) -> *mut c_void {
    // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
    unsafe { (*entry.cast::<Match>()).next.cast() }
}
unsafe extern "C" fn completion_previous(entry: *mut c_void) -> *mut c_void {
    // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
    unsafe { (*entry.cast::<Match>()).previous.cast() }
}
unsafe extern "C" fn completion_set_next(entry: *mut c_void, next: *mut c_void) {
    // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
    unsafe {
        (*entry.cast::<Match>()).next = next.cast();
    }
}
unsafe extern "C" fn completion_set_previous(entry: *mut c_void, previous: *mut c_void) {
    // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
    unsafe {
        (*entry.cast::<Match>()).previous = previous.cast();
    }
}
impl CompleteHost {
    #[inline]
    pub(crate) unsafe fn deleted_lines(&self, line: i32, count: i32) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::storage::change::reovim_change_line_marks(
                line,
                count,
                true,
                crate::input::edit::edit_hf::changes(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn expand_lua_pattern(&self, expansion: *mut c_void) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::upcalls::reovim_lua_expand_pat(expansion, self.lua_owner()) }
    }
    #[inline]
    pub(crate) unsafe fn callback_number(
        &self,
        callback: *mut Callback,
        count: i32,
        args: *mut Value,
    ) -> i64 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::value::expression::evaluator::userfunc::reovim_user_callback_call_retnr(
                self.user_owner(),
                callback,
                count,
                args,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn word_search(
        &self,
        buffer: *mut c_void,
        position: *mut crate::value::mbyte::Position,
        direction: i32,
        pattern: *mut u8,
        length: usize,
    ) -> i32 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::search::patterns::reovim_searchit(
                ptr::null_mut(),
                buffer,
                position,
                ptr::null_mut(),
                direction,
                pattern,
                length,
                1,
                self.search_options(),
                self.last_pattern(),
                ptr::null_mut(),
                &raw const crate::search::patterns::retired::reovim_search_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn apply_extmark(&self, info: *const crate::storage::undo::codec::Extmark) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::upcalls_l4_display::reovim_upcall_l4d_em_apply_undo(ptr::read(info.cast()), true)
        }
    }
    #[inline]
    pub(crate) unsafe fn splice_extmarks(
        &self,
        buffer: *mut c_void,
        row: i32,
        start: i32,
        end: i32,
        marks: *mut c_void,
    ) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::upcalls_l4_display::reovim_upcall_l4d_em_splice_delete(
                buffer,
                row,
                start,
                row,
                end,
                marks.cast(),
                true,
                self.extmark_undo(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn include_search(
        &self,
        pattern: *mut u8,
        direction: i32,
        size: usize,
        kind: i32,
        silent: bool,
    ) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::search::patterns::reovim_find_pattern_in_path(
                pattern,
                direction,
                size,
                false,
                false,
                kind,
                1,
                self.expand_action(),
                1,
                self.maximum_line(),
                false,
                silent,
                self.path_owner(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn index_error(&self, index: i32) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::message::typed_error_value(
                self.completion_formats()[0],
                Value {
                    kind: 1,
                    lock: 0,
                    data: crate::value::Payload {
                        number: index as i64,
                    },
                },
                false,
                &*crate::input::input_hf::messages(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn format_filename(&self, lead: *const u8, truncated: bool, name: *const u8) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            let mut args = [
                completion_string(lead),
                completion_string(if truncated {
                    c"<".as_ptr().cast()
                } else {
                    c"".as_ptr().cast()
                }),
                completion_string(name),
                completion_unknown(),
            ];
            self.format_into(
                self.io_buffer(),
                self.io_capacity() as usize,
                c"%s %s%s".as_ptr().cast(),
                args.as_mut_ptr(),
                false,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn format_reference(&self, number: i32, count: i32) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            let mut args = [
                completion_number(number),
                if count > 0 {
                    completion_number(count)
                } else {
                    completion_unknown()
                },
                completion_unknown(),
            ];
            self.format_into(
                self.match_reference(),
                self.match_reference_capacity(),
                self.completion_formats()[if count > 0 { 1 } else { 2 }],
                args.as_mut_ptr(),
                true,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn scan_message(&self, name: *const u8) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            let mut args = [completion_string(name), completion_unknown()];
            self.scan_format(self.completion_formats()[3], args.as_mut_ptr());
        }
    }
    #[inline]
    pub(crate) unsafe fn scan_buffer_message(&self, buffer: *mut c_void) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            let name = field::<*mut u8>(buffer, self.buffer_name_offset());
            let short = field::<*mut u8>(buffer, self.buffer_scan_offsets()[4]);
            let name = if name.is_null() {
                crate::value::window::reovim_buf_spname(
                    buffer,
                    (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
                        .cast::<crate::value::window::WindowHost>(),
                )
            } else if short.is_null() {
                name
            } else {
                short
            };
            let mut args = [completion_string(name), completion_unknown()];
            self.scan_format(self.completion_formats()[4], args.as_mut_ptr());
        }
    }
    #[inline]
    pub(crate) unsafe fn scan_tags_message(&self) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            let mut args = [
                completion_string((crate::input::prompt::prompt_hf::translate)(
                    self.completion_formats()[5],
                )),
                completion_unknown(),
            ];
            self.scan_format(c"%s".as_ptr().cast(), args.as_mut_ptr());
        }
    }
    unsafe fn format_into(
        &self,
        out: *mut u8,
        size: usize,
        format: *const u8,
        args: *mut Value,
        translate: bool,
    ) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            let m = &*crate::input::input_hf::messages();
            let format = if translate {
                (crate::input::prompt::prompt_hf::translate)(format)
            } else {
                format
            };
            crate::format::output::reovim_vsnprintf_typval(
                out,
                size,
                format,
                ptr::null_mut(),
                args,
            );
        }
    }
    unsafe fn scan_format(&self, format: *const u8, args: *mut Value) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            self.format_into(
                self.io_buffer(),
                self.io_capacity() as usize,
                format,
                args,
                true,
            );
            crate::message::reovim_msg_progress(
                self.io_buffer(),
                c"completion".as_ptr().cast(),
                c"running".as_ptr().cast(),
                self.highlights()[3],
                false,
                true,
                crate::input::input_hf::messages(),
            );
        }
    }
}
fn completion_string(s: *const u8) -> Value {
    Value {
        kind: 2,
        lock: 0,
        data: crate::value::Payload {
            string: s.cast_mut(),
        },
    }
}
fn completion_number(n: i32) -> Value {
    Value {
        kind: 1,
        lock: 0,
        data: crate::value::Payload { number: n as i64 },
    }
}
fn completion_unknown() -> Value {
    Value {
        kind: 0,
        lock: 0,
        data: crate::value::Payload { number: 0 },
    }
}

impl CompleteHost {
    #[inline]
    pub(crate) unsafe fn indentation(&self) -> i32 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            let owner = (&raw const crate::value::indent::retired::reovim_indent_edit_host)
                .cast::<crate::value::indent::IndentEditHost>();
            let b = (*self.current_buffer()).cast::<u8>();
            crate::value::indent::reovim_indent_size_ts(
                self.current_line(),
                ptr::read_unaligned(b.add(crate::value::indent::retired::B_P_TS).cast()),
                ptr::read_unaligned(b.add(crate::value::indent::retired::B_P_VTS_ARRAY).cast()),
                owner,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn case_insensitive(&self, pattern: *mut u8) -> i32 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::search::patterns::reovim_ignorecase_opt(
                pattern,
                *self.ignore_case(),
                *self.smart_case(),
                &raw const crate::search::patterns::retired::reovim_search_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn preview_window(&self) -> *mut c_void {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::value::window::reovim_win_float_find_preview(
                (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
                    .cast::<crate::value::window::WindowHost>(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn undo_allowed(&self, buffer: *mut c_void) -> bool {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::storage::undo::reovim_undo_allowed(
                buffer,
                (*crate::input::edit::edit_hf::changes()).undo(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn escape(&self, text: *const u8, escapes: *const u8) -> *mut u8 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            let o = &*self.options();
            crate::text_unicode::reovim_text_escape(
                text,
                escapes,
                92,
                false,
                crate::options::retired::rem_backslash,
                crate::options::retired::utf8proc_grapheme_break_stateful,
                *o.arabic_shape() != 0 && *o.terminal_bidi() == 0,
                crate::options::retired::xmalloc,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn free_wild(&self, count: i32, files: *mut *mut u8) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            if count <= 0 || files.is_null() {
                return;
            }
            for i in (0..count as usize).rev() {
                (*self.input()).free((*files.add(i)).cast());
            }
            (*self.input()).free(files.cast());
        }
    }
    #[inline]
    pub(crate) unsafe fn suppress_scan(&self) -> bool {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::options::reovim_shortmess(self.short_message_flags()[0], self.options()) }
    }
    #[inline]
    pub(crate) unsafe fn suppress_menu(&self) -> bool {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::options::reovim_shortmess(self.short_message_flags()[1], self.options()) }
    }
    #[inline]
    pub(crate) unsafe fn drive_letter(&self, text: *const u8, size: usize) -> bool {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { self.drive_letter_platform() && crate::paths::reovim_path_drive(text, size) }
    }
    #[inline]
    pub(crate) unsafe fn redraw_line(&self, window: *mut c_void, line: i32) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_winline(window, line) }
    }
    #[inline]
    pub(crate) unsafe fn fuzzy_string(&self, text: *mut u8, pattern: *const u8) -> i32 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::upcalls_l4_display::reovim_upcall_l4d_fuzzy_match_str(text, pattern) }
    }
    #[inline]
    pub(crate) unsafe fn fuzzy_in_line(
        &self,
        text: *mut *mut u8,
        pattern: *mut u8,
        length: *mut i32,
        position: *mut crate::value::mbyte::Position,
        score: *mut i32,
    ) -> bool {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::upcalls_l4_display::reovim_upcall_l4d_fuzzy_match_str_in_line(
                text, pattern, length, position, score,
            )
        }
    }
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(crate) unsafe fn fuzzy_search(
        &self,
        buffer: *mut c_void,
        position: *mut crate::value::mbyte::Position,
        pattern: *mut u8,
        direction: i32,
        start: *mut crate::value::mbyte::Position,
        length: *mut i32,
        text: *mut *mut u8,
        score: *mut i32,
    ) -> bool {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::upcalls_l4_display::reovim_upcall_l4d_fuzzy_search_for_match(
                buffer, position, pattern, direction, start, length, text, score,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn exact_line_search(
        &self,
        buffer: *mut c_void,
        position: *mut crate::value::mbyte::Position,
        direction: i32,
        pattern: *mut u8,
    ) -> i32 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::search::patterns::reovim_search_for_exact_line(
                buffer,
                position,
                direction,
                pattern,
                &raw const crate::search::patterns::retired::reovim_search_host,
            )
        }
    }
}

impl CompleteHost {
    unsafe fn position(&self) -> *mut crate::value::mbyte::Position {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            (*crate::input::buffer::buffer_hf::current_window())
                .cast::<u8>()
                .add(crate::input::buffer::WINDOW_CURSOR)
                .cast()
        }
    }
    #[inline]
    pub(crate) unsafe fn popup_height(&self) -> i32 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_pum_get_height() }
    }
    #[inline]
    pub(crate) unsafe fn identifier(&self, c: i32) -> bool {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::text::reovim_text_chartab(c, (*self.text()).chartab(), 32, false) }
    }
    #[inline]
    pub(crate) unsafe fn filename(&self, c: i32) -> bool {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::text::reovim_text_chartab(c, (*self.text()).chartab(), 64, true) }
    }
    #[inline]
    pub(crate) unsafe fn separator(&self, c: i32) -> bool {
        crate::paths::reovim_path_separator(c, crate::value::abi_types::PATH_FLAGS, false)
    }
    #[inline]
    pub(crate) unsafe fn printable(&self, c: i32) -> bool {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::unicode::reovim_isprint(c, (*self.text()).chartab()) }
    }
    #[inline]
    pub(crate) unsafe fn word(&self, c: i32) -> bool {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::unicode::reovim_isword(
                c,
                (*self.current_buffer())
                    .cast::<u8>()
                    .add(crate::input::edit::text::KEYWORD_OFFSET)
                    .cast(),
                super::edit::reovim_input_unicode_property,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn word_class(&self, text: *const u8) -> i32 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::unicode::reovim_mb_class(
                text,
                (*self.current_buffer())
                    .cast::<u8>()
                    .add(crate::input::edit::text::KEYWORD_OFFSET)
                    .cast(),
                super::edit::reovim_input_unicode_property,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn current_line(&self) -> *mut u8 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::storage::memline::reovim_ml_get((*self.position()).line, self.memline_owner())
        }
    }
    #[inline]
    pub(crate) unsafe fn internal_error(&self, where_: *const u8) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { (*self.buffers()).internal_error(where_) }
    }
    #[inline]
    pub(crate) unsafe fn clear_popup(&self) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_pum_clear() }
    }
    #[inline]
    pub(crate) unsafe fn highlight(&self, name: *const u8) -> i32 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_name2attr(name) }
    }
    #[inline]
    pub(crate) unsafe fn dictionary_string(
        &self,
        dict: *const Dict,
        key: *const u8,
        save: bool,
    ) -> *mut u8 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::value::reovim_tv_dict_get_string(
                self.values(),
                dict,
                key,
                save,
                self.dictionary_number_buffer(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn is_lower(&self, c: i32) -> bool {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::value::mbyte::reovim_mb_islower(c, self.mbyte_owner()) }
    }
    #[inline]
    pub(crate) unsafe fn is_upper(&self, c: i32) -> bool {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::value::mbyte::reovim_mb_isupper(c, self.mbyte_owner()) }
    }
    #[inline]
    pub(crate) unsafe fn completed_item(&self, dict: *mut Dict) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::value::expression::evaluator::reovim_set_vim_var_dict(
                &raw const crate::value::expression::evaluator::reovim_evaluator_host,
                self.completed_item_index(),
                dict,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn completion_event(&self, changed: bool) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            let c = &crate::input::edit::retired::reovim_insert_controller_host;
            if changed {
                crate::input::edit::controller::autocommands(
                    self.completion_events()[0],
                    ptr::null_mut(),
                    ptr::null_mut(),
                    false,
                    *self.current_buffer(),
                );
            } else {
                super::edit::controller::reovim_ins_apply_autocmds(self.completion_events()[1], c);
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn popup_event_info(&self, dict: *mut Dict) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_pum_set_event_info(dict) }
    }
    #[inline]
    pub(crate) unsafe fn window_valid(&self, window: *const c_void) -> bool {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            let owner = (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
                .cast::<crate::value::window::WindowHost>();
            crate::value::window::reovim_tabpage_win_valid(
                *(*owner).current_tab(),
                window.cast_mut(),
                owner,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn path_tail(&self, text: *const u8) -> *mut u8 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::paths::reovim_path_tail(
                text,
                crate::value::abi_types::PATH_FLAGS,
                crate::ffi::libc_ext::isalpha,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn fold_case(
        &self,
        text: *mut u8,
        length: i32,
        buffer: *mut u8,
        capacity: i32,
    ) -> *mut u8 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::value::expression::text::reovim_str_foldcase(
                self.text(),
                text,
                length,
                buffer,
                capacity,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn set_cursor(&self) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { (*self.buffers()).set_cursor() }
    }
    #[inline]
    pub(crate) unsafe fn undisplay(&self, immediate: bool) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_pum_undisplay(immediate) }
    }
    #[inline]
    pub(crate) unsafe fn line_length(&self) -> i32 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::storage::memline::reovim_ml_get_length(
                *self.current_buffer(),
                (*self.position()).line,
                self.memline_owner(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn delete_line(&self, line: i32) -> i32 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::storage::memline::reovim_ml_delete_current(line, 0, self.memline_owner()) }
    }
    #[inline]
    pub(crate) unsafe fn allow_backspace(&self, kind: i32) -> bool {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::options::reovim_can_bs(kind, self.options()) }
    }
    #[inline]
    pub(crate) unsafe fn redraw_valid(&self, window: *mut c_void) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(
                window,
                self.redraw_valid_kind(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn popup_visible(&self) -> bool {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_pum_visible() }
    }
    #[inline]
    pub(crate) unsafe fn check_cursor(&self, window: *mut c_void) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            let owner = (&raw const crate::value::marks::retired::reovim_mark_host)
                .cast::<crate::value::marks::MarkHost>();
            crate::cursor::reovim_check_cursor_lnum(window, (*owner).cursor());
            crate::cursor::reovim_check_cursor_col(window, (*owner).cursor())
        }
    }
    #[inline]
    pub(crate) unsafe fn beep(&self, flags: u32) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(flags) }
    }
    #[inline]
    pub(crate) unsafe fn message_delay(&self, milliseconds: u64, ignore: bool) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::message::reovim_msg_delay(
                milliseconds,
                ignore,
                crate::input::input_hf::messages(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn clear_command_line(&self) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::message::reovim_msg_clr_cmdline(crate::input::input_hf::messages()) }
    }
    #[inline]
    pub(crate) unsafe fn can_cindent(&self) -> bool {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            *crate::input::edit::edit_hf::cindent() && crate::input::edit::controller::indent_on()
        }
    }
    #[inline]
    pub(crate) unsafe fn done_pre_event(&self) {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            super::edit::controller::reovim_ins_apply_autocmds(
                self.completion_events()[2],
                (&raw const crate::input::edit::retired::reovim_insert_controller_host),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn in_indent(&self, extra: i32) -> bool {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::value::indent::reovim_inindent(
                extra,
                (&raw const crate::value::indent::retired::reovim_indent_edit_host)
                    .cast::<crate::value::indent::IndentEditHost>(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn show_mode(&self) -> i32 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_showmode() }
    }
    #[inline]
    pub(crate) unsafe fn buffer_line(&self, buffer: *mut c_void, line: i32) -> *mut u8 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::storage::memline::reovim_ml_get_impl(buffer, line, false, self.memline_owner())
        }
    }
    #[inline]
    pub(crate) unsafe fn buffer_line_length(&self, buffer: *mut c_void, line: i32) -> i32 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::storage::memline::reovim_ml_get_length(buffer, line, self.memline_owner()) }
    }
    #[inline]
    pub(crate) unsafe fn decrement(&self, position: *mut crate::value::mbyte::Position) -> i32 {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe { crate::storage::memline::reovim_ml_decrement(position, self.memline_owner()) }
    }
    #[inline]
    pub(crate) unsafe fn buffer_valid(&self, buffer: *mut c_void) -> bool {
        // SAFETY: `CompleteHost` FFI call; caller guarantees valid native editor state and pointers.
        unsafe {
            crate::value::window::reovim_buf_valid(
                buffer,
                (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
                    .cast::<crate::value::window::WindowHost>(),
            )
        }
    }
}

use crate::ffi::libc_ext::{atoi, fclose, strncmp};
unsafe fn completion_text(_h: &CompleteHost) -> *const super::edit::text::InsertTextHost {
    &raw const crate::input::edit::retired::reovim_insert_text_host
}
macro_rules! export {
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Native completion state and arguments satisfy the original function contract.
        #[allow(non_snake_case)]
        pub unsafe extern "C" fn $name($($arg:$typ,)*host:*const CompleteHost)->$ret {
            // SAFETY: Caller upholds the C ABI completion host and argument invariants.
            unsafe {let $h=&*host;let _=$h;$body}
        }
    };
}
macro_rules! export_c {
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Native completion state and arguments satisfy the original function contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg:$typ,)*host:*const CompleteHost)->$ret {
            // SAFETY: Caller upholds the C ABI completion host and argument invariants.
            unsafe {let $h=&*host;let _=$h;$body}
        }
    };
}
export!(reovim_ctrl_x_mode_not_default,()->bool,h,{*h.mode()!=0});
export!(reovim_compl_status_local,()->bool,h,{*h.continuation() & 32!=0});
export!(reovim_vim_is_ctrl_x_key,(key:i32)->bool,h,{
    if key==18 && *h.mode()!=19 {return true;}
    if tail::reovim_ins_compl_pum_key(key,h) {return true;}
    match *h.mode() {
        0=>matches!(key,14|16|24),
        1|17=>matches!(key,24|25|5|12|6|29|9|4|16|14|20|22|17|21|15|19|11|115|26|18),
        2=>matches!(key,25|5),3=>matches!(key,12|16|14),4=>matches!(key,6|16|14),
        265=>matches!(key,11|16|14),266=>matches!(key,20|16|14),261=>matches!(key,29|16|14),
        262=>matches!(key,16|14),263=>matches!(key,4|16|14),11=>matches!(key,22|17|16|14|24),
        12=>matches!(key,21|16|14),13=>matches!(key,14..=16),14=>matches!(key,19|16|14),
        16|18=>matches!(key,16|14),19=>matches!(key,18|16|14),
        _=>{h.internal_error(c"vim_is_ctrl_x_key()".as_ptr().cast());false}
    }
});
export!(reovim_ins_compl_accept_char,(character:i32)->bool,h,{
    if *h.autocomplete() && *h.nonkeyword() {return false;}
    if *h.mode() & 256!=0 {return h.identifier(character);}
    match *h.mode() {
        4=>h.filename(character) && !h.separator(character),
        11|17|13=>h.printable(character) && !matches!(character,32|9),
        3=>h.printable(character),_ =>h.word(character),
    }
});
export!(reovim_ins_compl_equal,(entry:*mut Match,text:*mut u8,length:usize)->bool,h,{
    if (*entry).flags & 8!=0 {return true;}
    // Identity and an empty prefix are equal without calling a comparison service.
    if length==0 || (*entry).text.data==text {return true;}
    if (*entry).flags & 16!=0 {crate::text::case_compare::strncasecmp((*entry).text.data,text,length)==0}
    else {strncmp((*entry).text.data.cast(),text.cast(),length)==0}
});
export!(reovim_prepend_startcol_text,(destination:*mut ApiString,source:*mut ApiString,start:i32)->(),h,{
    let prefix= *h.column()-start;let length=prefix+(*source).size as i32;
    (*destination).size=length as usize;(*destination).data=(*h.input()).allocate(length as usize+1).cast();
    let line=h.current_line();ptr::copy(line.add(start as usize),(*destination).data,prefix as usize);
    ptr::copy((*source).data,(*destination).data.add(prefix as usize),(*source).size);
    *(*destination).data.add(length as usize)=0;
});
export!(reovim_find_word_end,(text:*mut u8)->*mut u8,h,{
    let class=h.word_class(text);let mut text=text;
    if class>1 {
        let options=&*h.options();
        while *text!=0 {
            text=text.add(crate::grapheme::reovim_cluster_len(text,0,false,crate::options::retired::utf8proc_grapheme_break_stateful,*options.arabic_shape()!=0 && *options.terminal_bidi()==0) as usize);
            if h.word_class(text)!=class {break;}
        }
    }
    text
});
export!(reovim_strip_caret_numbers_in_place,(text:*mut u8)->(),_h,{
    if text.is_null() {return;}
    let mut read=text;let mut write=text;
    while *read!=0 {
        if *read==94 {
            let mut end=read.add(1);while (*end).is_ascii_digit() {end=end.add(1);}
            if matches!(*end,44|0) && end!=read.add(1) {read=end;continue;}
        }
        *write= *read;write=write.add(1);read=read.add(1);
    }
    *write=0;
});
export!(reovim_ins_compl_key2dir,(key:i32)->i32,h,{
    if h.deferred_keys().contains(&key) {return if *h.requested()<*h.selected() {-1} else {1};}
    if matches!(key,16|12) || h.backward_keys().contains(&key) {-1} else {1}
});
export!(reovim_ins_compl_key2count,(key:i32)->i32,h,{
    if h.deferred_keys().contains(&key) {return (*h.requested()-*h.selected()).wrapping_abs();}
    if tail::reovim_ins_compl_pum_key(key,h) && !h.vertical_keys().contains(&key) {
        let height=h.popup_height();if height>3 {height-2} else {height}
    } else {1}
});
export_c!(reovim_ins_compl_item_free,(entry:*mut Match)->(),h,{
    if entry.is_null() {return;}
    if match_arena_owns(entry) {
        if (*entry).user_data.kind != 0 {
            crate::value::typval_retired::entry_tv_clear(ptr::addr_of_mut!((*entry).user_data));
        }
        (*entry).text.data = ptr::null_mut();
        (*entry).text.size = 0;
        (*entry).filename = ptr::null_mut();
        (*entry).display = [ptr::null_mut(); 4];
        return;
    }
    (*h.input()).free((*entry).text.data.cast());(*entry).text.data=ptr::null_mut();(*entry).text.size=0;
    if (*entry).flags & 2!=0 {(*h.input()).free((*entry).filename.cast());}
    for text in (*entry).display {(*h.input()).free(text.cast());}
    crate::value::typval_retired::entry_tv_clear(ptr::addr_of_mut!((*entry).user_data));(*h.input()).free(entry.cast());
});
export!(reovim_ins_compl_make_cyclic,()->i32,h,{
    let mut entry= *h.first();if entry.is_null() {return 0;}
    let mut count=0;
    while !(*entry).next.is_null() && (*entry).next!= *h.first() {entry=(*entry).next;count+=1;}
    (*entry).next= *h.first();(**h.first()).previous=entry;count
});
export!(reovim_get_cpt_sources_count,()->i32,h,{
    let mut source= *(*h.current_buffer()).cast::<u8>().add(h.complete_option_offset()).cast::<*mut u8>();
    let mut count=0;let mut buffer=[0u8;512];
    while *source!=0 {
        while matches!(*source,44|32) {source=source.add(1);}
        if *source!=0 {crate::options::reovim_copy_option_part(&mut source,buffer.as_mut_ptr(),512,c",".as_ptr().cast_mut().cast(),h.options());count+=1;}
    }
    count
});
export!(reovim_ins_compl_dict_alloc,(entry:*mut Match)->*mut crate::value::Dict,h,{
    let dict=crate::value::reovim_tv_dict_alloc_lock(h.values(),2);
    for (key,text) in [(c"word",(*entry).text.data),(c"abbr",(*entry).display[0]),(c"menu",(*entry).display[2]),(c"kind",(*entry).display[1]),(c"info",(*entry).display[3])] {
        crate::value::reovim_tv_dict_add_str_len(h.values(),dict,key.as_ptr().cast(),key.count_bytes(),text,-1);
    }
    if (*entry).user_data.kind==0 {crate::value::reovim_tv_dict_add_str_len(h.values(),dict,c"user_data".as_ptr().cast(),9,c"".as_ptr().cast(),-1);}
    else {crate::value::reovim_tv_dict_add_tv(h.values(),dict,c"user_data".as_ptr().cast(),9,ptr::addr_of!((*entry).user_data));}
    dict
});

unsafe fn clear_string(h: &CompleteHost, string: *mut ApiString) {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let data = (*string).data;
        debug_assert!(
            !match_arena_owns_bytes(data),
            "clear_string must not heap-free a ByteArena-owned pointer"
        );
        if !data.is_null() && !match_arena_owns_bytes(data) {
            (*h.input()).free(data.cast());
        }
        (*string).data = ptr::null_mut();
        (*string).size = 0;
    }
}
export!(reovim_ins_compl_free,()->(),h,{
    clear_string(h,h.pattern());clear_string(h,h.leader());
    compl_index_clear();
    if (*h.first()).is_null() {
        match_arena_clear();
        return;
    }
    reovim_ins_compl_del_pum(h);POPUP_ITEMS.with_borrow_mut(|items| *items=Vec::new());h.clear_popup();
    // Every match allocated by `reovim_ins_compl_add` lives in `MATCH_ARENA`; clear in O(1).
    // Only walk the list if an external caller injected a non-arena head node.
    let first = *h.first();
    if !match_arena_owns(first) {
        let mut cur = first;
        while !cur.is_null() {
            let next = (*cur).next;
            reovim_ins_compl_item_free(cur, h);
            if next.is_null() || next == first {
                break;
            }
            cur = next;
        }
    }
    match_arena_clear();
    *h.first()=ptr::null_mut();*h.current()=ptr::null_mut();*h.shown()=ptr::null_mut();*h.old()=ptr::null_mut();
});
export_c!(reovim_ins_compl_has_preinsert,()->bool,h,{
    let flags=completion_flags(h);
    if *h.autocomplete() && *h.ignore_case()!=0 && *h.infer_case()==0 {return false;}
    if !*h.autocomplete() {flags & (h.preinsert()|h.fuzzy()|h.menu_one())==h.preinsert()|h.menu_one()}
    else {flags & (h.preinsert()|h.fuzzy())==h.preinsert()}
});
export!(reovim_pum_enough_matches,()->bool,h,{
    let mut entry= *h.first();let mut count=0;
    loop {
        if entry.is_null() {break;}
        if (*entry).flags & 1==0 {count+=1;if count==2 {break;}}
        entry=(*entry).next;if entry== *h.first() {break;}
    }
    if completion_flags(h) & h.menu_one()!=0 || *h.autocomplete() {count>=1} else {count>=2}
});
export!(reovim_compl_match_curr_select,(selected:i32)->bool,h,{
    if selected<0 {return false;}
    let mut entry= *h.first();let mut selected_index= -1;let mut index=0;
    loop {
        if (*entry).flags & 1==0 {
            if !(*h.current()).is_null() && (**h.current()).number==(*entry).number {selected_index=index;break;}
            index+=1;
        }
        entry=(*entry).next;if entry.is_null() || entry== *h.first() {break;}
    }
    selected==selected_index
});
export!(reovim_ins_compl_set_original_text,(text:*mut u8,length:usize)->(),h,{
    let first= *h.first();
    let entry=if (*first).flags & 1!=0 {first}
        else if !(*first).previous.is_null() && (*(*first).previous).flags & 1!=0 {(*first).previous}
        else {return;};
    if match_arena_owns(entry) {
        let slice = if text.is_null() || length == 0 {
            &[][..]
        } else {
            core::slice::from_raw_parts(text, length)
        };
        let copy = match_arena_alloc_cstr(slice);
        (*entry).text = ApiString { data: copy, size: length };
        return;
    }
    clear_string(h,ptr::addr_of_mut!((*entry).text));
    let copy=(*h.input()).allocate(length+1).cast::<u8>();ptr::copy_nonoverlapping(text,copy,length);*copy.add(length)=0;
    (*entry).text=ApiString {data:copy,size:length};
});
export!(reovim_ins_compl_update_sequence_numbers,()->(),h,{
    let forward= *h.direction()==1;debug_assert!(forward || *h.direction() == -1);
    let mut entry=if forward {(**h.current()).previous} else {(**h.current()).next};
    let mut number=0;
    while !entry.is_null() && entry!= *h.first() {
        if (*entry).number != -1 {number=(*entry).number;break;}
        entry=if forward {(*entry).previous} else {(*entry).next};
    }
    if !entry.is_null() {
        entry=if forward {(*entry).next} else {(*entry).previous};
        while !entry.is_null() && (*entry).number == -1 {
            number+=1;(*entry).number=number;entry=if forward {(*entry).next} else {(*entry).previous};
        }
    }
});

unsafe fn local_callback(h: &CompleteHost, buffer: *mut c_void, index: usize) -> *mut Callback {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe { buffer.cast::<u8>().add(h.callback_offsets()[index]).cast() }
}
unsafe fn local_function(h: &CompleteHost, buffer: *mut c_void, index: usize) -> *mut u8 {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        *buffer
            .cast::<u8>()
            .add(h.function_offsets()[index])
            .cast::<*mut u8>()
    }
}
unsafe fn free_callback(h: &CompleteHost, callback: *mut Callback) {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        crate::value::expression::reovim_callback_free(h.expression(), callback);
    }
}
export!(reovim_clear_cpt_callbacks,(callbacks:*mut *mut Callback,count:i32)->(),h,{
    if callbacks.is_null() || (*callbacks).is_null() {return;}
    for index in 0..count {free_callback(h,(*callbacks).add(index as usize));}
    (*h.input()).free((*callbacks).cast());*callbacks=ptr::null_mut();
});
export!(reovim_copy_cpt_callbacks,(destination:*mut *mut Callback,destination_count:*mut i32,source:*mut Callback,count:i32)->(),h,{
    if count==0 {return;}
    reovim_clear_cpt_callbacks(destination,*destination_count,h);
    *destination=crate::allocation::xcalloc(count as usize,core::mem::size_of::<Callback>()).cast();
    *destination_count=count;
    for index in 0..count as usize {
        let callback=source.add(index);
        if (*callback).kind!=0 {crate::value::expression::reovim_callback_copy(h.expression(),(*destination).add(index),callback);}
    }
});
export!(reovim_copy_global_to_buflocal_cb,(global:*mut Callback,local:*mut Callback)->(),h,{
    free_callback(h,local);
    if (*global).kind!=0 {crate::value::expression::reovim_callback_copy(h.expression(),local,global);}
});
export!(reovim_set_buflocal_cfu_callback,(buffer:*mut c_void)->(),h,{
    reovim_copy_global_to_buflocal_cb(h.global_callbacks()[0],local_callback(h,buffer,0),h);
});
export!(reovim_set_buflocal_ofu_callback,(buffer:*mut c_void)->(),h,{
    reovim_copy_global_to_buflocal_cb(h.global_callbacks()[1],local_callback(h,buffer,1),h);
});
export!(reovim_set_buflocal_cpt_callbacks,(buffer:*mut c_void)->(),h,{
    if buffer.is_null() || *h.cached_count()==0 {return;}
    reovim_copy_cpt_callbacks(buffer.cast::<u8>().add(h.buffer_callbacks_offset()).cast(),buffer.cast::<u8>().add(h.buffer_callback_count_offset()).cast(),*h.cached_callbacks(),*h.cached_count(),h);
});
unsafe fn set_function(
    h: &CompleteHost,
    args: *mut crate::options::OptionSet,
    index: usize,
) -> *const u8 {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let buffer = (*args).buffer;
        let result = if (*args).flags & 2 != 0 {
            crate::options::reovim_option_set_callback_func(
                (*args).new.string.data,
                local_callback(h, buffer, index),
                h.options(),
            )
        } else {
            let result = crate::options::reovim_option_set_callback_func(
                (*args).new.string.data,
                h.global_callbacks()[index],
                h.options(),
            );
            if result == 1 && (*args).flags & 1 == 0 {
                reovim_copy_global_to_buflocal_cb(
                    h.global_callbacks()[index],
                    local_callback(h, buffer, index),
                    h,
                );
            }
            result
        };
        if result == 0 {
            h.invalid_argument()
        } else {
            ptr::null()
        }
    }
}
export!(reovim_did_set_completefunc,(args:*mut crate::options::OptionSet)->*const u8,h,{set_function(h,args,0)});
export!(reovim_did_set_omnifunc,(args:*mut crate::options::OptionSet)->*const u8,h,{set_function(h,args,1)});
export!(reovim_did_set_thesaurusfunc,(args:*mut crate::options::OptionSet)->*const u8,h,{
    let buffer=(*args).buffer;
    let result=if (*args).flags & 2!=0 {
        crate::options::reovim_option_set_callback_func(local_function(h,buffer,2),local_callback(h,buffer,2),h.options())
    } else {
        let result=crate::options::reovim_option_set_callback_func(*h.global_thesaurus(),h.global_callbacks()[2],h.options());
        if (*args).flags & 1==0 {free_callback(h,local_callback(h,buffer,2));}
        result
    };
    if result==0 {h.invalid_argument()} else {ptr::null()}
});
export!(reovim_set_cpt_callbacks,(args:*mut crate::options::OptionSet)->i32,h,{
    let buffer= *h.current_buffer();if buffer.is_null() {return 0;}
    let callbacks=buffer.cast::<u8>().add(h.buffer_callbacks_offset()).cast::<*mut Callback>();
    let count=buffer.cast::<u8>().add(h.buffer_callback_count_offset()).cast::<i32>();
    reovim_clear_cpt_callbacks(callbacks,*count,h);*count=0;
    let source_count=reovim_get_cpt_sources_count(h);if source_count==0 {return 1;}
    *callbacks=crate::allocation::xcalloc(source_count as usize,core::mem::size_of::<Callback>()).cast();*count=source_count;
    let mut source= *buffer.cast::<u8>().add(h.complete_option_offset()).cast::<*mut u8>();
    let mut text=[0u8;512];let mut index=0;
    while *source!=0 {
        while matches!(*source,44|32) {source=source.add(1);}
        if *source!=0 {
            let length=crate::options::reovim_copy_option_part(&mut source,text.as_mut_ptr(),512,c",".as_ptr().cast_mut().cast(),h.options());
            if length>0 && text[0]==b'F' && text[1]!=0 {
                let mut caret=text.as_mut_ptr();while *caret!=0 && *caret!=b'^' {caret=caret.add(1);}
                if *caret==b'^' {*caret=0;}
                let callback=(*callbacks).add(index);
                if crate::options::reovim_option_set_callback_func(text.as_mut_ptr().add(1),callback,h.options())!=1 {(*callback).kind=0;}
            }
            index+=1;
        }
    }
    if (*args).flags & 2==0 {reovim_copy_cpt_callbacks(h.cached_callbacks(),h.cached_count(),*callbacks,*count,h);}
    1
});
export!(reovim_set_ref_in_cpt_callbacks,(callbacks:*mut Callback,count:i32,copy_id:i32)->bool,_h,{
    if callbacks.is_null() {return false;}
    let evaluator=crate::input::state::state_hf::evaluator();
    for index in 0..count as usize {
        if crate::value::expression::evaluator::reovim_set_ref_in_callback(evaluator,callbacks.add(index),copy_id,ptr::null_mut(),ptr::null_mut()) {return true;}
    }
    false
});
export!(reovim_set_ref_in_insexpand_funcs,(copy_id:i32)->bool,h,{
    let evaluator=crate::input::state::state_hf::evaluator();
    for callback in h.global_callbacks() {
        if crate::value::expression::evaluator::reovim_set_ref_in_callback(evaluator,callback,copy_id,ptr::null_mut(),ptr::null_mut()) {return true;}
    }
    reovim_set_ref_in_cpt_callbacks(*h.cached_callbacks(),*h.cached_count(),copy_id,h)
});
export!(reovim_get_complete_funcname,(kind:i32)->*mut u8,h,{
    let index=match kind {12=>0,13=>1,266=>2,_=>return c"".as_ptr().cast_mut().cast()};
    let local=local_function(h,*h.current_buffer(),index);
    if index==2 && *local==0 {*h.global_thesaurus()} else {local}
});
export!(reovim_get_insert_callback,(kind:i32)->*mut Callback,h,{
    let index=match kind {12=>0,13=>1,_=>2};
    if index==2 && *local_function(h,*h.current_buffer(),index)==0 {h.global_callbacks()[2]} else {local_callback(h,*h.current_buffer(),index)}
});
export!(reovim_ins_compl_add_list,(list:*mut List)->(),h,{
    if list.is_null() {return;}
    let mut direction= *h.direction();let mut item=(*list).first;
    while !item.is_null() {
        if reovim_ins_compl_add_tv(ptr::addr_of_mut!((*item).value),direction,true,h)==1 {direction=1;}
        else if *h.did_error()!=0 {break;}
        item=(*item).next;
    }
});
export!(reovim_ins_compl_add_dict,(dict:*mut Dict)->(),h,{
    *h.refresh_always()=false;
    let refresh=crate::value::reovim_tv_dict_find(h.values(),dict,c"refresh".as_ptr().cast(),7);
    if !refresh.is_null() && (*refresh).value.kind==2 {
        let text=(*refresh).value.data.string;
        if !text.is_null() && core::ffi::CStr::from_ptr(text.cast()).to_bytes()==b"always" {*h.refresh_always()=true;}
    }
    let words=crate::value::reovim_tv_dict_find(h.values(),dict,c"words".as_ptr().cast(),5);
    if !words.is_null() && (*words).value.kind==4 {reovim_ins_compl_add_list((*words).value.data.list,h);}
});
export!(reovim_ins_compl_make_linear,()->(),h,{
    let first= *h.first();if first.is_null() || (*first).previous.is_null() {return;}
    (*(*first).previous).next=ptr::null_mut();(*first).previous=ptr::null_mut();
});
export!(reovim_ins_compl_addfrommatch,()->(),h,{
    let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();
    let length=(*cursor).col-*h.column();let shown= *h.shown();assert!(!shown.is_null());
    let mut text=(*shown).text.data;
    if (*shown).text.size as i32<=length {
        if (*shown).flags & 1==0 {return;}
        text=ptr::null_mut();let mut size=0;let mut entry=(*shown).next;
        while !entry.is_null() && entry!= *h.first() {
            if (*h.leader()).data.is_null() || reovim_ins_compl_equal(entry,(*h.leader()).data,(*h.leader()).size,h) {text=(*entry).text.data;size=(*entry).text.size;break;}
            entry=(*entry).next;
        }
        if text.is_null() || size as i32<=length {return;}
    }
    reovim_ins_compl_addleader(crate::utf8::reovim_utf_ptr2char(text.add(length as usize)),h);
});
export!(reovim_ins_compl_fixRedoBufForLeader,(argument:*mut u8)->(),h,{
    let text=if argument.is_null() {(*h.leader()).data} else {argument};if text.is_null() {return;}
    let original=(*h.original()).data;let mut length=0;
    if !original.is_null() {
        while *original.add(length)!=0 && *original.add(length)== *text.add(length) {length+=1;}
        if length>0 {length-=crate::value::mbyte::reovim_utf_head_off(original,original.add(length),(*h.options()).mbyte()) as usize;}
        let options=&*h.options();let mut remainder=original.add(length);
        while *remainder!=0 {
            super::buffer::reovim_AppendCharToRedobuff(h.backspace(),h.buffers());
            remainder=remainder.add(crate::grapheme::reovim_cluster_len(remainder,0,false,crate::options::retired::utf8proc_grapheme_break_stateful,*options.arabic_shape()!=0 && *options.terminal_bidi()==0) as usize);
        }
    }
    super::buffer::reovim_AppendToRedobuffLit(text.add(length),-1,h.buffers());
});

export!(reovim_get_leader_for_startcol,(entry:*mut Match,cached:bool)->*mut ApiString,h,{
    if entry.is_null() {clear_string(h,h.adjusted_leader());return ptr::null_mut();}
    let sources= *h.sources();
    if sources.is_null() || (*entry).source_index<0 {return h.leader();}
    let start= *sources.cast::<u8>().add((*entry).source_index as usize*h.source_stride()+h.source_column_offset()).cast::<i32>();
    if (*h.leader()).data.is_null() {return if start<0 || start>= *h.column() {h.original()} else {h.leader()};}
    if *h.column()<=0 {return h.leader();}
    if start>=0 && start<*h.column() {
        let length=(*h.column()-start) as usize+(*h.leader()).size;
        if cached && length==(*h.adjusted_leader()).size && !(*h.adjusted_leader()).data.is_null() {return h.adjusted_leader();}
        clear_string(h,h.adjusted_leader());reovim_prepend_startcol_text(h.adjusted_leader(),h.leader(),start,h);return h.adjusted_leader();
    }
    h.leader()
});
export!(reovim_set_fuzzy_score,()->(),h,{
    if (*h.first()).is_null() {return;}
    let use_leader= !(*h.leader()).data.is_null() && (*h.leader()).size>0;
    let mut pattern=if use_leader {(*h.leader()).data} else {
        if (*h.original()).data.is_null() || (*h.original()).size==0 {return;}
        (*h.original()).data
    };
    if use_leader {reovim_get_leader_for_startcol(ptr::null_mut(),true,h);}
    let leader=if use_leader {core::slice::from_raw_parts((*h.leader()).data,(*h.leader()).size)} else {&[]};
    let skip_missed=use_leader && LAST_FUZZY_SCORE.with_borrow(|last| last.as_ref().is_some_and(|last| leader.starts_with(last)));
    let mut entry= *h.first();
    loop {
        if use_leader {pattern=(*reovim_get_leader_for_startcol(entry,true,h)).data;}
        if !(skip_missed && (*entry).score==i32::MIN) {(*entry).score=(*h.options()).fuzzy_string_match((*entry).text.data,pattern);}
        entry=(*entry).next;if entry.is_null() || entry== *h.first() {break;}
    }
    LAST_FUZZY_SCORE.with_borrow_mut(|last| *last=use_leader.then(|| leader.to_vec()));
});
thread_local! {
    /// The leader of the last fuzzy scoring. A fuzzy pattern matches as a subsequence,
    /// so a leader that extends it cannot match an entry it missed: those keep
    /// `i32::MIN` without a new match. Adding a match forgets it.
    static LAST_FUZZY_SCORE: core::cell::RefCell<Option<Vec<u8>>> = const { core::cell::RefCell::new(None) };
}
export!(reovim_ins_compl_update_shown_match,()->(),h,{
    reovim_get_leader_for_startcol(ptr::null_mut(),true,h);
    let mut leader=reovim_get_leader_for_startcol(*h.shown(),true,h);
    while !reovim_ins_compl_equal(*h.shown(),(*leader).data,(*leader).size,h) && !(**h.shown()).next.is_null() && (**h.shown()).next!= *h.first() {
        *h.shown()=(**h.shown()).next;leader=reovim_get_leader_for_startcol(*h.shown(),true,h);
    }
    if *h.shown_direction()== -1 && !reovim_ins_compl_equal(*h.shown(),(*leader).data,(*leader).size,h) && ((**h.shown()).next.is_null() || (**h.shown()).next== *h.first()) {
        while !reovim_ins_compl_equal(*h.shown(),(*leader).data,(*leader).size,h) && !(**h.shown()).previous.is_null() && (**h.shown()).previous!= *h.first() {
            *h.shown()=(**h.shown()).previous;leader=reovim_get_leader_for_startcol(*h.shown(),true,h);
        }
    }
});
export!(reovim_quote_meta,(destination:*mut u8,source:*mut u8,length:i32)->u32,h,{
    let mut output=destination;let mut source=source;let mut left=length;let mut size=(length as u32).wrapping_add(1);
    let options=&*h.options();
    while left>0 {
        left-=1;
        let dictionary=matches!(*h.mode(),265|266);
        let quote=match *source {
            b'.'|b'*'|b'['=>!dictionary && crate::options::reovim_magic_isset(h.options()),
            b'~'=>crate::options::reovim_magic_isset(h.options()) && !dictionary,
            b'\\'=>!dictionary,b'^'|b'$'=>true,_=>false,
        };
        if quote {size=size.wrapping_add(1);if !output.is_null() {*output=b'\\';output=output.add(1);}}
        if !output.is_null() {*output= *source;output=output.add(1);}
        let trailing=crate::grapheme::reovim_cluster_len(source,0,false,crate::options::retired::utf8proc_grapheme_break_stateful,*options.arabic_shape()!=0 && *options.terminal_bidi()==0)-1;
        if trailing>0 && left>=trailing {
            for _ in 0..trailing {left-=1;source=source.add(1);if !output.is_null() {*output= *source;output=output.add(1);}}
        }
        source=source.add(1);
    }
    if !output.is_null() {*output=0;}
    size
});
export!(reovim_free_cptext,(text:*const *mut u8)->(),h,{
    if !text.is_null() {for index in 0..4 {(*h.input()).free((*text.add(index)).cast());}}
});
unsafe fn advance_cluster(h: &CompleteHost, text: *mut u8) -> *mut u8 {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let options = &*h.options();
        text.add(crate::grapheme::reovim_cluster_len(
            text,
            0,
            false,
            crate::options::retired::utf8proc_grapheme_break_stateful,
            *options.arabic_shape() != 0 && *options.terminal_bidi() == 0,
        ) as usize)
    }
}
export!(reovim_ins_compl_longest_match,(entry:*mut Match)->(),h,{
    let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();
    if (*h.leader()).data.is_null() {
        *h.leader()=(*entry).text;
        if !(*entry).text.data.is_null() {
            let data=(*h.input()).allocate((*entry).text.size+1).cast::<u8>();
            ptr::copy_nonoverlapping((*entry).text.data,data,(*entry).text.size);*data.add((*entry).text.size)=0;(*h.leader()).data=data;
        }
        let had_match=(*cursor).col>*h.column();
        reovim_ins_compl_longest_insert((*h.leader()).data,h);if !had_match {reovim_ins_compl_delete(false,h);}
        *h.used_match()=false;return;
    }
    let mut prefix=(*h.leader()).data;let mut text=(*entry).text.data;
    while *prefix!=0 {
        let mut left=crate::utf8::reovim_utf_ptr2char(prefix);let mut right=crate::utf8::reovim_utf_ptr2char(text);
        if (*entry).flags & 16!=0 {left=crate::value::mbyte::reovim_mb_tolower(left,(*h.options()).mbyte());right=crate::value::mbyte::reovim_mb_tolower(right,(*h.options()).mbyte());}
        if left!=right {break;}
        prefix=advance_cluster(h,prefix);text=advance_cluster(h,text);
    }
    if *prefix!=0 {
        *prefix=0;(*h.leader()).size=prefix.offset_from((*h.leader()).data) as usize;
        let had_match=(*cursor).col>*h.column();
        reovim_ins_compl_longest_insert((*h.leader()).data,h);if !had_match {reovim_ins_compl_delete(false,h);}
    }
    *h.used_match()=false;
});

unsafe fn fuzzy(h: &CompleteHost) -> bool {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe { completion_flags(h) & h.fuzzy() != 0 && *h.mode() != 266 }
}
unsafe fn duplicate(h: &CompleteHost, text: *const u8, length: usize) -> *mut u8 {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let copy = (*h.input()).allocate(length + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text, copy, length);
        *copy.add(length) = 0;
        copy
    }
}
export!(reovim_ins_compl_add,(text:*mut u8,length:i32,filename:*mut u8,display:*const *mut u8,display_allocated:bool,user_data:*mut Value,direction:i32,flags:i32,allow_duplicate:bool,highlight:*const i32,score:i32)->i32,h,{
    let direction=if direction==0 {*h.direction()} else {direction};let mut flags=flags;
    if flags & 32!=0 {super::os::reovim_fast_breakcheck(super::reader::rh_hf::os());} else {super::os::reovim_os_breakcheck(super::reader::rh_hf::os());}
    if *h.interrupted() {if display_allocated {reovim_free_cptext(display,h);}return 0;}
    let length=if length<0 {crate::garray::string_len(text) as i32} else {length};
    if (*h.first()).is_null() {
        compl_index_clear();
        match_arena_clear();
    } else if !allow_duplicate
        && let Some(entry) = compl_index_find(text, length as usize)
    {
        if (*h.autocomplete() || completion_flags(h) & h.nearest() != 0)
            && !fuzzy(h)
            && score > 0
            && score < (*entry).score
        {
            (*entry).score = score;
        }
        if display_allocated {
            reovim_free_cptext(display, h);
        }
        return 2;
    }
    reovim_ins_compl_del_pum(h);
    LAST_PUM_FILTER.with_borrow_mut(|last| *last=None);
    let text_bytes = if text.is_null() || length == 0 {
        &[][..]
    } else {
        core::slice::from_raw_parts(text, length as usize)
    };
    let text_ptr = match_arena_alloc_cstr(text_bytes);
    let current = *h.current();
    let filename_ptr = if !filename.is_null()
        && !current.is_null()
        && !(*current).filename.is_null()
        && core::ffi::CStr::from_ptr(filename.cast())
            == core::ffi::CStr::from_ptr((*current).filename.cast())
    {
        (*current).filename
    } else if !filename.is_null() {
        flags |= 2;
        let fname_bytes = core::ffi::CStr::from_ptr(filename.cast()).to_bytes();
        match_arena_alloc_cstr(fname_bytes)
    } else {
        ptr::null_mut()
    };
    let mut display_ptrs = [ptr::null_mut(); 4];
    if !display.is_null() {
        for (index, slot) in display_ptrs.iter_mut().enumerate() {
            let item_text = *display.add(index);
            if item_text.is_null() {
                continue;
            }
            if *item_text != 0 {
                let slice = core::ffi::CStr::from_ptr(item_text.cast()).to_bytes();
                *slot = match_arena_alloc_cstr(slice);
            }
            if display_allocated {
                (*h.input()).free(item_text.cast());
            }
        }
    }
    let owned_user_data = if !user_data.is_null() {
        *user_data
    } else {
        Value {
            kind: 0,
            lock: 0,
            data: crate::value::Payload {
                pointer: ptr::null_mut(),
            },
        }
    };
    let entry = match_arena_alloc_match(Match {
        next: ptr::null_mut(),
        previous: ptr::null_mut(),
        matched_next: ptr::null_mut(),
        text: ApiString {
            data: text_ptr,
            size: length as usize,
        },
        display: display_ptrs,
        user_data: owned_user_data,
        filename: filename_ptr,
        flags,
        number: if flags & 1 != 0 { 0 } else { -1 },
        score,
        in_array: false,
        abbreviation_highlight: if highlight.is_null() { -1 } else { *highlight },
        kind_highlight: if highlight.is_null() { -1 } else { *highlight.add(1) },
        source_index: *h.source_index(),
    });
    LAST_FUZZY_SCORE.with_borrow_mut(|last| *last=None);
    if flags & 1 == 0 {
        compl_index_insert_text(entry);
    }
    if (*h.first()).is_null() {(*entry).next=ptr::null_mut();(*entry).previous=ptr::null_mut();}
    else if fuzzy(h) && score!=i32::MIN && *h.longest() {
        let first = *h.first();
        let after = compl_index_fuzzy_insert_after(first, score, entry);
        let next = (*after).next;
        (*entry).previous = after;
        (*entry).next = if next.is_null() { first } else { next };
    } else {
        if flags & 1 == 0 {
            compl_index_invalidate_fuzzy();
        }
        if direction==1 {(*entry).next=(*current).next;(*entry).previous=current;}
        else {(*entry).next=current;(*entry).previous=(*current).previous;}
    }
    if !(*entry).next.is_null() {(*(*entry).next).previous=entry;}
    if !(*entry).previous.is_null() {(*(*entry).previous).next=entry;} else {*h.first()=entry;}
    *h.current()=entry;
    let preinsert_longest= *h.autocomplete() && completion_flags(h) & (h.longest_flag()|h.preinsert()|h.fuzzy())==h.longest_flag();
    if *h.longest() && flags & 1==0 && !fuzzy(h) && !preinsert_longest && *h.mode()!=266 {reovim_ins_compl_longest_match(entry,h);}
    1
});
export!(reovim_ins_compl_add_tv,(value:*mut Value,direction:i32,fast:bool)->i32,h,{
    let mut flags=if fast {32} else {0};let mut highlight=[-1i32;2];
    let mut user_data=Value{kind:0,lock:0,data:crate::value::Payload{pointer:ptr::null_mut()}};
    if (*value).kind==5 && !(*value).data.dict.is_null() {
        let dict=(*value).data.dict;
        let word=h.dictionary_string(dict,c"word".as_ptr().cast(),false);
        let empty=crate::value::reovim_tv_dict_get_number_def(h.values(),dict,c"empty".as_ptr().cast(),0)!=0;
        if word.is_null() || (!empty && *word==0) {
            return 0;
        }
        // Copy word and display fields into thread-local scratch so we avoid 4x xmalloc/xfree
        // per dict item while protecting against shared `dictionary_number_buffer` reuse.
        let mut word_range = (0usize, 0usize);
        let mut disp_ranges = [None::<usize>; 4];
        ADD_TV_SCRATCH.with_borrow_mut(|scratch| {
            scratch.clear();
            let wb = core::ffi::CStr::from_ptr(word.cast()).to_bytes();
            word_range = (0, wb.len());
            scratch.extend_from_slice(wb);
            scratch.push(0);
            for (slot, key) in [
                (0usize, c"abbr"),
                (2usize, c"menu"),
                (1usize, c"kind"),
                (3usize, c"info"),
            ] {
                let s = h.dictionary_string(dict, key.as_ptr().cast(), false);
                if !s.is_null() && *s != 0 {
                    let start = scratch.len();
                    scratch.extend_from_slice(core::ffi::CStr::from_ptr(s.cast()).to_bytes());
                    scratch.push(0);
                    disp_ranges[slot] = Some(start);
                }
            }
        });
        for (index,key) in [c"abbr_hlgroup",c"kind_hlgroup"].into_iter().enumerate() {
            let name=h.dictionary_string(dict,key.as_ptr().cast(),false);
            if !name.is_null() && *name!=0 {highlight[index]=h.highlight(name);}
        }
        crate::value::reovim_tv_dict_get_tv(h.values(),dict,c"user_data".as_ptr().cast(),&mut user_data);
        if crate::value::reovim_tv_dict_get_number_def(h.values(),dict,c"icase".as_ptr().cast(),0)!=0 {flags|=16;}
        let allow_duplicate=crate::value::reovim_tv_dict_get_number_def(h.values(),dict,c"dup".as_ptr().cast(),0)!=0;
        if !h.dictionary_string(dict,c"equal".as_ptr().cast(),false).is_null() && crate::value::reovim_tv_dict_get_number_def(h.values(),dict,c"equal".as_ptr().cast(),0)!=0 {flags|=8;}
        let (word_ptr, display_ptrs) = ADD_TV_SCRATCH.with_borrow_mut(|scratch| {
            let base = scratch.as_mut_ptr();
            let wp = base.add(word_range.0);
            let mut dp = [ptr::null_mut(); 4];
            for (i, off) in disp_ranges.iter().enumerate() {
                if let Some(o) = *off {
                    dp[i] = base.add(o);
                }
            }
            (wp, dp)
        });
        let result=reovim_ins_compl_add(word_ptr,word_range.1 as i32,ptr::null_mut(),display_ptrs.as_ptr(),false,&mut user_data,direction,flags,allow_duplicate,highlight.as_ptr(),i32::MIN,h);
        if result!=1 {crate::value::typval_retired::entry_tv_clear(&mut user_data);}
        return result;
    }
    let word=crate::value::typval_retired::reovim_value_string(value,ptr::null_mut(),true).cast_mut();
    if word.is_null() || *word==0 {
        return 0;
    }
    let result=reovim_ins_compl_add(word,-1,ptr::null_mut(),ptr::null(),false,&mut user_data,direction,flags,false,highlight.as_ptr(),i32::MIN,h);
    if result!=1 {crate::value::typval_retired::entry_tv_clear(&mut user_data);}
    result
});

export!(reovim_ins_compl_infercase_gettext,(text:*const u8,character_count:i32,original_count:i32,minimum:i32,to_free:*mut *mut u8)->*mut u8,h,{
    let mut wide = Vec::with_capacity(character_count.max(0) as usize);
    let mut source=text.cast_mut();
    for _ in 0..character_count.max(0) as usize {wide.push(crate::utf8::reovim_utf_ptr2char(source));source=advance_cluster(h,source);}
    let mut has_lower=false;source=(*h.original()).data;
    for index in 0..minimum.max(0) as usize {
        let character=crate::utf8::reovim_utf_ptr2char(source);source=advance_cluster(h,source);
        if h.is_lower(character) {
            has_lower=true;
            if h.is_upper(wide[index]) {
                for slot in &mut wide[original_count.max(0) as usize..character_count.max(0) as usize] {*slot=crate::value::mbyte::reovim_mb_tolower(*slot,(*h.options()).mbyte());}
                break;
            }
        }
    }
    if !has_lower {
        let mut was_letter=false;source=(*h.original()).data;
        for index in 0..minimum.max(0) as usize {
            let character=crate::utf8::reovim_utf_ptr2char(source);source=advance_cluster(h,source);
            if was_letter && h.is_upper(character) && h.is_lower(wide[index]) {
                for slot in &mut wide[original_count.max(0) as usize..character_count.max(0) as usize] {*slot=crate::value::mbyte::reovim_mb_toupper(*slot,(*h.options()).mbyte());}
                break;
            }
            was_letter=h.is_lower(character) || h.is_upper(character);
        }
    }
    source=(*h.original()).data;
    for slot in wide.iter_mut().take(minimum.max(0) as usize) {
        let character=crate::utf8::reovim_utf_ptr2char(source);source=advance_cluster(h,source);
        if h.is_lower(character) {*slot=crate::value::mbyte::reovim_mb_tolower(*slot,(*h.options()).mbyte());}
        else if h.is_upper(character) {*slot=crate::value::mbyte::reovim_mb_toupper(*slot,(*h.options()).mbyte());}
    }
    let arrays=(*h.values()).array();
    let mut array=crate::garray::GArray{len:0,maxlen:0,itemsize:1,growsize:500,data:ptr::null_mut()};
    let mut output=h.io_buffer();let mut index=0;
    while index<wide.len() {
        if !array.data.is_null() {
            crate::garray::reovim_ga_grow(arrays,&mut array,10);
            output=array.data.add(array.len as usize);array.len+=crate::unicode::reovim_utf_char2bytes(wide[index],output);index+=1;
        } else if output.offset_from(h.io_buffer())+6>=h.io_capacity() as isize {
            crate::garray::reovim_ga_grow(arrays,&mut array,h.io_capacity());
            *output=0;let size=crate::garray::string_len(h.io_buffer())+1;ptr::copy_nonoverlapping(h.io_buffer(),array.data,size);array.len=output.offset_from(h.io_buffer()) as i32;
        } else {output=output.add(crate::unicode::reovim_utf_char2bytes(wide[index],output) as usize);index+=1;}
    }
    if !array.data.is_null() {*to_free=array.data;array.data} else {*output=0;h.io_buffer()}
});
export_c!(reovim_ins_compl_add_infercase,(text:*mut u8,length:i32,ignore_case:bool,filename:*mut u8,direction:i32,continuation:bool,score:i32)->i32,h,{
    let mut text=text;let mut to_free=ptr::null_mut();
    if *h.ignore_case()!=0 && *(*h.current_buffer()).cast::<u8>().add(h.buffer_infer_case_offset()).cast::<i32>()!=0 && length>0 {
        let mut source=text;let mut count=0;
        while *source!=0 {source=advance_cluster(h,source);count+=1;}
        let mut source=(*h.original()).data;let mut original_count=0;
        while *source!=0 {source=advance_cluster(h,source);original_count+=1;}
        text=reovim_ins_compl_infercase_gettext(text,count,original_count,count.min(original_count),&mut to_free,h);
    }
    let flags=(if continuation {4} else {0}) | (if ignore_case {16} else {0});
    let result=reovim_ins_compl_add(text,length,filename,ptr::null(),false,ptr::null_mut(),direction,flags,false,ptr::null(),score,h);
    (*h.input()).free(to_free.cast());result
});
export!(reovim_ins_compl_add_matches,(count:i32,matches:*mut *mut u8,ignore_case:i32)->(),h,{
    let mut direction= *h.direction();
    for index in 0..count.max(0) as usize {
        let result=reovim_ins_compl_add(*matches.add(index),-1,ptr::null_mut(),ptr::null(),false,ptr::null_mut(),direction,32 | if ignore_case!=0 {16} else {0},false,ptr::null(),i32::MIN,h);
        if result==0 {break;}
        if result==1 {direction=1;}
    }
    if count>0 && !matches.is_null() {
        for index in (0..count as usize).rev() {(*h.input()).free((*matches.add(index)).cast());}
        (*h.input()).free(matches.cast());
    }
});
export!(reovim_cpt_sources_clear,()->(),h,{
    (*h.input()).free((*h.sources()).cast());*h.sources().cast_mut()=ptr::null_mut();*h.source_index().cast_mut()= -1;*h.source_count()=0;
});
export!(reovim_setup_cpt_sources,()->(),h,{
    reovim_cpt_sources_clear(h);let count=reovim_get_cpt_sources_count(h);if count==0 {return;}
    let sources=crate::allocation::xcalloc(count as usize,core::mem::size_of::<Source>()).cast::<Source>();*h.sources().cast_mut()=sources.cast();
    let mut source= *(*h.current_buffer()).cast::<u8>().add(h.complete_option_offset()).cast::<*mut u8>();
    let mut index=0;
    while *source!=0 {
        while matches!(*source,44|32) {source=source.add(1);}
        if *source!=0 {
            (*sources.add(index)).flag= *source as i8;let mut text=[0u8;512];
            let length=crate::options::reovim_copy_option_part(&mut source,text.as_mut_ptr(),512,c",".as_ptr().cast_mut().cast(),h.options());
            if length>0 {
                let mut caret=text.as_ptr();while *caret!=0 && *caret!=b'^' {caret=caret.add(1);}
                if *caret==b'^' {(*sources.add(index)).maximum_matches=atoi(caret.add(1).cast());}
            }
            index+=1;
        }
    }
    *h.source_count()=count;
});
export!(reovim_get_callback_if_cpt_func,(text:*mut u8,index:i32)->*mut Callback,h,{
    if *text==b'o' {return local_callback(h,*h.current_buffer(),1);}
    if *text==b'F' {
        if !matches!(*text.add(1),44|0) {
            let callbacks= *(*h.current_buffer()).cast::<u8>().add(h.buffer_callbacks_offset()).cast::<*mut Callback>();
            let callback=callbacks.add(index as usize);return if (*callback).kind!=0 {callback} else {ptr::null_mut()};
        }
        return local_callback(h,*h.current_buffer(),0);
    }
    ptr::null_mut()
});
export!(reovim_prepare_cpt_compl_funcs,()->(),h,{
    let original= *(*h.current_buffer()).cast::<u8>().add(h.complete_option_offset()).cast::<*mut u8>();
    let text=duplicate(h,original,crate::garray::string_len(original));reovim_strip_caret_numbers_in_place(text,h);
    let mut source=text;let mut index=0;
    while *source!=0 {
        while matches!(*source,44|32) {source=source.add(1);}
        if *source==0 {break;}
        let callback=reovim_get_callback_if_cpt_func(source,index,h);
        if !callback.is_null() {
            let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();
            let mut start=0;
            let result=reovim_get_userdefined_compl_info((*cursor).col,callback,&mut start,h);
            if result==0 {
                if start== -3 {(*(*h.sources()).cast::<Source>().add(index as usize)).refresh_always=false;} else {start= -2;}
            } else {
                // User completion may replace the current window.
                let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();
                if start<0 || start>(*cursor).col {start=(*cursor).col;}
            }
            (*(*h.sources()).cast::<Source>().add(index as usize)).start_column=start;
        } else {(*(*h.sources()).cast::<Source>().add(index as usize)).start_column= -3;}
        crate::options::reovim_copy_option_part(&mut source,h.io_buffer(),h.io_capacity() as usize,c",".as_ptr().cast_mut().cast(),h.options());index+=1;
    }
    (*h.input()).free(text.cast());
});
export!(reovim_ins_compl_use_match,(key:i32)->bool,h,{
    if h.navigation_keys().contains(&key) {return false;}
    if h.deferred_keys().contains(&key) {*h.popup_wants_active() && *h.popup_wants_insert()} else {true}
});

export!(reovim_ins_compl_clear,()->(),h,{
    *h.continuation().cast_mut()=0;*h.started()=false;*h.matches()=0;*h.selected().cast_mut()= -1;*h.insertion_end()=0;
    *h.completion_window()=ptr::null_mut();*h.completion_buffer()=ptr::null_mut();
    clear_string(h,h.pattern());clear_string(h,h.leader());*h.extra_submode()=ptr::null_mut();
    clear_extmarks(h);clear_string(h,h.original());
    *h.enter_selects()=false;reovim_cpt_sources_clear(h);*h.autocomplete().cast_mut()=false;*h.nonkeyword().cast_mut()=false;*h.best_count()=0;
    h.completed_item(crate::value::reovim_tv_dict_alloc_lock(h.values(),2));
});
export!(reovim_ins_compl_restart,()->(),h,{
    (*crate::input::buffer::buffer_hf::state()).update_screen();reovim_ins_compl_free(h);
    *h.started()=false;*h.matches()=0;*h.continuation().cast_mut()=0;*h.continuation_mode()=0;
    reovim_cpt_sources_clear(h);*h.autocomplete().cast_mut()=false;*h.nonkeyword().cast_mut()=false;*h.best_count()=0;
});
unsafe fn preinsert_longest(h: &CompleteHost) -> bool {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        *h.autocomplete()
            && completion_flags(h) & (h.longest_flag() | h.preinsert() | h.fuzzy())
                == h.longest_flag()
    }
}
unsafe fn preinsert_effect(h: &CompleteHost) -> bool {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        if !reovim_ins_compl_has_preinsert(h) && !preinsert_longest(h) {
            return false;
        }
        let cursor = (*crate::input::buffer::buffer_hf::current_window())
            .cast::<u8>()
            .add(crate::input::buffer::WINDOW_CURSOR)
            .cast::<crate::value::mbyte::Position>();
        (*cursor).col < *h.insertion_end()
    }
}
unsafe fn need_restart(h: &CompleteHost) -> bool {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe { *h.was_interrupted() || (matches!(*h.mode(), 12 | 13) && *h.refresh_always()) }
}
export!(reovim_ins_compl_addleader,(character:i32)->(),h,{
    if preinsert_effect(h) {reovim_ins_compl_delete(false,h);}
    if super::edit::arrow::reovim_stop_arrow(&raw const crate::input::edit::retired::reovim_insert_arrow_host)==0 {return;}
    let mut bytes=[0u8;7];let length=crate::unicode::reovim_utf_char2bytes(character,bytes.as_mut_ptr());
    if length>1 {bytes[length as usize]=0;crate::storage::change::reovim_change_insert_character_bytes(bytes.as_mut_ptr(),length as usize,(&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>());} else {crate::storage::change::reovim_change_insert_character(character,(&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>());}
    if need_restart(h) {reovim_ins_compl_restart(h);}
    clear_string(h,h.leader());
    let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();
    let length=((*cursor).col-*h.column()) as usize;let line=h.current_line();
    *h.leader()=ApiString{data:duplicate(h,line.add(*h.column() as usize),length),size:length};reovim_ins_compl_new_leader(h);
});
export!(reovim_ins_compl_col_range_attr,(line:i32,column:i32)->i32,h,{
    let has_preinsert=reovim_ins_compl_has_preinsert(h) || preinsert_longest(h);
    if fuzzy(h) || (!*h.highlight_longest() && preinsert_longest(h)) {return -1;}
    let name=if has_preinsert {c"PreInsert"} else {c"ComplMatchIns"};let attribute=h.highlight(name.as_ptr().cast());
    if attribute==0 {return -1;}
    let leader=if !(*h.leader()).data.is_null() {h.leader()} else {h.original()};let start= *h.column()+(*leader).size as i32;
    let shown= *h.shown();let text=core::ffi::CStr::from_ptr((*shown).text.data.cast()).to_bytes();
    if !text.contains(&10) {return if column>=start && column<*h.insertion_end() {attribute} else {-1};}
    let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();
    if (line== *h.completion_line() && column>=start && column<h.maximum_column()) || (line>*h.completion_line() && line<(*cursor).line) || (line==(*cursor).line && column<= *h.insertion_end()) {attribute} else {-1}
});
export!(reovim_do_autocmd_completedone,(key:i32,mode:i32,word:*mut u8)->(),h,{
    use crate::value::expression::evaluator::parser::{SavedEvent,reovim_get_v_event,reovim_restore_v_event};
    let evaluator=crate::input::state::state_hf::evaluator();let mut saved:SavedEvent=core::mem::zeroed();let event=reovim_get_v_event(evaluator,&mut saved);
    let mode=mode & !256;let name= *h.mode_names().add(mode as usize);
    let word_text=if word.is_null() {c"".as_ptr().cast()} else {word};let mode_text=if name.is_null() {c"".as_ptr().cast()} else {name};
    crate::value::reovim_tv_dict_add_str_len(h.values(),event,c"complete_word".as_ptr().cast(),13,word_text,-1);
    crate::value::reovim_tv_dict_add_str_len(h.values(),event,c"complete_type".as_ptr().cast(),13,mode_text,-1);
    let reason=if key==25 || !word.is_null() {c"accept"} else if key==5 {c"cancel"} else {c"discard"};
    crate::value::reovim_tv_dict_add_str_len(h.values(),event,c"reason".as_ptr().cast(),6,reason.as_ptr().cast(),-1);
    crate::value::reovim_tv_dict_set_keys_readonly(h.values(),event);h.completion_event(false);reovim_restore_v_event(evaluator,event,&mut saved);
});
export!(reovim_trigger_complete_changed_event,(current:i32)->(),h,{
    use crate::value::expression::evaluator::parser::{SavedEvent,reovim_get_v_event,reovim_restore_v_event};
    if *h.event_recursive() {return;}
    let item=if current<0 {crate::value::reovim_tv_dict_alloc(h.values())} else {reovim_ins_compl_dict_alloc(*h.current(),h)};
    let evaluator=crate::input::state::state_hf::evaluator();let mut saved:SavedEvent=core::mem::zeroed();let event=reovim_get_v_event(evaluator,&mut saved);
    crate::value::reovim_tv_dict_add_dict(h.values(),event,c"completed_item".as_ptr().cast(),14,item);
    h.popup_event_info(event);crate::value::reovim_tv_dict_set_keys_readonly(h.values(),event);
    *h.event_recursive()=true;*h.text_lock()+=1;h.completion_event(true);*h.text_lock()-=1;*h.event_recursive()=false;
    reovim_restore_v_event(evaluator,event,&mut saved);
});

unsafe fn field<T: Copy>(base: *mut c_void, offset: usize) -> T {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe { *base.cast::<u8>().add(offset).cast::<T>() }
}
export!(reovim_ins_compl_next_buf,(buffer:*mut c_void,flag:i32)->*mut c_void,h,{
    let mut buffer=buffer;
    if flag==b'w' as i32 {
        if buffer== *h.current_buffer() || !h.window_valid(*h.scan_window()) {*h.scan_window()= *crate::input::buffer::buffer_hf::current_window();}
        assert!(!(*h.scan_window()).is_null());
        loop {
            let next=field::<*mut c_void>(*h.scan_window(),h.window_scan_offsets()[0]);*h.scan_window()=if next.is_null() {*h.first_window()} else {next};
            let scanned=field::<bool>(field::<*mut c_void>(*h.scan_window(),h.window_scan_offsets()[1]),h.buffer_scan_offsets()[1]);
            if *h.scan_window()== *crate::input::buffer::buffer_hf::current_window() || (!scanned && field::<bool>(*h.scan_window(),h.window_scan_offsets()[2])) {break;}
        }
        buffer=field(*h.scan_window(),h.window_scan_offsets()[1]);
    } else {
        loop {
            let next=field::<*mut c_void>(buffer,h.buffer_scan_offsets()[0]);buffer=if next.is_null() {*h.first_buffer()} else {next};
            if buffer== *h.current_buffer() {break;}
            let listed=field::<i32>(buffer,h.buffer_scan_offsets()[2])!=0;
            let skip=if flag==b'U' as i32 {listed} else {!listed || field::<*mut c_void>(buffer,h.buffer_scan_offsets()[3]).is_null()!=(flag==b'u' as i32)};
            if !skip && !field::<bool>(buffer,h.buffer_scan_offsets()[1]) {break;}
        }
    }
    buffer
});
export!(reovim_get_next_bufname_token,()->(),h,{
    let mut buffer= *h.first_buffer();
    while !buffer.is_null() {
        let name=field::<*mut u8>(buffer,h.buffer_scan_offsets()[4]);
        if field::<i32>(buffer,h.buffer_scan_offsets()[2])!=0 && !name.is_null() {
            let tail=h.path_tail(name);
            if strncmp(tail.cast(),(*h.original()).data.cast(),(*h.original()).size)==0 {
                reovim_ins_compl_add(tail,crate::garray::string_len(tail) as i32,ptr::null_mut(),ptr::null(),false,ptr::null_mut(),0,if *h.ignore_case()!=0 {16} else {0},false,ptr::null(),i32::MIN,h);
            }
        }
        buffer=field(buffer,h.buffer_scan_offsets()[0]);
    }
});
export!(reovim_ins_compl_expand_multiple,(text:*mut u8)->(),h,{
    let mut start=text;let mut current=text;let indent=h.indentation();
    while *current!=0 {
        if *current==10 {
            if current>start {crate::storage::change::reovim_change_insert_character_bytes(start,current.offset_from(start) as usize,(&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>());}
            crate::storage::change::open::reovim_change_open_line(1,h.open_line_flags(),indent,ptr::null_mut());start=current.add(1);
        }
        current=current.add(1);
    }
    if current>start {crate::storage::change::reovim_change_insert_character_bytes(start,current.offset_from(start) as usize,(&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>());}
    let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();*h.insertion_end()=(*cursor).col;
});
export!(reovim_ins_compl_insert_bytes,(text:*mut u8,length:i32)->(),h,{
    let length=if length== -1 {crate::garray::string_len(text) as i32} else {length};assert!(length>=0);
    crate::storage::change::reovim_change_insert_bytes(text,length as usize,(&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>());
    let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();*h.insertion_end()=(*cursor).col;
});
export!(reovim_get_wholeline_compl_info,(line:*mut u8,column:i32)->i32,h,{
    let mut white=0;while matches!(*line.add(white),32|9) {white+=1;}
    *h.column().cast_mut()=white as i32;*h.length()=(column-*h.column()).max(0);
    if *h.ignore_case()!=0 {
        let folded=h.fold_case(line.add(white),*h.length(),ptr::null_mut(),0);
        *h.pattern()=ApiString{data:folded,size:if folded.is_null() {0} else {crate::garray::string_len(folded)}};
    } else {*h.pattern()=ApiString{data:duplicate(h,line.add(white),*h.length() as usize),size:*h.length() as usize};}
    1
});
export!(reovim_get_spell_compl_info,(start:i32,column:i32)->i32,h,{
    if *h.spell_bad_length()>0 {assert!(*h.spell_bad_length()<=i32::MAX as usize);*h.column().cast_mut()=column-*h.spell_bad_length() as i32;}
    else {*h.column().cast_mut()=h.spell_start(start);}
    if *h.column()>=start {*h.length()=0;*h.column().cast_mut()=column;}
    else {h.spell_capital(*h.column());*h.length()=column-*h.column();}
    let line=h.current_line();*h.pattern()=ApiString{data:duplicate(h,line.add(*h.column() as usize),*h.length() as usize),size:*h.length() as usize};1
});
export!(reovim_set_compl_globals,(start:i32,column:i32,source_completion:bool)->(),h,{
    if source_completion {
        clear_string(h,h.source_pattern());
        if start<*h.column() {reovim_prepend_startcol_text(h.source_pattern(),h.original(),start,h);return;}
        *h.source_pattern()= *h.original();
        if !(*h.original()).data.is_null() {(*h.source_pattern()).data=duplicate(h,(*h.original()).data,(*h.original()).size);}
    } else {
        let start=if start<0 || start>column {column} else {start};let line=h.current_line();let length=column-start;
        *h.pattern()=ApiString{data:duplicate(h,line.add(start as usize),length as usize),size:length as usize};*h.column().cast_mut()=start;*h.length()=length;
    }
});
export!(reovim_show_pum,(previous_row:i32,previous_left:i32)->(),h,{
    let disabled= *h.redraw_disabled();*h.redraw_disabled()=0;h.set_cursor();
    let window= *crate::input::buffer::buffer_hf::current_window();
    if previous_row!=field::<i32>(window,h.window_scan_offsets()[3]) || previous_left!=field::<i32>(window,h.window_scan_offsets()[4]) {reovim_ins_compl_del_pum(h);}
    reovim_ins_compl_show_pum(h);h.set_cursor();*h.redraw_disabled()=disabled;
});

unsafe extern "C" fn compare_fuzzy(left: *const c_void, right: *const c_void) -> i32 {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let a = (*left.cast::<Match>()).score;
        let b = (*right.cast::<Match>()).score;
        if b > a {
            1
        } else if b < a {
            -1
        } else {
            0
        }
    }
}
unsafe extern "C" fn compare_nearest(left: *const c_void, right: *const c_void) -> i32 {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let a = (*left.cast::<Match>()).score;
        let b = (*right.cast::<Match>()).score;
        if a == i32::MIN || b == i32::MIN {
            0
        } else if a > b {
            1
        } else if a < b {
            -1
        } else {
            0
        }
    }
}
export!(reovim_cp_compare_fuzzy,(left:*const c_void,right:*const c_void)->i32,h,{let _=h;compare_fuzzy(left,right)});
export!(reovim_cp_compare_nearest,(left:*const c_void,right:*const c_void)->i32,h,{let _=h;compare_nearest(left,right)});
export!(reovim_sort_compl_match_list,(compare:Compare)->(),h,{
    let first= *h.first();if first.is_null() || (*first).next==first {return;}
    let last=(*first).previous;reovim_ins_compl_make_linear(h);
    let forward = *h.shown_direction() == 1;
    let is_fuzzy = core::ptr::fn_addr_eq(compare, compare_fuzzy as Compare);
    let is_nearest = core::ptr::fn_addr_eq(compare, compare_nearest as Compare);
    let start = if forward { (*first).next } else { first };
    let stop = if forward { ptr::null_mut() } else { last };
    let used_vec_sort = MATCH_SORT_BUF.with_borrow_mut(|buf| {
        buf.clear();
        let mut cur = start;
        let mut idx = 0u32;
        let mut has_min_score = false;
        while !cur.is_null() && cur != stop {
            let score = (*cur).score;
            if score == i32::MIN {
                has_min_score = true;
            }
            buf.push(MatchSortItem {
                entry: cur,
                score,
                orig_idx: idx,
            });
            idx = idx.wrapping_add(1);
            cur = (*cur).next;
        }
        if buf.len() <= 1 {
            return true;
        }
        if is_fuzzy {
            buf.sort_unstable_by(|a, b| {
                b.score.cmp(&a.score).then_with(|| a.orig_idx.cmp(&b.orig_idx))
            });
        } else if is_nearest {
            if has_min_score {
                return false;
            }
            buf.sort_unstable_by(|a, b| {
                a.score.cmp(&b.score).then_with(|| a.orig_idx.cmp(&b.orig_idx))
            });
        } else {
            buf.sort_by(|a, b| compare(a.entry.cast(), b.entry.cast()).cmp(&0));
        }
        for i in 0..buf.len() {
            let node = buf[i].entry;
            (*node).previous = if i == 0 {
                if forward { first } else { ptr::null_mut() }
            } else {
                buf[i - 1].entry
            };
            (*node).next = if i + 1 == buf.len() {
                if forward { ptr::null_mut() } else { last }
            } else {
                buf[i + 1].entry
            };
        }
        if forward {
            (*first).next = buf[0].entry;
        } else {
            *h.first() = buf[0].entry;
            (*last).previous = buf[buf.len() - 1].entry;
        }
        true
    });
    if !used_vec_sort {
        if forward {
            (*(*first).next).previous=ptr::null_mut();(*first).next=h.merge_list((*first).next,compare);(*(*first).next).previous=first;
        } else {
            (*(*last).previous).next=ptr::null_mut();*h.first()=h.merge_list(first,compare);
            let mut tail= *h.first();while !(*tail).next.is_null() {tail=(*tail).next;}(*tail).next=last;(*last).previous=tail;
        }
    }
    reovim_ins_compl_make_cyclic(h);
    compl_index_invalidate_fuzzy();
});
export!(reovim_ins_compl_del_pum,()->(),h,{
    if (*h.popup_array()).is_null() {return;}
    h.undisplay(false);*h.popup_array()=ptr::null_mut();
});
thread_local! {
    /// Backing store of the popup array. Each rebuild refills it in place instead of
    /// allocating a fresh array per typed character; `popup_array` points into it while
    /// the popup is shown.
    static POPUP_ITEMS: core::cell::RefCell<Vec<PopupItem>> = const { core::cell::RefCell::new(Vec::new()) };
}
export!(reovim_pum_wanted,()->bool,h,{completion_flags(h) & (h.popup_flags()[3]|h.menu_one())!=0 || *h.autocomplete()});
export!(reovim_ins_compl_need_restart,()->bool,h,{*h.was_interrupted() || reovim_ins_compl_refresh_always(h)});
/// The leader and settings of the last popup build. With the same settings a longer
/// leader can only drop matches, so the next build re-tests only the entries that were
/// in the popup. Adding a match, a fuzzy build or a per-source cap forgets it.
struct PumFilter {
    leader: Vec<u8>,
    mode: i32,
    flags: u32,
    ignore_case: bool,
}
thread_local! {
    static LAST_PUM_FILTER: core::cell::RefCell<Option<PumFilter>> = const { core::cell::RefCell::new(None) };
}
export!(reovim_ins_compl_build_pum,()->i32,h,{
    *h.popup_count()=0;if reovim_ins_compl_need_restart(h) {clear_string(h,h.leader());}
    let leader_text=if (*h.leader()).data.is_null() {None} else {Some(core::slice::from_raw_parts((*h.leader()).data,(*h.leader()).size))};
    let ignore_case=leader_text.is_some() && h.case_insensitive((*h.leader()).data)!=0;
    let (mode,flags)=(*h.mode(),completion_flags(h));
    let narrow= !fuzzy(h) && LAST_PUM_FILTER.with_borrow(|last| last.as_ref().is_some_and(|last| last.mode==mode && last.flags==flags && (last.ignore_case || !ignore_case) && leader_text.is_some_and(|text| text.starts_with(&last.leader))));
    let mut truncated=false;
    let no_select=completion_flags(h) & h.popup_flags()[0]!=0 || (*h.autocomplete() && !reovim_ins_compl_has_preinsert(h));
    let mut head: *mut Match=ptr::null_mut();let mut tail: *mut Match=ptr::null_mut();
    let forward= *h.shown_direction()==1;let sources= *h.sources() as *mut Source;let source_completion= !sources.is_null();
    let mut shown_ok=(**h.shown()).flags & 1!=0;
    if strings_equal((*h.leader()).data,(*h.original()).data) && !shown_ok {*h.shown()=if no_select {*h.first()} else {(**h.first()).next};}
    let mut found_shown=false;let mut shown: *mut Match=ptr::null_mut();let mut index=0;let mut current= -1;
    let mut counts = if source_completion {
        vec![0i32; (*h.source_count()).max(0) as usize]
    } else {
        Vec::new()
    };
    reovim_get_leader_for_startcol(ptr::null_mut(),true,h);
    let mut entry= *h.first();
    loop {
        let was_shown=(*entry).in_array;(*entry).in_array=false;let leader=reovim_get_leader_for_startcol(entry,true,h);
        if *h.mode()==0 && *h.infer_case()==0 && !(*leader).data.is_null() && h.case_insensitive((*leader).data)==0 && !fuzzy(h) {(*entry).flags &= !16;}
        if (*entry).flags & 1==0 && ((*leader).data.is_null() || ((!narrow || was_shown) && reovim_ins_compl_equal(entry,(*leader).data,(*leader).size,h)) || (fuzzy(h) && (*entry).score!=i32::MIN)) {
            let source=(*entry).source_index;let mut exceeded=false;
            if forward && source!= -1 && source_completion {
                counts[source as usize] += 1;let maximum=(*sources.add(source as usize)).maximum_matches;
                exceeded=maximum>0 && counts[source as usize]>maximum;
                truncated|=exceeded;
            }
            if !exceeded {
                *h.popup_count()+=1;(*entry).in_array=true;
                if head.is_null() {head=entry;} else {(*tail).matched_next=entry;}tail=entry;
                if !shown_ok && !fuzzy(h) {
                    if entry== *h.shown() || found_shown {*h.shown()=entry;found_shown=true;shown_ok=true;} else {shown=entry;}
                    current=index;
                } else if fuzzy(h) {
                    if index==0 {shown=entry;}
                    if !shown_ok && entry== *h.shown() {current=index;shown_ok=true;}
                }
                index+=1;
            }
        }
        if entry== *h.shown() && !fuzzy(h) {
            found_shown=true;if (*entry).flags & 1!=0 {shown_ok=true;}
            if !shown_ok && !shown.is_null() {*h.shown()=shown;shown_ok=true;}
        }
        entry=(*entry).next;if entry.is_null() || entry== *h.first() {break;}
    }
    let filter=(!fuzzy(h) && !truncated).then(|| PumFilter{leader:leader_text.unwrap_or_default().to_vec(),mode,flags,ignore_case});
    LAST_PUM_FILTER.with_borrow_mut(|last| *last=filter);
    if *h.popup_count()==0 {return -1;}
    if fuzzy(h) && !no_select && !shown_ok {*h.shown()=shown;shown_ok=true;current=0;}
    POPUP_ITEMS.with_borrow_mut(|items| {
        items.clear();items.reserve(*h.popup_count() as usize);entry=head;
        while !entry.is_null() {
            items.push(PopupItem{
                text:if !(*entry).display[0].is_null() {(*entry).display[0]} else {(*entry).text.data},
                kind:(*entry).display[1],
                extra:if !(*entry).display[2].is_null() {(*entry).display[2]} else {(*entry).filename},
                info:(*entry).display[3],
                source_index:(*entry).source_index,
                abbreviation_highlight:(*entry).abbreviation_highlight,
                kind_highlight:(*entry).kind_highlight,
            });
            let next=(*entry).matched_next;(*entry).matched_next=ptr::null_mut();entry=next;
        }
        *h.popup_array()=items.as_mut_ptr();
    });
    if shown_ok {current} else {-1}
});
export!(reovim_ins_compl_show_pum,()->(),h,{
    if !reovim_pum_wanted(h) || !reovim_pum_enough_matches(h) {return;}
    (*crate::input::buffer::buffer_hf::state()).update_screen();let mut current= -1;let changed=(*h.popup_array()).is_null();
    if changed {current=reovim_ins_compl_build_pum(h);} else {
        for index in 0..*h.popup_count() {let text=(*(*h.popup_array()).add(index as usize)).text;if text==(**h.shown()).text.data || text==(**h.shown()).display[0] {current=index;break;}}
    }
    if (*h.popup_array()).is_null() {if *h.started() && h.has_changed_event() {reovim_trigger_complete_changed_event(current,h);}return;}
    *h.dollar_column()= -1;let _buffers=&*h.buffers();
    let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();let column=(*cursor).col;(*cursor).col= *h.column();*h.selected().cast_mut()=current;
    h.display_popup(*h.popup_array(),*h.popup_count(),current,changed,0);
    let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();(*cursor).col=column;
    if *h.started() && *h.current()!= *h.shown() {*h.current()= *h.shown();}
    if h.has_changed_event() {reovim_trigger_complete_changed_event(current,h);}
});
export!(reovim_ins_compl_fuzzy_sort,()->(),h,{
    let flags=completion_flags(h);reovim_set_fuzzy_score(h);
    if flags & h.popup_flags()[1]==0 {
        reovim_sort_compl_match_list(compare_fuzzy,h);
        if flags & (h.popup_flags()[2]|h.popup_flags()[0])==h.popup_flags()[2] {
            let forward= *h.shown_direction()==1;let none= *h.shown()==if forward {*h.first()} else {(**h.first()).previous};
            if !none {*h.shown()=if !*h.autocomplete() && forward {(**h.first()).next} else {*h.first()};}
        }
    }
});

unsafe fn strings_equal(a: *const u8, b: *const u8) -> bool {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        if a.is_null() || b.is_null() {
            a == b
        } else {
            core::ffi::CStr::from_ptr(a.cast()).to_bytes()
                == core::ffi::CStr::from_ptr(b.cast()).to_bytes()
        }
    }
}
unsafe fn completion_cursor(h: &CompleteHost) -> *mut crate::value::mbyte::Position {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let _b = &*h.buffers();
        (*crate::input::buffer::buffer_hf::current_window())
            .cast::<u8>()
            .add(crate::input::buffer::WINDOW_CURSOR)
            .cast()
    }
}
unsafe fn leader_text(h: &CompleteHost) -> ApiString {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        if (*h.leader()).data.is_null() {
            *h.original()
        } else {
            *h.leader()
        }
    }
}
static SKIP_CURSOR_ORIG_MATCH: AtomicBool = AtomicBool::new(false);

struct SkipCursorOrigGuard;
impl Drop for SkipCursorOrigGuard {
    fn drop(&mut self) {
        SKIP_CURSOR_ORIG_MATCH.store(false, Ordering::Relaxed);
    }
}

unsafe fn completion_length(h: &CompleteHost) -> i32 {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe { ((*completion_cursor(h)).col - *h.column()).max(0) }
}
unsafe fn compl_line_matches(h: &CompleteHost, expected: ApiString) -> bool {
    // SAFETY: Caller holds valid `CompleteHost` on the main editor thread; all pointers
    // (`expected.data`, `line`) are null-checked and bounds-checked against `line_length()`.
    unsafe {
        if expected.data.is_null() || preinsert_effect(h) {
            return false;
        }
        let cursor = completion_cursor(h);
        if (*cursor).line != *h.completion_line() {
            return false;
        }
        let start = *h.column();
        let cur_col = (*cursor).col;
        if start < 0 || cur_col < start || (cur_col - start) as usize != expected.size {
            return false;
        }
        if cur_col > h.line_length() {
            return false;
        }
        let line = h.current_line();
        if line.is_null() {
            return false;
        }
        if expected.size == 0 {
            return true;
        }
        core::slice::from_raw_parts(line.add(start as usize), expected.size)
            == core::slice::from_raw_parts(expected.data, expected.size)
    }
}
unsafe fn cpt_only_builtin_word_sources(h: &CompleteHost) -> bool {
    // SAFETY: Caller guarantees `*h.current_buffer()` is a live buffer on the main thread.
    unsafe {
        let buf = *h.current_buffer();
        let mut source = *buf
            .cast::<u8>()
            .add(h.complete_option_offset())
            .cast::<*mut u8>();
        if source.is_null() {
            return false;
        }
        while *source != 0 {
            while matches!(*source, b',' | b' ') {
                source = source.add(1);
            }
            if *source == 0 {
                break;
            }
            match *source {
                b'.' | b'w' | b'b' | b'u' | b'U' | b'k' | b'i' | b'd' | b']' => {}
                b't' => {
                    let b_tfu = h.buffer_tagfunc(buf);
                    let g_tfu =
                        *(&raw const crate::startup::globals_retired::p_tfu).cast::<*const u8>();
                    if (!b_tfu.is_null() && *b_tfu != 0) || (!g_tfu.is_null() && *g_tfu != 0) {
                        return false;
                    }
                }
                b's' => {
                    let b_tsrfu = h.buffer_thesaurusfunc(buf);
                    let g_tsrfu =
                        *(&raw const crate::startup::globals_retired::p_tsrfu).cast::<*const u8>();
                    if (!b_tsrfu.is_null() && *b_tsrfu != 0)
                        || (!g_tsrfu.is_null() && *g_tsrfu != 0)
                    {
                        return false;
                    }
                }
                _ => return false,
            }
            while *source != 0 && *source != b',' {
                if *source == b'\\' && *source.add(1) != 0 {
                    source = source.add(2);
                } else {
                    source = source.add(1);
                }
            }
        }
        true
    }
}

unsafe fn compl_line_matches_at_word_end(h: &CompleteHost, expected: ApiString) -> bool {
    // SAFETY: Caller holds valid `CompleteHost` on the main editor thread; `cur_col < line_len`
    // guarantees `cur_col` is in-bounds of `h.current_line()`.
    unsafe {
        if !compl_line_matches(h, expected) {
            return false;
        }
        let cur_col = (*completion_cursor(h)).col;
        let line_len = h.line_length();
        if cur_col >= line_len {
            return true;
        }
        let next_ptr = h.current_line().add(cur_col as usize);
        !crate::value::expression::text::reovim_vim_iswordp_buf(
            h.text(),
            next_ptr,
            *h.current_buffer(),
        )
    }
}
export!(reovim_ins_compl_refresh_always,()->bool,h,{matches!(*h.mode(),12|13) && *h.refresh_always()});
export!(reovim_ins_compl_has_autocomplete,()->bool,h,{
    let local=field::<i32>(*h.current_buffer(),h.local_autocomplete_offset());if local>=0 {local!=0} else {*h.global_autocomplete()!=0}
});
export!(reovim_ins_compl_has_multiple,()->bool,h,{!crate::text_unicode::reovim_text_strchr((**h.shown()).text.data,i32::from(b'\n')).is_null()});
export!(reovim_ins_compl_lnum_in_range,(line:i32)->bool,h,{reovim_ins_compl_has_multiple(h) && line>= *h.completion_line() && line<=(*completion_cursor(h)).line});
export!(reovim_is_cpt_func_refresh_always,()->bool,h,{
    let sources= *h.sources() as *mut Source;for index in 0..*h.source_count() {if (*sources.add(index as usize)).refresh_always {return true;}}false
});
export!(reovim_find_word_start,(text:*mut u8)->*mut u8,h,{
    let mut p=text;let _m=&*(*h.options()).mbyte();
    while *p!=0 && *p!=10 && h.word_class(p)<=1 {p=p.add(crate::grapheme::reovim_utfc_ptr2len(p,crate::value::mbyte::retired::utf_composinglike) as usize);}p
});
export!(reovim_find_line_end,(text:*mut u8)->*mut u8,h,{
    let _=h;let mut p=text.add(core::ffi::CStr::from_ptr(text.cast()).to_bytes().len());while p>text && matches!(*p.sub(1),10|13) {p=p.sub(1);}p
});
export!(reovim_get_user_highlight_attr,(name:*const u8)->i32,h,{if name.is_null() || *name==0 {-1} else {h.highlight(name)}});
export!(reovim_remove_old_matches,()->(),h,{
    let mut removed=false;let forward=(**h.first()).source_index<0;let source= *h.source_index();if source<0 {return;}
    *h.direction().cast_mut()=if forward {1} else {-1};*h.shown_direction().cast_mut()= *h.direction();
    let mut current= *h.first();
    while !current.is_null() {
        if (*current).source_index==source {
            let old=current;if !removed && *h.shown()==current {removed=true;}current=(*current).next;
            if old== *h.first() {*h.first()=(*old).next;(**h.first()).previous=ptr::null_mut();}
            else if (*old).next.is_null() {(*(*old).previous).next=ptr::null_mut();}
            else {(*(*old).previous).next=(*old).next;(*(*old).next).previous=(*old).previous;}
            reovim_ins_compl_item_free(old,h);
        } else {current=(*current).next;}
    }
    if removed {
        if forward {*h.shown()= *h.first();} else {let mut last= *h.first();while !(*last).next.is_null() {last=(*last).next;}*h.shown()=last;}
    }
    *h.current()= *h.first();current= *h.first();
    while !current.is_null() {
        if if forward {(*current).source_index<source} else {(*current).source_index>source} {*h.current()=if forward {current} else {(*current).next};current=(*current).next;} else {break;}
    }
    compl_index_rebuild(*h.first());
});
/// Upstream `find_common_prefix` `memcmp()`s and counts `size` bytes (`MB_BYTE2LEN` of
/// the lead byte). `a` and `b` run to their NUL; stop there so a truncated lead byte at
/// the end reads and counts nothing past it. `None` when the character differs.
fn common_char_bytes(a: &[u8], b: &[u8], size: usize) -> Option<usize> {
    for i in 0..size {
        let x = *a.get(i)?;
        if b.get(i) != Some(&x) {
            return None;
        }
        if x == 0 {
            return Some(i);
        }
    }
    Some(size)
}
export!(reovim_find_common_prefix,(prefix_length:*mut usize,current_buffer_only:bool)->*mut u8,h,{
    let sources= *h.sources() as *mut Source;if sources.is_null() {return ptr::null_mut();}
    let mut counts = vec![0i32; (*h.source_count()).max(0) as usize];
    reovim_get_leader_for_startcol(ptr::null_mut(),true,h);let mut entry= *h.first();let mut first: *mut u8=ptr::null_mut();let mut first_length=0i32;let mut length= -1i32;
    loop {
        let leader=reovim_get_leader_for_startcol(entry,true,h);
        if *h.mode()==0 && *h.infer_case()==0 && !(*leader).data.is_null() && h.case_insensitive((*leader).data)==0 {(*entry).flags &= !16;}
        if (*entry).flags & 1==0 && ((*leader).data.is_null() || reovim_ins_compl_equal(entry,(*leader).data,(*leader).size,h)) {
            let source=(*entry).source_index;let mut exceeded=false;
            if source!= -1 {counts[source as usize]+=1;let maximum=(*sources.add(source as usize)).maximum_matches;exceeded=maximum>0 && counts[source as usize]>maximum;}
            if !exceeded && (!current_buffer_only || (source!= -1 && (*sources.add(source as usize)).flag==b'.' as i8)) {
                let original=leader_text(h);
                if first.is_null() && strncmp(original.data.cast(),(*entry).text.data.cast(),original.size)==0 {first=(*entry).text.data;first_length=crate::garray::string_len(first) as i32;length=first_length;}
                else if !first.is_null() {
                    let mut count=0i32;let mut a=first;let mut b=(*entry).text.data;
                    let first_bytes=core::ffi::CStr::from_ptr(first.cast()).to_bytes_with_nul();let entry_bytes=core::ffi::CStr::from_ptr(b.cast()).to_bytes_with_nul();
                    while count<length && *a!=0 && *b!=0 {
                        let size=crate::utf8::lead_length(*a);if size!=crate::utf8::lead_length(*b) {break;}
                        let Some(used)=common_char_bytes(&first_bytes[a.offset_from(first) as usize..],&entry_bytes[b.offset_from((*entry).text.data) as usize..],size) else {break;};
                        count+=used as i32;let compose=crate::value::mbyte::retired::utf_composinglike;a=a.add(crate::grapheme::reovim_utfc_ptr2len(a,compose) as usize);b=b.add(crate::grapheme::reovim_utfc_ptr2len(b,compose) as usize);
                    }
                    length=count;if length==0 {break;}
                }
            }
        }
        entry=(*entry).next;if entry.is_null() || entry== *h.first() {break;}
    }
    let leader=leader_text(h);
    if length>leader.size as i32 {
        if length==first_length {
            let p=h.current_line().add((*completion_cursor(h)).col as usize);
            if !matches!(*p,0|32|9) {
                let end=reovim_find_word_end(p,h);let text_length=end.offset_from(p) as i32;
                if text_length>0 && text_length<length-leader.size as i32 && strncmp(first.add((length-text_length) as usize).cast(),p.cast(),text_length as usize)==0 {length-=text_length;}
            }
        }
        *prefix_length=length as usize;first
    } else {ptr::null_mut()}
});
export!(reovim_ins_compl_delete,(new_leader:bool)->(),h,{
    let mut original_column=0i32;
    if new_leader {
        let mut original=(*h.original()).data;let mut leader=leader_text(h).data;
        while *original!=0 && crate::utf8::reovim_utf_ptr2char(original)==crate::utf8::reovim_utf_ptr2char(leader) {leader=leader.add(crate::utf8::reovim_utf_ptr2len(leader) as usize);original=original.add(crate::utf8::reovim_utf_ptr2len(original) as usize);}
        original_column=original.offset_from((*h.original()).data) as i32;
    }
    let mut column= *h.column()+if *h.continuation() & 1!=0 {*h.length()} else {original_column};
    if preinsert_effect(h) {column+=leader_text(h).size as i32;(*completion_cursor(h)).col= *h.insertion_end();}
    let mut remaining=ApiString{data:ptr::null_mut(),size:0};
    if (*completion_cursor(h)).line>*h.completion_line() {
        let cursor=completion_cursor(h);let length=h.line_length();
        if (*cursor).col<length {
            remaining.size=(length-(*cursor).col) as usize;remaining.data=(*h.input()).allocate(remaining.size+1).cast();ptr::copy_nonoverlapping(h.current_line().add((*cursor).col as usize),remaining.data,remaining.size);*remaining.data.add(remaining.size)=0;
        }
        while (*completion_cursor(h)).line>*h.completion_line() {
            let line=(*completion_cursor(h)).line;if h.delete_line(line)==0 {(*h.input()).free(remaining.data.cast());return;}
            h.deleted_lines(line,1);(*completion_cursor(h)).line-=1;
        }
        (*completion_cursor(h)).col=h.line_length();
    }
    if (*completion_cursor(h)).col>column {
        if super::edit::arrow::reovim_stop_arrow(&raw const crate::input::edit::retired::reovim_insert_arrow_host)==0 {(*h.input()).free(remaining.data.cast());return;}
        super::edit::lifecycle::reovim_backspace_until_column(column,(&raw const crate::input::edit::retired::reovim_insert_lifecycle_host));*h.insertion_end()=(*completion_cursor(h)).col;
    }
    if !remaining.data.is_null() {original_column=(*completion_cursor(h)).col;crate::storage::change::reovim_change_insert_string(remaining.data,remaining.size,(&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>());(*completion_cursor(h)).col=original_column;(*h.input()).free(remaining.data.cast());}
    h.changed_line(*crate::input::buffer::buffer_hf::current_window());h.completed_item(crate::value::reovim_tv_dict_alloc_lock(h.values(),2));
});
export!(reovim_ins_compl_insert,(move_cursor:bool,insert_prefix:bool)->(),h,{
    let length=completion_length(h);let preinsert=reovim_ins_compl_has_preinsert(h);let mut text=(**h.shown()).text;let leader_length=leader_text(h).size;
    let multiple=reovim_ins_compl_has_multiple(h);
    if insert_prefix {
        let mut size=text.size;let mut prefix=reovim_find_common_prefix(&mut size,false,h);
        if prefix.is_null() {prefix=reovim_find_common_prefix(&mut size,true,h);}
        if !prefix.is_null() {text=ApiString{data:prefix,size};}
    } else {
        let sources= *h.sources() as *mut Source;
        if !sources.is_null() {let index=(**h.shown()).source_index;if index>=0 && *h.column()>=0 {
            let start=(*sources.add(index as usize)).start_column;
            if start>=0 && start<*h.column() {let skip=(*h.column()-start) as usize;if skip<=text.size {text.size-=skip;text.data=text.data.add(skip);}}
        }}
    }
    if length<(text.size as i32) {
        if multiple {reovim_ins_compl_expand_multiple(text.data.add(length as usize),h);}
        else {
            reovim_ins_compl_insert_bytes(text.data.add(length as usize),if insert_prefix {text.size as i32-length} else {-1},h);
            if (preinsert || insert_prefix) && move_cursor {(*completion_cursor(h)).col-=text.size.wrapping_sub(leader_length) as i32;}
        }
    }
    *h.used_match()= !((**h.shown()).flags & 1!=0 || (preinsert && !insert_prefix));
    let dictionary=reovim_ins_compl_dict_alloc(*h.shown(),h);h.completed_item(dictionary);*h.highlight_longest().cast_mut()=insert_prefix && move_cursor;
});
export!(reovim_ins_compl_longest_insert,(prefix:*mut u8)->(),h,{
    reovim_ins_compl_delete(false,h);reovim_ins_compl_insert_bytes(prefix.add(completion_length(h) as usize),-1,h);super::edit::redraw::reovim_ins_redraw(false,(&raw const crate::input::edit::retired::reovim_insert_redraw_host));
});
export!(reovim_ins_compl_bs,()->i32,h,{
    if preinsert_effect(h) {reovim_ins_compl_delete(false,h);}
    let line=h.current_line();let mut p=line.add((*completion_cursor(h)).col as usize);
    if p>line {p=p.sub(1);p=p.sub(crate::value::mbyte::reovim_utf_head_off(line,p,(*h.options()).mbyte()) as usize);}
    let offset=p.offset_from(line);let relative=offset as i32-*h.column();
    if relative<0 || (relative==0 && *h.mode()!=13) || *h.mode()==16 || (!h.allow_backspace(b's' as i32) && relative-*h.length()<0) {return h.backspace();}
    if (*completion_cursor(h)).col<= *h.column()+*h.length() || reovim_ins_compl_need_restart(h) {reovim_ins_compl_restart(h);}
    let line=h.current_line();clear_string(h,h.leader());
    let size=(offset-*h.column() as isize) as usize;let text=(*h.input()).allocate(size+1).cast::<u8>();ptr::copy_nonoverlapping(line.add(*h.column() as usize),text,size);*text.add(size)=0;*h.leader()=ApiString{data:text,size};
    if *h.autocomplete() && !(*h.first()).is_null() && !reovim_ins_compl_has_preinsert(h) {*h.shown()= *h.first();}
    reovim_ins_compl_new_leader(h);if !(*h.shown()).is_null() {*h.current()= *h.shown();}0
});
export!(reovim_ins_compl_new_leader,()->(),h,{
    reovim_ins_compl_del_pum(h);
    if compl_line_matches(h, *h.leader()) {
        *h.insertion_end() = (*completion_cursor(h)).col;
        h.completed_item(crate::value::reovim_tv_dict_alloc_lock(h.values(), 2));
    } else {
        reovim_ins_compl_delete(true,h);reovim_ins_compl_insert_bytes((*h.leader()).data.add(completion_length(h) as usize),-1,h);
    }
    *h.used_match()=false;
    if *h.autocomplete_delay()>0 {h.undisplay(true);h.redraw_valid(*crate::input::buffer::buffer_hf::current_window());(*crate::input::buffer::buffer_hf::state()).update_screen();(*h.buffers()).flush_ui();}
    if *h.started() {
        reovim_ins_compl_set_original_text((*h.leader()).data,(*h.leader()).size,h);
        if reovim_is_cpt_func_refresh_always(h) {reovim_cpt_compl_refresh(h);}
        if fuzzy(h) {reovim_ins_compl_fuzzy_sort(h);}
    } else {
        *h.spell_bad_length().cast_mut()=0;*h.restarting()=true;
        if reovim_ins_compl_has_autocomplete(h) {*h.autocomplete().cast_mut()=true;*h.longest().cast_mut()=false;} else {*h.autocomplete().cast_mut()=false;}
        if reovim_ins_complete(14,true,h)==0 {*h.continuation().cast_mut()=0;}*h.restarting()=false;
    }
    *h.enter_selects()= !*h.used_match() && *h.selected()!= -1;reovim_ins_compl_show_pum(h);
    if (*h.popup_array()).is_null() {*h.enter_selects()=false;}
    else if reovim_ins_compl_has_preinsert(h) && (*h.leader()).size>0 {reovim_ins_compl_insert(true,false,h);}
    else if *h.started() && preinsert_longest(h) && (*h.leader()).size>0 && !preinsert_effect(h) {reovim_ins_compl_insert(true,true,h);}
    if reovim_ins_compl_refresh_always(h) {*h.enter_selects()=false;}
});

export!(reovim_fill_complete_info_dict,(dictionary:*mut Dict,entry:*mut Match,add_match:bool)->(),h,{
    for (key,text) in [(c"word",(*entry).text.data),(c"abbr",(*entry).display[0]),(c"menu",(*entry).display[2]),(c"kind",(*entry).display[1]),(c"info",(*entry).display[3])] {crate::value::reovim_tv_dict_add_str_len(h.values(),dictionary,key.as_ptr().cast(),key.to_bytes().len(),text,-1);}
    if add_match {crate::value::reovim_tv_dict_add_bool(h.values(),dictionary,c"match".as_ptr().cast(),5,i32::from((*entry).in_array));}
    if (*entry).user_data.kind==0 {crate::value::reovim_tv_dict_add_str_len(h.values(),dictionary,c"user_data".as_ptr().cast(),9,c"".as_ptr().cast(),-1);}
    else {crate::value::reovim_tv_dict_add_tv(h.values(),dictionary,c"user_data".as_ptr().cast(),9,ptr::addr_of!((*entry).user_data));}
});
export!(reovim_ins_compl_mode,()->*mut u8,h,{if matches!(*h.mode(),1|2) || *h.started() {*h.mode_names().add((*h.mode() & !256) as usize)} else {c"".as_ptr().cast_mut().cast()}});
export!(reovim_get_complete_info,(what:*mut List,dictionary:*mut Dict)->(),h,{
    let mut flags=255 & !(32|16);
    if !what.is_null() {
        flags=0;let mut item=(*what).first;
        while !item.is_null() {
            let mut buffer=[0u8;64];let name=(*h.input()).value_string_buffer(ptr::addr_of!((*item).value),buffer.as_mut_ptr());
            flags |= match core::ffi::CStr::from_ptr(name.cast()).to_bytes() {b"mode"=>1,b"pum_visible"=>2,b"items"=>4,b"selected"=>8,b"completed"=>16,b"matches"=>32,b"preinserted_text"=>64,_=>0};item=(*item).next;
        }
    }
    let mut result=1;
    if flags & 1!=0 {result=crate::value::reovim_tv_dict_add_str_len(h.values(),dictionary,c"mode".as_ptr().cast(),4,reovim_ins_compl_mode(h),-1);}
    if result==1 && flags & 2!=0 {result=crate::value::reovim_tv_dict_add_nr(h.values(),dictionary,c"pum_visible".as_ptr().cast(),11,i64::from(h.popup_visible()));}
    if result==1 && flags & 64!=0 {
        let line=h.current_line();let cursor=completion_cursor(h);let length= *h.insertion_end()-(*cursor).col;
        let text=if length>0 {line.add((*cursor).col as usize)} else {c"".as_ptr().cast_mut().cast()};result=crate::value::reovim_tv_dict_add_str_len(h.values(),dictionary,c"preinserted_text".as_ptr().cast(),16,text,length.max(0));
    }
    if result==1 && flags & (4|8|32|16)!=0 {
        let mut list=ptr::null_mut();let mut selected= -1;let items=flags & 4!=0;let matches=flags & 32!=0;let completed=flags & 16!=0;
        if items || matches {list=crate::value::reovim_tv_list_alloc(h.values(),-3);let key=if matches && !items {c"matches"} else {c"items"};result=crate::value::reovim_tv_dict_add_list(h.values(),dictionary,key.as_ptr().cast(),key.to_bytes().len(),list);}
        if result==1 && flags & 8!=0 && !(*h.current()).is_null() && (**h.current()).number== -1 {reovim_ins_compl_update_sequence_numbers(h);}
        if result==1 && !(*h.first()).is_null() {
            let mut index=0;let mut entry= *h.first();
            loop {
                if (*entry).flags & 1==0 {
                    if items || (matches && (*entry).in_array) {let d=crate::value::reovim_tv_dict_alloc(h.values());crate::value::reovim_tv_list_append_dict(h.values(),list,d);reovim_fill_complete_info_dict(d,entry,matches && items,h);}
                    if !(*h.current()).is_null() && (**h.current()).number==(*entry).number {selected=index;}
                    if !matches || (*entry).in_array {index+=1;}
                }
                entry=(*entry).next;if entry.is_null() || entry== *h.first() {break;}
            }
        }
        if result==1 && flags & 8!=0 {
            result=crate::value::reovim_tv_dict_add_nr(h.values(),dictionary,c"selected".as_ptr().cast(),8,selected as i64);
            let window=h.preview_window();if !window.is_null() {
                let handle=field::<i32>(window,crate::input::buffer::buffer_hf::window_mouse_offsets()[1]);let buffer=field::<*mut c_void>(window,h.window_scan_offsets()[1]);let number=field::<i32>(buffer,h.buffer_handle_offset());
                crate::value::reovim_tv_dict_add_nr(h.values(),dictionary,c"preview_winid".as_ptr().cast(),13,handle as i64);crate::value::reovim_tv_dict_add_nr(h.values(),dictionary,c"preview_bufnr".as_ptr().cast(),13,number as i64);
            }
        }
        if result==1 && selected!= -1 && completed {let d=crate::value::reovim_tv_dict_alloc(h.values());reovim_fill_complete_info_dict(d,*h.current(),false,h);crate::value::reovim_tv_dict_add_dict(h.values(),dictionary,c"completed".as_ptr().cast(),9,d);}
    }
});
export!(reovim_f_complete_info,(arguments:*mut Value,result:*mut Value,_function:super::HistoryFunctionData)->(),h,{
    crate::value::reovim_tv_dict_alloc_ret(h.values(),result);let mut what=ptr::null_mut();
    if (*arguments).kind!=0 {if (*arguments).kind!=4 {(*h.buffers()).error(h.list_required());return;}what=(*arguments).data.list;}
    reovim_get_complete_info(what,(*result).data.dict,h);
});
export!(reovim_set_completion,(start:i32,list:*mut List)->(),h,{
    let flags=completion_flags(h);let longest=flags & h.longest_flag()!=0;let no_insert=flags & h.popup_flags()[2]!=0;let no_select=flags & h.popup_flags()[0]!=0;
    if *h.mode()!=0 {reovim_ins_compl_prep(32,h);}reovim_ins_compl_clear(h);reovim_ins_compl_free(h);*h.longest().cast_mut()=longest;*h.direction().cast_mut()=1;
    let start=start.min((*completion_cursor(h)).col);*h.column().cast_mut()=start;*h.completion_line().cast_mut()=(*completion_cursor(h)).line;*h.length()=(*completion_cursor(h)).col-start;
    let size= *h.length() as usize;let text=(*h.input()).allocate(size+1).cast::<u8>();ptr::copy_nonoverlapping(h.current_line().add(start as usize),text,size);*text.add(size)=0;*h.original()=ApiString{data:text,size};tail::reovim_save_orig_extmarks(h);
    let match_flags=1|32|if *h.ignore_case()!=0 {16} else {0};
    if reovim_ins_compl_add(text,size as i32,ptr::null_mut(),ptr::null(),false,ptr::null_mut(),0,match_flags,false,ptr::null(),i32::MIN,h)!=1 {return;}
    *h.mode().cast_mut()=16;reovim_ins_compl_add_list(list,h);*h.matches()=reovim_ins_compl_make_cyclic(h);*h.started()=true;*h.used_match()=true;*h.continuation().cast_mut()=0;
    let window= *crate::input::buffer::buffer_hf::current_window();let row=field::<i32>(window,h.window_scan_offsets()[3]);let left=field::<i32>(window,h.window_scan_offsets()[4]);
    *h.current()= *h.first();let none=no_select || longest;
    if no_insert || none {reovim_ins_complete(h.vertical_keys()[1],false,h);if none {reovim_ins_complete(h.vertical_keys()[0],false,h);}} else {reovim_ins_complete(14,false,h);}
    *h.enter_selects()=no_insert;if !*h.completion_interrupted() {reovim_show_pum(row,left,h);}
    super::state::reovim_may_trigger_modechanged(crate::input::buffer::buffer_hf::state());(*h.buffers()).flush_ui();
});
export!(reovim_f_complete,(arguments:*mut Value,_result:*mut Value,_function:super::HistoryFunctionData)->(),h,{
    if *crate::input::state::state_hf::mode() & 16==0 {(*h.buffers()).error(c"E785: complete() can only be used in Insert mode".as_ptr().cast());return;}
    if !h.undo_allowed(*h.current_buffer()) {return;}
    if (*arguments.add(1)).kind!=4 {(*h.buffers()).error(h.invalid_argument());} else {let start=(*h.input()).value_number_checked(arguments,ptr::null_mut()) as i32;if start>0 {reovim_set_completion(start-1,(*arguments.add(1)).data.list,h);}}
});
export!(reovim_f_complete_check,(_arguments:*mut Value,result:*mut Value,_function:super::HistoryFunctionData)->(),h,{
    let previous= *h.redraw_disabled();*h.redraw_disabled()=0;reovim_ins_compl_check_keys(0,true,h);(*result).data.number=i64::from(*h.completion_interrupted() || *h.time_expired());*h.redraw_disabled()=previous;
});

export!(reovim_thesaurus_add_words_in_line,(filename:*mut u8,buffer:*mut *mut u8,direction:i32,skip:*const u8)->i32,h,{
    let mut status=1;let mut text= *buffer;let compose=crate::value::mbyte::retired::utf_composinglike;
    while !*h.interrupted() {
        text=reovim_find_word_start(text,h);if matches!(*text,0|10) {break;}
        let start=text;
        while *text!=0 {let size=crate::grapheme::reovim_utfc_ptr2len(text,compose);if size<2 && !h.word(*text as i32) {break;}text=text.add(size as usize);}
        if start!=skip.cast_mut() {status=reovim_ins_compl_add_infercase(start,text.offset_from(start) as i32,*h.ignore_case()!=0,filename,direction,false,i32::MIN,h);if status==0 {break;}}
    }
    *buffer=text;status
});
export!(reovim_ins_compl_files,(count:i32,files:*mut *mut u8,thesaurus:bool,flags:i32,expression:*mut crate::regex::Match,buffer:*mut u8,direction:*mut i32)->(),h,{
    let leader=if fuzzy(h) {leader_text(h).data} else {ptr::null_mut()};let leader_length=if fuzzy(h) {leader_text(h).size as i32} else {0};
    for index in 0..count {
        if *h.interrupted() || *h.completion_interrupted() {break;}
        let filename= *files.add(index as usize);let file=h.open_dictionary(filename,c"r".as_ptr().cast());
        if flags!=2 && !h.suppress_scan() && !*h.autocomplete() {h.scan_message(filename);}
        if file.is_null() {continue;}
        while !*h.interrupted() && !*h.completion_interrupted() && !h.read_dictionary(buffer,h.dictionary_capacity(),file) {
            let mut text=buffer;
            if fuzzy(h) && leader_length>0 {
                let end=reovim_find_line_end(text,h);
                while text<end {
                    let mut score=0;let mut length=0;
                    if h.fuzzy_in_line(&mut text,leader,&mut length,ptr::null_mut(),&mut score) {
                        let next=if matches!(*h.mode(),3|16) {reovim_find_line_end(text,h)} else {reovim_find_word_end(text,h)};
                        let added=reovim_ins_compl_add_infercase(text,next.offset_from(text) as i32,*h.ignore_case()!=0,filename,*direction,false,score,h);if added==0 {break;}
                        text=next;
                        if *h.longest() && *h.mode()==0 && !(**h.first()).next.is_null() && score==(*(**h.first()).next).score {*h.best_count()+=1;}
                    }
                }
            } else if !expression.is_null() {
                while (*h.input()).execute(expression,buffer,text.offset_from(buffer) as i32) {
                    text=(*expression).start[0];text=if matches!(*h.mode(),3|16) {reovim_find_line_end(text,h)} else {reovim_find_word_end(text,h)};
                    let mut added=reovim_ins_compl_add_infercase((*expression).start[0],text.offset_from((*expression).start[0]) as i32,*h.ignore_case()!=0,filename,*direction,false,i32::MIN,h);
                    if thesaurus {text=buffer;added=reovim_thesaurus_add_words_in_line(filename,&mut text,*direction,(*expression).start[0],h);}
                    if added==1 {*direction=1;} else if added==0 {break;}
                    if *text==10 || *h.interrupted() {break;}
                }
            }
            super::os::reovim_line_breakcheck(super::reader::rh_hf::os());reovim_ins_compl_check_keys(50,false,h);
        }
        h.close_dictionary(file);
    }
});
export!(reovim_ins_compl_dictionaries,(start:*mut u8,pattern:*mut u8,flags:i32,thesaurus:bool)->(),h,{
    let mut dictionary=start;let mut direction= *h.direction();
    if *dictionary==0 {if !thesaurus && field::<i32>(*crate::input::buffer::buffer_hf::current_window(),h.spell_offset())!=0 {dictionary=c"spell".as_ptr().cast_mut().cast();} else {return;}}
    let buffer=(*h.input()).allocate(h.dictionary_capacity() as usize).cast::<u8>();let old_case= *h.smart_case();
    if field::<i32>(*h.current_buffer(),h.buffer_infer_case_offset())!=0 {*h.smart_case()=0;}
    let mut expression=crate::regex::Match{prog:ptr::null_mut(),start:[ptr::null_mut();10],end:[ptr::null_mut();10],col:0,ic:false};
    let mut compiled=true;
    if matches!(*h.mode(),3|16) {
        let escaped=h.escape(pattern,c"\\".as_ptr().cast());let size=core::ffi::CStr::from_ptr(escaped.cast()).to_bytes().len();
        let text=(*h.input()).allocate(size+10).cast::<u8>();let prefix=b"^\\s*\\zs\\V";ptr::copy_nonoverlapping(prefix.as_ptr(),text,prefix.len());ptr::copy_nonoverlapping(escaped,text.add(prefix.len()),size+1);
        expression.prog=(*h.input()).compile(text,1);(*h.input()).free(escaped.cast());(*h.input()).free(text.cast());
    } else {expression.prog=(*h.input()).compile(pattern,i32::from(crate::options::reovim_magic_isset(h.options())));compiled= !expression.prog.is_null();}
    if compiled {
        expression.ic=h.case_insensitive(pattern)!=0;
        while *dictionary!=0 && !*h.interrupted() && !*h.completion_interrupted() {
            let mut count=0;let mut files=ptr::null_mut();
            if flags==2 {count=1;files=&mut dictionary;} else {
                crate::options::reovim_copy_option_part(&mut dictionary,buffer,h.dictionary_capacity() as usize,c",".as_ptr().cast_mut().cast(),h.options());
                if !thesaurus && core::ffi::CStr::from_ptr(buffer.cast()).to_bytes()==b"spell" {count= -1;}
                else if core::ffi::CStr::from_ptr(buffer.cast()).to_bytes().contains(&b'`') || h.expand_dictionary(buffer,&mut count,&mut files)!=1 {count=0;}
            }
            if count== -1 {let text=if *pattern==b'\\' && *pattern.add(1)==b'<' {pattern.add(2)} else {pattern};h.spell_dump(text,i32::from(expression.ic),&mut direction,0);}
            else if count>0 {reovim_ins_compl_files(count,files,thesaurus,flags,&mut expression,buffer,&mut direction,h);if flags!=2 {h.free_wild(count,files);}}
            if flags!=0 {break;}
        }
    }
    *h.smart_case()=old_case;crate::regex::entry_vim_regfree(expression.prog);(*h.input()).free(buffer.cast());
});

export!(reovim_may_advance_cpt_index,(source:*const u8)->bool,h,{
    if *h.source_index()== -1 {return false;}let mut p=source;while matches!(*p,32|44) {p=p.add(1);}*p!=0
});
export!(reovim_compl_source_start_timer,(index:i32)->(),h,{
    if *h.autocomplete() || *h.timeout_option()>0 {let sources= *h.sources() as *mut Source;(*sources.add(index as usize)).started=h.clock();*h.time_expired()=false;}
});
export!(reovim_advance_cpt_sources_index_safe,()->i32,h,{
    if *h.source_index()>=0 && *h.source_index()<*h.source_count()-1 {*h.source_index().cast_mut()+=1;1} else {h.index_error(*h.source_index());0}
});
export!(reovim_check_elapsed_time,()->(),h,{
    let sources= *h.sources() as *mut Source;let start=(*sources.add(*h.source_index() as usize)).started;let elapsed=h.clock().wrapping_sub(start)/1_000_000;
    if elapsed>*h.timeout() {*h.time_expired()=true;if *h.timeout()>5 {*h.timeout()/=2;}}
});
export!(reovim_ins_compl_check_keys,(frequency:i32,in_function:bool)->(),h,{
    let _buffers=&*h.buffers();
    if !in_function && (*crate::input::buffer::buffer_hf::current_script()>=0 || *h.normal_busy()!=0) {return;}
    *h.check_key_count()+=1;if *h.check_key_count()<frequency {return;}*h.check_key_count()=0;
    let mut character=super::buffer::reovim_vpeekc_any(h.buffers());
    if character!=0 && !*crate::input::buffer::buffer_hf::disable_available() {
        if reovim_vim_is_ctrl_x_key(character,h) && !matches!(character,24|18) {
            character=super::buffer::reovim_safe_vgetc(h.buffers());*h.shown_direction().cast_mut()=reovim_ins_compl_key2dir(character,h);
            reovim_ins_compl_next(false,reovim_ins_compl_key2count(character,h),!h.vertical_keys().contains(&character),h);
        } else {
            character=super::buffer::reovim_safe_vgetc(h.buffers());
            if character!=crate::input::buffer::buffer_hf::ignored_keys()[0] {if character!=18 && *crate::input::buffer::buffer_hf::key_typed() {*h.completion_interrupted().cast_mut()=true;}super::buffer::reovim_vungetc(character,h.buffers());}
        }
    } else {
        let normal= *h.mode()==0 && *h.continuation() & 32==0 && !(*h.sources()).is_null() && *h.source_index()>=0;
        if normal && (*h.autocomplete() || *h.timeout_option()>0) {reovim_check_elapsed_time(h);}
    }
    if *h.pending()!=0 && !*h.interrupted() && *h.global_flags() & (h.popup_flags()[2]|h.fuzzy())==0 && (!*h.autocomplete() || reovim_ins_compl_has_preinsert(h)) {
        let todo=(*h.pending()).wrapping_abs();*h.pending()=0;reovim_ins_compl_next(false,todo,true,h);
    }
});
export!(reovim_ins_compl_continue_search,(line:*mut u8)->(),h,{
    *h.continuation().cast_mut() &= !6;
    if matches!(*h.mode(),0|262|263) {
        let cursor=completion_cursor(h);
        if (*h.start_position()).line!=(*cursor).line {
            let mut p=line;while matches!(*p,32|9) {p=p.add(1);}*h.column().cast_mut()=p.offset_from(line) as i32;(*h.start_position()).col= *h.column();(*h.start_position()).line=(*cursor).line;*h.continuation().cast_mut() &= !16;
        } else {
            if *h.continuation() & 8!=0 {*h.continuation().cast_mut() |= 16;let mut p=line.add((*h.length()+(*h.start_position()).col) as usize);while matches!(*p,32|9) {p=p.add(1);}(*h.start_position()).col=p.offset_from(line) as i32;}
            *h.column().cast_mut()=(*h.start_position()).col;
        }
        *h.length()=(*cursor).col-*h.column();
        if *h.length()>h.io_capacity()-75 {*h.continuation().cast_mut() &= !16;*h.length()=h.io_capacity()-75;*h.column().cast_mut()=(*cursor).col-*h.length();}
        *h.continuation().cast_mut() |= 1|4;if *h.length()<1 {*h.continuation().cast_mut() &= 32;}
    } else if matches!(*h.mode(),3|16|19) {*h.continuation().cast_mut()=1|4;} else {*h.continuation().cast_mut()=0;}
});
export!(reovim_expand_by_function,(kind:i32,base:*mut u8,callback:*mut Callback)->(),h,{
    let mut callback=callback;let state=crate::input::buffer::buffer_hf::state();let original_mode= *crate::input::state::state_hf::mode();
    if callback.is_null() {let name=reovim_get_complete_funcname(kind,h);if *name==0 {return;}callback=reovim_get_insert_callback(kind,h);}
    let empty=c"".as_ptr().cast_mut().cast();
    let mut arguments=[Value{kind:1,lock:0,data:crate::value::Payload{number:0}},Value{kind:2,lock:0,data:crate::value::Payload{string:if base.is_null() {empty} else {base}}},Value{kind:0,lock:0,data:crate::value::Payload{number:0}}];
    let position= *completion_cursor(h);*h.text_lock()+=1;let mut result=Value{kind:0,lock:0,data:crate::value::Payload{number:0}};
    let mut list=ptr::null_mut();let mut dictionary=ptr::null_mut();
    if crate::value::expression::evaluator::reovim_callback_call(crate::input::state::state_hf::evaluator(),callback,2,arguments.as_mut_ptr(),&mut result) {
        match result.kind {4=>list=result.data.list,5=>dictionary=result.data.dict,_=>crate::value::typval_retired::entry_tv_clear(&mut result)}
    }
    *h.text_lock()-=1;*completion_cursor(h)=position;h.check_cursor(*crate::input::buffer::buffer_hf::current_window());h.validate_cursor(*crate::input::buffer::buffer_hf::current_window());
    let cursor= *completion_cursor(h);
    if cursor.line!=position.line || cursor.col!=position.col || cursor.extra!=position.extra {(*h.buffers()).error(h.deleted_completion_error());}
    else if !list.is_null() {reovim_ins_compl_add_list(list,h);} else if !dictionary.is_null() {reovim_ins_compl_add_dict(dictionary,h);}
    *crate::input::state::state_hf::mode().cast_mut()=original_mode;
    if !dictionary.is_null() {crate::value::reovim_tv_dict_unref(h.values(),dictionary);}
    if !list.is_null() {crate::value::reovim_tv_list_unref(h.values(),list);}
});
export!(reovim_get_cpt_func_completion_matches,(callback:*mut Callback)->(),h,{
    let index= *h.source_index() as usize;let sources= *h.sources() as *mut Source;let start=(*sources.add(index)).start_column;if matches!(start,-2|-3) {return;}
    reovim_set_compl_globals(start,(*completion_cursor(h)).col,true,h);
    if !(*sources.add(index)).refresh_always {reovim_ins_compl_insert_bytes(leader_text(h).data,-1,h);}
    reovim_expand_by_function(0,(*h.source_pattern()).data,callback,h);
    let sources= *h.sources() as *mut Source;if !(*sources.add(index)).refresh_always {reovim_ins_compl_delete(false,h);}
    let sources= *h.sources() as *mut Source;(*sources.add(index)).refresh_always= *h.refresh_always();*h.refresh_always()=false;
});
export!(reovim_cpt_compl_refresh,()->(),h,{
    reovim_ins_compl_make_linear(h);let original=field::<*mut u8>(*h.current_buffer(),h.complete_option_offset());let size=core::ffi::CStr::from_ptr(original.cast()).to_bytes().len();let source=(*h.input()).save_string(original,size);
    reovim_strip_caret_numbers_in_place(source,h);*h.source_index().cast_mut()=0;let mut p=source;
    while *p!=0 {
        while matches!(*p,32|44) {p=p.add(1);}
    if *p==0 {break;}
        let index= *h.source_index() as usize;let sources= *h.sources() as *mut Source;
        if (*sources.add(index)).refresh_always {
            let callback=reovim_get_callback_if_cpt_func(p,index as i32,h);
            if !callback.is_null() {
                reovim_remove_old_matches(h);let mut start=0;let result=reovim_get_userdefined_compl_info((*completion_cursor(h)).col,callback,&mut start,h);
                let sources= *h.sources() as *mut Source;
                if result==0 {if start== -3 {(*sources.add(index)).refresh_always=false;} else {start= -2;}}
                else if start<0 || start>(*completion_cursor(h)).col {start=(*completion_cursor(h)).col;}
                (*sources.add(index)).start_column=start;
                if result==1 {reovim_compl_source_start_timer(index as i32,h);reovim_get_cpt_func_completion_matches(callback,h);}
            }
        }
        crate::options::reovim_copy_option_part(&mut p,h.io_buffer(),h.io_capacity() as usize,c",".as_ptr().cast_mut().cast(),h.options());
        if reovim_may_advance_cpt_index(p,h) {reovim_advance_cpt_sources_index_safe(h);}
    }
    *h.source_index().cast_mut()= -1;(*h.input()).free(source.cast());*h.matches()=reovim_ins_compl_make_cyclic(h);
});
export!(reovim_find_next_match_in_menu,()->*mut Match,h,{
    let forward= *h.shown_direction()==1;let mut entry= *h.shown();
    loop {entry=if forward {(*entry).next} else {(*entry).previous};if (*entry).next.is_null() || (*entry).in_array || (*entry).flags & 1!=0 {break;}}entry
});
export!(reovim_find_next_completion_match,(allow_expansion:bool,todo:i32,advance:bool,matches:*mut i32)->i32,h,{
    let mut todo=todo;let mut found: *mut Match=ptr::null_mut();let no_select=completion_flags(h) & h.popup_flags()[0]!=0 || (*h.autocomplete() && !reovim_ins_compl_has_preinsert(h));
    loop {
        todo-=1;if todo<0 {break;}let mut found_end;
        if *h.shown_direction()==1 && !(**h.shown()).next.is_null() {
            *h.shown()=if !(*h.popup_array()).is_null() {reovim_find_next_match_in_menu(h)} else {(**h.shown()).next};found_end= !(*h.first()).is_null() && ((**h.shown()).next== *h.first() || *h.shown()== *h.first());
        } else if *h.shown_direction()== -1 && !(**h.shown()).previous.is_null() {
            found_end= *h.shown()== *h.first();*h.shown()=if !(*h.popup_array()).is_null() {reovim_find_next_match_in_menu(h)} else {(**h.shown()).previous};found_end |= *h.shown()== *h.first();
        } else {
            if !allow_expansion {if advance {if *h.shown_direction()== -1 {*h.pending()-=todo+1;} else {*h.pending()+=todo+1;}}return -1;}
            if !no_select && advance {if *h.shown_direction()== -1 {*h.pending()-=1;} else {*h.pending()+=1;}}
            *matches=reovim_ins_compl_get_exp(h.start_position(),h);
            while *h.pending()!=0 && *h.direction()== *h.shown_direction() && advance {
                if *h.pending()>0 && !(**h.shown()).next.is_null() {*h.shown()=(**h.shown()).next;*h.pending()-=1;}
                else if *h.pending()<0 && !(**h.shown()).previous.is_null() {*h.shown()=(**h.shown()).previous;*h.pending()+=1;} else {break;}
            }
            found_end=false;
        }
        let leader=reovim_get_leader_for_startcol(*h.shown(),false,h);
        if (**h.shown()).flags & 1==0 && !(*leader).data.is_null() && !reovim_ins_compl_equal(*h.shown(),(*leader).data,(*leader).size,h) && !(fuzzy(h) && (**h.shown()).score!=i32::MIN) {todo+=1;} else {found= *h.shown();}
        if found_end {if !found.is_null() {*h.shown()=found;break;}todo=1;}
    }1
});
export!(reovim_ins_compl_next,(allow_expansion:bool,count:i32,insert_match:bool)->i32,h,{
    let mut matches= -1;let started= *h.started();let original_buffer= *h.current_buffer();let flags=completion_flags(h);
    let no_insert=flags & h.popup_flags()[2]!=0 || (*h.autocomplete() && !reovim_ins_compl_has_preinsert(h));let preinsert=reovim_ins_compl_has_preinsert(h);let delay= *h.autocomplete() && *h.autocomplete_delay()>0;
    if (*h.shown()).is_null() {return -1;}
    if !(*h.leader()).data.is_null() && (**h.shown()).flags & 1==0 && !fuzzy(h) {reovim_ins_compl_update_shown_match(h);}
    let saved_col = (*completion_cursor(h)).col;
    let mut skipped_orig_delete = false;
    if allow_expansion && insert_match && (!*h.longest() || *h.used_match()) {
        if no_insert
            && !started
            && !preinsert
            && !preinsert_longest(h)
            && *h.mode() == 0
            && cpt_only_builtin_word_sources(h)
            && compl_line_matches_at_word_end(h, *h.original())
        {
            (*completion_cursor(h)).col = *h.column();
            *h.insertion_end() = *h.column();
            h.completed_item(crate::value::reovim_tv_dict_alloc_lock(h.values(), 2));
            skipped_orig_delete = true;
        } else {
            reovim_ins_compl_delete(false,h);
        }
    }
    let mut advance=count!=1 || !allow_expansion || !*h.longest();if *h.restarting() {advance=false;*h.restarting()=false;}
    let _skip_guard = if skipped_orig_delete {
        SKIP_CURSOR_ORIG_MATCH.store(true, Ordering::Relaxed);
        Some(SkipCursorOrigGuard)
    } else {
        None
    };
    let found_rc = reovim_find_next_completion_match(allow_expansion,count,advance,&mut matches,h);
    drop(_skip_guard);
    if found_rc == -1 {
        if skipped_orig_delete && *h.current_buffer() == original_buffer {
            (*completion_cursor(h)).col = saved_col;
            *h.insertion_end() = saved_col;
        }
        return -1;
    }
    if *h.current_buffer()!=original_buffer {return -1;}
    if skipped_orig_delete {
        (*completion_cursor(h)).col = saved_col;
        *h.insertion_end() = saved_col;
    }
    if !started && preinsert_longest(h) {reovim_ins_compl_insert(true,true,h);if delay {(*crate::input::buffer::buffer_hf::state()).update_screen();}}
    else if no_insert && !started && !preinsert {
        if skipped_orig_delete && compl_line_matches(h, *h.original()) {
            *h.insertion_end() = (*completion_cursor(h)).col;
            *h.used_match()=false;
        } else {
            reovim_ins_compl_insert_bytes((*h.original()).data.add(completion_length(h) as usize),-1,h);*h.used_match()=false;tail::reovim_restore_orig_extmarks(h);
        }
    }
    else if insert_match {
        if !*h.longest() || *h.used_match() {let prefix=preinsert_longest(h) && (**h.shown()).flags & 1!=0;reovim_ins_compl_insert(preinsert || prefix,prefix,h);}
        else {reovim_ins_compl_insert_bytes((*h.leader()).data.add(completion_length(h) as usize),-1,h);}
        if strings_equal((**h.shown()).text.data,(*h.original()).data) {tail::reovim_restore_orig_extmarks(h);}
    } else {*h.used_match()=false;}
    if !allow_expansion {(*crate::input::buffer::buffer_hf::state()).update_screen();if !delay {reovim_ins_compl_show_pum(h);}reovim_ins_compl_delete(false,h);}
    *h.enter_selects()=if no_insert && !started && (**h.shown()).flags & 1==0 {true} else {!insert_match && !(*h.popup_array()).is_null()};
    if !(**h.shown()).filename.is_null() {reovim_ins_compl_show_filename(h);}matches
});

export!(reovim_ins_ctrl_x,()->(),h,{
    if *h.mode()!=11 {
        if *h.continuation() & 4!=0 {*h.continuation().cast_mut() |= 6;} else {*h.continuation().cast_mut()=0;}
        *h.mode().cast_mut()=1;*h.submode()=crate::options::retired::translate(*h.ctrl_x_message()).cast_mut();*h.previous_submode()=ptr::null_mut();*h.redraw_mode()=true;
    } else {*h.mode().cast_mut()=17;}
    super::state::reovim_may_trigger_modechanged(crate::input::buffer::buffer_hf::state());
});
export!(reovim_check_compl_option,(dictionary:bool)->bool,h,{
    let index=usize::from(!dictionary);let local=field::<*mut u8>(*h.current_buffer(),h.dictionary_offsets()[index]);let global= *h.dictionary_globals()[index];
    let empty= *local==0 && *global==0 && if dictionary {field::<i32>(*crate::input::buffer::buffer_hf::current_window(),h.spell_offset())==0} else {*local_function(h,*h.current_buffer(),2)==0 && **h.global_thesaurus()==0};
    if empty {
        *h.mode().cast_mut()=0;*h.submode()=ptr::null_mut();let message=if dictionary {c"'dictionary' option is empty"} else {c"'thesaurus' option is empty"};(*h.buffers()).error(message.as_ptr().cast());
        if *h.error_silent()==0 && !*h.assert_failure() {h.beep(h.completion_beep());(*h.buffers()).set_cursor();h.message_delay(2004,false);}false
    } else {true}
});
export!(reovim_get_next_dict_tsr_completion,(kind:i32,dictionary:*mut u8,flags:i32)->(),h,{
    let thesaurus=kind==266;
    if thesaurus && (*local_function(h,*h.current_buffer(),2)!=0 || **h.global_thesaurus()!=0) {reovim_expand_by_function(kind,(*h.pattern()).data,ptr::null_mut(),h);}
    else {
        let index=usize::from(thesaurus);let local=field::<*mut u8>(*h.current_buffer(),h.dictionary_offsets()[index]);
        let source=if !dictionary.is_null() {dictionary} else if *local==0 {*h.dictionary_globals()[index]} else {local};
        reovim_ins_compl_dictionaries(source,(*h.pattern()).data,if dictionary.is_null() {0} else {flags},thesaurus,h);
    }
});
export!(reovim_ins_compl_show_filename,()->(),h,{
    let lead=crate::options::retired::translate(c"match in file".as_ptr().cast());let mut space= *h.status_column()-(*h.input()).string_width(lead)-2;if space<=0 {return;}
    let filename=(**h.shown()).filename;let mut start=filename;let mut end=filename;let compose=crate::value::mbyte::retired::utf_composinglike;
    while *end!=0 {
        space-=crate::value::expression::text::reovim_ptr2cells(h.text(),end);
        while space<0 {space+=crate::value::expression::text::reovim_ptr2cells(h.text(),start);start=start.add(crate::grapheme::reovim_utfc_ptr2len(start,compose) as usize);}
        end=end.add(crate::grapheme::reovim_utfc_ptr2len(end,compose) as usize);
    }
    if !*h.autocomplete() {*h.message_history_off()=true;h.format_filename(lead,start>filename,start);(*h.input()).message(h.io_buffer(),0);*h.message_history_off()=false;*h.redraw_command_line()=false;}
});
export!(reovim_spell_back_to_badword,()->(),h,{
    let mut previous= *completion_cursor(h);*h.spell_bad_length().cast_mut()=h.spell_previous(*crate::input::buffer::buffer_hf::current_window());
    if (*completion_cursor(h)).col!=previous.col {super::edit::arrow::reovim_start_arrow(&mut previous,(&raw const crate::input::edit::retired::reovim_insert_arrow_host));}
});
export!(reovim_get_next_tag_completion,()->(),h,{
    let old= *h.ignore_case();*h.ignore_case().cast_mut()=h.case_insensitive((*h.pattern()).data);*h.tag_at_cursor()=true;
    let mut count=0;let mut matches=ptr::null_mut();let flags=h.tag_flags()[0]|if *h.mode()!=0 {h.tag_flags()[1]} else {0};
    let filename=field::<*mut u8>(*h.current_buffer(),h.buffer_filename_offset());
    if h.find_tags((*h.pattern()).data,&mut count,&mut matches,flags,h.tag_flags()[2],filename)==1 && count>0 {reovim_ins_compl_add_matches(count,matches,*h.ignore_case(),h);}
    *h.tag_at_cursor()=false;*h.ignore_case().cast_mut()=old;
});

unsafe fn previous_character(h: &CompleteHost, line: *mut u8, text: *mut u8) -> *mut u8 {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        text.sub(
            crate::value::mbyte::reovim_utf_head_off(line, text.sub(1), (*h.options()).mbyte())
                as usize
                + 1,
        )
    }
}
unsafe fn word_pointer(h: &CompleteHost, text: *const u8) -> bool {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        crate::value::expression::text::reovim_vim_iswordp_buf(h.text(), text, *h.current_buffer())
    }
}
unsafe fn copy_pattern(h: &CompleteHost, text: *const u8, size: usize) {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let output = (*h.input()).allocate(size + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text, output, size);
        *output.add(size) = 0;
        *h.pattern() = ApiString { data: output, size };
    }
}
export!(reovim_get_normal_compl_info,(line:*mut u8,start:i32,column:i32)->i32,h,{
    let mut start=start;
    if *h.continuation() & 16!=0 || *h.mode()==263 {
        if *h.continuation() & 1==0 {
            loop {start-=1;if start<0 || !h.identifier(*line.add(start as usize) as i32) {break;}}
            start+=1;*h.column().cast_mut()+=start;*h.length()=column-start;
        }
        if *h.ignore_case()!=0 {let text=h.fold_case(line.add(*h.column() as usize),*h.length(),ptr::null_mut(),0);*h.pattern()=ApiString{data:text,size:core::ffi::CStr::from_ptr(text.cast()).to_bytes().len()};}
        else {copy_pattern(h,line.add(*h.column() as usize),*h.length() as usize);}
    } else if *h.continuation() & 1!=0 {
        let prefix=if !word_pointer(h,line.add(*h.column() as usize)) || (*h.column()>0 && word_pointer(h,previous_character(h,line,line.add(*h.column() as usize)))) {&b""[..]} else {&b"\\<"[..]};
        let size=reovim_quote_meta(ptr::null_mut(),line.add(*h.column() as usize),*h.length(),h) as usize+prefix.len();let text=(*h.input()).allocate(size).cast::<u8>();ptr::copy_nonoverlapping(prefix.as_ptr(),text,prefix.len());*text.add(prefix.len())=0;
        reovim_quote_meta(text.add(prefix.len()),line.add(*h.column() as usize),*h.length(),h);*h.pattern()=ApiString{data:text,size:size-1};
    } else {
        start-=1;
        if start<0 || !word_pointer(h,previous_character(h,line,line.add((start+1) as usize))) {
            copy_pattern(h,b"\\<\\k\\k".as_ptr(),6);*h.column().cast_mut()+=column;*h.length()=0;*h.nonkeyword().cast_mut()=true;
        } else {
            start-=crate::value::mbyte::reovim_utf_head_off(line,line.add(start as usize),(*h.options()).mbyte());
            let class=h.word_class(line.add(start as usize));
            loop {start-=1;if start<0 {break;}let offset=crate::value::mbyte::reovim_utf_head_off(line,line.add(start as usize),(*h.options()).mbyte());if class!=h.word_class(line.add((start-offset) as usize)) {break;}start-=offset;}
            start+=1;*h.column().cast_mut()+=start;*h.length()=column-start;
            if *h.length()==1 {
                let text=(*h.input()).allocate(7).cast::<u8>();*text=b'\\';*text.add(1)=b'<';*text.add(2)=0;reovim_quote_meta(text.add(2),line.add(*h.column() as usize),1,h);
                let end=core::ffi::CStr::from_ptr(text.cast()).to_bytes().len();*text.add(end)=b'\\';*text.add(end+1)=b'k';*text.add(end+2)=0;*h.pattern()=ApiString{data:text,size:end+2};
            } else {
                let size=reovim_quote_meta(ptr::null_mut(),line.add(*h.column() as usize),*h.length(),h) as usize+2;let text=(*h.input()).allocate(size).cast::<u8>();*text=b'\\';*text.add(1)=b'<';*text.add(2)=0;reovim_quote_meta(text.add(2),line.add(*h.column() as usize),*h.length(),h);*h.pattern()=ApiString{data:text,size:size-1};
            }
        }
    }
    if *h.mode()==0 && *h.continuation() & 32==0 {reovim_setup_cpt_sources(h);reovim_prepare_cpt_compl_funcs(h);}1
});
export!(reovim_get_filename_compl_info,(line:*mut u8,start:i32,column:i32)->i32,h,{
    let mut start=start;
    if start>0 {
        let original=line.add(start as usize);let mut p=previous_character(h,line,original);
        while p>line && h.filename(crate::utf8::reovim_utf_ptr2char(p)) {p=previous_character(h,line,p);}
        let mut file_character=false;
        if h.windows() && p>line && h.drive_letter(p.sub(1),original.offset_from(p.sub(1)) as usize) {p=p.sub(if p==line.add(1) {1} else {2});file_character=true;}
        file_character |= h.filename(crate::utf8::reovim_utf_ptr2char(p));start=if p==line && file_character {0} else {p.offset_from(line) as i32+1};
    }
    *h.column().cast_mut()+=start;*h.length()=column-start;
    let text=crate::completion::reovim_addstar(line.add(*h.column() as usize),*h.length() as usize,h.expansion_modes()[0],h.options());*h.pattern()=ApiString{data:text,size:core::ffi::CStr::from_ptr(text.cast()).to_bytes().len()};1
});
export!(reovim_get_cmdline_compl_info,(line:*mut u8,column:i32)->i32,h,{
    copy_pattern(h,line,column as usize);let xp=h.command_expansion();crate::completion::reovim_set_cmd_context(xp,(*h.pattern()).data,(*h.pattern()).size as i32,column,0,h.options());
    if field::<i32>(xp,crate::options::EXPAND_CONTEXT)==h.expansion_modes()[1] {h.expand_lua_pattern(xp);}
    let context=field::<i32>(xp,crate::options::EXPAND_CONTEXT);
    *h.column().cast_mut()=if context==h.expansion_modes()[2] || context==h.expansion_modes()[3] {column} else {field::<*mut u8>(xp,crate::options::EXPAND_PATTERN).offset_from((*h.pattern()).data) as i32};
    *h.length()=column-*h.column();1
});
export!(reovim_get_userdefined_compl_info,(column:i32,callback:*mut Callback,start_column:*mut i32)->i32,h,{
    let mut callback=callback;let is_source= !callback.is_null();let state=crate::input::buffer::buffer_hf::state();let mode= *crate::input::state::state_hf::mode();
    if !is_source {
        let name=reovim_get_complete_funcname(*h.mode(),h);if *name==0 {let option=if *h.mode()==12 {c"completefunc"} else {c"omnifunc"};(*h.input()).argument_error(h.option_not_set(),option.as_ptr().cast());return 0;}callback=reovim_get_insert_callback(*h.mode(),h);
    }
    let mut arguments=[Value{kind:1,lock:0,data:crate::value::Payload{number:1}},Value{kind:2,lock:0,data:crate::value::Payload{string:c"".as_ptr().cast_mut().cast()}},Value{kind:0,lock:0,data:crate::value::Payload{number:0}}];
    let position= *completion_cursor(h);*h.text_lock()+=1;let start=h.callback_number(callback,2,arguments.as_mut_ptr()) as i32;*h.text_lock()-=1;
    *crate::input::state::state_hf::mode().cast_mut()=mode;*completion_cursor(h)=position;h.check_cursor(*crate::input::buffer::buffer_hf::current_window());h.validate_cursor(*crate::input::buffer::buffer_hf::current_window());
    let cursor= *completion_cursor(h);if cursor.line!=position.line || cursor.col!=position.col || cursor.extra!=position.extra {(*h.buffers()).error(h.deleted_completion_error());return 0;}
    if !start_column.is_null() {*start_column=start;}
    if start== -2 || crate::options::retired::aborting() {return 0;}
    if start== -3 {if is_source {return 0;}*h.mode().cast_mut()=0;*h.submode()=ptr::null_mut();if !h.suppress_menu() {h.clear_command_line();}return 0;}
    *h.refresh_always()=false;if !is_source {reovim_set_compl_globals(start,column,false,h);}1
});
export!(reovim_compl_get_info,(line:*mut u8,start:i32,column:i32,line_invalid:*mut bool)->i32,h,{
    let mode= *h.mode();let thesaurus=mode==266 && (*local_function(h,*h.current_buffer(),2)!=0 || **h.global_thesaurus()!=0);
    if matches!(mode,0|19) || (mode & 256!=0 && !thesaurus) {if reovim_get_normal_compl_info(line,start,column,h)!=1 {return 0;}*line_invalid=true;}
    else if matches!(mode,3|16) {return reovim_get_wholeline_compl_info(line,column,h);}
    else if mode==4 {return reovim_get_filename_compl_info(line,start,column,h);}
    else if mode==11 {return reovim_get_cmdline_compl_info(line,column,h);}
    else if matches!(mode,12|13) || thesaurus {if reovim_get_userdefined_compl_info(column,ptr::null_mut(),ptr::null_mut(),h)!=1 {return 0;}*line_invalid=true;}
    else if mode==14 {if reovim_get_spell_compl_info(start,column,h)==0 {return 0;}*line_invalid=true;}
    else {h.internal_error(c"ins_complete()".as_ptr().cast());return 0;}1
});

export!(reovim_set_ctrl_x_mode,(character:i32)->bool,h,{
    let mut result=false;
    match character {
        5|25=>{
            *h.mode().cast_mut()=2;let message=if *crate::input::state::state_hf::mode() & 256==0 {c" (insert) Scroll (^E/^Y)"} else {c" (replace) Scroll (^E/^Y)"};
            *h.submode()=crate::options::retired::translate(message.as_ptr().cast()).cast_mut();*h.previous_submode()=ptr::null_mut();*h.redraw_mode()=true;
        },
        12=>*h.mode().cast_mut()=3,6=>*h.mode().cast_mut()=4,11=>*h.mode().cast_mut()=265,
        18=>{if super::buffer::reovim_vpeekc(h.buffers())!=b'=' as i32 {*h.mode().cast_mut()=19;}},
        20=>*h.mode().cast_mut()=266,21=>*h.mode().cast_mut()=12,15=>*h.mode().cast_mut()=13,
        115|19=>{*h.mode().cast_mut()=14;*h.error_off()+=1;reovim_spell_back_to_badword(h);*h.error_off()-=1;},
        29=>*h.mode().cast_mut()=261,
        9=>*h.mode().cast_mut()=262,4=>*h.mode().cast_mut()=263,22|17=>*h.mode().cast_mut()=11,
        26=>{*h.mode().cast_mut()=0;*h.submode()=ptr::null_mut();*h.redraw_mode()=true;result=true;},
        key if key==h.mode_keys()[0]=>*h.mode().cast_mut()=262,
        key=>{
            if matches!(key,16|14) {if *h.continuation() & 6==0 {*h.continuation().cast_mut() |= 32;} else if *h.continuation_mode()!=0 {*h.continuation().cast_mut() &= !32;}}
            if key==24 {if *h.continuation_mode()!=0 {*h.continuation().cast_mut()=0;} else {*h.continuation_mode()=1;}}
            *h.mode().cast_mut()=0;*h.submode()=ptr::null_mut();*h.redraw_mode()=true;
        }
    }result
});
export!(reovim_ins_compl_stop,(character:i32,previous_mode:i32,result:bool)->bool,h,{
    let mut result=result;let window= *crate::input::buffer::buffer_hf::current_window();
    let active= *h.started() && window== *h.completion_window() && field::<*mut c_void>(window,h.window_scan_offsets()[1])== *h.completion_buffer();
    if preinsert_effect(h) && active {reovim_ins_compl_delete(false,h);}
    if !(*h.current()).is_null() || !(*h.leader()).data.is_null() || character==5 {
        let text=if !(*h.current()).is_null() && *h.used_match() && character!=5 {(**h.current()).text.data} else {ptr::null_mut()};reovim_ins_compl_fixRedoBufForLeader(text,h);
    }
    let mut cindent=h.can_cindent();
    if *h.continuation_mode()==3 {if cindent {h.cindent();cindent=false;}}
    else if !*h.autocomplete() || *h.used_match() {
        let column=(*completion_cursor(h)).col;if column>0 {crate::cursor::reovim_dec_cursor(h.cursor_owner());}
        if !*crate::input::buffer::buffer_hf::arrow_used() && !super::edit::reovim_ins_need_undo_get(&raw const crate::input::edit::retired::reovim_edit_host) && character!=5 {super::edit::text::reovim_insertchar(0,0,-1,completion_text(h));}
        if column>0 && *h.current_line().add((*completion_cursor(h)).col as usize)!=0 {crate::cursor::reovim_inc_cursor(h.cursor_owner());}
    }
    let mut word=ptr::null_mut();
    if (character==25 || (*h.enter_selects() && (matches!(character,13|10) || character==h.mode_keys()[1]))) && h.popup_visible() {
        let text=(**h.shown()).text.data;word=(*h.input()).save_string(text,core::ffi::CStr::from_ptr(text.cast()).to_bytes().len());result=true;h.redraw_line(*crate::input::buffer::buffer_hf::current_window(),(*completion_cursor(h)).line);
    }
    if word.is_null() && character!=5 && *h.used_match() && (*h.popup_array()).is_null() && !(*h.current()).is_null() && !(**h.current()).text.data.is_null() {
        let text=(**h.current()).text.data;word=(*h.input()).save_string(text,core::ffi::CStr::from_ptr(text.cast()).to_bytes().len());
    }
    if character==5 {
        let text=if !(*h.leader()).data.is_null() {*h.leader()} else if !(*h.first()).is_null() {*h.original()} else {ApiString{data:ptr::null_mut(),size:0}};
        if compl_line_matches(h, text) {
            *h.insertion_end() = (*completion_cursor(h)).col;
            h.completed_item(crate::value::reovim_tv_dict_alloc_lock(h.values(), 2));
        } else {
            reovim_ins_compl_delete(false,h);
            if !text.data.is_null() {let length=completion_length(h);if text.size as i32>length {reovim_ins_compl_insert_bytes(text.data.add(length as usize),text.size as i32-length,h);}}
        }
        tail::reovim_restore_orig_extmarks(h);result=true;
    }
    h.auto_format(false,true);*h.mode().cast_mut()=previous_mode;h.done_pre_event();
    reovim_ins_compl_free(h);*h.started()=false;*h.matches()=0;if !h.suppress_menu() {h.clear_command_line();}
    *h.mode().cast_mut()=0;*h.enter_selects()=false;if !(*h.submode()).is_null() {*h.submode()=ptr::null_mut();*h.redraw_mode()=true;}
    *h.autocomplete().cast_mut()=false;*h.nonkeyword().cast_mut()=false;*h.best_count()=0;*h.insertion_end()=0;
    if character==3 && *h.command_window_type()!=0 {(*crate::input::buffer::buffer_hf::state()).update_screen();}
    if cindent && h.cinkeys(h.complete_key(),b' ' as i32,h.in_indent(0)) {h.cindent();}
    reovim_do_autocmd_completedone(character,previous_mode,word,h);(*h.input()).free(word.cast());result
});
export!(reovim_ins_compl_prep,(character:i32)->bool,h,{
    let mut result=false;let previous= *h.mode();
    if character!=18 && reovim_vim_is_ctrl_x_key(character,h) {*h.extra_submode()=ptr::null_mut();}
    if h.ignore_prep_keys().contains(&character) {return false;}
    if *h.mode()==17 && character!=24 {
        if matches!(character,22|17|26) || tail::reovim_ins_compl_pum_key(character,h) || !reovim_vim_is_ctrl_x_key(character,h) {*h.mode().cast_mut()=11;if character==26 {result=true;}}
        else {*h.mode().cast_mut()=11;reovim_ins_compl_prep(32,h);*h.mode().cast_mut()=1;}
    }
    if *h.mode()==1 || (*h.mode()==0 && !*h.started()) {*h.longest().cast_mut()=completion_flags(h) & h.longest_flag()!=0;*h.used_match()=true;}
    if *h.mode()==1 {result=reovim_set_ctrl_x_mode(character,h);}
    else if *h.mode()!=0 {if !reovim_vim_is_ctrl_x_key(character,h) {*h.mode().cast_mut()=if *h.mode()==2 {0} else {8};*h.submode()=ptr::null_mut();}*h.redraw_mode()=true;}
    if *h.started() || *h.mode()==8 {
        *h.redraw_mode()=true;
        if (*h.mode()==0 && !matches!(character,14|16|18) && !tail::reovim_ins_compl_pum_key(character,h)) || *h.mode()==8 {result=reovim_ins_compl_stop(character,previous,result,h);}
    } else if *h.mode()==15 {reovim_do_autocmd_completedone(character,*h.mode(),ptr::null_mut(),h);}
    super::state::reovim_may_trigger_modechanged(crate::input::buffer::buffer_hf::state());
    if !reovim_vim_is_ctrl_x_key(character,h) {*h.continuation().cast_mut()=0;*h.continuation_mode()=0;}result
});

export!(reovim_ins_compl_start,()->i32,h,{
    let did_indent= *h.indentation_flags()[0];for flag in h.indentation_flags() {*flag=false;}
    if super::edit::arrow::reovim_stop_arrow(&raw const crate::input::edit::retired::reovim_insert_arrow_host)==0 {*h.indentation_flags()[0]=did_indent;return 0;}
    let mut line=h.current_line();let column=(*completion_cursor(h)).col;*h.pending()=0;*h.completion_line().cast_mut()=(*completion_cursor(h)).line;
    if *h.continuation() & 6==6 && *h.continuation_mode()== *h.mode() {reovim_ins_compl_continue_search(line,h);} else {*h.continuation().cast_mut() &= 32;}
    let mut start=0;
    if *h.continuation() & 1==0 {
        *h.continuation_mode()= *h.mode();if *h.mode()!=0 {*h.continuation().cast_mut()=0;}*h.continuation().cast_mut() |= 4;*h.start_position()= *completion_cursor(h);start=column;*h.column().cast_mut()=0;
    }
    let mut invalid=false;
    if reovim_compl_get_info(line,start,column,&mut invalid,h)==0 {
        if matches!(*h.mode(),12|13) || (*h.mode()==266 && (*local_function(h,*h.current_buffer(),2)!=0 || **h.global_thesaurus()!=0)) {*h.indentation_flags()[0]=did_indent;}return 0;
    }
    if invalid {line=h.current_line();}
    if *h.continuation() & 1!=0 {
        if !h.suppress_menu() {*h.previous_submode()=crate::options::retired::translate(c" Adding".as_ptr().cast()).cast_mut();}
        if matches!(*h.mode(),3|16) {
            let buffer= *h.current_buffer();let comments=buffer.cast::<u8>().add(h.comments_offset()).cast::<*mut u8>();let old= *comments;*comments=c"".as_ptr().cast_mut().cast();
            (*h.start_position()).line=(*completion_cursor(h)).line;(*h.start_position()).col= *h.column();super::edit::lifecycle::reovim_ins_eol(13,(&raw const crate::input::edit::retired::reovim_insert_lifecycle_host));
            let comments=(*h.current_buffer()).cast::<u8>().add(h.comments_offset()).cast::<*mut u8>();*comments=old;
            *h.length()=0;*h.column().cast_mut()=(*completion_cursor(h)).col;*h.completion_line().cast_mut()=(*completion_cursor(h)).line;
        }
    } else {*h.previous_submode()=ptr::null_mut();(*h.start_position()).col= *h.column();}
    if !h.suppress_menu() && !*h.autocomplete() {let mode=if *h.continuation() & 32!=0 {15} else {*h.mode() & !256};*h.submode()=crate::options::retired::translate(*h.submode_messages().add(mode as usize)).cast_mut();}
    reovim_ins_compl_fixRedoBufForLeader(ptr::null_mut(),h);clear_string(h,h.original());clear_extmarks(h);
    let size= *h.length() as usize;let text=(*h.input()).allocate(size+1).cast::<u8>();ptr::copy_nonoverlapping(line.add(*h.column() as usize),text,size);*text.add(size)=0;*h.original()=ApiString{data:text,size};tail::reovim_save_orig_extmarks(h);
    let flags=1|if *h.ignore_case()!=0 {16} else {0};
    if reovim_ins_compl_add(text,size as i32,ptr::null_mut(),ptr::null(),false,ptr::null_mut(),0,flags,false,ptr::null(),i32::MIN,h)!=1 {clear_string(h,h.pattern());clear_string(h,h.original());clear_extmarks(h);*h.indentation_flags()[0]=did_indent;return 0;}
    if !h.suppress_menu() && !*h.autocomplete() {*h.extra_submode()=crate::options::retired::translate(c"-- Searching...".as_ptr().cast()).cast_mut();*h.submode_highlight()=h.highlights()[2];h.show_mode();*h.extra_submode()=ptr::null_mut();(*h.buffers()).flush_ui();}
    *h.indentation_flags()[0]=did_indent;1
});
export!(reovim_ins_compl_show_statusmsg,()->(),h,{
    if (**h.first()).next== *h.first() {let message=if *h.continuation() & 1!=0 && *h.length()>1 {h.status_errors()[0]} else {h.status_errors()[1]};*h.extra_submode()=crate::options::retired::translate(message).cast_mut();*h.submode_highlight()=h.highlights()[0];}
    if (*h.extra_submode()).is_null() {
        if (**h.current()).flags & 1!=0 {*h.extra_submode()=crate::options::retired::translate(c"Back at original".as_ptr().cast()).cast_mut();*h.submode_highlight()=h.highlights()[1];}
        else if *h.continuation() & 8!=0 {*h.extra_submode()=crate::options::retired::translate(c"Word from other line".as_ptr().cast()).cast_mut();*h.submode_highlight()=h.highlights()[2];}
        else if (**h.current()).next==(**h.current()).previous {*h.extra_submode()=crate::options::retired::translate(c"The only match".as_ptr().cast()).cast_mut();*h.submode_highlight()=h.highlights()[2];(**h.current()).number=1;}
        else {
            if (**h.current()).number== -1 {reovim_ins_compl_update_sequence_numbers(h);}
            if (**h.current()).number!= -1 {h.format_reference((**h.current()).number,*h.matches());*h.extra_submode()=h.match_reference();*h.submode_highlight()=h.highlights()[3];if *h.dollar_column()>=0 {h.cursor_columns(*crate::input::buffer::buffer_hf::current_window(),0);}}
        }
    }
    *h.redraw_mode()=true;
    if !h.suppress_menu() {
        if !(*h.extra_submode()).is_null() {if *h.show_mode_option()==0 {*h.message_history_off()=true;(*h.input()).set_message_kind(c"completion".as_ptr().cast());let attribute=if *h.submode_highlight()<h.highlights()[2] {*h.submode_highlight()+1} else {0};(*h.input()).message(*h.extra_submode(),attribute);*h.message_history_off()=false;}}
        else {h.clear_command_line();}
    }
});
export!(reovim_ins_complete,(character:i32,enable_popup:bool)->i32,h,{
    let disable_delay= *h.started() && *h.mode()==0 && (matches!(character,14|16|18) || tail::reovim_ins_compl_pum_key(character,h));
    *h.direction().cast_mut()=reovim_ins_compl_key2dir(character,h);let insert=reovim_ins_compl_use_match(character,h);
    if !*h.started() {if reovim_ins_compl_start(h)==0 {return 0;}} else if insert && super::edit::arrow::reovim_stop_arrow(&raw const crate::input::edit::retired::reovim_insert_arrow_host)==0 {return 0;}
    let mut started=0;if *h.autocomplete() && *h.autocomplete_delay()>0 && !disable_delay {started=h.clock();}
    let window= *crate::input::buffer::buffer_hf::current_window();*h.completion_window()=window;*h.completion_buffer()=field::<*mut c_void>(window,h.window_scan_offsets()[1]);*h.shown()= *h.current();*h.shown_direction().cast_mut()= *h.direction();*h.best_count()=0;
    let row=field::<i32>(window,h.window_scan_offsets()[3]);let left=field::<i32>(window,h.window_scan_offsets()[4]);
    let count=reovim_ins_compl_next(true,reovim_ins_compl_key2count(character,h),insert,h);
    if *h.autocomplete() {*h.time_expired()=false;}
    if count>1 {*h.matches()=count;}*h.current()= *h.shown();*h.direction().cast_mut()= *h.shown_direction();
    let state=&*crate::input::buffer::buffer_hf::state();
    if *h.interrupted() && *crate::input::state::state_hf::global_busy()==0 {super::buffer::reovim_vgetc(h.buffers());*h.interrupted().cast_mut()=false;}
    let no_matches=(**h.first()).next== *h.first();
    if no_matches && (*h.length()>1 || *h.continuation() & 1!=0 || (*h.mode()!=0 && !matches!(*h.mode(),262|263))) {*h.continuation().cast_mut() &= !4;}
    if (**h.current()).flags & 4!=0 {*h.continuation().cast_mut() |= 8;} else {*h.continuation().cast_mut() &= !8;}
    if !h.suppress_menu() && !*h.autocomplete() {reovim_ins_compl_show_statusmsg(h);}
    if *h.autocomplete() && *h.autocomplete_delay()>0 && !disable_delay && !no_matches && h.clock().wrapping_sub(started)/1_000_000<*h.autocomplete_delay() as u64 {
        (*h.buffers()).set_cursor();(*h.buffers()).flush_ui();
        loop {
            if super::buffer::reovim_char_avail(h.buffers()) {
                let window= *crate::input::buffer::buffer_hf::current_window();let active= *h.started() && window== *h.completion_window() && field::<*mut c_void>(window,h.window_scan_offsets()[1])== *h.completion_buffer();
                if preinsert_effect(h) && active {reovim_ins_compl_delete(false,h);*h.insertion_end()= *h.column();}
                reovim_ins_compl_restart(h);*h.completion_interrupted().cast_mut()=true;break;
            } else {h.delay(2,true);}
            if h.clock().wrapping_sub(started)/1_000_000>= *h.autocomplete_delay() as u64 {break;}
        }
    }
    if enable_popup && !*h.completion_interrupted() {reovim_show_pum(row,left,h);}*h.was_interrupted().cast_mut()= *h.completion_interrupted();*h.completion_interrupted().cast_mut()=false;1
});
export!(reovim_fuzzy_longest_match,()->(),h,{
    if *h.best_count()==0 {return;}
    let next=(*(**h.first()).next).next;let more= !next.is_null() && next!= *h.first();let mut entry=if *h.mode()==3 {*h.first()} else {(**h.first()).next};
    if *h.best_count()==1 {if !more {reovim_ins_compl_longest_insert((*entry).text.data,h);*h.best_count()=0;}*h.best_count()=0;return;}
    let count= *h.best_count() as usize;if count>usize::MAX/core::mem::size_of::<*mut Match>() {return;}
    let mut matches = Vec::with_capacity(count);
    for _ in 0..count {if entry.is_null() {break;}matches.push(entry);entry=(*entry).next;}
    if matches.is_empty() {*h.best_count()=0;return;}
    let prefix=(*matches[0]).text.data;let mut length=(*matches[0]).text.size as i32;let compose=crate::value::mbyte::retired::utf_composinglike;
    for &item in &matches[1..] {
        let mut match_text=(*item).text.data;let mut text=prefix;let mut matched=0;
        while matched<length && *match_text!=0 && *text!=0 {
            if strncmp(text.cast(),match_text.cast(),crate::grapheme::reovim_utfc_ptr2len(text,compose) as usize)!=0 {break;}
            text=advance_cluster(h,text);match_text=advance_cluster(h,match_text);matched+=1;
        }
        if matched>0 {length=matched;}
    }
    let leader=leader_text(h);
    if leader.size==0 || strncmp(prefix.cast(),leader.data.cast(),leader.size)==0 {
        let mut buf = Vec::with_capacity(length as usize + 1);
        buf.extend_from_slice(core::slice::from_raw_parts(prefix, length as usize));
        buf.push(0);
        reovim_ins_compl_longest_insert(buf.as_mut_ptr(),h);
    }
    *h.best_matches()=ptr::null_mut();*h.best_count()=0;
});

export!(reovim_get_register_completion,()->(),h,{
    let mut direction= *h.direction();let adding= *h.continuation() & 1!=0;let compose=crate::value::mbyte::retired::utf_composinglike;
    for index in 0..39 {
        let name=super::register::name(index) as i32;if !super::register::reovim_valid_yank_reg(name,false,h.registers()) || name==95 {continue;}
        let register=super::register::reovim_copy_register(name,h.registers());
        if (*register).lines.is_null() || (*register).count==0 {super::register::reovim_free_register(register,h.registers());(*h.input()).free(register.cast());continue;}
        for index in 0..(*register).count {
            let text=(*(*register).lines.add(index)).data;if text.is_null() {continue;}
            let size=core::ffi::CStr::from_ptr(text.cast()).to_bytes().len();
            if adding {
                if size==0 {continue;}
                let original= *h.original();let equal=original.data.is_null() || if *h.ignore_case()!=0 {crate::text::case_compare::strncasecmp(text, original.data, original.size)==0} else {strncmp(text.cast(),original.data.cast(),original.size)==0};
                if equal && reovim_ins_compl_add_infercase(text,size as i32,*h.ignore_case()!=0,ptr::null_mut(),direction,false,i32::MIN,h)==1 {direction=1;}
            } else {
                let end=text.add(size);let mut p=text;
                while p<end && *p!=0 {
                    let old=p;p=reovim_find_word_start(p,h);if p>=end || *p==0 {break;}
                    let mut word_end=reovim_find_word_end(p,h);if word_end<=p {word_end=p.add(crate::grapheme::reovim_utfc_ptr2len(p,compose) as usize);}
    if word_end>end {word_end=end;}
                    let length=word_end.offset_from(p) as i32;let original= *h.original();
                    let equal=original.data.is_null() || if *h.ignore_case()!=0 {crate::text::case_compare::strncasecmp(p, original.data, original.size)==0} else {strncmp(p.cast(),original.data.cast(),original.size)==0};
                    if length>0 && equal && reovim_ins_compl_add_infercase(p,length,*h.ignore_case()!=0,ptr::null_mut(),direction,false,i32::MIN,h)==1 {direction=1;}
                    p=word_end;if p<=old {p=old.add(crate::grapheme::reovim_utfc_ptr2len(old,compose) as usize);}
                }
            }
        }
        super::register::reovim_free_register(register,h.registers());(*h.input()).free(register.cast());
    }
});
export!(reovim_ins_compl_get_next_word_or_line,(buffer:*mut c_void,position:*mut crate::value::mbyte::Position,length:*mut i32,continued:*mut bool)->*mut u8,h,{
    *length=0;let mut text=h.buffer_line(buffer,(*position).line).add((*position).col as usize);let mut size=h.buffer_line_length(buffer,(*position).line)-(*position).col;
    let line_count=field::<i32>(buffer,LINE_COUNT_OFFSET);
    if matches!(*h.mode(),3|16) {
        if *h.continuation() & 1!=0 {if (*position).line>=line_count {return ptr::null_mut();}text=h.buffer_line(buffer,(*position).line+1);size=h.buffer_line_length(buffer,(*position).line+1);
            if *h.paste_mode()==0 {let original=text;while matches!(*text,32|9) {text=text.add(1);}size-=text.offset_from(original) as i32;}
        }
    } else {
        let mut end=text;
        if *h.continuation() & 1!=0 && *h.length()<=size {end=end.add(*h.length() as usize);if word_pointer(h,end) {return ptr::null_mut();}end=reovim_find_word_start(end,h);}
        end=reovim_find_word_end(end,h);size=end.offset_from(text) as i32;
        if *h.continuation() & 1!=0 && size== *h.length() {
            if (*position).line<line_count {
                let mut copied=0;while copied<size && *text.add(copied as usize)!=0 {*h.io_buffer().add(copied as usize)= *text.add(copied as usize);copied+=1;}ptr::write_bytes(h.io_buffer().add(copied as usize),0,(size-copied) as usize);
                text=h.buffer_line(buffer,(*position).line+1);while matches!(*text,32|9) {text=text.add(1);}end=reovim_find_word_start(text,h);end=reovim_find_word_end(end,h);
                if end>text {
                    if *text!=b')' && *h.io_buffer().add((size-1) as usize)!=9 {
                        if *h.io_buffer().add((size-1) as usize)!=32 {*h.io_buffer().add(size as usize)=32;size+=1;}
                        if *h.join_spaces()!=0 && matches!(*h.io_buffer().add((size-2) as usize),b'.'|b'?'|b'!') {*h.io_buffer().add(size as usize)=32;size+=1;}
                    }
                    if end.offset_from(text)>= (h.io_capacity()-size) as isize {end=text.add((h.io_capacity()-size-1) as usize);}
                    (*h.input()).string_copy(h.io_buffer().add(size as usize),text,(h.io_capacity()-size) as usize);size+=end.offset_from(text) as i32;*continued=true;
                }
                *h.io_buffer().add(size as usize)=0;text=h.io_buffer();
            }
            if size== *h.length() {return ptr::null_mut();}
        }
    }
    *length=size;text
});
export!(reovim_process_next_cpt_value,(state:*mut NextState,kind:*mut i32,start:*mut crate::value::mbyte::Position,fuzzy_collect:bool,advance:*mut bool)->i32,h,{
    let mut mode= -1;let mut result=1;let skip= *h.autocomplete() && *h.nonkeyword();(*state).found_all=false;*advance=false;
    while matches!(*(*state).source,32|44) {(*state).source=(*state).source.add(1);}
    let source= *(*state).source;let current= *h.current_buffer();
    if source==b'.' && !field::<bool>(current,h.buffer_scan_offsets()[1]) && !skip && !*h.time_expired() {
        (*state).buffer=current;(*state).first_position= *start;
        if *h.mode()==0 && !fuzzy_collect && h.decrement(ptr::addr_of_mut!((*state).first_position))<0 {(*state).first_position.line=field::<i32>((*state).buffer,LINE_COUNT_OFFSET);(*state).first_position.col=h.buffer_line_length((*state).buffer,(*state).first_position.line);}
        (*state).last_position=(*state).first_position;mode=0;(*state).set_position=true;
    } else if !skip && !*h.time_expired() && matches!(source,b'b'|b'u'|b'w'|b'U') && {(*state).buffer=reovim_ins_compl_next_buf((*state).buffer,source as i32,h);(*state).buffer!= *h.current_buffer()} {
        let buffer=(*state).buffer;
        if !field::<*mut c_void>(buffer,h.buffer_scan_offsets()[3]).is_null() {*h.started()=true;(*state).first_position.col=0;(*state).last_position.col=0;(*state).first_position.line=field::<i32>(buffer,LINE_COUNT_OFFSET)+1;(*state).last_position.line=0;mode=0;}
        else {(*state).found_all=true;let name=field::<*mut u8>(buffer,h.buffer_name_offset());if name.is_null() {*kind=mode;return 2;}mode=265;(*state).dictionary=name;(*state).dictionary_flags=2;}
        if !h.suppress_scan() && !*h.autocomplete() {h.scan_buffer_message(buffer);}
    } else if source==0 {result=3;}
    else {
        if matches!(*h.mode(),3|16) {} else if matches!(source,b'F'|b'o') {mode=12;(*state).callback=reovim_get_callback_if_cpt_func((*state).source,*h.source_index(),h);if (*state).callback.is_null() {mode= -1;}}
        else if !skip {
            match source {
                b'k'|b's'=>{mode=if source==b'k' {265} else {266};(*state).source=(*state).source.add(1);if !matches!(*(*state).source,0|44) {(*state).dictionary=(*state).source;(*state).dictionary_flags=1;}},
                b'i'=>mode=262,b'd'=>mode=263,b'f'=>mode=18,b']'|b't'=>{mode=261;if !h.suppress_scan() && !*h.autocomplete() {h.scan_tags_message();}},_=>{}
            }
        }
        crate::options::reovim_copy_option_part(ptr::addr_of_mut!((*state).source),h.io_buffer(),h.io_capacity() as usize,c",".as_ptr().cast_mut().cast(),h.options());*advance=reovim_may_advance_cpt_index((*state).source,h);(*state).found_all=true;if mode== -1 {result=2;}
    }
    *kind=mode;result
});
export!(reovim_get_next_default_completion,(state:*mut NextState,start:*mut crate::value::mbyte::Position)->i32,h,{
    let mut text=ptr::null_mut();let mut length=0;let fuzzy_collect= *h.continuation() & 1==0 && fuzzy(h) && *h.length()>0;let leader=leader_text(h).data;let mut score=i32::MIN;let current=(*state).buffer== *h.current_buffer();
    let old_case= *h.smart_case();if field::<i32>((*state).buffer,h.buffer_infer_case_offset())!=0 {*h.smart_case()=0;}
    let old_wrap= *h.wrap_scan();if !current {*h.wrap_scan()=0;} else if *(*state).source==b'.' {*h.wrap_scan()=1;}
    // WS-M3 fast path: serve standard keyword / fuzzy buffer completion from per-buffer WordIndex.
    if *h.mode() == 0 && (*h.continuation() & (1 | 16)) == 0 {
        let leader_len = (*h.length()).max(0) as usize;
        let leader_slice = if !leader.is_null() && leader_len > 0 {
            core::slice::from_raw_parts(leader, leader_len)
        } else {
            &[][..]
        };
        let eff_ic = *h.ignore_case() != 0
            && !(*h.smart_case() != 0 && leader_slice.iter().any(u8::is_ascii_uppercase));
        let leader_eligible = if fuzzy_collect {
            !leader.is_null() && leader_len > 0
        } else if eff_ic {
            leader_slice.iter().all(|&b| b < 0x80)
        } else {
            true
        };
        if leader_eligible {
            let min_word_len = if fuzzy_collect {
                1
            } else if leader_slice.len() <= 1 {
                2
            } else {
                leader_slice.len()
            };
            let min_word_chars = if !fuzzy_collect && leader_slice.is_empty() {
                2
            } else {
                1
            };
            let wrap = *h.wrap_scan() != 0;
            let nearest = (*h.autocomplete() || completion_flags(h) & h.nearest() != 0)
                && !fuzzy(h)
                && current;
            let start_pos = if current {
                if *h.autocomplete() && nearest && (*start).col == 0 {
                    ((*start).line, -1)
                } else {
                    ((*start).line, (*start).col)
                }
            } else {
                (1, 0)
            };
            let skip_cursor = if current && SKIP_CURSOR_ORIG_MATCH.load(Ordering::Relaxed) {
                Some((*h.completion_line(), *h.column()))
            } else {
                None
            };
            let cur_line = (*completion_cursor(h)).line;
            let preinsert = reovim_ins_compl_has_preinsert(h);
            let filename = if current {
                ptr::null_mut()
            } else {
                field::<*mut u8>((*state).buffer, h.buffer_scan_offsets()[4])
            };
            let ml = crate::host_tables::memline();
            let handled = super::word_index::with_buffer_matches(
                h,
                (*state).buffer,
                *h.current_buffer(),
                ml,
                h.text(),
                leader_slice,
                min_word_len,
                min_word_chars,
                eff_ic,
                fuzzy_collect,
                if fuzzy_collect {
                    Some(|wptr: *const u8| h.fuzzy_string(wptr.cast_mut(), leader))
                } else {
                    None
                },
                current,
                start_pos,
                *h.direction(),
                wrap,
                skip_cursor,
                |idx, hits| {
                    for (hit_i, hit) in hits.iter().enumerate() {
                        if (hit_i & 63) == 63 {
                            super::os::reovim_line_breakcheck(super::reader::rh_hf::os());
                            reovim_ins_compl_check_keys(0, false, h);
                            if (*h.autocomplete() || *h.timeout_option() > 0)
                                && *h.source_index() >= 0
                                && !(*h.sources()).is_null()
                            {
                                reovim_check_elapsed_time(h);
                            }
                            if *h.interrupted()
                                || *h.completion_interrupted()
                                || *h.time_expired()
                            {
                                break;
                            }
                        }
                        let entry = &idx.entries[hit.entry_idx as usize];
                        let wptr = idx.word_ptr(entry).cast_mut();
                        let wlen = entry.len as i32;
                        if preinsert && strings_equal(wptr, leader) {
                            continue;
                        }
                        let s = if fuzzy_collect {
                            hit.score
                        } else if nearest {
                            (hit.lnum - cur_line).abs()
                        } else {
                            i32::MIN
                        };
                        if reovim_ins_compl_add_infercase(
                            wptr,
                            wlen,
                            *h.ignore_case() != 0,
                            filename,
                            0,
                            false,
                            s,
                            h,
                        ) != 2
                            && fuzzy_collect
                            && s == (*(**h.first()).next).score
                        {
                            *h.best_count() += 1;
                        }
                    }
                },
            );
            if handled {
                *h.smart_case() = old_case;
                *h.wrap_scan() = old_wrap;
                return 0;
            }
        }
    }
    let mut looped=false;let mut result;
    loop {
        let mut continued=false;*crate::input::buffer::buffer_hf::message_silent().cast_mut()+=1;
        result=if fuzzy_collect {i32::from(h.fuzzy_search((*state).buffer,(*state).current_position,leader,*h.direction(),start,&mut length,&mut text,&mut score))}
            else if matches!(*h.mode(),3|16) || *h.continuation() & 16!=0 {h.exact_line_search((*state).buffer,(*state).current_position,*h.direction(),(*h.pattern()).data)}
            else {h.word_search((*state).buffer,(*state).current_position,*h.direction(),(*h.pattern()).data,(*h.pattern()).size)};
        *crate::input::buffer::buffer_hf::message_silent().cast_mut()-=1;
        if !*h.started() || (*state).set_position {*h.started()=true;(*state).first_position= *(*state).current_position;(*state).last_position= *(*state).current_position;(*state).set_position=false;}
        else if (*state).first_position.line==(*state).last_position.line && (*state).first_position.col==(*state).last_position.col {result=0;}
        else {
            let previous=(*state).previous_position;let position= *(*state).current_position;
            let wrapped=if *h.direction()==1 {previous.line>position.line || (previous.line==position.line && previous.col>=position.col)} else {previous.line<position.line || (previous.line==position.line && previous.col<=position.col)};
            if wrapped {if looped {result=0;} else {looped=true;}}
        }
        (*state).previous_position= *(*state).current_position;if result==0 {break;}
        if current
            && ((*h.continuation() & 1 != 0
                && (*start).line == (*(*state).current_position).line
                && (*start).col == (*(*state).current_position).col)
                || (SKIP_CURSOR_ORIG_MATCH.load(Ordering::Relaxed)
                    && *h.completion_line() == (*(*state).current_position).line
                    && (if fuzzy_collect {
                        (*(*state).current_position).col.saturating_sub(length)
                    } else {
                        (*(*state).current_position).col
                    }) == *h.column()))
        {
            continue;
        }
        if !fuzzy_collect {text=reovim_ins_compl_get_next_word_or_line((*state).buffer,(*state).current_position,&mut length,&mut continued,h);}
        if text.is_null() || (reovim_ins_compl_has_preinsert(h) && strings_equal(text,leader_text(h).data)) {continue;}
        if (*h.autocomplete() || completion_flags(h) & h.nearest()!=0) && !fuzzy(h) && current {score=(*(*state).current_position).line-(*completion_cursor(h)).line;if score<0 {score= -score;}}
        let filename=if current {ptr::null_mut()} else {field::<*mut u8>((*state).buffer,h.buffer_scan_offsets()[4])};
        if reovim_ins_compl_add_infercase(text,length,*h.ignore_case()!=0,filename,0,continued,score,h)!=2 {if fuzzy_collect && score==(*(**h.first()).next).score {*h.best_count()+=1;}result=1;break;}
    }
    *h.smart_case()=old_case;*h.wrap_scan()=old_wrap;result
});

export!(reovim_get_next_cmdline_completion,()->(),h,{
    let mut count=0;let mut matches=ptr::null_mut();
    if crate::completion::reovim_expand_cmdline(h.command_expansion(),(*h.pattern()).data,(*h.pattern()).size as i32,&mut count,&mut matches,h.options())== -1 {reovim_ins_compl_add_matches(count,matches,0,h);}
});
export!(reovim_get_next_spell_completion,(line:i32)->(),h,{
    let mut matches=ptr::null_mut();let count=h.spelling_completion(line,(*h.pattern()).data,&mut matches);
    if count>0 {reovim_ins_compl_add_matches(count,matches,*h.ignore_case(),h);} else {(*h.input()).free(matches.cast());}
});
export!(reovim_get_next_completion_match,(kind:i32,state:*mut NextState,start:*mut crate::value::mbyte::Position)->bool,h,{
    let mut found=0;
    match kind {
        -1=>{},262|263=>tail::reovim_get_next_include_file_completion(kind,h),
        265|266=>{reovim_get_next_dict_tsr_completion(kind,(*state).dictionary,(*state).dictionary_flags,h);(*state).dictionary=ptr::null_mut();},
        261=>reovim_get_next_tag_completion(h),4=>reovim_get_next_filename_completion(h),
        11|17=>reovim_get_next_cmdline_completion(h),
        12=>{if *h.mode()==0 {reovim_get_cpt_func_completion_matches((*state).callback,h);} else {reovim_expand_by_function(kind,(*h.pattern()).data,ptr::null_mut(),h);}},
        13=>reovim_expand_by_function(kind,(*h.pattern()).data,ptr::null_mut(),h),
        14=>reovim_get_next_spell_completion((*state).first_position.line,h),18=>reovim_get_next_bufname_token(h),19=>reovim_get_register_completion(h),
        _=>{found=reovim_get_next_default_completion(state,start,h);if found==0 && (*state).buffer== *h.current_buffer() {(*state).found_all=true;}}
    }
    if kind!=0 && *h.current()!= *h.old() {found=1;}found!=0
});
export!(reovim_ins_compl_get_exp,(initial:*mut crate::value::mbyte::Position)->i32,h,{
    let state=h.next_state();let mut kind= *h.mode();let mut advance=false;let mut start= *initial;
    if !*h.started() {
        let mut buffer= *h.first_buffer();while !buffer.is_null() {*buffer.cast::<u8>().add(h.buffer_scan_offsets()[1]).cast::<bool>()=false;buffer=field::<*mut c_void>(buffer,h.buffer_scan_offsets()[0]);}
        if !*h.next_state_cleared() {ptr::write_bytes(state,0,1);*h.next_state_cleared()=true;}
        (*state).found_all=false;(*state).buffer= *h.current_buffer();(*h.input()).free((*state).source_copy.cast());
        let source=if *h.continuation() & 32!=0 {c".".as_ptr().cast_mut().cast()} else {field::<*mut u8>(*h.current_buffer(),h.complete_option_offset())};
        (*state).source_copy=(*h.input()).save_string(source,core::ffi::CStr::from_ptr(source.cast()).to_bytes().len());reovim_strip_caret_numbers_in_place((*state).source_copy,h);(*state).source=(*state).source_copy;
        let nearest=(*h.autocomplete() || completion_flags(h) & h.nearest()!=0) && !fuzzy(h);
        if *h.autocomplete() && nearest {start.line=(start.line-1000).max(1);start.col=0;}
        (*state).last_position=start;(*state).first_position=start;
    } else if (*state).buffer!= *h.current_buffer() && !h.buffer_valid((*state).buffer) {(*state).buffer= *h.current_buffer();}
    *h.old()= *h.current();(*state).current_position=if *h.direction()==1 {ptr::addr_of_mut!((*state).last_position)} else {ptr::addr_of_mut!((*state).first_position)};
    let normal= *h.mode()==0 && *h.continuation() & 32==0 && !(*h.sources()).is_null();
    if normal {*h.source_index().cast_mut()=0;if *h.autocomplete() || *h.timeout_option()>0 {reovim_compl_source_start_timer(0,h);*h.time_expired()=false;*h.timeout()=if *h.autocomplete() {(*h.autocomplete_timeout()).max(h.collection_timeouts()[0] as i64) as u64} else {*h.timeout_option() as u64};}}
    let mut found;
    loop {
        found=false;(*state).set_position=false;
        if matches!(*h.mode(),0|3|16) && (!*h.started() || (*state).found_all) {
            let result=reovim_process_next_cpt_value(state,&mut kind,&mut start,fuzzy(h),&mut advance,h);if result==3 {break;}
            if result==2 {if advance {if reovim_advance_cpt_sources_index_safe(h)==0 {break;}reovim_compl_source_start_timer(*h.source_index(),h);}continue;}
        }
        let mut old_timeout=0;
        if normal && kind==12 && (*h.autocomplete() || *h.timeout_option()>0) {old_timeout= *h.timeout();*h.timeout()=h.collection_timeouts()[if *h.nonkeyword() {2} else {1}];}
        found=reovim_get_next_completion_match(kind,state,&mut start,h);
        if (*h.pattern()).data.is_null() {break;}
        if advance {if reovim_advance_cpt_sources_index_safe(h)==0 {break;}reovim_compl_source_start_timer(*h.source_index(),h);}
        let special= *h.mode()!=0 && !matches!(*h.mode(),3|16);
        if special || found {
            if *h.interrupted() {break;}
    if kind!= -1 {reovim_ins_compl_check_keys(0,false,h);}
            if (*h.mode()!=0 && !matches!(*h.mode(),3|16)) || *h.completion_interrupted() {break;}*h.started()= !*h.time_expired();
        } else {
            if h.buffer_valid((*state).buffer) && matches!(kind,0|262) {*(*state).buffer.cast::<u8>().add(h.buffer_scan_offsets()[1]).cast::<bool>()=true;}*h.started()=false;
        }
        if normal && kind==12 && (*h.autocomplete() || *h.timeout_option()>0) {*h.timeout()=old_timeout;}
        if *h.direction()!=1 {while !(**h.current()).previous.is_null() && (*(**h.current()).previous).flags & 1==0 {*h.current()=(**h.current()).previous;}}
    }
    *h.source_index().cast_mut()= -1;*h.started()=true;
    if matches!(*h.mode(),0|3|16) && *(*state).source==0 {found=false;}
    let mut count= -1;if !found || (*h.mode()!=0 && !matches!(*h.mode(),3|16)) {count=reovim_ins_compl_make_cyclic(h);}
    if fuzzy(h) && *h.longest() && *h.best_count()>0 {reovim_fuzzy_longest_match(h);}
    if !(*h.old()).is_null() {*h.current()=if *h.direction()==1 {(**h.old()).next} else {(**h.old()).previous};if (*h.current()).is_null() {*h.current()= *h.old();}}
    super::state::reovim_may_trigger_modechanged(crate::input::buffer::buffer_hf::state());
    if count>0 && *h.mode()!=14 {
        if (*h.autocomplete() || completion_flags(h) & h.nearest()!=0) && !fuzzy(h) && !reovim_ins_compl_has_preinsert(h) {reovim_sort_compl_match_list(compare_nearest,h);}
        if fuzzy(h) && leader_text(h).size>0 {reovim_ins_compl_fuzzy_sort(h);}
    }count
});

/// Sort initialized filename indices without crossing the native comparator bridge.
///
/// # Safety
/// `indices` contains `length` initialized entries in independent writable storage.
/// Each entry is nonnegative and indexes an initialized score in `scores`.
pub unsafe extern "C" fn reovim_sort_filename_indices(
    indices: *mut i32,
    length: usize,
    scores: *const i32,
) {
    if length < 2 {
        return;
    }
    // SAFETY: Caller guarantees `indices` has `length` entries indexing valid `scores`.
    unsafe {
        let slice = core::slice::from_raw_parts_mut(indices, length);
        slice.sort_unstable_by(|&a, &b| {
            let sa = *scores.add(a as usize);
            let sb = *scores.add(b as usize);
            sb.cmp(&sa).then_with(|| a.cmp(&b))
        });
    }
}

export!(reovim_compare_scores,(left:*const c_void,right:*const c_void)->i32,h,{
    let a= *left.cast::<i32>();let b= *right.cast::<i32>();let score_a= *(*h.fuzzy_scores()).add(a as usize);let score_b= *(*h.fuzzy_scores()).add(b as usize);
    if score_a==score_b {if a==b {0} else if a<b {-1} else {1}} else if score_a>score_b {-1} else {1}
});
export!(reovim_get_next_filename_completion,()->(),h,{
    let mut matches=ptr::null_mut();let mut count=0;let original=leader_text(h);let mut leader=original.data;let mut leader_length=original.size;
    let mut collect=fuzzy(h) && leader_length>0;let best=collect && *h.longest();let mut maximum=0;let mut direction= *h.direction();
    let slash=if h.backslash_paths() {*field::<*mut u8>(*h.current_buffer(),h.complete_slash_offset())} else {0};
    let separator=if slash==b's' {b'/'} else if slash==b'b' {b'\\'} else {h.path_separator()};
    if collect {
        if h.backslash_paths() {
            let slash= *field::<*mut u8>(*h.current_buffer(),h.complete_slash_offset());
            if matches!(slash,b's'|b'b') {for index in 0..leader_length {let byte=leader.add(index);if slash==b's' && *byte==b'\\' {*byte=b'/';} else if slash==b'b' && *byte==b'/' {*byte=b'\\';}}}
        }
        let mut p=leader;let mut last=ptr::null_mut();while *p!=0 {if *p==separator {last=p;}p=p.add(1);}
        if last.is_null() {clear_string(h,h.pattern());copy_pattern(h,b"*".as_ptr(),1);}
        else if *last.add(1)==0 {collect=false;}
        else {
            let size=last.offset_from(leader) as usize+1;let text=(*h.input()).allocate(size+2).cast::<u8>();ptr::copy_nonoverlapping(leader,text,size);*text.add(size)=b'*';*text.add(size+1)=0;clear_string(h,h.pattern());*h.pattern()=ApiString{data:text,size:size+1};leader=last.add(1);leader_length-=size;
        }
    }
    if h.expand_files((*h.pattern()).data,&mut count,&mut matches)!=1 {return;}
    crate::completion::reovim_tilde_replace((*h.pattern()).data,count,matches,h.options());
    if h.backslash_paths()
        && *field::<*mut u8>(*h.current_buffer(),h.complete_slash_offset())!=0 {
            let compose=crate::value::mbyte::retired::utf_composinglike;
            for index in 0..count {let mut p= *matches.add(index as usize);while *p!=0 {let slash= *field::<*mut u8>(*h.current_buffer(),h.complete_slash_offset());if slash==b's' && *p==b'\\' {*p=b'/';} else if slash==b'b' && *p==b'/' {*p=b'\\';}p=p.add(crate::grapheme::reovim_utfc_ptr2len(p,compose) as usize);}}
        }
    if collect {
        let mut indices: Vec<i32> = Vec::new();
        let mut scores = vec![0i32; count.max(0) as usize];
        for index in 0..count {
            let score = h.fuzzy_string(*matches.add(index as usize), leader);
            if score != i32::MIN {
                indices.push(index);
                scores[index as usize] = score;
            }
        }
        if !indices.is_empty() {
            indices.sort_unstable_by(|&a, &b| {
                scores[b as usize]
                    .cmp(&scores[a as usize])
                    .then_with(|| a.cmp(&b))
            });
            for (index, &matched) in indices.iter().enumerate() {
                let text = *matches.add(matched as usize);
                let score = scores[matched as usize];
                if reovim_ins_compl_add(text,-1,ptr::null_mut(),ptr::null(),false,ptr::null_mut(),direction,32 | if *h.file_ignore_case()!=0 || *h.wild_ignore_case()!=0 {16} else {0},false,ptr::null(),score,h)==1 {direction=1;}
                if best && (index==0 || score==maximum) {*h.best_count()+=1;maximum=score;}
            }
            h.free_wild(count,matches);
        } else if leader_length>0 {h.free_wild(count,matches);}
        if *h.best_count()>0 && *h.longest() {reovim_fuzzy_longest_match(h);}return;
    }
    if count>0 {reovim_ins_compl_add_matches(count,matches,i32::from(*h.file_ignore_case()!=0 || *h.wild_ignore_case()!=0),h);}
});

unsafe fn completion_flags(h: &CompleteHost) -> u32 {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let local = field::<u32>(*h.current_buffer(), h.local_flags_offset());
        if local != 0 { local } else { *h.global_flags() }
    }
}
pub mod retired;
pub mod tail;

unsafe fn clear_extmarks(h: &CompleteHost) {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        (*h.input()).free((*h.extmarks()).items.cast());
        h.extmarks().write(crate::storage::updates::Vector {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        });
    }
}

impl CompleteHost {
    #[inline]
    pub(crate) unsafe fn changed_line(&self, a0: *mut c_void) {
        // SAFETY: Native completion pointers and offsets are valid for the active editor state.
        unsafe {
            let v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
            crate::cursor::viewport::reovim_changed_cline_bef_curs(a0, v)
        }
    }
    #[inline]
    pub(crate) unsafe fn validate_cursor(&self, a0: *mut c_void) {
        // SAFETY: Native completion pointers and offsets are valid for the active editor state.
        unsafe {
            let v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
            crate::cursor::viewport::reovim_validate_cursor(a0, v)
        }
    }
    #[inline]
    pub(crate) unsafe fn cursor_columns(&self, a0: *mut c_void, a1: i32) {
        // SAFETY: Native completion pointers and offsets are valid for the active editor state.
        unsafe {
            let _v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
            crate::cursor::viewport::scroll::reovim_curs_columns(
                a0,
                a1,
                crate::cursor::hosts::scroll(),
            )
        }
    }
}

#[cfg(test)]
mod common_prefix_tests {
    use super::common_char_bytes;

    #[test]
    fn whole_characters_match_like_memcmp() {
        assert_eq!(
            common_char_bytes("é\0".as_bytes(), "éz\0".as_bytes(), 2),
            Some(2)
        );
        assert_eq!(common_char_bytes(b"c\0", b"d\0", 1), None);
        assert_eq!(
            common_char_bytes("é\0".as_bytes(), "è\0".as_bytes(), 2),
            None
        );
    }

    #[test]
    fn truncated_lead_byte_stops_at_the_terminator() {
        assert_eq!(common_char_bytes(b"\xe3\0", b"\xe3\0", 3), Some(1));
        assert_eq!(common_char_bytes(b"\xe3\x81\0", b"\xe3\x81\0", 3), Some(2));
        assert_eq!(common_char_bytes(b"\xe3\0", b"\xe3x\0", 3), None);
        assert_eq!(common_char_bytes(b"\xf0\0", b"\xf0\0", 4), Some(1));
    }
}

#[cfg(test)]
mod arena_tests {
    use super::*;

    fn dummy_match(text_ptr: *mut u8, len: usize, score: i32) -> Match {
        Match {
            next: ptr::null_mut(),
            previous: ptr::null_mut(),
            matched_next: ptr::null_mut(),
            text: ApiString {
                data: text_ptr,
                size: len,
            },
            display: [ptr::null_mut(); 4],
            user_data: Value {
                kind: 0,
                lock: 0,
                data: crate::value::Payload {
                    pointer: ptr::null_mut(),
                },
            },
            filename: ptr::null_mut(),
            flags: 0,
            number: -1,
            score,
            in_array: false,
            abbreviation_highlight: -1,
            kind_highlight: -1,
            source_index: 0,
        }
    }

    #[test]
    fn byte_arena_preserves_pointers_across_chunk_growth() {
        let mut arena = ByteArena::new();
        let mut ptrs = Vec::new();
        // Exceed INITIAL_BYTE_CHUNK (64 KiB) to force multiple chunks.
        for i in 0..2000 {
            let s = format!("completion_candidate_word_{i:06}_padding_payload");
            let p = arena.alloc_cstr(s.as_bytes());
            ptrs.push((p, s));
        }
        assert!(arena.chunks.len() >= 2, "expected multiple byte chunks");
        for (p, expected) in &ptrs {
            assert!(arena.owns_ptr(*p));
            // SAFETY: `p` was allocated by `arena` and remains valid until `clear()`.
            let got = unsafe { core::ffi::CStr::from_ptr((*p).cast()).to_bytes() };
            assert_eq!(got, expected.as_bytes());
        }
        assert!(!arena.owns_ptr(ptr::null()));
        let stack_byte = b'z';
        assert!(!arena.owns_ptr(&raw const stack_byte));
        arena.clear();
        assert!(!arena.owns_ptr(ptrs[0].0));
        assert_eq!(arena.chunks.len(), 1);
        assert_eq!(arena.chunks[0].len(), 0);
        assert!(arena.chunks[0].capacity() <= INITIAL_BYTE_CHUNK);
    }

    #[test]
    fn byte_arena_releases_oversized_first_chunk_on_clear() {
        let mut arena = ByteArena::new();
        let huge = vec![b'x'; MAX_BYTE_CHUNK + 4096];
        let p = arena.alloc_cstr(&huge);
        assert_eq!(arena.chunks.len(), 1);
        assert!(arena.chunks[0].capacity() > MAX_BYTE_CHUNK);
        // SAFETY: `p` points to the NUL-terminated oversized string in `arena`.
        let got = unsafe { core::ffi::CStr::from_ptr(p.cast()).to_bytes() };
        assert_eq!(got.len(), huge.len());
        assert_eq!(got[0], b'x');
        assert_eq!(got[got.len() - 1], b'x');

        arena.clear();
        // Oversized first chunk must be dropped to avoid pinning RSS permanently.
        assert!(arena.chunks.is_empty());
        assert_eq!(arena.active, 0);
    }

    #[test]
    fn match_arena_pointer_stability_and_owns_match() {
        let mut arena = MatchArena::new();
        let mut ptrs = Vec::new();
        // Exceed INITIAL_MATCH_CHUNK (256) to force slab growth.
        for i in 0..600 {
            let s = format!("match_{i:04}");
            let text_ptr = arena.alloc_cstr(s.as_bytes());
            let m = arena.alloc_match(dummy_match(text_ptr, s.len(), i));
            ptrs.push((m, i));
        }
        assert!(arena.chunks.len() >= 2, "expected multiple match chunks");

        // Positive owns_match across chunks + intact contents.
        for &(m, expected_score) in &ptrs {
            assert!(arena.owns_match(m));
            // SAFETY: `m` is owned by `arena` and remains live until `clear()`.
            assert_eq!(unsafe { (*m).score }, expected_score);
        }

        // Negative owns_match cases: null and stack-allocated Match.
        assert!(!arena.owns_match(ptr::null()));
        let stack_match = dummy_match(ptr::null_mut(), 0, 99);
        assert!(!arena.owns_match(&raw const stack_match));

        arena.clear_with(|_| {});
        assert_eq!(arena.chunks.len(), 1);
        assert_eq!(arena.chunks[0].len(), 0);
        // Previously owned pointers are no longer owned after clear().
        assert!(!arena.owns_match(ptrs[0].0));
    }
}
