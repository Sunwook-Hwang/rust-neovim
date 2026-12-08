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
    cell::{Cell, RefCell, UnsafeCell},
    collections::{BTreeMap, HashMap},
};

/// Safe Rust thread-local runtime flags, counters, positions, strings, callbacks, and scan state
/// for insert-mode completion (0 `SyncCell` globals remaining in `input/complete`).
pub(super) struct CompleteRuntimeState {
    pub(super) enter_selects: Cell<bool>,
    pub(super) used_match: Cell<bool>,
    pub(super) was_interrupted: Cell<bool>,
    pub(super) completion_interrupted: Cell<bool>,
    pub(super) get_longest: Cell<bool>,
    pub(super) restarting: Cell<bool>,
    pub(super) timeout_ms: Cell<u64>,
    pub(super) time_expired: Cell<bool>,
    pub(super) nonkeyword: Cell<bool>,
    pub(super) highlight_longest: Cell<bool>,
    pub(super) refresh_always: Cell<bool>,
    pub(super) event_recursive: Cell<bool>,
    pub(super) check_key_count: Cell<i32>,
    pub(super) next_state_cleared: Cell<bool>,
    pub(super) matches: Cell<i32>,
    pub(super) continuation_mode: Cell<i32>,
    pub(super) spell_bad_len: Cell<usize>,
    pub(super) selected: Cell<i32>,
    pub(super) source_count: Cell<i32>,
    pub(super) popup_count: Cell<i32>,
    pub(super) started: Cell<bool>,
    pub(super) mode: Cell<i32>,
    pub(super) direction: Cell<i32>,
    pub(super) shown_direction: Cell<i32>,
    pub(super) pending: Cell<i32>,
    pub(super) start_position: Cell<crate::value::mbyte::Position>,
    pub(super) length: Cell<i32>,
    pub(super) completion_line: Cell<i32>,
    pub(super) column: Cell<i32>,
    pub(super) insertion_end: Cell<i32>,
    pub(super) autocomplete: Cell<bool>,
    pub(super) continuation: Cell<i32>,
    pub(super) source_index: Cell<i32>,
    pub(super) best_count: Cell<i32>,
    pub(super) sources: RefCell<Vec<Source>>,
    pub(super) popup_items: RefCell<Vec<PopupItem>>,
    pub(super) popup_active: Cell<bool>,
    pub(super) orig_extmarks: RefCell<Vec<crate::storage::undo::codec::Extmark>>,
    pub(super) cached_cpt_callbacks: RefCell<Vec<Callback>>,
    pub(super) curr_win: Cell<*mut c_void>,
    pub(super) curr_buf: Cell<*mut c_void>,
    pub(super) scan_window: Cell<*mut c_void>,
    pub(super) first_match: Cell<*mut Match>,
    pub(super) curr_match: Cell<*mut Match>,
    pub(super) shown_match: Cell<*mut Match>,
    pub(super) old_match: Cell<*mut Match>,
    pub(super) pattern: Cell<ApiString>,
    pub(super) source_pattern: Cell<ApiString>,
    pub(super) leader: UnsafeCell<ApiString>,
    pub(super) orig_text: UnsafeCell<ApiString>,
    pub(super) adjusted_leader: UnsafeCell<ApiString>,
    expand: UnsafeCell<retired::Expand>,
    pub(super) cfu_cb: UnsafeCell<Callback>,
    pub(super) ofu_cb: UnsafeCell<Callback>,
    pub(super) tsrfu_cb: UnsafeCell<Callback>,
    pub(super) match_reference: UnsafeCell<[u8; 81]>,
    pub(super) next_state: UnsafeCell<NextState>,
}

impl CompleteRuntimeState {
    const fn new() -> Self {
        Self {
            enter_selects: Cell::new(false),
            used_match: Cell::new(false),
            was_interrupted: Cell::new(false),
            completion_interrupted: Cell::new(false),
            get_longest: Cell::new(false),
            restarting: Cell::new(false),
            timeout_ms: Cell::new(80),
            time_expired: Cell::new(false),
            nonkeyword: Cell::new(false),
            highlight_longest: Cell::new(false),
            refresh_always: Cell::new(false),
            event_recursive: Cell::new(false),
            check_key_count: Cell::new(0),
            next_state_cleared: Cell::new(false),
            matches: Cell::new(0),
            continuation_mode: Cell::new(0),
            spell_bad_len: Cell::new(0),
            selected: Cell::new(-1),
            source_count: Cell::new(0),
            popup_count: Cell::new(0),
            started: Cell::new(false),
            mode: Cell::new(0),
            direction: Cell::new(1),
            shown_direction: Cell::new(1),
            pending: Cell::new(0),
            start_position: Cell::new(crate::value::mbyte::Position {
                line: 0,
                col: 0,
                extra: 0,
            }),
            length: Cell::new(0),
            completion_line: Cell::new(0),
            column: Cell::new(0),
            insertion_end: Cell::new(0),
            autocomplete: Cell::new(false),
            continuation: Cell::new(0),
            source_index: Cell::new(-1),
            best_count: Cell::new(0),
            sources: RefCell::new(Vec::new()),
            popup_items: RefCell::new(Vec::new()),
            popup_active: Cell::new(false),
            orig_extmarks: RefCell::new(Vec::new()),
            cached_cpt_callbacks: RefCell::new(Vec::new()),
            curr_win: Cell::new(ptr::null_mut()),
            curr_buf: Cell::new(ptr::null_mut()),
            scan_window: Cell::new(ptr::null_mut()),
            first_match: Cell::new(ptr::null_mut()),
            curr_match: Cell::new(ptr::null_mut()),
            shown_match: Cell::new(ptr::null_mut()),
            old_match: Cell::new(ptr::null_mut()),
            pattern: Cell::new(ApiString {
                data: ptr::null_mut(),
                size: 0,
            }),
            source_pattern: Cell::new(ApiString {
                data: ptr::null_mut(),
                size: 0,
            }),
            leader: UnsafeCell::new(retired::EMPTY_STRING),
            orig_text: UnsafeCell::new(retired::EMPTY_STRING),
            adjusted_leader: UnsafeCell::new(retired::EMPTY_STRING),
            expand: UnsafeCell::new(retired::Expand([0; retired::EXPAND_SIZE])),
            cfu_cb: UnsafeCell::new(retired::EMPTY_CALLBACK),
            ofu_cb: UnsafeCell::new(retired::EMPTY_CALLBACK),
            tsrfu_cb: UnsafeCell::new(retired::EMPTY_CALLBACK),
            match_reference: UnsafeCell::new([0; 81]),
            next_state: UnsafeCell::new(NextState {
                source_copy: ptr::null_mut(),
                source: ptr::null_mut(),
                buffer: ptr::null_mut(),
                current_position: ptr::null_mut(),
                previous_position: retired::EMPTY_POS,
                set_position: false,
                first_position: retired::EMPTY_POS,
                last_position: retired::EMPTY_POS,
                found_all: false,
                dictionary: ptr::null_mut(),
                dictionary_flags: 0,
                callback: ptr::null_mut(),
            }),
        }
    }

    fn clear_orig_extmarks(&self) {
        self.orig_extmarks.borrow_mut().clear();
    }

    fn append_orig_extmarks(&self, marks: &[crate::storage::undo::codec::Extmark]) {
        self.orig_extmarks.borrow_mut().extend_from_slice(marks);
    }

    fn snapshot_orig_extmarks(&self) -> Vec<crate::storage::undo::codec::Extmark> {
        self.orig_extmarks.borrow().clone()
    }

    fn has_popup_array(&self) -> bool {
        self.popup_active.get()
    }

    fn find_popup_match_index(&self, text: *const u8, display0: *const u8) -> i32 {
        let items = self.popup_items.borrow();
        let limit = (self.popup_count.get().max(0) as usize).min(items.len());
        find_popup_item_index(&items[..limit], text, display0)
    }

    fn release_popup_items(&self) {
        self.popup_active.set(false);
        *self.popup_items.borrow_mut() = Vec::new();
    }

    fn clear_sources(&self) {
        self.sources.borrow_mut().clear();
        self.source_index.set(-1);
        self.source_count.set(0);
    }

    fn init_sources(&self, items: Vec<Source>) {
        self.source_count.set(items.len() as i32);
        *self.sources.borrow_mut() = items;
    }

    fn has_sources(&self) -> bool {
        !self.sources.borrow().is_empty()
    }

    fn any_source_refresh_always(&self) -> bool {
        self.sources.borrow().iter().any(|src| src.refresh_always)
    }

    fn source_at(&self, index: usize) -> Option<Source> {
        self.sources.borrow().get(index).copied()
    }

    fn with_source_mut(&self, index: usize, f: impl FnOnce(&mut Source)) {
        if let Some(src) = self.sources.borrow_mut().get_mut(index) {
            f(src);
        }
    }

    fn update_start_position(&self, f: impl FnOnce(&mut crate::value::mbyte::Position)) {
        let mut pos = self.start_position.get();
        f(&mut pos);
        self.start_position.set(pos);
    }

    fn or_continuation(&self, bits: i32) {
        self.continuation.set(self.continuation.get() | bits);
    }

    fn clear_continuation(&self, bits: i32) {
        self.continuation.set(self.continuation.get() & !bits);
    }

    fn add_best_count(&self, delta: i32) {
        self.best_count.set(self.best_count.get() + delta);
    }

    fn record_elapsed_ms(&self, elapsed: u64) {
        let timeout = self.timeout_ms.get();
        if elapsed > timeout {
            self.time_expired.set(true);
            if timeout > 5 {
                self.timeout_ms.set(timeout / 2);
            }
        }
    }

    fn should_check_keys(&self, frequency: i32) -> bool {
        let next = self.check_key_count.get() + 1;
        if next < frequency {
            self.check_key_count.set(next);
            false
        } else {
            self.check_key_count.set(0);
            true
        }
    }
}

std::thread_local! {
    static COMPL_STATE: CompleteRuntimeState = const { CompleteRuntimeState::new() };
}

pub(super) fn compl_state<R>(f: impl FnOnce(&CompleteRuntimeState) -> R) -> R {
    COMPL_STATE.with(f)
}

#[inline(always)]
pub(super) fn compl_first_match() -> *mut Match {
    COMPL_STATE.with(|s| s.first_match.get())
}

#[inline(always)]
pub(super) fn set_compl_first_match(m: *mut Match) {
    COMPL_STATE.with(|s| s.first_match.set(m));
}

#[inline(always)]
pub(super) fn compl_curr_match() -> *mut Match {
    COMPL_STATE.with(|s| s.curr_match.get())
}

#[inline(always)]
pub(super) fn set_compl_curr_match(m: *mut Match) {
    COMPL_STATE.with(|s| s.curr_match.set(m));
}

#[inline(always)]
pub(super) fn compl_shown_match() -> *mut Match {
    COMPL_STATE.with(|s| s.shown_match.get())
}

#[inline(always)]
pub(super) fn set_compl_shown_match(m: *mut Match) {
    COMPL_STATE.with(|s| s.shown_match.set(m));
}

pub(crate) fn current_ctrl_x_mode() -> i32 {
    compl_state(|s| s.mode.get())
}

#[inline]
fn clear_cell_api_string(cell: &Cell<ApiString>) {
    let mut pat = cell.get();
    clear_string(&mut pat);
    cell.set(pat);
}

#[inline]
pub(super) fn compl_pattern() -> ApiString {
    compl_state(|s| s.pattern.get())
}

#[inline]
fn set_compl_pattern(value: ApiString) {
    compl_state(|s| s.pattern.set(value));
}

#[inline]
fn compl_source_pattern() -> ApiString {
    compl_state(|s| s.source_pattern.get())
}

#[inline]
fn set_compl_source_pattern(value: ApiString) {
    compl_state(|s| s.source_pattern.set(value));
}

/// Pure Safe Rust encoder converting wide completion codepoints into UTF-8 bytes via `encode_char`.
fn encode_wide_chars_into_vec(
    wide: &[i32],
    mut encode_char: impl FnMut(i32, &mut [u8; 6]) -> usize,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(wide.len());
    let mut scratch = [0u8; 6];
    for &ch in wide {
        let n = encode_char(ch, &mut scratch);
        out.extend_from_slice(&scratch[..n]);
    }
    out
}

/// Unwind-safe RAII re-entrancy guard for `CompleteChanged` autocommand dispatch.
struct CompletionEventGuard;

impl CompletionEventGuard {
    fn try_enter() -> Option<Self> {
        compl_state(|s| (!s.event_recursive.replace(true)).then_some(Self))
    }
}

impl Drop for CompletionEventGuard {
    fn drop(&mut self) {
        compl_state(|s| s.event_recursive.set(false));
    }
}

/// Unwind-safe RAII guard that temporarily overrides `timeout_ms` for user-function completion
/// sources and restores the previous timeout on exit (including early `break`).
struct TimeoutOverrideGuard {
    saved: u64,
}

impl TimeoutOverrideGuard {
    fn push(new_timeout: u64) -> Self {
        let saved = compl_state(|s| s.timeout_ms.replace(new_timeout));
        Self { saved }
    }
}

impl Drop for TimeoutOverrideGuard {
    fn drop(&mut self) {
        compl_state(|s| s.timeout_ms.set(self.saved));
    }
}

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
    fn from_bytes(bytes: &[u8]) -> Self {
        if bytes.is_empty() {
            return Self {
                ptr: ptr::null(),
                len: 0,
            };
        }
        let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        Self {
            ptr: bytes.as_ptr(),
            len,
        }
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

fn compl_index_rebuild(first: Option<&mut Match>) {
    let first = first.map_or(ptr::null_mut(), |m| m as *mut Match);
    COMPL_INDEX.with_borrow_mut(|idx| {
        idx.by_text.clear();
        idx.fuzzy_tails.clear();
        idx.fuzzy_valid = false;
        let mut cur = first;
        while !cur.is_null() {
            // SAFETY: `cur` is a live node in the completion list.
            unsafe {
                if (*cur).flags & 1 == 0 {
                    let bytes = if (*cur).text.data.is_null() || (*cur).text.size == 0 {
                        &[]
                    } else {
                        core::slice::from_raw_parts((*cur).text.data, (*cur).text.size)
                    };
                    let key = MatchTextKey::from_bytes(bytes);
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
fn compl_index_find(key: MatchTextKey) -> Option<*mut Match> {
    COMPL_INDEX.with_borrow(|idx| idx.by_text.get(&key).copied())
}

#[inline]
fn compl_index_insert_text(key: MatchTextKey, entry: *mut Match) {
    COMPL_INDEX.with_borrow_mut(|idx| {
        idx.by_text.entry(key).or_insert(entry);
    });
}

/// Returns the node after which `entry` (with `score`) should be inserted to keep
/// the list after `first` sorted in descending `score` order (ties in insertion order),
/// and records `entry` as the new tail for `score`.
fn compl_index_fuzzy_insert_after(first: &mut Match, score: i32, entry: &mut Match) -> *mut Match {
    let first: *mut Match = first;
    let entry: *mut Match = entry;
    COMPL_INDEX.with_borrow_mut(|idx| {
        if !idx.fuzzy_valid {
            idx.fuzzy_tails.clear();
            // SAFETY: `first` is a live completion list head on the main editor thread.
            let mut cur = unsafe { (*first).next };
            while !cur.is_null() && cur != first {
                // SAFETY: `cur` is a live node in the completion list.
                let s = unsafe { (*cur).score };
                idx.fuzzy_tails.insert(Reverse(s), cur);
                // SAFETY: `cur` is a live node in the completion list.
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
            return chunk[start..].as_mut_ptr();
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

    #[cfg(test)]
    fn get_cstr(&self, ptr: *const u8) -> Option<&[u8]> {
        if ptr.is_null() {
            return None;
        }
        let addr = ptr as usize;
        for chunk in &self.chunks {
            let start = chunk.as_ptr() as usize;
            let end = start + chunk.len();
            if addr >= start && addr < end {
                let tail = &chunk[addr - start..];
                let nul = tail.iter().position(|&b| b == 0)?;
                return Some(&tail[..nul]);
            }
        }
        None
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
            return core::ptr::from_mut(&mut chunk[idx]);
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

    #[cfg(test)]
    fn get_match(&self, ptr: *const Match) -> Option<&Match> {
        if ptr.is_null() {
            return None;
        }
        let addr = ptr as usize;
        let stride = core::mem::size_of::<Match>();
        for chunk in &self.chunks {
            let start = chunk.as_ptr() as usize;
            let end = start + chunk.len() * stride;
            if addr >= start && addr < end && (addr - start).is_multiple_of(stride) {
                return chunk.get((addr - start) / stride);
            }
        }
        None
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
pub(crate) mod host {
    pub use super::retired::host_retired::*;
    use super::*;

    pub(crate) use crate::spell::incoming::reovim_spell_expand_cap_direct as spell_capital;
    pub(crate) use crate::spell::incoming::reovim_spell_word_start_direct as spell_start;
    #[inline]
    pub(crate) fn has_changed_event() -> bool {
        // SAFETY: `CompleteHost` FFI call; main-thread editor state is live.
        unsafe { crate::autocmd::dispatch::reovim_autocmd_has_event(completion_events()[0]) }
    }
    #[inline]
    pub(crate) fn display_popup(items: &[PopupItem], selected: i32, changed: bool, cmdline: i32) {
        // SAFETY: `items` is a valid slice of `PopupItem`s on the main editor thread.
        unsafe {
            crate::upcalls_l6_grid::reovim_upcall_l6g_pum_display(
                items.as_ptr().cast_mut().cast(),
                items.len() as i32,
                selected,
                changed,
                cmdline,
            );
        }
    }
    #[inline]
    pub(crate) fn expand_dictionary(
        name: &core::ffi::CStr,
        count: &mut i32,
        files: &mut *mut *mut u8,
    ) -> i32 {
        let mut pat = name.as_ptr().cast_mut().cast::<u8>();
        // SAFETY: `name` is NUL-terminated and `count`/`files` are valid mutable out-refs.
        unsafe { crate::paths::native::expand_wildcards(1, &mut pat, count, files, 0x02 | 0x20) }
    }
    pub(crate) use crate::ffi::libc_ext::fclose as close_dictionary;
    pub(crate) use crate::filesystem::reovim_os_fopen as open_dictionary;
    pub(crate) use crate::os_time::entry_os_delay as delay;
    pub(crate) use crate::os_time::entry_os_hrtime as clock;
    pub(crate) use crate::spell::incoming::reovim_spell_dump_direct as spell_dump;
    pub(crate) use crate::spell::incoming::reovim_spell_expand_direct as spelling_completion;
    pub(crate) use crate::spell::incoming::reovim_spell_previous_direct as spell_previous;
    pub(crate) use crate::value::cindent::retired::native_do_c_expr_indent as cindent;
    pub(crate) use crate::value::cindent::retired::native_in_cinkeys as cinkeys;
    pub(crate) use crate::value::textformat::retired::entry_auto_format as auto_format;
    #[inline]
    pub(crate) fn expand_files(
        pattern: &core::ffi::CStr,
        count: &mut i32,
        matches: &mut *mut *mut u8,
    ) -> i32 {
        let mut pat = pattern.as_ptr().cast_mut().cast::<u8>();
        // SAFETY: `pattern` is NUL-terminated and `count`/`matches` are valid mutable out-refs.
        unsafe {
            crate::paths::native::expand_wildcards(
                1,
                &mut pat,
                count,
                matches,
                0x02 | 0x01 | 0x08 | 0x20,
            )
        }
    }
    #[inline]
    pub(crate) fn merge_list(head: Option<&mut Match>, compare: Compare) -> *mut Match {
        let Some(head) = head else {
            return ptr::null_mut();
        };
        // SAFETY: `head` is a live doubly-linked `Match` list head; comparator layout matches `allocation::Compare`.
        unsafe {
            // Both C signatures use identical pointer arguments. Constness changes
            // the Rust view only; the comparator must not mutate list links.
            let compare: crate::allocation::Compare = core::mem::transmute(compare);
            crate::allocation::reovim_mergesort_list(
                (head as *mut Match).cast(),
                completion_next,
                completion_set_next,
                completion_previous,
                completion_set_previous,
                compare,
            )
            .cast()
        }
    }

    pub(crate) use crate::upcalls::reovim_lua_expand_pat as expand_lua_pattern;
    pub(crate) use crate::value::expression::evaluator::userfunc::reovim_user_callback_call_retnr as callback_number;
    #[inline]
    pub(crate) fn word_search(
        buffer: reovim_state::typed_refs::BufferRef,
        position: &mut crate::value::mbyte::Position,
        direction: i32,
        pattern: &[u8],
    ) -> i32 {
        // SAFETY: `buffer` is a live `BufferRef`, `position` is a valid mutable ref, and `pattern` is bounded by `pattern.len()`.
        unsafe {
            let pat_ptr = if pattern.is_empty() {
                ptr::null_mut()
            } else {
                pattern.as_ptr().cast_mut()
            };
            crate::search::patterns::reovim_searchit(
                ptr::null_mut(),
                buffer.as_ptr(),
                position,
                ptr::null_mut(),
                direction,
                pat_ptr,
                pattern.len(),
                1,
                host::search_options(),
                host::last_pattern(),
                ptr::null_mut(),
            )
        }
    }
    #[inline]
    pub(crate) fn apply_extmark(info: &crate::storage::undo::codec::Extmark) {
        // SAFETY: `info` is a valid `Extmark` undo entry on the main editor thread.
        unsafe {
            crate::upcalls_l4_display::reovim_upcall_l4d_em_apply_undo(
                ptr::read(ptr::from_ref(info).cast()),
                true,
            )
        }
    }
    #[inline]
    pub(crate) fn splice_extmarks(
        buffer: reovim_state::typed_refs::BufferRef,
        row: i32,
        start: i32,
        end: i32,
        marks: &mut crate::storage::updates::Vector<crate::storage::undo::codec::Extmark>,
    ) {
        // SAFETY: `BufferRef` guarantees `buffer` is live and `marks` is a writable `Vector`.
        unsafe {
            reovim_display::extmark::native::extmark_splice_delete(
                buffer.as_ptr(),
                row,
                start,
                row,
                end,
                ptr::from_mut(marks).cast(),
                true,
                extmark_undo(),
            )
        }
    }
    #[inline]
    pub(crate) fn include_search(pattern: &[u8], direction: i32, kind: i32, silent: bool) {
        // SAFETY: `pattern` is bounded by `pattern.len()` on the main editor thread.
        unsafe {
            let pat_ptr = if pattern.is_empty() {
                ptr::null_mut()
            } else {
                pattern.as_ptr().cast_mut()
            };
            crate::search::patterns::reovim_find_pattern_in_path(
                pat_ptr,
                direction,
                pattern.len(),
                false,
                false,
                kind,
                1,
                expand_action(),
                1,
                maximum_line(),
                false,
                silent,
            )
        }
    }
    #[inline]
    pub(crate) fn index_error(index: i32) {
        let mut buf = [0u8; 64];
        let _ = super::format_index_error_into(&mut buf, index);
        // SAFETY: `buf` is a NUL-terminated error message on the main-thread runtime.
        unsafe {
            crate::message::reovim_emsg(buf.as_ptr());
        }
    }
    #[inline]
    pub(crate) fn show_filename_message(lead: &[u8], truncated: bool, name: &[u8]) {
        let mut buf = [0u8; 1025];
        let _ = super::format_completion_filename_into(&mut buf, lead, truncated, name);
        if let Ok(msg) = core::ffi::CStr::from_bytes_until_nul(&buf) {
            crate::input::message(msg, 0);
        }
    }
    #[inline]
    pub(crate) fn format_reference(number: i32, count: i32) {
        // SAFETY: `match_reference` points to our thread-local `[u8; 81]` buffer and is not aliased during formatting.
        unsafe {
            let out = &mut *super::compl_state(|s| s.match_reference.get());
            let _ = super::format_match_reference_into(out, number, count);
        }
    }
    #[inline]
    pub(crate) fn scan_message(name: &[u8]) {
        let mut buf = [0u8; 1025];
        let _ = super::format_scan_progress_into(&mut buf, b"Scanning dictionary: ", Some(name));
        if let Ok(msg) = core::ffi::CStr::from_bytes_until_nul(&buf) {
            emit_scan_progress(msg);
        }
    }
    #[inline]
    pub(crate) fn scan_buffer_message(buffer: reovim_state::typed_refs::BufferRef) {
        let mut buf = [0u8; 1025];
        let buffer = buffer.as_ptr();
        // SAFETY: `BufferRef` guarantees `buffer` is a live `buf_T`; `buf_spname` returns a NUL-terminated name.
        unsafe {
            let name = field::<*mut u8>(buffer, buffer_name_offset());
            let short = field::<*mut u8>(buffer, buffer_scan_offsets()[4]);
            let name = if name.is_null() {
                crate::value::window::reovim_buf_spname(buffer)
            } else if short.is_null() {
                name
            } else {
                short
            };
            let name_bytes = if name.is_null() {
                &[][..]
            } else {
                core::ffi::CStr::from_ptr(name.cast()).to_bytes()
            };
            let _ = super::format_scan_progress_into(&mut buf, b"Scanning: ", Some(name_bytes));
        }
        if let Ok(msg) = core::ffi::CStr::from_bytes_until_nul(&buf) {
            emit_scan_progress(msg);
        }
    }
    #[inline]
    pub(crate) fn scan_tags_message() {
        let mut buf = [0u8; 1025];
        let _ = super::format_scan_progress_into(&mut buf, b"Scanning tags.", None);
        if let Ok(msg) = core::ffi::CStr::from_bytes_until_nul(&buf) {
            emit_scan_progress(msg);
        }
    }
    #[inline]
    fn emit_scan_progress(message: &core::ffi::CStr) {
        // SAFETY: `message` is NUL-terminated on the main-thread Neovim UI runtime.
        unsafe {
            crate::message::reovim_msg_progress(
                message.as_ptr().cast_mut().cast(),
                c"completion".as_ptr().cast(),
                c"running".as_ptr().cast(),
                highlights()[3],
                false,
                true,
            );
        }
    }

    #[inline]
    pub(crate) fn indentation() -> i32 {
        // SAFETY: `CompleteHost` FFI call; main-thread editor state is live.
        unsafe {
            let b = (*current_buffer()).cast::<u8>();
            crate::value::indent::reovim_indent_size_ts(
                current_line(),
                ptr::read_unaligned(b.add(crate::value::indent::retired::B_P_TS).cast()),
                ptr::read_unaligned(b.add(crate::value::indent::retired::B_P_VTS_ARRAY).cast()),
            )
        }
    }
    #[inline]
    pub(crate) fn case_insensitive(pattern: &core::ffi::CStr) -> i32 {
        // SAFETY: `pattern` is NUL-terminated and ignorecase/smartcase globals are live.
        unsafe {
            crate::search::patterns::reovim_ignorecase_opt(
                pattern.as_ptr().cast_mut().cast(),
                *ignore_case(),
                *smart_case(),
            )
        }
    }
    pub(crate) use crate::storage::undo::reovim_undo_allowed as undo_allowed;
    pub(crate) use crate::value::window::reovim_win_float_find_preview as preview_window;
    #[inline]
    pub(crate) fn escape(text: &core::ffi::CStr, escapes: &core::ffi::CStr) -> *mut u8 {
        // SAFETY: `text` and `escapes` are NUL-terminated on the main editor thread.
        unsafe {
            crate::text_unicode::reovim_text_escape(
                text.as_ptr().cast(),
                escapes.as_ptr().cast(),
                92,
                false,
                crate::options::retired::rem_backslash,
                crate::options::retired::utf8proc_grapheme_break_stateful,
                *crate::options::host::arabic_shape() != 0
                    && *crate::options::host::terminal_bidi() == 0,
                crate::options::retired::xmalloc,
            )
        }
    }
    pub(crate) struct WildMatches {
        ptr: *mut *mut u8,
        count: usize,
    }
    impl WildMatches {
        #[inline]
        pub(crate) fn from_raw(ptr: *mut *mut u8, count: i32) -> Self {
            Self {
                ptr,
                count: count.max(0) as usize,
            }
        }
    }
    impl Drop for WildMatches {
        fn drop(&mut self) {
            if self.count == 0 || self.ptr.is_null() {
                return;
            }
            // SAFETY: `self.ptr` is an xmalloc-allocated array of `self.count` xmalloc-owned C strings.
            unsafe {
                for i in (0..self.count).rev() {
                    crate::allocation::xfree((*self.ptr.add(i)).cast());
                }
                crate::allocation::xfree(self.ptr.cast());
            }
        }
    }
    #[inline]
    pub(crate) fn suppress_scan() -> bool {
        // SAFETY: `CompleteHost` FFI call; main-thread editor state is live.
        unsafe { crate::options::reovim_shortmess(short_message_flags()[0]) }
    }
    #[inline]
    pub(crate) fn suppress_menu() -> bool {
        // SAFETY: `CompleteHost` FFI call; main-thread editor state is live.
        unsafe { crate::options::reovim_shortmess(short_message_flags()[1]) }
    }
    #[inline]
    pub(crate) fn drive_letter(text: &[u8]) -> bool {
        // SAFETY: `text` is bounded by `text.len()`.
        unsafe {
            drive_letter_platform() && crate::paths::reovim_path_drive(text.as_ptr(), text.len())
        }
    }
    pub(crate) use crate::search::patterns::reovim_search_for_exact_line as exact_line_search;
    pub(crate) use crate::upcalls_l4_display::reovim_upcall_l4d_fuzzy_match_str as fuzzy_string;
    pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_winline as redraw_line;
    pub(crate) use reovim_display::fuzzy::reovim_fuzzy_match_str_in_line as fuzzy_in_line;
    pub(crate) use reovim_display::fuzzy::reovim_search_for_fuzzy_match as fuzzy_search;

    pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_pum_get_height as popup_height;
    use crate::value::cindent::cursor as position;
    #[inline]
    pub(crate) fn identifier(c: i32) -> bool {
        // SAFETY: `CompleteHost` FFI call; main-thread editor state is live.
        unsafe {
            crate::text::reovim_text_chartab(
                c,
                crate::value::expression::text::chartab(),
                32,
                false,
            )
        }
    }
    #[inline]
    pub(crate) fn filename(c: i32) -> bool {
        // SAFETY: `CompleteHost` FFI call; main-thread editor state is live.
        unsafe {
            crate::text::reovim_text_chartab(c, crate::value::expression::text::chartab(), 64, true)
        }
    }
    #[inline]
    pub(crate) fn separator(c: i32) -> bool {
        crate::paths::reovim_path_separator(c, crate::value::abi_types::PATH_FLAGS, false)
    }
    #[inline]
    pub(crate) fn printable(c: i32) -> bool {
        // SAFETY: `CompleteHost` FFI call; main-thread editor state is live.
        unsafe { crate::unicode::reovim_isprint(c, crate::value::expression::text::chartab()) }
    }
    #[inline]
    pub(crate) fn word(c: i32) -> bool {
        // SAFETY: `CompleteHost` FFI call; main-thread editor state is live.
        unsafe {
            crate::unicode::reovim_isword(
                c,
                (*current_buffer())
                    .cast::<u8>()
                    .add(crate::input::edit::text::KEYWORD_OFFSET)
                    .cast(),
                crate::input::edit::reovim_input_unicode_property,
            )
        }
    }
    #[inline]
    pub(crate) fn word_class(text: &[u8]) -> i32 {
        if text.is_empty() {
            return 0;
        }
        let mut buf = [0u8; 8];
        let copy_len = text.len().min(7);
        buf[..copy_len].copy_from_slice(&text[..copy_len]);
        // SAFETY: `buf` is NUL-terminated and `curbuf->b_chartab` is initialized on the main thread.
        unsafe {
            crate::unicode::reovim_mb_class(
                buf.as_ptr(),
                (*current_buffer())
                    .cast::<u8>()
                    .add(crate::input::edit::text::KEYWORD_OFFSET)
                    .cast(),
                crate::input::edit::reovim_input_unicode_property,
            )
        }
    }
    #[inline]
    pub(crate) fn current_line() -> *mut u8 {
        // SAFETY: `CompleteHost` FFI call; main-thread editor state is live.
        unsafe { crate::storage::memline::reovim_ml_get((*position()).line) }
    }
    pub(crate) use crate::input::buffer::host::internal_error;
    pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_pum_clear as clear_popup;
    pub(crate) use reovim_display::highlight_group::boundary::reovim_group_syn_name2attr as highlight;
    #[inline]
    pub(crate) fn dictionary_string(dict: &Dict, key: &core::ffi::CStr, save: bool) -> *mut u8 {
        // SAFETY: `dict` is a live `Dict`, `key` is NUL-terminated, and number buffer is static.
        unsafe {
            crate::value::reovim_tv_dict_get_string(
                dict,
                key.as_ptr().cast(),
                save,
                dictionary_number_buffer(),
            )
        }
    }
    pub(crate) use crate::value::mbyte::reovim_mb_islower as is_lower;
    pub(crate) use crate::value::mbyte::reovim_mb_isupper as is_upper;
    #[inline]
    pub(crate) fn completed_item(dict: &mut Dict) {
        // SAFETY: `dict` is a valid mutable `Dict` ref on the main editor thread.
        unsafe {
            crate::value::expression::evaluator::reovim_set_vim_var_dict(
                completed_item_index(),
                dict,
            )
        }
    }
    #[inline]
    pub(crate) fn completion_event(changed: bool) {
        // SAFETY: `CompleteHost` FFI call; main-thread editor state is live.
        unsafe {
            if changed {
                crate::input::edit::controller::autocommands(
                    completion_events()[0],
                    ptr::null_mut(),
                    ptr::null_mut(),
                    false,
                    *current_buffer(),
                );
            } else {
                crate::input::edit::controller::reovim_ins_apply_autocmds(completion_events()[1]);
            }
        }
    }
    pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_pum_set_event_info as popup_event_info;
    #[inline]
    pub(crate) fn window_valid(window: Option<reovim_state::typed_refs::WindowRef>) -> bool {
        let Some(win) = window else {
            return false;
        };
        // SAFETY: `win` is a `WindowRef` checked against the current tabpage window list.
        unsafe {
            crate::value::window::reovim_tabpage_win_valid(
                *crate::value::window::host::current_tab(),
                win.as_ptr(),
            )
        }
    }
    #[inline]
    pub(crate) fn path_tail(text: &core::ffi::CStr) -> *mut u8 {
        // SAFETY: `text` is NUL-terminated on the main editor thread.
        unsafe {
            crate::paths::reovim_path_tail(
                text.as_ptr().cast(),
                crate::value::abi_types::PATH_FLAGS,
                crate::ffi::libc_ext::isalpha,
            )
        }
    }
    pub(crate) use crate::input::buffer::host::set_cursor;
    pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_pum_undisplay as undisplay;
    pub(crate) use crate::value::expression::text::reovim_str_foldcase as fold_case;
    #[inline]
    pub(crate) fn line_length() -> i32 {
        // SAFETY: `CompleteHost` FFI call; main-thread editor state is live.
        unsafe {
            crate::storage::memline::reovim_ml_get_length(*current_buffer(), (*position()).line)
        }
    }
    pub(crate) use crate::options::reovim_can_bs as allow_backspace;
    pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_pum_visible as popup_visible;
    #[inline]
    pub(crate) fn check_cursor(window: reovim_state::typed_refs::WindowRef) {
        // SAFETY: `window` is a live `WindowRef` on the main editor thread.
        unsafe {
            crate::cursor::reovim_check_cursor_lnum(window.as_ptr());
            crate::cursor::reovim_check_cursor_col(window.as_ptr())
        }
    }
    pub(crate) use crate::message::reovim_msg_clr_cmdline as clear_command_line;
    pub(crate) use crate::message::reovim_msg_delay as message_delay;
    pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_showmode as show_mode;
    pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep as beep;
    pub(crate) use crate::value::indent::reovim_inindent as in_indent;
    #[inline]
    pub(crate) fn buffer_line(buffer: reovim_state::typed_refs::BufferRef, line: i32) -> *mut u8 {
        // SAFETY: `BufferRef` guarantees `buffer` is a live `buf_T` on the main editor thread.
        unsafe { crate::storage::memline::reovim_ml_get_impl(buffer.as_ptr(), line, false) }
    }
    pub(crate) use crate::storage::memline::reovim_ml_decrement as decrement;
    pub(crate) use crate::storage::memline::reovim_ml_get_length as buffer_line_length;
    pub(crate) use crate::value::window::reovim_buf_valid as buffer_valid;

    pub(crate) use crate::cursor::viewport::reovim_changed_cline_bef_curs as changed_line;
    pub(crate) use crate::cursor::viewport::reovim_validate_cursor as validate_cursor;
    pub(crate) use crate::cursor::viewport::scroll::reovim_curs_columns as cursor_columns;
}
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Source {
    pub refresh_always: bool,
    pub start_column: i32,
    pub maximum_matches: i32,
    pub started: u64,
    pub flag: i8,
}
pub(crate) use crate::value::abi_types::LINE_COUNT_OFFSET;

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

/// Unwind-safe 0-unsafe RAII guard ensuring `msg_hist_off` is always cleared on exit.
struct MsgHistOffGuard;

impl MsgHistOffGuard {
    fn enter() -> Self {
        reovim_base::editor_globals::set_msg_hist_off(true);
        Self
    }
}

impl Drop for MsgHistOffGuard {
    fn drop(&mut self) {
        reovim_base::editor_globals::set_msg_hist_off(false);
    }
}

use crate::ffi::libc_ext::fclose;
macro_rules! export {
    (@emit [$($uns:tt)*] $name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Native completion state and arguments satisfy the original function contract.
        #[allow(non_snake_case, unused_unsafe, clippy::too_many_arguments)]
        pub $($uns)* fn $name($($arg:$typ),*) -> $ret {
            // SAFETY: Main-thread completion host and argument invariants hold.
            unsafe { $body }
        }
    };
    (safe $name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $body:block) => {
        export!(@emit [] $name, ($($arg:$typ),*) -> $ret, $body);
    };
    (safe $name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $_h:ident, $body:block) => {
        export!(@emit [] $name, ($($arg:$typ),*) -> $ret, $body);
    };
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $body:block) => {
        export!(@emit [unsafe] $name, ($($arg:$typ),*) -> $ret, $body);
    };
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $_h:ident, $body:block) => {
        export!(@emit [unsafe] $name, ($($arg:$typ),*) -> $ret, $body);
    };
}
macro_rules! export_c {
    (@emit [$($uns:tt)*] $name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Native completion state and arguments satisfy the original function contract.
        #[allow(unused_unsafe)]
        pub $($uns)* fn $name($($arg:$typ),*) -> $ret {
            // SAFETY: Main-thread completion host and argument invariants hold.
            unsafe { $body }
        }
    };
    (safe $name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $body:block) => {
        export_c!(@emit [] $name, ($($arg:$typ),*) -> $ret, $body);
    };
    (safe $name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $_h:ident, $body:block) => {
        export_c!(@emit [] $name, ($($arg:$typ),*) -> $ret, $body);
    };
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $body:block) => {
        export_c!(@emit [unsafe] $name, ($($arg:$typ),*) -> $ret, $body);
    };
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $_h:ident, $body:block) => {
        export_c!(@emit [unsafe] $name, ($($arg:$typ),*) -> $ret, $body);
    };
}
pub fn reovim_ctrl_x_mode_not_default() -> bool {
    compl_state(|s| s.mode.get() != 0)
}
pub fn reovim_compl_status_local() -> bool {
    compl_state(|s| s.continuation.get() & 32 != 0)
}
/// Classify whether `key` is a recognized CTRL-X completion key in `mode`.
/// Returns `None` for an unknown `ctrl_x_mode` so the caller can report an internal error.
fn classify_ctrl_x_key(mode: i32, key: i32) -> Option<bool> {
    Some(match mode {
        0 => matches!(key, 14 | 16 | 24),
        1 | 17 => matches!(
            key,
            24 | 25
                | 5
                | 12
                | 6
                | 29
                | 9
                | 4
                | 16
                | 14
                | 20
                | 22
                | 17
                | 21
                | 15
                | 19
                | 11
                | 115
                | 26
                | 18
        ),
        2 => matches!(key, 25 | 5),
        3 => matches!(key, 12 | 16 | 14),
        4 => matches!(key, 6 | 16 | 14),
        265 => matches!(key, 11 | 16 | 14),
        266 => matches!(key, 20 | 16 | 14),
        261 => matches!(key, 29 | 16 | 14),
        262 => matches!(key, 16 | 14),
        263 => matches!(key, 4 | 16 | 14),
        11 => matches!(key, 22 | 17 | 16 | 14 | 24),
        12 => matches!(key, 21 | 16 | 14),
        13 => matches!(key, 14..=16),
        14 => matches!(key, 19 | 16 | 14),
        16 | 18 => matches!(key, 16 | 14),
        19 => matches!(key, 18 | 16 | 14),
        _ => return None,
    })
}

/// Strip `^<digits>` count suffixes immediately preceding `,` or end-of-slice in place,
/// returning the compacted byte length.
fn strip_caret_numbers_slice(buf: &mut [u8]) -> usize {
    let mut read = 0usize;
    let mut write = 0usize;
    while read < buf.len() {
        if buf[read] == b'^' {
            let mut end = read + 1;
            while end < buf.len() && buf[end].is_ascii_digit() {
                end += 1;
            }
            if end > read + 1 && (end == buf.len() || buf[end] == b',') {
                read = end;
                continue;
            }
        }
        buf[write] = buf[read];
        write += 1;
        read += 1;
    }
    write
}

/// Compare up to `n` leading bytes of two NUL-free byte slices (exact Safe equivalent of C `strncmp`).
fn prefix_eq_n(a: &[u8], b: &[u8], n: usize) -> bool {
    a[..a.len().min(n)] == b[..b.len().min(n)]
}

/// Count comma-separated entries in a `'complete'` option string, respecting backslash escapes.
fn count_cpt_sources_bytes(cpt: &[u8]) -> i32 {
    let mut count = 0i32;
    let mut i = 0usize;
    while i < cpt.len() {
        while i < cpt.len() && matches!(cpt[i], b',' | b' ') {
            i += 1;
        }
        if i >= cpt.len() {
            break;
        }
        count += 1;
        while i < cpt.len() && cpt[i] != b',' {
            if cpt[i] == b'\\' && i + 1 < cpt.len() {
                i += 2;
            } else {
                i += 1;
            }
        }
    }
    count
}

/// Return true if `'complete'` contains only built-in word sources (and no custom `tagfunc`/`thesaurusfunc`
/// when `t`/`s` are present).
fn cpt_only_builtin_word_sources_bytes(
    cpt: &[u8],
    has_tagfunc: bool,
    has_thesaurusfunc: bool,
) -> bool {
    let mut i = 0usize;
    while i < cpt.len() {
        while i < cpt.len() && matches!(cpt[i], b',' | b' ') {
            i += 1;
        }
        if i >= cpt.len() {
            break;
        }
        match cpt[i] {
            b'.' | b'w' | b'b' | b'u' | b'U' | b'k' | b'i' | b'd' | b']' => {}
            b't' => {
                if has_tagfunc {
                    return false;
                }
            }
            b's' => {
                if has_thesaurusfunc {
                    return false;
                }
            }
            _ => return false,
        }
        while i < cpt.len() && cpt[i] != b',' {
            if cpt[i] == b'\\' && i + 1 < cpt.len() {
                i += 2;
            } else {
                i += 1;
            }
        }
    }
    true
}

/// Compute the byte length of the longest common whole-UTF-8-character prefix of `a` and `b`.
fn common_utf8_prefix_len(a: &[u8], b: &[u8]) -> usize {
    let mut offset = 0usize;
    while offset < a.len() && offset < b.len() {
        let len_a = crate::utf8::lead_length(a[offset]).min(a.len() - offset);
        let len_b = crate::utf8::lead_length(b[offset]).min(b.len() - offset);
        if len_a != len_b || a[offset..offset + len_a] != b[offset..offset + len_b] {
            break;
        }
        offset += len_a;
    }
    offset
}

/// Compute the navigation direction (`-1` or `1`) for a completion key.
fn compl_key_direction(
    key: i32,
    is_deferred: bool,
    requested: i32,
    selected: i32,
    is_backward: bool,
) -> i32 {
    if is_deferred {
        if requested < selected { -1 } else { 1 }
    } else if matches!(key, 16 | 12) || is_backward {
        -1
    } else {
        1
    }
}

/// Compute the page-step count for a popup menu of height `pum_height`.
fn compl_page_count(pum_height: i32) -> i32 {
    if pum_height > 3 {
        pum_height - 2
    } else {
        pum_height
    }
}

/// Parse the optional `^<count>` maximum-matches suffix in a `'complete'` option entry.
/// Matches C `atoi` semantics on the bytes after the first `^`.
fn parse_cpt_max_matches(part: &[u8]) -> Option<i32> {
    let caret = part.iter().position(|&b| b == b'^')?;
    let mut rest = &part[caret + 1..];
    while let Some(&b) = rest.first() {
        if b.is_ascii_whitespace() {
            rest = &rest[1..];
        } else {
            break;
        }
    }
    let (neg, rest) = match rest.first() {
        Some(&b'-') => (true, &rest[1..]),
        Some(&b'+') => (false, &rest[1..]),
        _ => (false, rest),
    };
    let mut val: i64 = 0;
    for &b in rest {
        if !b.is_ascii_digit() {
            break;
        }
        val = val.wrapping_mul(10).wrapping_add(i64::from(b - b'0'));
    }
    Some(if neg {
        val.wrapping_neg() as i32
    } else {
        val as i32
    })
}

export!(safe reovim_vim_is_ctrl_x_key,(key:i32)->bool,{
    if key == 18 && compl_state(|s| s.mode.get()) != 19 {
        return true;
    }
    if tail::reovim_ins_compl_pum_key(key) {
        return true;
    }
    match classify_ctrl_x_key(compl_state(|s| s.mode.get()), key) {
        Some(matched) => matched,
        None => {
            host::internal_error(c"vim_is_ctrl_x_key()".as_ptr().cast());
            false
        }
    }
});
export!(safe reovim_ins_compl_accept_char,(character:i32)->bool,{
    if compl_state(|s| s.autocomplete.get()) && compl_state(|s| s.nonkeyword.get()) {return false;}
    if compl_state(|s| s.mode.get()) & 256!=0 {return host::identifier(character);}
    match compl_state(|s| s.mode.get()) {
        4=>host::filename(character) && !host::separator(character),
        11|17|13=>host::printable(character) && !matches!(character,32|9),
        3=>host::printable(character),_ =>host::word(character),
    }
});
export!(reovim_ins_compl_equal,(entry:*mut Match,text:*mut u8,length:usize)->bool,{
    if (*entry).flags & 8!=0 {return true;}
    // Identity and an empty prefix are equal without calling a comparison service.
    if length==0 || (*entry).text.data==text {return true;}
    if (*entry).flags & 16!=0 {crate::text::case_compare::strncasecmp((*entry).text.data,text,length)==0}
    else {
        let a = core::ffi::CStr::from_ptr((*entry).text.data.cast()).to_bytes();
        let b = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
        prefix_eq_n(a, b, length)
    }
});
export!(reovim_prepend_startcol_text,(destination:*mut ApiString,source:*mut ApiString,start:i32)->(),{
    let prefix= compl_state(|s| s.column.get())-start;let length=prefix+(*source).size as i32;
    (*destination).size=length as usize;(*destination).data=crate::allocation::xmalloc(length as usize+1).cast();
    let line=host::current_line();ptr::copy(line.add(start as usize),(*destination).data,prefix as usize);
    ptr::copy((*source).data,(*destination).data.add(prefix as usize),(*source).size);
    *(*destination).data.add(length as usize)=0;
});
export!(reovim_find_word_end,(text:*mut u8)->*mut u8,{
    let bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
    let arabic = *crate::options::host::arabic_shape() != 0 && *crate::options::host::terminal_bidi() == 0;
    let offset = find_word_end_offset(
        bytes,
        host::word_class,
        |s| {
            crate::grapheme::reovim_cluster_len(
                s.as_ptr(),
                0,
                false,
                crate::options::retired::utf8proc_grapheme_break_stateful,
                arabic,
            ) as usize
        },
    );
    text.add(offset)
});
fn strip_caret_numbers_nul(bytes: &[u8]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(bytes.len() + 1);
    buf.extend_from_slice(bytes);
    let new_len = strip_caret_numbers_slice(&mut buf);
    buf.truncate(new_len);
    buf.push(0);
    buf
}

export!(reovim_strip_caret_numbers_in_place,(text:*mut u8)->(),{
    if text.is_null() {
        return;
    }
    let len = crate::garray::string_len(text);
    let slice = core::slice::from_raw_parts_mut(text, len);
    let new_len = strip_caret_numbers_slice(slice);
    *text.add(new_len) = 0;
});
export!(safe reovim_ins_compl_key2dir,(key:i32)->i32,{
    compl_key_direction(
        key,
        host::deferred_keys().contains(&key),
        *host::requested(),
        compl_state(|s| s.selected.get()),
        host::backward_keys().contains(&key),
    )
});
export!(safe reovim_ins_compl_key2count,(key:i32)->i32,{
    if host::deferred_keys().contains(&key) {return (*host::requested()-compl_state(|s| s.selected.get())).wrapping_abs();}
    if tail::reovim_ins_compl_pum_key(key) && !host::vertical_keys().contains(&key) {
        compl_page_count(host::popup_height())
    } else {1}
});
export_c!(reovim_ins_compl_item_free,(entry:*mut Match)->(),{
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
    crate::allocation::xfree((*entry).text.data.cast());(*entry).text.data=ptr::null_mut();(*entry).text.size=0;
    if (*entry).flags & 2!=0 {crate::allocation::xfree((*entry).filename.cast());}
    for text in (*entry).display {crate::allocation::xfree(text.cast());}
    crate::value::typval_retired::entry_tv_clear(ptr::addr_of_mut!((*entry).user_data));crate::allocation::xfree(entry.cast());
});
export!(safe reovim_ins_compl_make_cyclic,()->i32,{
    let mut entry= compl_first_match();if entry.is_null() {return 0;}
    let mut count=0;
    while !(*entry).next.is_null() && (*entry).next!= compl_first_match() {entry=(*entry).next;count+=1;}
    (*entry).next= compl_first_match();(*compl_first_match()).previous=entry;count
});
export!(safe reovim_get_cpt_sources_count,()->i32,{
    let source= *(*host::current_buffer()).cast::<u8>().add(host::complete_option_offset()).cast::<*mut u8>();
    if source.is_null() { return 0; }
    count_cpt_sources_bytes(core::ffi::CStr::from_ptr(source.cast()).to_bytes())
});
export!(reovim_ins_compl_dict_alloc,(entry:*mut Match)->*mut crate::value::Dict,{
    let dict=crate::value::reovim_tv_dict_alloc_lock(2);
    for (key,text) in [(c"word",(*entry).text.data),(c"abbr",(*entry).display[0]),(c"menu",(*entry).display[2]),(c"kind",(*entry).display[1]),(c"info",(*entry).display[3])] {
        crate::value::reovim_tv_dict_add_str_len(dict,key.as_ptr().cast(),key.count_bytes(),text,-1);
    }
    if (*entry).user_data.kind==0 {crate::value::reovim_tv_dict_add_str_len(dict,c"user_data".as_ptr().cast(),9,c"".as_ptr().cast(),-1);}
    else {crate::value::reovim_tv_dict_add_tv(dict,c"user_data".as_ptr().cast(),9,ptr::addr_of!((*entry).user_data));}
    dict
});

fn clear_string(string: &mut ApiString) {
    let data = string.data;
    debug_assert!(
        !match_arena_owns_bytes(data),
        "clear_string must not heap-free a ByteArena-owned pointer"
    );
    if !data.is_null() && !match_arena_owns_bytes(data) {
        // SAFETY: Non-arena `ApiString::data` was heap-allocated by `xmalloc`.
        unsafe {
            crate::allocation::xfree(data.cast());
        }
    }
    string.data = ptr::null_mut();
    string.size = 0;
}
export!(safe reovim_ins_compl_free,()->(),{
    compl_state(|s| clear_cell_api_string(&s.pattern));clear_string(&mut *host::leader());
    compl_index_clear();
    if compl_first_match().is_null() {
        match_arena_clear();
        return;
    }
    reovim_ins_compl_del_pum();compl_state(CompleteRuntimeState::release_popup_items);host::clear_popup();
    // Every match allocated by `reovim_ins_compl_add` lives in `MATCH_ARENA`; clear in O(1).
    // Only walk the list if an external caller injected a non-arena head node.
    let first = compl_first_match();
    if !match_arena_owns(first) {
        let mut cur = first;
        while !cur.is_null() {
            let next = (*cur).next;
            reovim_ins_compl_item_free(cur);
            if next.is_null() || next == first {
                break;
            }
            cur = next;
        }
    }
    match_arena_clear();
    set_compl_first_match(ptr::null_mut());set_compl_curr_match(ptr::null_mut());set_compl_shown_match(ptr::null_mut());compl_state(|s| s.old_match.set(ptr::null_mut()));
});
export_c!(safe reovim_ins_compl_has_preinsert,()->bool,{
    let flags=completion_flags();
    if compl_state(|s| s.autocomplete.get()) && *host::ignore_case()!=0 && *host::infer_case()==0 {return false;}
    if !compl_state(|s| s.autocomplete.get()) {flags & (host::preinsert()|retired::host_retired::fuzzy()|host::menu_one())==host::preinsert()|host::menu_one()}
    else {flags & (host::preinsert()|retired::host_retired::fuzzy())==host::preinsert()}
});
export!(safe reovim_pum_enough_matches,()->bool,{
    let mut entry= compl_first_match();let mut count=0;
    loop {
        if entry.is_null() {break;}
        if (*entry).flags & 1==0 {count+=1;if count==2 {break;}}
        entry=(*entry).next;if entry== compl_first_match() {break;}
    }
    if completion_flags() & host::menu_one()!=0 || compl_state(|s| s.autocomplete.get()) {count>=1} else {count>=2}
});
export!(safe reovim_compl_match_curr_select,(selected:i32)->bool,{
    if selected<0 {return false;}
    let mut entry= compl_first_match();let mut selected_index= -1;let mut index=0;
    loop {
        if (*entry).flags & 1==0 {
            if !compl_curr_match().is_null() && (*compl_curr_match()).number==(*entry).number {selected_index=index;break;}
            index+=1;
        }
        entry=(*entry).next;if entry.is_null() || entry== compl_first_match() {break;}
    }
    selected==selected_index
});
export!(reovim_ins_compl_set_original_text,(text:*mut u8,length:usize)->(),{
    let first= compl_first_match();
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
    clear_string(&mut (*entry).text);
    (*entry).text = alloc_api_string(core::slice::from_raw_parts(text, length));
});
export!(safe reovim_ins_compl_update_sequence_numbers,()->(),{
    let forward= compl_state(|s| s.direction.get())==1;debug_assert!(forward || compl_state(|s| s.direction.get()) == -1);
    let mut entry=if forward {(*compl_curr_match()).previous} else {(*compl_curr_match()).next};
    let mut number=0;
    while !entry.is_null() && entry!= compl_first_match() {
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

fn local_callback(buffer: reovim_state::typed_refs::BufferRef, index: usize) -> *mut Callback {
    // SAFETY: `BufferRef` guarantees `buffer` is a live `buf_T` with callback slot at `callback_offsets()[index]`.
    unsafe {
        buffer
            .as_ptr()
            .cast::<u8>()
            .add(host::callback_offsets()[index])
            .cast()
    }
}
fn local_function(buffer: reovim_state::typed_refs::BufferRef, index: usize) -> *mut u8 {
    // SAFETY: `BufferRef` guarantees `buffer` is a live `buf_T` with option string at `function_offsets()[index]`.
    unsafe {
        *buffer
            .as_ptr()
            .cast::<u8>()
            .add(host::function_offsets()[index])
            .cast::<*mut u8>()
    }
}
use crate::value::expression::reovim_callback_free as free_callback;
export!(reovim_clear_cpt_callbacks,(callbacks:*mut *mut Callback,count:i32)->(),{
    if callbacks.is_null() || (*callbacks).is_null() {return;}
    for index in 0..count {free_callback((*callbacks).add(index as usize));}
    crate::allocation::xfree((*callbacks).cast());*callbacks=ptr::null_mut();
});
export!(reovim_copy_cpt_callbacks,(destination:*mut *mut Callback,destination_count:*mut i32,source:*mut Callback,count:i32)->(),{
    if count==0 {return;}
    reovim_clear_cpt_callbacks(destination,*destination_count);
    *destination=crate::allocation::xcalloc(count as usize,core::mem::size_of::<Callback>()).cast();
    *destination_count=count;
    for index in 0..count as usize {
        let callback=source.add(index);
        if (*callback).kind!=0 {crate::value::expression::reovim_callback_copy((*destination).add(index),callback);}
    }
});
export!(reovim_copy_global_to_buflocal_cb,(global:*mut Callback,local:*mut Callback)->(),{
    free_callback(local);
    if (*global).kind!=0 {crate::value::expression::reovim_callback_copy(local,global);}
});
export!(reovim_set_buflocal_cfu_callback,(buffer:*mut c_void)->(),{
    reovim_copy_global_to_buflocal_cb(host::global_callbacks()[0],local_callback(reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer),0));
});
export!(reovim_set_buflocal_ofu_callback,(buffer:*mut c_void)->(),{
    reovim_copy_global_to_buflocal_cb(host::global_callbacks()[1],local_callback(reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer),1));
});
export!(reovim_set_buflocal_cpt_callbacks,(buffer:*mut c_void)->(),{
    if buffer.is_null() {return;}
    let mut cached = compl_state(|s| core::mem::take(&mut *s.cached_cpt_callbacks.borrow_mut()));
    if !cached.is_empty() {
        reovim_copy_cpt_callbacks(
            buffer.cast::<u8>().add(host::buffer_callbacks_offset()).cast(),
            buffer.cast::<u8>().add(host::buffer_callback_count_offset()).cast(),
            cached.as_mut_ptr(),
            cached.len() as i32,
        );
    }
    compl_state(|s| *s.cached_cpt_callbacks.borrow_mut() = cached);
});
fn set_function(args: &crate::options::OptionSet, index: usize) -> *const u8 {
    // SAFETY: `args.buffer` is a live `buf_T` and `args.new.string.data` is NUL-terminated.
    unsafe {
        let buffer = reovim_state::typed_refs::BufferRef::from_raw_unchecked(args.buffer);
        let result = if args.flags & 2 != 0 {
            crate::options::reovim_option_set_callback_func(
                args.new.string.data,
                local_callback(buffer, index),
            )
        } else {
            let result = crate::options::reovim_option_set_callback_func(
                args.new.string.data,
                host::global_callbacks()[index],
            );
            if result == 1 && args.flags & 1 == 0 {
                reovim_copy_global_to_buflocal_cb(
                    host::global_callbacks()[index],
                    local_callback(buffer, index),
                );
            }
            result
        };
        if result == 0 {
            host::invalid_argument()
        } else {
            ptr::null()
        }
    }
}
export!(reovim_did_set_completefunc,(args:*mut crate::options::OptionSet)->*const u8,{set_function(&*args,0)});
export!(reovim_did_set_omnifunc,(args:*mut crate::options::OptionSet)->*const u8,{set_function(&*args,1)});
export!(reovim_did_set_thesaurusfunc,(args:*mut crate::options::OptionSet)->*const u8,{
    let buffer=reovim_state::typed_refs::BufferRef::from_raw_unchecked((*args).buffer);
    let result=if (*args).flags & 2!=0 {
        crate::options::reovim_option_set_callback_func(local_function(buffer,2),local_callback(buffer,2))
    } else {
        let result=crate::options::reovim_option_set_callback_func(*host::global_thesaurus(),host::global_callbacks()[2]);
        if (*args).flags & 1==0 {free_callback(local_callback(buffer,2));}
        result
    };
    if result==0 {host::invalid_argument()} else {ptr::null()}
});
export!(reovim_set_cpt_callbacks,(args:*mut crate::options::OptionSet)->i32,{
    let buffer= *host::current_buffer();if buffer.is_null() {return 0;}
    let callbacks=buffer.cast::<u8>().add(host::buffer_callbacks_offset()).cast::<*mut Callback>();
    let count=buffer.cast::<u8>().add(host::buffer_callback_count_offset()).cast::<i32>();
    reovim_clear_cpt_callbacks(callbacks,*count);*count=0;
    let source_count=reovim_get_cpt_sources_count();if source_count==0 {return 1;}
    *callbacks=crate::allocation::xcalloc(source_count as usize,core::mem::size_of::<Callback>()).cast();*count=source_count;
    let mut source= *buffer.cast::<u8>().add(host::complete_option_offset()).cast::<*mut u8>();
    let mut text=[0u8;512];let mut index=0;
    while *source!=0 {
        while matches!(*source,44|32) {source=source.add(1);}
        if *source!=0 {
            let length=crate::options::reovim_copy_option_part(&mut source,text.as_mut_ptr(),512,c",".as_ptr().cast_mut().cast());
            if truncate_cpt_func_at_caret(&mut text, length) {
                let callback = (*callbacks).add(index);
                if crate::options::reovim_option_set_callback_func(
                    text.as_mut_ptr().add(1),
                    callback,
                ) != 1
                {
                    (*callback).kind = 0;
                }
            }
            index+=1;
        }
    }
    if (*args).flags & 2==0 {
        let cb_slice = if *count > 0 && !(*callbacks).is_null() {
            core::slice::from_raw_parts(*callbacks, *count as usize)
        } else {
            &[]
        };
        replace_cached_cpt_callbacks(cb_slice);
    }
    1
});
export!(reovim_set_ref_in_cpt_callbacks,(callbacks:*mut Callback,count:i32,copy_id:i32)->bool,{
    if callbacks.is_null() {return false;}
    for index in 0..count as usize {
        if crate::value::expression::evaluator::reovim_set_ref_in_callback(callbacks.add(index),copy_id,ptr::null_mut(),ptr::null_mut()) {return true;}
    }
    false
});
export!(safe reovim_set_ref_in_insexpand_funcs,(copy_id:i32)->bool,{
    for callback in host::global_callbacks() {
        if crate::value::expression::evaluator::reovim_set_ref_in_callback(callback,copy_id,ptr::null_mut(),ptr::null_mut()) {return true;}
    }
    let mut cached = compl_state(|s| core::mem::take(&mut *s.cached_cpt_callbacks.borrow_mut()));
    let found = reovim_set_ref_in_cpt_callbacks(cached.as_mut_ptr(), cached.len() as i32, copy_id);
    compl_state(|s| *s.cached_cpt_callbacks.borrow_mut() = cached);
    found
});
export!(safe reovim_get_complete_funcname,(kind:i32)->*mut u8,{
    let index=match kind {12=>0,13=>1,266=>2,_=>return c"".as_ptr().cast_mut().cast()};
    let local=local_function(reovim_state::typed_refs::BufferRef::from_raw_unchecked(*host::current_buffer()),index);
    if index==2 && *local==0 {*host::global_thesaurus()} else {local}
});
export!(safe reovim_get_insert_callback,(kind:i32)->*mut Callback,{
    let index=match kind {12=>0,13=>1,_=>2};
    let cur_buf = reovim_state::typed_refs::BufferRef::from_raw_unchecked(*host::current_buffer());
    if index==2 && *local_function(cur_buf,index)==0 {host::global_callbacks()[2]} else {local_callback(cur_buf,index)}
});
export!(reovim_ins_compl_add_list,(list:*mut List)->(),{
    if list.is_null() {return;}
    let mut direction= compl_state(|s| s.direction.get());let mut item=(*list).first;
    while !item.is_null() {
        if reovim_ins_compl_add_tv(ptr::addr_of_mut!((*item).value),direction,true)==1 {direction=1;}
        else if *host::did_error()!=0 {break;}
        item=(*item).next;
    }
});
export!(reovim_ins_compl_add_dict,(dict:*mut Dict)->(),{
    compl_state(|s| s.refresh_always.set(false));
    let refresh=crate::value::reovim_tv_dict_find(dict,c"refresh".as_ptr().cast(),7);
    if !refresh.is_null() && (*refresh).value.kind==2 {
        let text=(*refresh).value.data.string;
        if !text.is_null() && core::ffi::CStr::from_ptr(text.cast()).to_bytes()==b"always" {compl_state(|s| s.refresh_always.set(true));}
    }
    let words=crate::value::reovim_tv_dict_find(dict,c"words".as_ptr().cast(),5);
    if !words.is_null() && (*words).value.kind==4 {reovim_ins_compl_add_list((*words).value.data.list);}
});
export!(safe reovim_ins_compl_make_linear,()->(),{
    let first= compl_first_match();if first.is_null() || (*first).previous.is_null() {return;}
    (*(*first).previous).next=ptr::null_mut();(*first).previous=ptr::null_mut();
});
export!(safe reovim_ins_compl_addfrommatch,()->(),{
    let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();
    let length=(*cursor).col-compl_state(|s| s.column.get());let shown= compl_shown_match();assert!(!shown.is_null());
    let mut text=(*shown).text.data;
    if (*shown).text.size as i32<=length {
        if (*shown).flags & 1==0 {return;}
        text=ptr::null_mut();let mut size=0;let mut entry=(*shown).next;
        while !entry.is_null() && entry!= compl_first_match() {
            if (*host::leader()).data.is_null() || reovim_ins_compl_equal(entry,(*host::leader()).data,(*host::leader()).size) {text=(*entry).text.data;size=(*entry).text.size;break;}
            entry=(*entry).next;
        }
        if text.is_null() || size as i32<=length {return;}
    }
    reovim_ins_compl_addleader(crate::utf8::reovim_utf_ptr2char(text.add(length as usize)));
});
export!(reovim_ins_compl_fixRedoBufForLeader,(argument:*mut u8)->(),{
    let text=if argument.is_null() {(*host::leader()).data} else {argument};if text.is_null() {return;}
    let original = (*host::original()).data;
    let mut length = 0;
    if !original.is_null() {
        let orig_bytes = core::ffi::CStr::from_ptr(original.cast()).to_bytes();
        let text_bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
        length = common_utf8_prefix_len(orig_bytes, text_bytes);
        let mut remainder = original.add(length);
        while *remainder!=0 {
            super::buffer::reovim_AppendCharToRedobuff(host::backspace());
            remainder=remainder.add(crate::grapheme::reovim_cluster_len(remainder,0,false,crate::options::retired::utf8proc_grapheme_break_stateful,*crate::options::host::arabic_shape()!=0 && *crate::options::host::terminal_bidi()==0) as usize);
        }
    }
    super::buffer::reovim_AppendToRedobuffLit(text.add(length),-1);
});

export!(reovim_get_leader_for_startcol,(entry:*mut Match,cached:bool)->*mut ApiString,{
    if entry.is_null() {clear_string(&mut *host::adjusted_leader());return ptr::null_mut();}
    let src_idx = (*entry).source_index;
    let Some(start) = (src_idx >= 0)
        .then(|| compl_state(|s| s.source_at(src_idx as usize).map(|src| src.start_column)))
        .flatten()
    else {
        return host::leader();
    };
    if (*host::leader()).data.is_null() {return if start<0 || start>= compl_state(|s| s.column.get()) {host::original()} else {host::leader()};}
    if compl_state(|s| s.column.get())<=0 {return host::leader();}
    if start>=0 && start<compl_state(|s| s.column.get()) {
        let length=(compl_state(|s| s.column.get())-start) as usize+(*host::leader()).size;
        if cached && length==(*host::adjusted_leader()).size && !(*host::adjusted_leader()).data.is_null() {return host::adjusted_leader();}
        clear_string(&mut *host::adjusted_leader());reovim_prepend_startcol_text(host::adjusted_leader(),host::leader(),start);return host::adjusted_leader();
    }
    host::leader()
});
export!(safe reovim_set_fuzzy_score,()->(),{
    if compl_first_match().is_null() {return;}
    let use_leader= !(*host::leader()).data.is_null() && (*host::leader()).size>0;
    let mut pattern=if use_leader {(*host::leader()).data} else {
        if (*host::original()).data.is_null() || (*host::original()).size==0 {return;}
        (*host::original()).data
    };
    if use_leader {reovim_get_leader_for_startcol(ptr::null_mut(),true);}
    let leader=if use_leader {core::slice::from_raw_parts((*host::leader()).data,(*host::leader()).size)} else {&[]};
    let skip_missed=use_leader && LAST_FUZZY_SCORE.with_borrow(|last| last.as_ref().is_some_and(|last| leader.starts_with(last)));
    let mut entry= compl_first_match();
    loop {
        if use_leader {pattern=(*reovim_get_leader_for_startcol(entry,true)).data;}
        if !(skip_missed && (*entry).score==i32::MIN) {(*entry).score=crate::options::host::fuzzy_string_match((*entry).text.data,pattern);}
        entry=(*entry).next;if entry.is_null() || entry== compl_first_match() {break;}
    }
    LAST_FUZZY_SCORE.with_borrow_mut(|last| *last=use_leader.then(|| leader.to_vec()));
});
thread_local! {
    /// The leader of the last fuzzy scoring. A fuzzy pattern matches as a subsequence,
    /// so a leader that extends it cannot match an entry it missed: those keep
    /// `i32::MIN` without a new match. Adding a match forgets it.
    static LAST_FUZZY_SCORE: core::cell::RefCell<Option<Vec<u8>>> = const { core::cell::RefCell::new(None) };
}
export!(safe reovim_ins_compl_update_shown_match,()->(),{
    reovim_get_leader_for_startcol(ptr::null_mut(),true);
    let mut leader=reovim_get_leader_for_startcol(compl_shown_match(),true);
    while !reovim_ins_compl_equal(compl_shown_match(),(*leader).data,(*leader).size) && !(*compl_shown_match()).next.is_null() && (*compl_shown_match()).next!= compl_first_match() {
        set_compl_shown_match((*compl_shown_match()).next);leader=reovim_get_leader_for_startcol(compl_shown_match(),true);
    }
    if compl_state(|s| s.shown_direction.get())== -1 && !reovim_ins_compl_equal(compl_shown_match(),(*leader).data,(*leader).size) && ((*compl_shown_match()).next.is_null() || (*compl_shown_match()).next== compl_first_match()) {
        while !reovim_ins_compl_equal(compl_shown_match(),(*leader).data,(*leader).size) && !(*compl_shown_match()).previous.is_null() && (*compl_shown_match()).previous!= compl_first_match() {
            set_compl_shown_match((*compl_shown_match()).previous);leader=reovim_get_leader_for_startcol(compl_shown_match(),true);
        }
    }
});
/// Returns whether `byte` must be backslash-escaped in a completion search pattern.
fn should_quote_meta_byte(byte: u8, magic: bool, dictionary: bool) -> bool {
    match byte {
        b'.' | b'*' | b'[' | b'~' => magic && !dictionary,
        b'\\' => !dictionary,
        b'^' | b'$' => true,
        _ => false,
    }
}

/// Builds `prefix + quote_meta(input) + suffix` into an owned `Vec<u8>` in a single pass.
fn quote_meta_into(
    prefix: &[u8],
    input: &[u8],
    suffix: &[u8],
    magic: bool,
    dictionary: bool,
    mut cluster_len: impl FnMut(&[u8]) -> usize,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(prefix.len() + input.len() + suffix.len());
    out.extend_from_slice(prefix);
    let mut i = 0usize;
    while i < input.len() {
        let b = input[i];
        if should_quote_meta_byte(b, magic, dictionary) {
            out.push(b'\\');
        }
        let step = cluster_len(&input[i..]).max(1).min(input.len() - i);
        out.extend_from_slice(&input[i..i + step]);
        i += step;
    }
    out.extend_from_slice(suffix);
    out
}

/// Builds the NUL-terminated whole-line dictionary regex pattern (`^\s*\zs\V<escaped>\0`).
fn build_whole_line_dict_pattern(escaped: &[u8]) -> Vec<u8> {
    const PREFIX: &[u8] = b"^\\s*\\zs\\V";
    let mut out = Vec::with_capacity(PREFIX.len() + escaped.len() + 1);
    out.extend_from_slice(PREFIX);
    out.extend_from_slice(escaped);
    out.push(0);
    out
}

/// Allocates a NUL-terminated `xmalloc` buffer copying `bytes` at a single centralized boundary.
fn alloc_cstr(bytes: &[u8]) -> *mut u8 {
    // SAFETY: `xmalloc` returns a freshly allocated writable buffer of `bytes.len() + 1` bytes.
    unsafe {
        let copy = crate::allocation::xmalloc(bytes.len() + 1).cast::<u8>();
        ptr::copy_nonoverlapping(bytes.as_ptr(), copy, bytes.len());
        *copy.add(bytes.len()) = 0;
        copy
    }
}

/// Allocates a NUL-terminated `ApiString` owned by the native completion state.
fn alloc_api_string(bytes: &[u8]) -> ApiString {
    ApiString {
        data: alloc_cstr(bytes),
        size: bytes.len(),
    }
}
export!(reovim_free_cptext,(text:*const *mut u8)->(),{
    if !text.is_null() {for index in 0..4 {crate::allocation::xfree((*text.add(index)).cast());}}
});
fn advance_cluster(text: &[u8]) -> usize {
    if text.is_empty() {
        return 0;
    }
    // SAFETY: `text` is bounded by `text.len()` and grapheme globals are live on the main thread.
    unsafe {
        (crate::grapheme::reovim_cluster_len(
            text.as_ptr(),
            text.len().min(i32::MAX as usize) as i32,
            true,
            crate::options::retired::utf8proc_grapheme_break_stateful,
            *crate::options::host::arabic_shape() != 0
                && *crate::options::host::terminal_bidi() == 0,
        ) as usize)
            .min(text.len())
    }
}
export!(reovim_ins_compl_longest_match,(entry:*mut Match)->(),{
    let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();
    if (*host::leader()).data.is_null() {
        *host::leader()=(*entry).text;
        if !(*entry).text.data.is_null() {
            (*host::leader()) = alloc_api_string(core::slice::from_raw_parts(
                (*entry).text.data,
                (*entry).text.size,
            ));
        }
        let had_match=(*cursor).col>compl_state(|s| s.column.get());
        reovim_ins_compl_longest_insert((*host::leader()).data);if !had_match {reovim_ins_compl_delete(false);}
        compl_state(|s| s.used_match.set(false));return;
    }
    let leader_data = (*host::leader()).data;
    let leader_len = core::ffi::CStr::from_ptr(leader_data.cast()).to_bytes().len();
    let entry_data = (*entry).text.data;
    let entry_len = core::ffi::CStr::from_ptr(entry_data.cast()).to_bytes().len();
    let prefix_slice = core::slice::from_raw_parts(leader_data, leader_len);
    let text_slice = core::slice::from_raw_parts(entry_data, entry_len);
    let new_len = longest_common_prefix_len(
        prefix_slice,
        text_slice,
        (*entry).flags & 16 != 0,
        |s| crate::utf8::reovim_utf_ptr2char(s.as_ptr()),
        |c| crate::value::mbyte::reovim_mb_tolower(c),
        advance_cluster,
    );
    if new_len < leader_len {
        *leader_data.add(new_len) = 0;
        (*host::leader()).size = new_len;
        let had_match = (*cursor).col > compl_state(|s| s.column.get());
        reovim_ins_compl_longest_insert((*host::leader()).data);
        if !had_match {
            reovim_ins_compl_delete(false);
        }
    }
    compl_state(|s| s.used_match.set(false));
});

pub(super) fn fuzzy() -> bool {
    completion_flags() & retired::host_retired::fuzzy() != 0 && compl_state(|s| s.mode.get()) != 266
}
export!(reovim_ins_compl_add,(text:*mut u8,length:i32,filename:*mut u8,display:*const *mut u8,display_allocated:bool,user_data:*mut Value,direction:i32,flags:i32,allow_duplicate:bool,highlight:*const i32,score:i32)->i32,{
    let direction=if direction==0 {compl_state(|s| s.direction.get())} else {direction};let mut flags=flags;
    if flags & 32!=0 {super::os::reovim_fast_breakcheck();} else {super::os::reovim_os_breakcheck();}
    if *host::interrupted() {if display_allocated {reovim_free_cptext(display);}return 0;}
    let length=if length<0 {crate::garray::string_len(text) as i32} else {length};
    if compl_first_match().is_null() {
        compl_index_clear();
        match_arena_clear();
    } else if !allow_duplicate
        && let Some(entry) = compl_index_find(MatchTextKey::from_bytes(
            if text.is_null() || length <= 0 {
                &[]
            } else {
                core::slice::from_raw_parts(text, length as usize)
            },
        ))
    {
        if (compl_state(|s| s.autocomplete.get()) || completion_flags() & host::nearest() != 0)
            && !fuzzy()
            && score > 0
            && score < (*entry).score
        {
            (*entry).score = score;
        }
        if display_allocated {
            reovim_free_cptext(display);
        }
        return 2;
    }
    reovim_ins_compl_del_pum();
    LAST_PUM_FILTER.with_borrow_mut(|last| *last=None);
    let text_bytes = if text.is_null() || length == 0 {
        &[][..]
    } else {
        core::slice::from_raw_parts(text, length as usize)
    };
    let text_ptr = match_arena_alloc_cstr(text_bytes);
    let current = compl_curr_match();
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
                crate::allocation::xfree(item_text.cast());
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
        source_index: compl_state(|s| s.source_index.get()),
    });
    LAST_FUZZY_SCORE.with_borrow_mut(|last| *last=None);
    if flags & 1 == 0 {
        compl_index_insert_text(
            MatchTextKey::from_bytes(if (*entry).text.data.is_null() || (*entry).text.size == 0 {
                &[]
            } else {
                core::slice::from_raw_parts((*entry).text.data, (*entry).text.size)
            }),
            entry,
        );
    }
    if compl_first_match().is_null() {(*entry).next=ptr::null_mut();(*entry).previous=ptr::null_mut();}
    else if fuzzy() && score!=i32::MIN && compl_state(|s| s.get_longest.get()) {
        let first = compl_first_match();
        let after = compl_index_fuzzy_insert_after(&mut *first, score, &mut *entry);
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
    if !(*entry).previous.is_null() {(*(*entry).previous).next=entry;} else {set_compl_first_match(entry);}
    set_compl_curr_match(entry);
    let preinsert_longest= compl_state(|s| s.autocomplete.get()) && completion_flags() & (host::longest_flag()|host::preinsert()|retired::host_retired::fuzzy())==host::longest_flag();
    if compl_state(|s| s.get_longest.get()) && flags & 1==0 && !fuzzy() && !preinsert_longest && compl_state(|s| s.mode.get())!=266 {reovim_ins_compl_longest_match(entry);}
    1
});
export!(reovim_ins_compl_add_tv,(value:*mut Value,direction:i32,fast:bool)->i32,{
    let mut flags=if fast {32} else {0};let mut highlight=[-1i32;2];
    let mut user_data=Value{kind:0,lock:0,data:crate::value::Payload{pointer:ptr::null_mut()}};
    if (*value).kind==5 && !(*value).data.dict.is_null() {
        let dict=(*value).data.dict;
        let word=host::dictionary_string(&*dict,c"word",false);
        let empty=crate::value::reovim_tv_dict_get_number_def(dict,c"empty".as_ptr().cast(),0)!=0;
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
                let s = host::dictionary_string(&*dict, key, false);
                if !s.is_null() && *s != 0 {
                    let start = scratch.len();
                    scratch.extend_from_slice(core::ffi::CStr::from_ptr(s.cast()).to_bytes());
                    scratch.push(0);
                    disp_ranges[slot] = Some(start);
                }
            }
        });
        for (index,key) in [c"abbr_hlgroup",c"kind_hlgroup"].into_iter().enumerate() {
            let name=host::dictionary_string(&*dict,key,false);
            if !name.is_null() && *name!=0 {highlight[index]=host::highlight(name);}
        }
        crate::value::reovim_tv_dict_get_tv(dict,c"user_data".as_ptr().cast(),&mut user_data);
        if crate::value::reovim_tv_dict_get_number_def(dict,c"icase".as_ptr().cast(),0)!=0 {flags|=16;}
        let allow_duplicate=crate::value::reovim_tv_dict_get_number_def(dict,c"dup".as_ptr().cast(),0)!=0;
        if !host::dictionary_string(&*dict,c"equal",false).is_null() && crate::value::reovim_tv_dict_get_number_def(dict,c"equal".as_ptr().cast(),0)!=0 {flags|=8;}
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
        let result=reovim_ins_compl_add(word_ptr,word_range.1 as i32,ptr::null_mut(),display_ptrs.as_ptr(),false,&mut user_data,direction,flags,allow_duplicate,highlight.as_ptr(),i32::MIN);
        if result!=1 {crate::value::typval_retired::entry_tv_clear(&mut user_data);}
        return result;
    }
    let word=crate::value::typval_retired::reovim_value_string(value,ptr::null_mut(),true).cast_mut();
    if word.is_null() || *word==0 {
        return 0;
    }
    let result=reovim_ins_compl_add(word,-1,ptr::null_mut(),ptr::null(),false,&mut user_data,direction,flags,false,highlight.as_ptr(),i32::MIN);
    if result!=1 {crate::value::typval_retired::entry_tv_clear(&mut user_data);}
    result
});

/// Pure Safe Rust `infercase` transformation matching Neovim's `ins_compl_infercase_gettext`.
/// Safe for any `wide.len()` vs `orig.len()` (including shorter thesaurus completions where
/// `orig.len() > wide.len()`), with zero unchecked slice indexing.
fn apply_infercase(
    wide: &mut [i32],
    orig: &[i32],
    is_lower: impl Fn(i32) -> bool,
    is_upper: impl Fn(i32) -> bool,
    to_lower: impl Fn(i32) -> i32,
    to_upper: impl Fn(i32) -> i32,
) {
    let min_len = wide.len().min(orig.len());
    let mut has_lower = false;
    for index in 0..min_len {
        if is_lower(orig[index]) {
            has_lower = true;
            if is_upper(wide[index]) {
                for slot in wide.iter_mut().skip(orig.len()) {
                    *slot = to_lower(*slot);
                }
                break;
            }
        }
    }
    if !has_lower {
        let mut was_letter = false;
        for index in 0..min_len {
            let ch = orig[index];
            if was_letter && is_upper(ch) && is_lower(wide[index]) {
                for slot in wide.iter_mut().skip(orig.len()) {
                    *slot = to_upper(*slot);
                }
                break;
            }
            was_letter = is_lower(ch) || is_upper(ch);
        }
    }
    for (slot, &orig_ch) in wide.iter_mut().zip(orig.iter()) {
        if is_lower(orig_ch) {
            *slot = to_lower(*slot);
        } else if is_upper(orig_ch) {
            *slot = to_upper(*slot);
        }
    }
}

export!(reovim_ins_compl_infercase_gettext,(text:*const u8,character_count:i32,original_count:i32,minimum:i32,to_free:*mut *mut u8)->*mut u8,{
    let char_count = character_count.max(0) as usize;
    let orig_count = original_count.max(0) as usize;
    let _ = minimum;
    let mut wide = Vec::with_capacity(char_count);
    let mut source = text.cast_mut();
    for _ in 0..char_count {
        wide.push(crate::utf8::reovim_utf_ptr2char(source));
        source = source.add(advance_cluster(core::ffi::CStr::from_ptr(source.cast()).to_bytes()));
    }
    let mut orig = Vec::with_capacity(orig_count);
    let orig_data = (*host::original()).data;
    if !orig_data.is_null() {
        let mut orig_src = orig_data;
        for _ in 0..orig_count {
            orig.push(crate::utf8::reovim_utf_ptr2char(orig_src));
            orig_src = orig_src.add(advance_cluster(core::ffi::CStr::from_ptr(orig_src.cast()).to_bytes()));
        }
    }
    apply_infercase(
        &mut wide,
        &orig,
        |c| host::is_lower(c),
        |c| host::is_upper(c),
        |c| crate::value::mbyte::reovim_mb_tolower(c),
        |c| crate::value::mbyte::reovim_mb_toupper(c),
    );
    let encoded = encode_wide_chars_into_vec(&wide, |ch, scratch| {
        crate::unicode::reovim_utf_char2bytes(ch, scratch.as_mut_ptr()) as usize
    });
    if encoded.len() < host::io_capacity() as usize {
        let io_buf = host::io_buffer();
        ptr::copy_nonoverlapping(encoded.as_ptr(), io_buf, encoded.len());
        *io_buf.add(encoded.len()) = 0;
        io_buf
    } else {
        let buf = alloc_cstr(&encoded);
        *to_free = buf;
        buf
    }
});
export_c!(reovim_ins_compl_add_infercase,(text:*mut u8,length:i32,ignore_case:bool,filename:*mut u8,direction:i32,continuation:bool,score:i32)->i32,{
    let mut text = text;
    let mut add_len = length;
    let mut to_free = ptr::null_mut();
    if *host::ignore_case() != 0
        && *(*host::current_buffer())
            .cast::<u8>()
            .add(host::buffer_infer_case_offset())
            .cast::<i32>()
            != 0
        && length > 0
    {
        let text_bytes = core::slice::from_raw_parts(text, length as usize);
        let orig = *host::original();
        let orig_bytes = if orig.data.is_null() || orig.size == 0 {
            &[][..]
        } else {
            core::slice::from_raw_parts(orig.data, orig.size)
        };
        let step = advance_cluster;
        let count = count_clusters(text_bytes, step);
        let original_count = count_clusters(orig_bytes, step);
        text = reovim_ins_compl_infercase_gettext(
            text,
            count,
            original_count,
            count.min(original_count),
            &mut to_free,
        );
        add_len = -1;
    }
    let flags = infercase_add_flags(continuation, ignore_case);
    let result = reovim_ins_compl_add(
        text,
        add_len,
        filename,
        ptr::null(),
        false,
        ptr::null_mut(),
        direction,
        flags,
        false,
        ptr::null(),
        score,
    );
    crate::allocation::xfree(to_free.cast());
    result
});
export!(reovim_ins_compl_add_matches,(count:i32,matches:*mut *mut u8,ignore_case:i32)->(),{
    let mut direction= compl_state(|s| s.direction.get());
    for index in 0..count.max(0) as usize {
        let result=reovim_ins_compl_add(*matches.add(index),-1,ptr::null_mut(),ptr::null(),false,ptr::null_mut(),direction,32 | if ignore_case!=0 {16} else {0},false,ptr::null(),i32::MIN);
        if result==0 {break;}
        if result==1 {direction=1;}
    }
    if count>0 && !matches.is_null() {
        for index in (0..count as usize).rev() {crate::allocation::xfree((*matches.add(index)).cast());}
        crate::allocation::xfree(matches.cast());
    }
});
pub fn reovim_cpt_sources_clear() {
    compl_state(CompleteRuntimeState::clear_sources);
}
export!(safe reovim_setup_cpt_sources,()->(),{
    reovim_cpt_sources_clear();let count=reovim_get_cpt_sources_count();if count==0 {return;}
    let mut sources = vec![Source::default(); count as usize];
    let mut source= *(*host::current_buffer()).cast::<u8>().add(host::complete_option_offset()).cast::<*mut u8>();
    let mut index=0;
    while *source!=0 {
        while matches!(*source,44|32) {source=source.add(1);}
        if *source!=0 {
            sources[index].flag = *source as i8;
            let mut text=[0u8;512];
            let length=crate::options::reovim_copy_option_part(&mut source,text.as_mut_ptr(),512,c",".as_ptr().cast_mut().cast());
            if length > 0
                && let Some(max_matches) = parse_cpt_max_matches(&text[..length])
            {
                sources[index].maximum_matches = max_matches;
            }
            index+=1;
        }
    }
    compl_state(|s| s.init_sources(sources));
});
export!(reovim_get_callback_if_cpt_func,(text:*mut u8,index:i32)->*mut Callback,{
    let bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
    match classify_cpt_callback_kind(bytes) {
        CptCallbackKind::Omni => local_callback(reovim_state::typed_refs::BufferRef::from_raw_unchecked(*host::current_buffer()), 1),
        CptCallbackKind::BufferCallback => {
            let callbacks = *(*host::current_buffer())
                .cast::<u8>()
                .add(host::buffer_callbacks_offset())
                .cast::<*mut Callback>();
            let callback = callbacks.add(index as usize);
            if (*callback).kind != 0 {
                callback
            } else {
                ptr::null_mut()
            }
        }
        CptCallbackKind::CompleteFunc => local_callback(reovim_state::typed_refs::BufferRef::from_raw_unchecked(*host::current_buffer()), 0),
        CptCallbackKind::None => ptr::null_mut(),
    }
});
export!(safe reovim_prepare_cpt_compl_funcs,()->(),{
    let original= *(*host::current_buffer()).cast::<u8>().add(host::complete_option_offset()).cast::<*mut u8>();
    let mut text_buf = strip_caret_numbers_nul(core::ffi::CStr::from_ptr(original.cast()).to_bytes());
    let mut source=text_buf.as_mut_ptr();let mut index=0;
    while *source!=0 {
        while matches!(*source,44|32) {source=source.add(1);}
        if *source==0 {break;}
        let callback=reovim_get_callback_if_cpt_func(source,index);
        if !callback.is_null() {
            let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();
            let mut start=0;
            let result=reovim_get_userdefined_compl_info((*cursor).col,callback,&mut start);
            if result==0 {
                if start== -3 {compl_state(|s| s.with_source_mut(index as usize, |src| src.refresh_always = false));} else {start= -2;}
            } else {
                // User completion may replace the current window.
                let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();
                if start<0 || start>(*cursor).col {start=(*cursor).col;}
            }
            compl_state(|s| s.with_source_mut(index as usize, |src| src.start_column = start));
        } else {compl_state(|s| s.with_source_mut(index as usize, |src| src.start_column = -3));}
        crate::options::reovim_copy_option_part(&mut source,host::io_buffer(),host::io_capacity() as usize,c",".as_ptr().cast_mut().cast());index+=1;
    }
});
export!(safe reovim_ins_compl_use_match,(key:i32)->bool,{
    if host::navigation_keys().contains(&key) {return false;}
    if host::deferred_keys().contains(&key) {*host::popup_wants_active() && *host::popup_wants_insert()} else {true}
});

export!(safe reovim_ins_compl_clear,()->(),{
    compl_state(|s| s.continuation.set(0));compl_state(|s| s.started.set(false));compl_state(|s| {s.matches.set(0);s.selected.set(-1);});compl_state(|s| s.insertion_end.set(0));
    compl_state(|s| {
        s.curr_win.set(ptr::null_mut());
        s.curr_buf.set(ptr::null_mut());
    });
    compl_state(|s| clear_cell_api_string(&s.pattern));clear_string(&mut *host::leader());*host::extra_submode()=ptr::null_mut();
    clear_extmarks();clear_string(&mut *host::original());
    compl_state(|s| {s.enter_selects.set(false);s.nonkeyword.set(false);});reovim_cpt_sources_clear();compl_state(|s| s.autocomplete.set(false));compl_state(|s| s.best_count.set(0));
    host::completed_item(&mut *crate::value::reovim_tv_dict_alloc_lock(2));
});
export!(safe reovim_ins_compl_restart,()->(),{
    crate::input::state::update_screen();reovim_ins_compl_free();
    compl_state(|s| s.started.set(false));compl_state(|s| s.continuation.set(0));compl_state(|s| {s.matches.set(0);s.continuation_mode.set(0);});
    reovim_cpt_sources_clear();compl_state(|s| s.autocomplete.set(false));compl_state(|s| s.nonkeyword.set(false));compl_state(|s| s.best_count.set(0));
});
fn preinsert_longest() -> bool {
    compl_state(|s| s.autocomplete.get())
        && completion_flags()
            & (host::longest_flag() | host::preinsert() | retired::host_retired::fuzzy())
            == host::longest_flag()
}
fn preinsert_effect() -> bool {
    if !reovim_ins_compl_has_preinsert() && !preinsert_longest() {
        return false;
    }
    // SAFETY: Current window cursor pointer is live on the main editor thread.
    unsafe {
        let cursor = (*crate::input::buffer::buffer_hf::current_window())
            .cast::<u8>()
            .add(crate::input::buffer::WINDOW_CURSOR)
            .cast::<crate::value::mbyte::Position>();
        (*cursor).col < compl_state(|s| s.insertion_end.get())
    }
}
export!(safe reovim_ins_compl_addleader,(character:i32)->(),{
    if preinsert_effect() {reovim_ins_compl_delete(false);}
    if crate::input::edit::arrow::reovim_stop_arrow()==0 {return;}
    let mut bytes=[0u8;7];let length=crate::unicode::reovim_utf_char2bytes(character,bytes.as_mut_ptr());
    if length>1 {bytes[length as usize]=0;crate::storage::change::reovim_change_insert_character_bytes(bytes.as_mut_ptr(),length as usize);} else {crate::storage::change::reovim_change_insert_character(character);}
    if compl_state(|s| s.was_interrupted.get() || (matches!(compl_state(|s| s.mode.get()), 12 | 13) && s.refresh_always.get())) {reovim_ins_compl_restart();}
    clear_string(&mut *host::leader());
    let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();
    let length=((*cursor).col-compl_state(|s| s.column.get())) as usize;let line=host::current_line();
    *host::leader()=alloc_api_string(core::slice::from_raw_parts(line.add(compl_state(|s| s.column.get()) as usize),length));reovim_ins_compl_new_leader();
});
export!(safe reovim_ins_compl_col_range_attr,(line:i32,column:i32)->i32,{
    let has_preinsert=reovim_ins_compl_has_preinsert() || preinsert_longest();
    if fuzzy() || (!compl_state(|s| s.highlight_longest.get()) && preinsert_longest()) {return -1;}
    let name=if has_preinsert {c"PreInsert"} else {c"ComplMatchIns"};let attribute=host::highlight(name.as_ptr().cast());
    if attribute==0 {return -1;}
    let leader=if !(*host::leader()).data.is_null() {host::leader()} else {host::original()};let start= compl_state(|s| s.column.get())+(*leader).size as i32;
    let shown= compl_shown_match();let text=core::ffi::CStr::from_ptr((*shown).text.data.cast()).to_bytes();
    if !text.contains(&10) {return if column>=start && column<compl_state(|s| s.insertion_end.get()) {attribute} else {-1};}
    let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();
    if (line== compl_state(|s| s.completion_line.get()) && column>=start && column<host::maximum_column()) || (line>compl_state(|s| s.completion_line.get()) && line<(*cursor).line) || (line==(*cursor).line && column<= compl_state(|s| s.insertion_end.get())) {attribute} else {-1}
});
export!(reovim_do_autocmd_completedone,(key:i32,mode:i32,word:*mut u8)->(),{
    use crate::value::expression::evaluator::parser::{reovim_get_v_event,reovim_restore_v_event};
    let mut saved = crate::input::empty_saved_event();
    let event=reovim_get_v_event(&mut saved);
    let mode=mode & !256;let name= *host::mode_names().add(mode as usize);
    let word_text=if word.is_null() {c"".as_ptr().cast()} else {word};let mode_text=if name.is_null() {c"".as_ptr().cast()} else {name};
    crate::value::reovim_tv_dict_add_str_len(event,c"complete_word".as_ptr().cast(),13,word_text,-1);
    crate::value::reovim_tv_dict_add_str_len(event,c"complete_type".as_ptr().cast(),13,mode_text,-1);
    let reason=if key==25 || !word.is_null() {c"accept"} else if key==5 {c"cancel"} else {c"discard"};
    crate::value::reovim_tv_dict_add_str_len(event,c"reason".as_ptr().cast(),6,reason.as_ptr().cast(),-1);
    crate::value::reovim_tv_dict_set_keys_readonly(event);host::completion_event(false);reovim_restore_v_event(event,&mut saved);
});
export!(safe reovim_trigger_complete_changed_event,(current:i32)->(),{
    use crate::value::expression::evaluator::parser::{reovim_get_v_event,reovim_restore_v_event};
    let Some(_guard) = CompletionEventGuard::try_enter() else {return;};
    let item=if current<0 {crate::value::reovim_tv_dict_alloc()} else {reovim_ins_compl_dict_alloc(compl_curr_match())};
    let mut saved = crate::input::empty_saved_event();
    let event=reovim_get_v_event(&mut saved);
    crate::value::reovim_tv_dict_add_dict(event,c"completed_item".as_ptr().cast(),14,item);
    host::popup_event_info(event);crate::value::reovim_tv_dict_set_keys_readonly(event);
    *host::text_lock()+=1;host::completion_event(true);*host::text_lock()-=1;
    reovim_restore_v_event(event,&mut saved);
});

use crate::cursor::load as field;
export!(reovim_ins_compl_next_buf,(buffer:*mut c_void,flag:i32)->*mut c_void,{
    let mut buffer=buffer;
    if flag==b'w' as i32 {
        if buffer== *host::current_buffer() || !host::window_valid(reovim_state::typed_refs::WindowRef::from_raw(compl_state(|s| s.scan_window.get()))) {compl_state(|s| s.scan_window.set(*crate::input::buffer::buffer_hf::current_window()));}
        assert!(!compl_state(|s| s.scan_window.get()).is_null());
        loop {
            let next=field::<*mut c_void>(compl_state(|s| s.scan_window.get()),host::window_scan_offsets()[0]);compl_state(|s| s.scan_window.set(if next.is_null() {*host::first_window()} else {next}));
            let scanned=field::<bool>(field::<*mut c_void>(compl_state(|s| s.scan_window.get()),host::window_scan_offsets()[1]),host::buffer_scan_offsets()[1]);
            if compl_state(|s| s.scan_window.get())== *crate::input::buffer::buffer_hf::current_window() || (!scanned && field::<bool>(compl_state(|s| s.scan_window.get()),host::window_scan_offsets()[2])) {break;}
        }
        buffer=field(compl_state(|s| s.scan_window.get()),host::window_scan_offsets()[1]);
    } else {
        loop {
            let next=field::<*mut c_void>(buffer,host::buffer_scan_offsets()[0]);buffer=if next.is_null() {*host::first_buffer()} else {next};
            if buffer== *host::current_buffer() {break;}
            let listed=field::<i32>(buffer,host::buffer_scan_offsets()[2])!=0;
            let skip=if flag==b'U' as i32 {listed} else {!listed || field::<*mut c_void>(buffer,host::buffer_scan_offsets()[3]).is_null()!=(flag==b'u' as i32)};
            if !skip && !field::<bool>(buffer,host::buffer_scan_offsets()[1]) {break;}
        }
    }
    buffer
});
export!(safe reovim_get_next_bufname_token,()->(),{
    let mut buffer= *host::first_buffer();
    while !buffer.is_null() {
        let name=field::<*mut u8>(buffer,host::buffer_scan_offsets()[4]);
        if field::<i32>(buffer,host::buffer_scan_offsets()[2])!=0 && !name.is_null() {
            let tail=host::path_tail(core::ffi::CStr::from_ptr(name.cast()));
            let tail_bytes=core::ffi::CStr::from_ptr(tail.cast()).to_bytes();
            let orig_bytes=core::ffi::CStr::from_ptr((*host::original()).data.cast()).to_bytes();
            if prefix_eq_n(tail_bytes,orig_bytes,(*host::original()).size) {
                reovim_ins_compl_add(tail,crate::garray::string_len(tail) as i32,ptr::null_mut(),ptr::null(),false,ptr::null_mut(),0,if *host::ignore_case()!=0 {16} else {0},false,ptr::null(),i32::MIN);
            }
        }
        buffer=field(buffer,host::buffer_scan_offsets()[0]);
    }
});
export!(reovim_ins_compl_expand_multiple,(text:*mut u8)->(),{
    let indent = host::indentation();
    let bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
    for (idx, chunk) in bytes.split(|&b| b == b'\n').enumerate() {
        if idx > 0 {
            crate::storage::change::open::reovim_change_open_line(
                1,
                host::open_line_flags(),
                indent,
                ptr::null_mut(),
            );
        }
        if !chunk.is_empty() {
            crate::storage::change::reovim_change_insert_character_bytes(
                chunk.as_ptr().cast_mut(),
                chunk.len(),
            );
        }
    }
    let cursor = (*crate::input::buffer::buffer_hf::current_window())
        .cast::<u8>()
        .add(crate::input::buffer::WINDOW_CURSOR)
        .cast::<crate::value::mbyte::Position>();
    compl_state(|s| s.insertion_end.set((*cursor).col));
});
export!(reovim_ins_compl_insert_bytes,(text:*mut u8,length:i32)->(),{
    let length=if length== -1 {crate::garray::string_len(text) as i32} else {length};assert!(length>=0);
    crate::storage::change::reovim_change_insert_bytes(text,length as usize);
    let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();compl_state(|s| s.insertion_end.set((*cursor).col));
});
export!(reovim_get_wholeline_compl_info,(line:*mut u8,column:i32)->i32,{
    let line_bytes = core::ffi::CStr::from_ptr(line.cast()).to_bytes();
    let white = leading_indent_len(line_bytes);
    compl_state(|s| s.column.set(white as i32));
    compl_state(|s| s.length.set((column - compl_state(|s| s.column.get())).max(0)));
    if *host::ignore_case() != 0 {
        let folded = host::fold_case(line.add(white), compl_state(|s| s.length.get()), ptr::null_mut(), 0);
        set_compl_pattern(ApiString {
            data: folded,
            size: if folded.is_null() {
                0
            } else {
                crate::garray::string_len(folded)
            },
        });
    } else {
        set_compl_pattern(ApiString {
            data: alloc_cstr(core::slice::from_raw_parts(
                line.add(white),
                compl_state(|s| s.length.get()) as usize,
            )),
            size: compl_state(|s| s.length.get()) as usize,
        });
    }
    1
});
export!(safe reovim_get_spell_compl_info,(start:i32,column:i32)->i32,{
    let bad_len = compl_state(|s| s.spell_bad_len.get());
    if bad_len>0 {assert!(bad_len<=i32::MAX as usize);compl_state(|s| s.column.set(column-bad_len as i32));}
    else {compl_state(|s| s.column.set(host::spell_start(start)));}
    if compl_state(|s| s.column.get())>=start {compl_state(|s| s.length.set(0));compl_state(|s| s.column.set(column));}
    else {host::spell_capital(compl_state(|s| s.column.get()));compl_state(|s| s.length.set(column-compl_state(|s| s.column.get())));}
    let line=host::current_line();set_compl_pattern(alloc_api_string(core::slice::from_raw_parts(line.add(compl_state(|s| s.column.get()) as usize),compl_state(|s| s.length.get()) as usize)));1
});
export!(safe reovim_set_compl_globals,(start:i32,column:i32,source_completion:bool)->(),{
    if source_completion {
        compl_state(|s| clear_cell_api_string(&s.source_pattern));
        if start<compl_state(|s| s.column.get()) {let mut pat=compl_source_pattern();reovim_prepend_startcol_text(&mut pat,host::original(),start);set_compl_source_pattern(pat);return;}
        let mut pat = *host::original();
        if !(*host::original()).data.is_null() {pat.data=alloc_cstr(core::slice::from_raw_parts((*host::original()).data,(*host::original()).size));}
        set_compl_source_pattern(pat);
    } else {
        let start=if start<0 || start>column {column} else {start};let line=host::current_line();let length=column-start;
        set_compl_pattern(alloc_api_string(core::slice::from_raw_parts(line.add(start as usize),length as usize)));compl_state(|s| s.column.set(start));compl_state(|s| s.length.set(length));
    }
});
export!(safe reovim_show_pum,(previous_row:i32,previous_left:i32)->(),{
    let disabled= *host::redraw_disabled();*host::redraw_disabled()=0;host::set_cursor();
    let window= *crate::input::buffer::buffer_hf::current_window();
    if previous_row!=field::<i32>(window,host::window_scan_offsets()[3]) || previous_left!=field::<i32>(window,host::window_scan_offsets()[4]) {reovim_ins_compl_del_pum();}
    reovim_ins_compl_show_pum();host::set_cursor();*host::redraw_disabled()=disabled;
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
export!(reovim_cp_compare_fuzzy,(left:*const c_void,right:*const c_void)->i32,{compare_fuzzy(left,right)});
export!(reovim_cp_compare_nearest,(left:*const c_void,right:*const c_void)->i32,{compare_nearest(left,right)});
export!(safe reovim_sort_compl_match_list,(compare:Compare)->(),{
    let first= compl_first_match();if first.is_null() || (*first).next==first {return;}
    let last=(*first).previous;reovim_ins_compl_make_linear();
    let forward = compl_state(|s| s.shown_direction.get()) == 1;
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
            set_compl_first_match(buf[0].entry);
            (*last).previous = buf[buf.len() - 1].entry;
        }
        true
    });
    if !used_vec_sort {
        if forward {
            (*(*first).next).previous=ptr::null_mut();(*first).next=host::merge_list((*first).next.as_mut(),compare);(*(*first).next).previous=first;
        } else {
            (*(*last).previous).next=ptr::null_mut();set_compl_first_match(host::merge_list(first.as_mut(),compare));
            let mut tail= compl_first_match();while !(*tail).next.is_null() {tail=(*tail).next;}(*tail).next=last;(*last).previous=tail;
        }
    }
    reovim_ins_compl_make_cyclic();
    compl_index_invalidate_fuzzy();
});
export!(safe reovim_ins_compl_del_pum,()->(),{
    if !compl_state(CompleteRuntimeState::has_popup_array) {return;}
    host::undisplay(false);
    compl_state(|s| s.popup_active.set(false));
});
export!(safe reovim_pum_wanted,()->bool,{completion_flags() & (host::popup_flags()[3]|host::menu_one())!=0 || compl_state(|s| s.autocomplete.get())});
pub fn reovim_ins_compl_need_restart() -> bool {
    compl_state(|s| s.was_interrupted.get()) || reovim_ins_compl_refresh_always()
}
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
export!(safe reovim_ins_compl_build_pum,()->i32,{
    compl_state(|s| s.popup_count.set(0));if reovim_ins_compl_need_restart() {clear_string(&mut *host::leader());}
    let leader_text=if (*host::leader()).data.is_null() {None} else {Some(core::slice::from_raw_parts((*host::leader()).data,(*host::leader()).size))};
    let ignore_case=leader_text.is_some() && host::case_insensitive(core::ffi::CStr::from_ptr((*host::leader()).data.cast()))!=0;
    let (mode,flags)=(compl_state(|s| s.mode.get()),completion_flags());
    let narrow= !fuzzy() && LAST_PUM_FILTER.with_borrow(|last| last.as_ref().is_some_and(|last| last.mode==mode && last.flags==flags && (last.ignore_case || !ignore_case) && leader_text.is_some_and(|text| text.starts_with(&last.leader))));
    let mut truncated=false;
    let no_select=completion_flags() & host::popup_flags()[0]!=0 || (compl_state(|s| s.autocomplete.get()) && !reovim_ins_compl_has_preinsert());
    let mut head: *mut Match=ptr::null_mut();let mut tail: *mut Match=ptr::null_mut();
    let forward= compl_state(|s| s.shown_direction.get())==1;let source_completion= compl_state(CompleteRuntimeState::has_sources);
    let mut shown_ok=(*compl_shown_match()).flags & 1!=0;
    if strings_equal(
        (!(*host::leader()).data.is_null()).then(|| core::ffi::CStr::from_ptr((*host::leader()).data.cast())),
        (!(*host::original()).data.is_null()).then(|| core::ffi::CStr::from_ptr((*host::original()).data.cast())),
    ) && !shown_ok {set_compl_shown_match(if no_select {compl_first_match()} else {(*compl_first_match()).next});}
    let mut found_shown=false;let mut shown: *mut Match=ptr::null_mut();let mut index=0;let mut current= -1;
    let mut counts = if source_completion {
        vec![0i32; compl_state(|s| s.source_count.get()).max(0) as usize]
    } else {
        Vec::new()
    };
    reovim_get_leader_for_startcol(ptr::null_mut(),true);
    let mut entry= compl_first_match();
    loop {
        let was_shown=(*entry).in_array;(*entry).in_array=false;let leader=reovim_get_leader_for_startcol(entry,true);
        if compl_state(|s| s.mode.get())==0 && *host::infer_case()==0 && !(*leader).data.is_null() && host::case_insensitive(core::ffi::CStr::from_ptr((*leader).data.cast()))==0 && !fuzzy() {(*entry).flags &= !16;}
        if (*entry).flags & 1==0 && ((*leader).data.is_null() || ((!narrow || was_shown) && reovim_ins_compl_equal(entry,(*leader).data,(*leader).size)) || (fuzzy() && (*entry).score!=i32::MIN)) {
            let source=(*entry).source_index;let mut exceeded=false;
            if forward && source!= -1 && source_completion {
                counts[source as usize] += 1;
                let maximum = compl_state(|s| s.source_at(source as usize).map_or(0, |src| src.maximum_matches));
                exceeded=maximum>0 && counts[source as usize]>maximum;
                truncated|=exceeded;
            }
            if !exceeded {
                compl_state(|s| s.popup_count.set(s.popup_count.get() + 1));(*entry).in_array=true;
                if head.is_null() {head=entry;} else {(*tail).matched_next=entry;}tail=entry;
                if !shown_ok && !fuzzy() {
                    if entry== compl_shown_match() || found_shown {set_compl_shown_match(entry);found_shown=true;shown_ok=true;} else {shown=entry;}
                    current=index;
                } else if fuzzy() {
                    if index==0 {shown=entry;}
                    if !shown_ok && entry== compl_shown_match() {current=index;shown_ok=true;}
                }
                index+=1;
            }
        }
        if entry== compl_shown_match() && !fuzzy() {
            found_shown=true;if (*entry).flags & 1!=0 {shown_ok=true;}
            if !shown_ok && !shown.is_null() {set_compl_shown_match(shown);shown_ok=true;}
        }
        entry=(*entry).next;if entry.is_null() || entry== compl_first_match() {break;}
    }
    let filter=(!fuzzy() && !truncated).then(|| PumFilter{leader:leader_text.unwrap_or_default().to_vec(),mode,flags,ignore_case});
    LAST_PUM_FILTER.with_borrow_mut(|last| *last=filter);
    let popup_count = compl_state(|s| s.popup_count.get());
    if popup_count==0 {return -1;}
    if fuzzy() && !no_select && !shown_ok {set_compl_shown_match(shown);shown_ok=true;current=0;}
    compl_state(|s| {
        let mut items = s.popup_items.borrow_mut();
        items.clear();
        items.reserve(s.popup_count.get() as usize);
        entry = head;
        while !entry.is_null() {
            items.push(PopupItem {
                text: if !(*entry).display[0].is_null() {
                    (*entry).display[0]
                } else {
                    (*entry).text.data
                },
                kind: (*entry).display[1],
                extra: if !(*entry).display[2].is_null() {
                    (*entry).display[2]
                } else {
                    (*entry).filename
                },
                info: (*entry).display[3],
                source_index: (*entry).source_index,
                abbreviation_highlight: (*entry).abbreviation_highlight,
                kind_highlight: (*entry).kind_highlight,
            });
            let next = (*entry).matched_next;
            (*entry).matched_next = ptr::null_mut();
            entry = next;
        }
        s.popup_active.set(!items.is_empty());
    });
    if shown_ok {current} else {-1}
});
export!(safe reovim_ins_compl_show_pum,()->(),{
    if !reovim_pum_wanted() || !reovim_pum_enough_matches() {return;}
    crate::input::state::update_screen();
    let changed = !compl_state(CompleteRuntimeState::has_popup_array);
    let current = if changed {
        reovim_ins_compl_build_pum()
    } else {
        compl_state(|s| s.find_popup_match_index((*compl_shown_match()).text.data, (*compl_shown_match()).display[0]))
    };
    if !compl_state(CompleteRuntimeState::has_popup_array) {if compl_state(|s| s.started.get()) && host::has_changed_event() {reovim_trigger_complete_changed_event(current);}return;}
    reovim_base::editor_globals::set_dollar_vcol(-1);    let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();let column=(*cursor).col;(*cursor).col= compl_state(|s| s.column.get());compl_state(|s| s.selected.set(current));
    let popup_ptr = compl_state(|s| s.popup_items.borrow_mut().as_mut_ptr());
    let popup_count = compl_state(|s| s.popup_count.get()).max(0) as usize;
    let popup_slice = if popup_count == 0 || popup_ptr.is_null() {
        &[]
    } else {
        core::slice::from_raw_parts(popup_ptr, popup_count)
    };
    host::display_popup(popup_slice,current,changed,0);
    let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();(*cursor).col=column;
    if compl_state(|s| s.started.get()) && compl_curr_match()!= compl_shown_match() {set_compl_curr_match(compl_shown_match());}
    if host::has_changed_event() {reovim_trigger_complete_changed_event(current);}
});
export!(safe reovim_ins_compl_fuzzy_sort,()->(),{
    let flags=completion_flags();reovim_set_fuzzy_score();
    if flags & host::popup_flags()[1]==0 {
        reovim_sort_compl_match_list(compare_fuzzy);
        if flags & (host::popup_flags()[2]|host::popup_flags()[0])==host::popup_flags()[2] {
            let forward= compl_state(|s| s.shown_direction.get())==1;let none= compl_shown_match()==if forward {compl_first_match()} else {(*compl_first_match()).previous};
            if !none {set_compl_shown_match(if !compl_state(|s| s.autocomplete.get()) && forward {(*compl_first_match()).next} else {compl_first_match()});}
        }
    }
});

fn strings_equal(a: Option<&core::ffi::CStr>, b: Option<&core::ffi::CStr>) -> bool {
    a == b
}
use crate::value::cindent::cursor as completion_cursor;
fn leader_text() -> ApiString {
    // SAFETY: Native completion leader/original `ApiString` cells are live on the main thread.
    unsafe {
        if (*host::leader()).data.is_null() {
            *host::original()
        } else {
            *host::leader()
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

fn completion_length() -> i32 {
    // SAFETY: Active window cursor pointer is live on the main editor thread.
    unsafe { ((*completion_cursor()).col - compl_state(|s| s.column.get())).max(0) }
}
fn compl_line_matches(expected: &[u8]) -> bool {
    if preinsert_effect() {
        return false;
    }
    // SAFETY: Active window cursor and `curbuf` line are live on the main editor thread.
    unsafe {
        let cursor = completion_cursor();
        if (*cursor).line != compl_state(|s| s.completion_line.get()) {
            return false;
        }
        let start = compl_state(|s| s.column.get());
        let cur_col = (*cursor).col;
        if start < 0 || cur_col < start || (cur_col - start) as usize != expected.len() {
            return false;
        }
        if cur_col > host::line_length() {
            return false;
        }
        let line = host::current_line();
        if line.is_null() {
            return false;
        }
        if expected.is_empty() {
            return true;
        }
        core::slice::from_raw_parts(line.add(start as usize), expected.len()) == expected
    }
}
fn cpt_only_builtin_word_sources() -> bool {
    // SAFETY: `*host::current_buffer()` is a live buffer on the main thread.
    unsafe {
        let buf = *host::current_buffer();
        let buf_ref = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf);
        let source = *buf
            .cast::<u8>()
            .add(host::complete_option_offset())
            .cast::<*mut u8>();
        if source.is_null() {
            return false;
        }
        let b_tfu = host::buffer_tagfunc(buf_ref);
        let g_tfu = *crate::startup::globals_retired::p_tfu
            .get()
            .cast_const()
            .cast::<*const u8>();
        let has_tagfunc = (!b_tfu.is_null() && *b_tfu != 0) || (!g_tfu.is_null() && *g_tfu != 0);
        let b_tsrfu = host::buffer_thesaurusfunc(buf_ref);
        let g_tsrfu = *crate::startup::globals_retired::p_tsrfu
            .get()
            .cast_const()
            .cast::<*const u8>();
        let has_thesaurusfunc =
            (!b_tsrfu.is_null() && *b_tsrfu != 0) || (!g_tsrfu.is_null() && *g_tsrfu != 0);
        let cpt = core::ffi::CStr::from_ptr(source.cast()).to_bytes();
        cpt_only_builtin_word_sources_bytes(cpt, has_tagfunc, has_thesaurusfunc)
    }
}

fn compl_line_matches_at_word_end(expected: &[u8]) -> bool {
    if !compl_line_matches(expected) {
        return false;
    }
    // SAFETY: Active window cursor and `curbuf` line are live; `cur_col < line_len` is in-bounds.
    unsafe {
        let cur_col = (*completion_cursor()).col;
        let line_len = host::line_length();
        if cur_col >= line_len {
            return true;
        }
        let next_ptr = host::current_line().add(cur_col as usize);
        !crate::value::expression::text::reovim_vim_iswordp_buf(next_ptr, *host::current_buffer())
    }
}
pub fn reovim_ins_compl_refresh_always() -> bool {
    matches!(compl_state(|s| s.mode.get()), 12 | 13) && compl_state(|s| s.refresh_always.get())
}
export!(safe reovim_ins_compl_has_autocomplete,()->bool,{
    let local=field::<i32>(*host::current_buffer(),host::local_autocomplete_offset());if local>=0 {local!=0} else {*host::global_autocomplete()!=0}
});
export!(safe reovim_ins_compl_has_multiple,()->bool,{!crate::text_unicode::reovim_text_strchr((*compl_shown_match()).text.data,i32::from(b'\n')).is_null()});
export!(safe reovim_ins_compl_lnum_in_range,(line:i32)->bool,{reovim_ins_compl_has_multiple() && line>= compl_state(|s| s.completion_line.get()) && line<=(*completion_cursor()).line});
pub fn reovim_is_cpt_func_refresh_always() -> bool {
    compl_state(CompleteRuntimeState::any_source_refresh_always)
}
export!(reovim_find_word_start,(text:*mut u8)->*mut u8,{
    let bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
    let compose = crate::value::mbyte::retired::utf_composinglike;
    let offset = find_word_start_offset(
        bytes,
        host::word_class,
        |s| crate::grapheme::reovim_utfc_ptr2len(s.as_ptr(), compose) as usize,
    );
    text.add(offset)
});
export!(reovim_find_line_end,(text:*mut u8)->*mut u8,{
    let bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
    text.add(trim_trailing_crlf_len(bytes))
});
export!(reovim_get_user_highlight_attr,(name:*const u8)->i32,{if name.is_null() || *name==0 {-1} else {host::highlight(name)}});
export!(safe reovim_remove_old_matches,()->(),{
    let mut removed=false;let forward=(*compl_first_match()).source_index<0;let source= compl_state(|s| s.source_index.get());if source<0 {return;}
    compl_state(|s| s.direction.set(if forward {1} else {-1}));compl_state(|s| s.shown_direction.set(compl_state(|s| s.direction.get())));
    let mut current= compl_first_match();
    while !current.is_null() {
        if (*current).source_index==source {
            let old=current;if !removed && compl_shown_match()==current {removed=true;}current=(*current).next;
            if old== compl_first_match() {set_compl_first_match((*old).next);(*compl_first_match()).previous=ptr::null_mut();}
            else if (*old).next.is_null() {(*(*old).previous).next=ptr::null_mut();}
            else {(*(*old).previous).next=(*old).next;(*(*old).next).previous=(*old).previous;}
            reovim_ins_compl_item_free(old);
        } else {current=(*current).next;}
    }
    if removed {
        if forward {set_compl_shown_match(compl_first_match());} else {let mut last= compl_first_match();while !(*last).next.is_null() {last=(*last).next;}set_compl_shown_match(last);}
    }
    set_compl_curr_match(compl_first_match());current= compl_first_match();
    while !current.is_null() {
        if if forward {(*current).source_index<source} else {(*current).source_index>source} {set_compl_curr_match(if forward {current} else {(*current).next});current=(*current).next;} else {break;}
    }
    compl_index_rebuild(compl_first_match().as_mut());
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
export!(reovim_find_common_prefix,(prefix_length:*mut usize,current_buffer_only:bool)->*mut u8,{
    if !compl_state(CompleteRuntimeState::has_sources) {return ptr::null_mut();}
    let mut counts = vec![0i32; compl_state(|s| s.source_count.get()).max(0) as usize];
    reovim_get_leader_for_startcol(ptr::null_mut(),true);let mut entry= compl_first_match();let mut first: *mut u8=ptr::null_mut();let mut first_length=0i32;let mut length= -1i32;
    loop {
        let leader=reovim_get_leader_for_startcol(entry,true);
        if compl_state(|s| s.mode.get())==0 && *host::infer_case()==0 && !(*leader).data.is_null() && host::case_insensitive(core::ffi::CStr::from_ptr((*leader).data.cast()))==0 {(*entry).flags &= !16;}
        if (*entry).flags & 1==0 && ((*leader).data.is_null() || reovim_ins_compl_equal(entry,(*leader).data,(*leader).size)) {
            let source=(*entry).source_index;let mut exceeded=false;
            let src_info = (source != -1).then(|| compl_state(|s| s.source_at(source as usize))).flatten();
            if let Some(src) = src_info {counts[source as usize]+=1;let maximum=src.maximum_matches;exceeded=maximum>0 && counts[source as usize]>maximum;}
            if !exceeded && (!current_buffer_only || src_info.is_some_and(|src| src.flag==b'.' as i8)) {
                let original=leader_text();
                let orig_bytes=core::ffi::CStr::from_ptr(original.data.cast()).to_bytes();
                let entry_bytes_cmp=core::ffi::CStr::from_ptr((*entry).text.data.cast()).to_bytes();
                if first.is_null() && prefix_eq_n(orig_bytes,entry_bytes_cmp,original.size) {first=(*entry).text.data;first_length=crate::garray::string_len(first) as i32;length=first_length;}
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
        entry=(*entry).next;if entry.is_null() || entry== compl_first_match() {break;}
    }
    let leader=leader_text();
    if length>leader.size as i32 {
        if length==first_length {
            let p=host::current_line().add((*completion_cursor()).col as usize);
            if !matches!(*p,0|32|9) {
                let end=reovim_find_word_end(p);let text_length=end.offset_from(p) as i32;
                if text_length>0 && text_length<length-leader.size as i32 {
                    let tail_first=core::ffi::CStr::from_ptr(first.add((length-text_length) as usize).cast()).to_bytes();
                    let p_bytes=core::ffi::CStr::from_ptr(p.cast()).to_bytes();
                    if prefix_eq_n(tail_first,p_bytes,text_length as usize) {length-=text_length;}
                }
            }
        }
        *prefix_length=length as usize;first
    } else {ptr::null_mut()}
});
export!(safe reovim_ins_compl_delete,(new_leader:bool)->(),{
    let mut original_column=0i32;
    if new_leader {
        let orig_bytes = core::ffi::CStr::from_ptr((*host::original()).data.cast()).to_bytes();
        let leader_bytes = core::ffi::CStr::from_ptr(leader_text().data.cast()).to_bytes();
        original_column = common_utf8_prefix_len(orig_bytes, leader_bytes) as i32;
    }
    let mut column= compl_state(|s| s.column.get())+if compl_state(|s| s.continuation.get()) & 1!=0 {compl_state(|s| s.length.get())} else {original_column};
    if preinsert_effect() {column+=leader_text().size as i32;(*completion_cursor()).col= compl_state(|s| s.insertion_end.get());}
    let mut remaining=ApiString{data:ptr::null_mut(),size:0};
    if (*completion_cursor()).line>compl_state(|s| s.completion_line.get()) {
        let cursor=completion_cursor();let length=host::line_length();
        if (*cursor).col<length {
            let rem_len = (length - (*cursor).col) as usize;
            remaining = alloc_api_string(core::slice::from_raw_parts(host::current_line().add((*cursor).col as usize), rem_len));
        }
        while (*completion_cursor()).line>compl_state(|s| s.completion_line.get()) {
            let line=(*completion_cursor()).line;if crate::storage::memline::reovim_ml_delete_current(line, 0)==0 {crate::allocation::xfree(remaining.data.cast());return;}
            crate::storage::change::reovim_change_line_marks(line, 1, true);(*completion_cursor()).line-=1;
        }
        (*completion_cursor()).col=host::line_length();
    }
    if (*completion_cursor()).col>column {
        if crate::input::edit::arrow::reovim_stop_arrow()==0 {crate::allocation::xfree(remaining.data.cast());return;}
        crate::input::edit::lifecycle::reovim_backspace_until_column(column);compl_state(|s| s.insertion_end.set((*completion_cursor()).col));
    }
    if !remaining.data.is_null() {original_column=(*completion_cursor()).col;crate::storage::change::reovim_change_insert_string(remaining.data,remaining.size);(*completion_cursor()).col=original_column;crate::allocation::xfree(remaining.data.cast());}
    host::changed_line(*crate::input::buffer::buffer_hf::current_window());host::completed_item(&mut *crate::value::reovim_tv_dict_alloc_lock(2));
});
export!(safe reovim_ins_compl_insert,(move_cursor:bool,insert_prefix:bool)->(),{
    let length=completion_length();let preinsert=reovim_ins_compl_has_preinsert();let mut text=(*compl_shown_match()).text;let leader_length=leader_text().size;
    let multiple=reovim_ins_compl_has_multiple();
    if insert_prefix {
        let mut size=text.size;let mut prefix=reovim_find_common_prefix(&mut size,false);
        if prefix.is_null() {prefix=reovim_find_common_prefix(&mut size,true);}
        if !prefix.is_null() {text=ApiString{data:prefix,size};}
    } else {
        let index=(*compl_shown_match()).source_index;
        if index>=0 && compl_state(|s| s.column.get())>=0 && let Some(src) = compl_state(|s| s.source_at(index as usize)) {
            let start=src.start_column;
            if start>=0 && start<compl_state(|s| s.column.get()) {let skip=(compl_state(|s| s.column.get())-start) as usize;if skip<=text.size {text.size-=skip;text.data=text.data.add(skip);}}
        }
    }
    if length<(text.size as i32) {
        if multiple {reovim_ins_compl_expand_multiple(text.data.add(length as usize));}
        else {
            reovim_ins_compl_insert_bytes(text.data.add(length as usize),if insert_prefix {text.size as i32-length} else {-1});
            if (preinsert || insert_prefix) && move_cursor {(*completion_cursor()).col-=text.size.wrapping_sub(leader_length) as i32;}
        }
    }
    compl_state(|s| s.used_match.set(!((*compl_shown_match()).flags & 1!=0 || (preinsert && !insert_prefix))));
    let dictionary=reovim_ins_compl_dict_alloc(compl_shown_match());host::completed_item(&mut *dictionary);compl_state(|s| s.highlight_longest.set(insert_prefix && move_cursor));
});
export!(reovim_ins_compl_longest_insert,(prefix:*mut u8)->(),{
    reovim_ins_compl_delete(false);reovim_ins_compl_insert_bytes(prefix.add(completion_length() as usize),-1);crate::input::edit::redraw::reovim_ins_redraw(false);
});
export!(safe reovim_ins_compl_bs,()->i32,{
    if preinsert_effect() {reovim_ins_compl_delete(false);}
    let line=host::current_line();let mut p=line.add((*completion_cursor()).col as usize);
    if p>line {p=p.sub(1);p=p.sub(crate::value::mbyte::reovim_utf_head_off(line,p) as usize);}
    let offset=p.offset_from(line);let relative=offset as i32-compl_state(|s| s.column.get());
    if relative<0 || (relative==0 && compl_state(|s| s.mode.get())!=13) || compl_state(|s| s.mode.get())==16 || (!host::allow_backspace(b's' as i32) && relative-compl_state(|s| s.length.get())<0) {return host::backspace();}
    if (*completion_cursor()).col<= compl_state(|s| s.column.get())+compl_state(|s| s.length.get()) || reovim_ins_compl_need_restart() {reovim_ins_compl_restart();}
    let line=host::current_line();clear_string(&mut *host::leader());
    let size=(offset-compl_state(|s| s.column.get()) as isize) as usize;*host::leader()=alloc_api_string(core::slice::from_raw_parts(line.add(compl_state(|s| s.column.get()) as usize),size));
    if compl_state(|s| s.autocomplete.get()) && !compl_first_match().is_null() && !reovim_ins_compl_has_preinsert() {set_compl_shown_match(compl_first_match());}
    reovim_ins_compl_new_leader();if !compl_shown_match().is_null() {set_compl_curr_match(compl_shown_match());}0
});
export!(safe reovim_ins_compl_new_leader,()->(),{
    reovim_ins_compl_del_pum();
    let leader = *host::leader();
    if !leader.data.is_null() && compl_line_matches(core::slice::from_raw_parts(leader.data, leader.size)) {
        compl_state(|s| s.insertion_end.set((*completion_cursor()).col));
        host::completed_item(&mut *crate::value::reovim_tv_dict_alloc_lock(2));
    } else {
        reovim_ins_compl_delete(true);reovim_ins_compl_insert_bytes((*host::leader()).data.add(completion_length() as usize),-1);
    }
    compl_state(|s| s.used_match.set(false));
    if *host::autocomplete_delay()>0 {host::undisplay(true);crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(*crate::input::buffer::buffer_hf::current_window(), host::redraw_valid_kind());crate::input::state::update_screen();crate::input::buffer::host::flush_ui();}
    if compl_state(|s| s.started.get()) {
        reovim_ins_compl_set_original_text((*host::leader()).data,(*host::leader()).size);
        if reovim_is_cpt_func_refresh_always() {reovim_cpt_compl_refresh();}
        if fuzzy() {reovim_ins_compl_fuzzy_sort();}
    } else {
        compl_state(|s| {s.spell_bad_len.set(0);s.restarting.set(true);});
        if reovim_ins_compl_has_autocomplete() {compl_state(|s| s.autocomplete.set(true));compl_state(|s| s.get_longest.set(false));} else {compl_state(|s| s.autocomplete.set(false));}
        if reovim_ins_complete(14,true)==0 {compl_state(|s| s.continuation.set(0));}compl_state(|s| s.restarting.set(false));
    }
    compl_state(|s| s.enter_selects.set(!s.used_match.get() && s.selected.get()!= -1));reovim_ins_compl_show_pum();
    if !compl_state(CompleteRuntimeState::has_popup_array) {compl_state(|s| s.enter_selects.set(false));}
    else if reovim_ins_compl_has_preinsert() && (*host::leader()).size>0 {reovim_ins_compl_insert(true,false);}
    else if compl_state(|s| s.started.get()) && preinsert_longest() && (*host::leader()).size>0 && !preinsert_effect() {reovim_ins_compl_insert(true,true);}
    if reovim_ins_compl_refresh_always() {compl_state(|s| s.enter_selects.set(false));}
});

export!(reovim_fill_complete_info_dict,(dictionary:*mut Dict,entry:*mut Match,add_match:bool)->(),{
    for (key,text) in [(c"word",(*entry).text.data),(c"abbr",(*entry).display[0]),(c"menu",(*entry).display[2]),(c"kind",(*entry).display[1]),(c"info",(*entry).display[3])] {crate::value::reovim_tv_dict_add_str_len(dictionary,key.as_ptr().cast(),key.to_bytes().len(),text,-1);}
    if add_match {crate::value::reovim_tv_dict_add_bool(dictionary,c"match".as_ptr().cast(),5,i32::from((*entry).in_array));}
    if (*entry).user_data.kind==0 {crate::value::reovim_tv_dict_add_str_len(dictionary,c"user_data".as_ptr().cast(),9,c"".as_ptr().cast(),-1);}
    else {crate::value::reovim_tv_dict_add_tv(dictionary,c"user_data".as_ptr().cast(),9,ptr::addr_of!((*entry).user_data));}
});
export!(safe reovim_ins_compl_mode,()->*mut u8,{if matches!(compl_state(|s| s.mode.get()),1|2) || compl_state(|s| s.started.get()) {*host::mode_names().add((compl_state(|s| s.mode.get()) & !256) as usize)} else {c"".as_ptr().cast_mut().cast()}});
export!(reovim_get_complete_info,(what:*mut List,dictionary:*mut Dict)->(),{
    let mut flags=255 & !(32|16);
    if !what.is_null() {
        flags=0;let mut item=(*what).first;
        while !item.is_null() {
            let mut buffer=[0u8;64];let name=crate::input::value_string_buffer(ptr::addr_of!((*item).value),buffer.as_mut_ptr());
            flags |= match core::ffi::CStr::from_ptr(name.cast()).to_bytes() {b"mode"=>1,b"pum_visible"=>2,b"items"=>4,b"selected"=>8,b"completed"=>16,b"matches"=>32,b"preinserted_text"=>64,_=>0};item=(*item).next;
        }
    }
    let mut result=1;
    if flags & 1!=0 {result=crate::value::reovim_tv_dict_add_str_len(dictionary,c"mode".as_ptr().cast(),4,reovim_ins_compl_mode(),-1);}
    if result==1 && flags & 2!=0 {result=crate::value::reovim_tv_dict_add_nr(dictionary,c"pum_visible".as_ptr().cast(),11,i64::from(host::popup_visible()));}
    if result==1 && flags & 64!=0 {
        let line=host::current_line();let cursor=completion_cursor();let length= compl_state(|s| s.insertion_end.get())-(*cursor).col;
        let text=if length>0 {line.add((*cursor).col as usize)} else {c"".as_ptr().cast_mut().cast()};result=crate::value::reovim_tv_dict_add_str_len(dictionary,c"preinserted_text".as_ptr().cast(),16,text,length.max(0));
    }
    if result==1 && flags & (4|8|32|16)!=0 {
        let mut list=ptr::null_mut();let mut selected= -1;let items=flags & 4!=0;let matches=flags & 32!=0;let completed=flags & 16!=0;
        if items || matches {list=crate::value::reovim_tv_list_alloc(-3);let key=if matches && !items {c"matches"} else {c"items"};result=crate::value::reovim_tv_dict_add_list(dictionary,key.as_ptr().cast(),key.to_bytes().len(),list);}
        if result==1 && flags & 8!=0 && !compl_curr_match().is_null() && (*compl_curr_match()).number== -1 {reovim_ins_compl_update_sequence_numbers();}
        if result==1 && !compl_first_match().is_null() {
            let mut index=0;let mut entry= compl_first_match();
            loop {
                if (*entry).flags & 1==0 {
                    if items || (matches && (*entry).in_array) {let d=crate::value::reovim_tv_dict_alloc();crate::value::reovim_tv_list_append_dict(list,d);reovim_fill_complete_info_dict(d,entry,matches && items);}
                    if !compl_curr_match().is_null() && (*compl_curr_match()).number==(*entry).number {selected=index;}
                    if !matches || (*entry).in_array {index+=1;}
                }
                entry=(*entry).next;if entry.is_null() || entry== compl_first_match() {break;}
            }
        }
        if result==1 && flags & 8!=0 {
            result=crate::value::reovim_tv_dict_add_nr(dictionary,c"selected".as_ptr().cast(),8,selected as i64);
            let window=host::preview_window();if !window.is_null() {
                let handle=field::<i32>(window,crate::input::buffer::buffer_hf::window_mouse_offsets()[1]);let buffer=field::<*mut c_void>(window,host::window_scan_offsets()[1]);let number=field::<i32>(buffer,host::buffer_handle_offset());
                crate::value::reovim_tv_dict_add_nr(dictionary,c"preview_winid".as_ptr().cast(),13,handle as i64);crate::value::reovim_tv_dict_add_nr(dictionary,c"preview_bufnr".as_ptr().cast(),13,number as i64);
            }
        }
        if result==1 && selected!= -1 && completed {let d=crate::value::reovim_tv_dict_alloc();reovim_fill_complete_info_dict(d,compl_curr_match(),false);crate::value::reovim_tv_dict_add_dict(dictionary,c"completed".as_ptr().cast(),9,d);}
    }
});
export!(reovim_f_complete_info,(arguments:*mut Value,result:*mut Value,_function:super::HistoryFunctionData)->(),{
    crate::value::reovim_tv_dict_alloc_ret(result);let mut what=ptr::null_mut();
    if (*arguments).kind!=0 {if (*arguments).kind!=4 {crate::input::buffer::host::error(core::ffi::CStr::from_ptr(host::list_required().cast()));return;}what=(*arguments).data.list;}
    reovim_get_complete_info(what,(*result).data.dict);
});
export!(reovim_set_completion,(start:i32,list:*mut List)->(),{
    let flags=completion_flags();let longest=flags & host::longest_flag()!=0;let no_insert=flags & host::popup_flags()[2]!=0;let no_select=flags & host::popup_flags()[0]!=0;
    if compl_state(|s| s.mode.get())!=0 {reovim_ins_compl_prep(32);}reovim_ins_compl_clear();reovim_ins_compl_free();compl_state(|s| s.get_longest.set(longest));compl_state(|s| s.direction.set(1));
    let start=start.min((*completion_cursor()).col);compl_state(|s| s.column.set(start));compl_state(|s| s.completion_line.set((*completion_cursor()).line));compl_state(|s| s.length.set((*completion_cursor()).col-start));
    let size= compl_state(|s| s.length.get()) as usize;*host::original()=alloc_api_string(core::slice::from_raw_parts(host::current_line().add(start as usize),size));let text=(*host::original()).data;tail::reovim_save_orig_extmarks();
    let match_flags=1|32|if *host::ignore_case()!=0 {16} else {0};
    if reovim_ins_compl_add(text,size as i32,ptr::null_mut(),ptr::null(),false,ptr::null_mut(),0,match_flags,false,ptr::null(),i32::MIN)!=1 {return;}
    compl_state(|s| s.mode.set(16));reovim_ins_compl_add_list(list);compl_state(|s| {s.matches.set(reovim_ins_compl_make_cyclic());s.used_match.set(true);});compl_state(|s| s.started.set(true));compl_state(|s| s.continuation.set(0));
    let window= *crate::input::buffer::buffer_hf::current_window();let row=field::<i32>(window,host::window_scan_offsets()[3]);let left=field::<i32>(window,host::window_scan_offsets()[4]);
    set_compl_curr_match(compl_first_match());let none=no_select || longest;
    if no_insert || none {reovim_ins_complete(host::vertical_keys()[1],false);if none {reovim_ins_complete(host::vertical_keys()[0],false);}} else {reovim_ins_complete(14,false);}
    compl_state(|s| s.enter_selects.set(no_insert));if !compl_state(|s| s.completion_interrupted.get()) {reovim_show_pum(row,left);}
    super::state::reovim_may_trigger_modechanged();crate::input::buffer::host::flush_ui();
});
export!(reovim_f_complete,(arguments:*mut Value,_result:*mut Value,_function:super::HistoryFunctionData)->(),{
    if *crate::input::state::state_hf::mode() & 16==0 {crate::input::buffer::host::error(c"E785: complete() can only be used in Insert mode");return;}
    if !host::undo_allowed(*host::current_buffer()) {return;}
    if (*arguments.add(1)).kind!=4 {crate::input::buffer::host::error(core::ffi::CStr::from_ptr(host::invalid_argument().cast()));} else {let start=crate::input::value_number_checked(arguments,ptr::null_mut()) as i32;if start>0 {reovim_set_completion(start-1,(*arguments.add(1)).data.list);}}
});
export!(reovim_f_complete_check,(_arguments:*mut Value,result:*mut Value,_function:super::HistoryFunctionData)->(),{
    let previous= *host::redraw_disabled();*host::redraw_disabled()=0;reovim_ins_compl_check_keys(0,true);(*result).data.number=i64::from(compl_state(|s| s.completion_interrupted.get() || s.time_expired.get()));*host::redraw_disabled()=previous;
});

export!(reovim_thesaurus_add_words_in_line,(filename:*mut u8,buffer:*mut *mut u8,direction:i32,skip:*const u8)->i32,{
    let mut status=1;let mut text= *buffer;let compose=crate::value::mbyte::retired::utf_composinglike;
    while !*host::interrupted() {
        text=reovim_find_word_start(text);if matches!(*text,0|10) {break;}
        let start = text;
        let tail = core::ffi::CStr::from_ptr(start.cast()).to_bytes();
        let word_len = thesaurus_word_len(
            tail,
            |s| crate::grapheme::reovim_utfc_ptr2len(s.as_ptr(), compose) as usize,
            |b| host::word(i32::from(b)),
        );
        text = start.add(word_len);
        if start!=skip.cast_mut() {status=reovim_ins_compl_add_infercase(start,text.offset_from(start) as i32,*host::ignore_case()!=0,filename,direction,false,i32::MIN);if status==0 {break;}}
    }
    *buffer=text;status
});
export!(reovim_ins_compl_files,(count:i32,files:*mut *mut u8,thesaurus:bool,flags:i32,expression:*mut crate::regex::Match,buffer:*mut u8,direction:*mut i32)->(),{
    let leader=if fuzzy() {leader_text().data} else {ptr::null_mut()};let leader_length=if fuzzy() {leader_text().size as i32} else {0};
    for index in 0..count {
        if *host::interrupted() || compl_state(|s| s.completion_interrupted.get()) {break;}
        let filename= *files.add(index as usize);let file=host::open_dictionary(filename,c"r".as_ptr().cast());
        if flags!=2 && !host::suppress_scan() && !compl_state(|s| s.autocomplete.get()) {host::scan_message(if filename.is_null() { &[] } else { core::ffi::CStr::from_ptr(filename.cast()).to_bytes() });}
        if file.is_null() {continue;}
        while !*host::interrupted() && !compl_state(|s| s.completion_interrupted.get()) && !host::read_dictionary(buffer,host::dictionary_capacity(),file) {
            let mut text=buffer;
            if fuzzy() && leader_length>0 {
                let end=reovim_find_line_end(text);
                while text<end {
                    let mut score=0;let mut length=0;
                    if host::fuzzy_in_line(&mut text,leader,&mut length,ptr::null_mut(),&mut score) {
                        let next=if matches!(compl_state(|s| s.mode.get()),3|16) {reovim_find_line_end(text)} else {reovim_find_word_end(text)};
                        let added=reovim_ins_compl_add_infercase(text,next.offset_from(text) as i32,*host::ignore_case()!=0,filename,*direction,false,score);if added==0 {break;}
                        text=next;
                        if compl_state(|s| s.get_longest.get()) && compl_state(|s| s.mode.get())==0 && !(*compl_first_match()).next.is_null() && score==(*(*compl_first_match()).next).score {compl_state(|s| s.add_best_count(1));}
                    }
                }
            } else if !expression.is_null() {
                while crate::input::execute(&mut *expression,core::ffi::CStr::from_ptr(buffer.cast()),text.offset_from(buffer) as i32) {
                    text=(*expression).start[0];text=if matches!(compl_state(|s| s.mode.get()),3|16) {reovim_find_line_end(text)} else {reovim_find_word_end(text)};
                    let mut added=reovim_ins_compl_add_infercase((*expression).start[0],text.offset_from((*expression).start[0]) as i32,*host::ignore_case()!=0,filename,*direction,false,i32::MIN);
                    if thesaurus {text=buffer;added=reovim_thesaurus_add_words_in_line(filename,&mut text,*direction,(*expression).start[0]);}
                    if added==1 {*direction=1;} else if added==0 {break;}
                    if *text==10 || *host::interrupted() {break;}
                }
            }
            super::os::reovim_line_breakcheck();reovim_ins_compl_check_keys(50,false);
        }
        host::close_dictionary(file);
    }
});
export!(reovim_ins_compl_dictionaries,(start:*mut u8,pattern:*mut u8,flags:i32,thesaurus:bool)->(),{
    let mut dictionary=start;let mut direction= compl_state(|s| s.direction.get());
    if *dictionary==0 {if !thesaurus && field::<i32>(*crate::input::buffer::buffer_hf::current_window(),host::spell_offset())!=0 {dictionary=c"spell".as_ptr().cast_mut().cast();} else {return;}}
    let mut buffer = vec![0u8; host::dictionary_capacity() as usize];
    let old_case = *host::smart_case();
    if field::<i32>(*host::current_buffer(),host::buffer_infer_case_offset())!=0 {*host::smart_case()=0;}
    let mut expression=crate::regex::Match{prog:ptr::null_mut(),start:[ptr::null_mut();10],end:[ptr::null_mut();10],col:0,ic:false};
    let mut compiled=true;
    if matches!(compl_state(|s| s.mode.get()),3|16) {
        let escaped=host::escape(core::ffi::CStr::from_ptr(pattern.cast()),c"\\");
        let escaped_bytes = core::ffi::CStr::from_ptr(escaped.cast()).to_bytes();
        let mut dict_pat = build_whole_line_dict_pattern(escaped_bytes);
        expression.prog=crate::input::compile(dict_pat.as_mut_ptr(),1);
        crate::allocation::xfree(escaped.cast());
    } else {expression.prog=crate::input::compile(pattern,i32::from(crate::options::reovim_magic_isset()));compiled= !expression.prog.is_null();}
    if compiled {
        expression.ic=host::case_insensitive(core::ffi::CStr::from_ptr(pattern.cast()))!=0;
        while *dictionary!=0 && !*host::interrupted() && !compl_state(|s| s.completion_interrupted.get()) {
            let mut count=0;let mut files=ptr::null_mut();
            if flags==2 {count=1;files=&mut dictionary;} else {
                crate::options::reovim_copy_option_part(&mut dictionary,buffer.as_mut_ptr(),buffer.len(),c",".as_ptr().cast_mut().cast());
                if !thesaurus && core::ffi::CStr::from_ptr(buffer.as_ptr().cast()).to_bytes()==b"spell" {count= -1;}
                else if core::ffi::CStr::from_ptr(buffer.as_ptr().cast()).to_bytes().contains(&b'`') || host::expand_dictionary(core::ffi::CStr::from_ptr(buffer.as_ptr().cast()),&mut count,&mut files)!=1 {count=0;}
            }
            if count== -1 {let text=if *pattern==b'\\' && *pattern.add(1)==b'<' {pattern.add(2)} else {pattern};host::spell_dump(text,i32::from(expression.ic),&mut direction,0);}
            else if count>0 {reovim_ins_compl_files(count,files,thesaurus,flags,&mut expression,buffer.as_mut_ptr(),&mut direction);if flags!=2 {drop(host::WildMatches::from_raw(files,count));}}
            if flags!=0 {break;}
        }
    }
    *host::smart_case()=old_case;crate::regex::entry_vim_regfree(expression.prog);
});

export!(reovim_may_advance_cpt_index,(source:*const u8)->bool,{
    if compl_state(|s| s.source_index.get())== -1 {return false;}let mut p=source;while matches!(*p,32|44) {p=p.add(1);}*p!=0
});
export!(safe reovim_compl_source_start_timer,(index:i32)->(),{
    if compl_state(|s| s.autocomplete.get()) || *host::timeout_option()>0 {
        let now = host::clock();
        compl_state(|s| {
            s.with_source_mut(index as usize, |src| src.started = now);
            s.time_expired.set(false);
        });
    }
});
export!(safe reovim_advance_cpt_sources_index_safe,()->i32,{
    let idx = compl_state(|s| s.source_index.get());
    if idx >= 0 && idx < compl_state(|s| s.source_count.get()) - 1 {
        compl_state(|s| s.source_index.set(idx + 1));
        1
    } else {
        host::index_error(idx);
        0
    }
});
export!(safe reovim_check_elapsed_time,()->(),{
    let start = compl_state(|s| s.source_at(s.source_index.get() as usize).map_or(0, |src| src.started));
    let elapsed=host::clock().wrapping_sub(start)/1_000_000;
    compl_state(|s| s.record_elapsed_ms(elapsed));
});
export!(safe reovim_ins_compl_check_keys,(frequency:i32,in_function:bool)->(),{
    if !in_function && (crate::input::buffer::retired::with_getchar_state(|s| s.curscript >= 0) || reovim_base::editor_globals::ex_normal_busy()!=0) {return;}
    if !compl_state(|s| s.should_check_keys(frequency)) {return;}
    let mut character=super::buffer::reovim_vpeekc_any();
    if character!=0 && !*crate::input::buffer::buffer_hf::disable_available() {
        if reovim_vim_is_ctrl_x_key(character) && !matches!(character,24|18) {
            character=super::buffer::reovim_safe_vgetc();compl_state(|s| s.shown_direction.set(reovim_ins_compl_key2dir(character)));
            reovim_ins_compl_next(false,reovim_ins_compl_key2count(character),!host::vertical_keys().contains(&character));
        } else {
            character=super::buffer::reovim_safe_vgetc();
            if character!=crate::input::buffer::buffer_hf::ignored_keys()[0] {if character!=18 && *crate::input::buffer::buffer_hf::key_typed() {compl_state(|s| s.completion_interrupted.set(true));}super::buffer::reovim_vungetc(character);}
        }
    } else {
        let normal= compl_state(|s| s.mode.get())==0 && compl_state(|s| s.continuation.get()) & 32==0 && compl_state(CompleteRuntimeState::has_sources) && compl_state(|s| s.source_index.get())>=0;
        if normal && (compl_state(|s| s.autocomplete.get()) || *host::timeout_option()>0) {reovim_check_elapsed_time();}
    }
    if compl_state(|s| s.pending.get())!=0 && !*host::interrupted() && *host::global_flags() & (host::popup_flags()[2]|retired::host_retired::fuzzy())==0 && (!compl_state(|s| s.autocomplete.get()) || reovim_ins_compl_has_preinsert()) {
        let todo=(compl_state(|s| s.pending.get())).wrapping_abs();compl_state(|s| s.pending.set(0));reovim_ins_compl_next(false,todo,true);
    }
});
export!(reovim_ins_compl_continue_search,(line:*mut u8)->(),{
    compl_state(|s| s.continuation.set(s.continuation.get() & (!6)));
    if matches!(compl_state(|s| s.mode.get()),0|262|263) {
        let cursor=completion_cursor();
        if compl_state(|s| s.start_position.get().line)!=(*cursor).line {
            let mut p=line;while matches!(*p,32|9) {p=p.add(1);}compl_state(|s| s.column.set(p.offset_from(line) as i32));compl_state(|s| s.update_start_position(|p| p.col = compl_state(|s| s.column.get())));compl_state(|s| s.update_start_position(|p| p.line = (*cursor).line));compl_state(|s| s.continuation.set(s.continuation.get() & (!16)));
        } else {
            if compl_state(|s| s.continuation.get()) & 8 != 0 {
                compl_state(|s| s.or_continuation(16));
                let mut p = line.add(
                    (compl_state(|s| s.length.get()) + compl_state(|s| s.start_position.get().col))
                        as usize,
                );
                while matches!(*p, 32 | 9) {
                    p = p.add(1);
                }
                let new_col = p.offset_from(line) as i32;
                compl_state(|s| s.update_start_position(|pos| pos.col = new_col));
            }
            compl_state(|s| s.column.set(compl_state(|s| s.start_position.get().col)));
        }
        compl_state(|s| s.length.set((*cursor).col-compl_state(|s| s.column.get())));
        if compl_state(|s| s.length.get())>host::io_capacity()-75 {compl_state(|s| s.continuation.set(s.continuation.get() & (!16)));compl_state(|s| s.length.set(host::io_capacity()-75));compl_state(|s| s.column.set((*cursor).col-compl_state(|s| s.length.get())));}
        compl_state(|s| s.or_continuation(1|4));if compl_state(|s| s.length.get())<1 {compl_state(|s| s.continuation.set(s.continuation.get() & (32)));}
    } else if matches!(compl_state(|s| s.mode.get()),3|16|19) {compl_state(|s| s.continuation.set(1|4));} else {compl_state(|s| s.continuation.set(0));}
});
export!(reovim_expand_by_function,(kind:i32,base:*mut u8,callback:*mut Callback)->(),{
    let mut callback=callback;let original_mode= *crate::input::state::state_hf::mode();
    if callback.is_null() {let name=reovim_get_complete_funcname(kind);if *name==0 {return;}callback=reovim_get_insert_callback(kind);}
    let empty=c"".as_ptr().cast_mut().cast();
    let mut arguments=[Value{kind:1,lock:0,data:crate::value::Payload{number:0}},Value{kind:2,lock:0,data:crate::value::Payload{string:if base.is_null() {empty} else {base}}},Value{kind:0,lock:0,data:crate::value::Payload{number:0}}];
    let position= *completion_cursor();*host::text_lock()+=1;let mut result=Value{kind:0,lock:0,data:crate::value::Payload{number:0}};
    let mut list=ptr::null_mut();let mut dictionary=ptr::null_mut();
    if crate::value::expression::evaluator::reovim_callback_call(callback,2,arguments.as_mut_ptr(),&mut result) {
        match result.kind {4=>list=result.data.list,5=>dictionary=result.data.dict,_=>crate::value::typval_retired::entry_tv_clear(&mut result)}
    }
    *host::text_lock()-=1;*completion_cursor()=position;host::check_cursor(reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::input::buffer::buffer_hf::current_window()));host::validate_cursor(*crate::input::buffer::buffer_hf::current_window());
    let cursor= *completion_cursor();
    if cursor.line!=position.line || cursor.col!=position.col || cursor.extra!=position.extra {crate::input::buffer::host::error(core::ffi::CStr::from_ptr(host::deleted_completion_error().cast()));}
    else if !list.is_null() {reovim_ins_compl_add_list(list);} else if !dictionary.is_null() {reovim_ins_compl_add_dict(dictionary);}
    *crate::input::state::state_hf::mode().cast_mut()=original_mode;
    if !dictionary.is_null() {crate::value::reovim_tv_dict_unref(dictionary);}
    if !list.is_null() {crate::value::reovim_tv_list_unref(list);}
});
export!(reovim_get_cpt_func_completion_matches,(callback:*mut Callback)->(),{
    let index= compl_state(|s| s.source_index.get()) as usize;
    let Some(src) = compl_state(|s| s.source_at(index)) else { return; };
    let start=src.start_column;if matches!(start,-2|-3) {return;}
    reovim_set_compl_globals(start,(*completion_cursor()).col,true);
    if !src.refresh_always {reovim_ins_compl_insert_bytes(leader_text().data,-1);}
    reovim_expand_by_function(0,compl_source_pattern().data,callback);
    if compl_state(|s| s.source_at(index).is_some_and(|s| !s.refresh_always)) {reovim_ins_compl_delete(false);}
    let refresh = compl_state(|s| s.refresh_always.replace(false));
    compl_state(|s| s.with_source_mut(index, |s| s.refresh_always = refresh));
});
export!(safe reovim_cpt_compl_refresh,()->(),{
    reovim_ins_compl_make_linear();
    let original=field::<*mut u8>(*host::current_buffer(),host::complete_option_offset());
    let mut source_buf = strip_caret_numbers_nul(core::ffi::CStr::from_ptr(original.cast()).to_bytes());
    compl_state(|s| s.source_index.set(0));
    let mut p = source_buf.as_mut_ptr();
    while *p!=0 {
        while matches!(*p,32|44) {p=p.add(1);}
    if *p==0 {break;}
        let index= compl_state(|s| s.source_index.get()) as usize;
        if compl_state(|s| s.source_at(index).is_some_and(|src| src.refresh_always)) {
            let callback=reovim_get_callback_if_cpt_func(p,index as i32);
            if !callback.is_null() {
                reovim_remove_old_matches();let mut start=0;let result=reovim_get_userdefined_compl_info((*completion_cursor()).col,callback,&mut start);
                let (resolved_start, disable_refresh) =
                    resolve_cpt_refresh_start_col(result, start, (*completion_cursor()).col);
                compl_state(|s| s.with_source_mut(index, |src| {
                    if disable_refresh {
                        src.refresh_always = false;
                    }
                    src.start_column = resolved_start;
                }));
                if result==1 {reovim_compl_source_start_timer(index as i32);reovim_get_cpt_func_completion_matches(callback);}
            }
        }
        crate::options::reovim_copy_option_part(&mut p,host::io_buffer(),host::io_capacity() as usize,c",".as_ptr().cast_mut().cast());
        if reovim_may_advance_cpt_index(p) {reovim_advance_cpt_sources_index_safe();}
    }
    compl_state(|s| s.source_index.set(-1));compl_state(|s| s.matches.set(reovim_ins_compl_make_cyclic()));
});
export!(safe reovim_find_next_match_in_menu,()->*mut Match,{
    let forward= compl_state(|s| s.shown_direction.get())==1;let mut entry= compl_shown_match();
    loop {entry=if forward {(*entry).next} else {(*entry).previous};if (*entry).next.is_null() || (*entry).in_array || (*entry).flags & 1!=0 {break;}}entry
});
export!(reovim_find_next_completion_match,(allow_expansion:bool,todo:i32,advance:bool,matches:*mut i32)->i32,{
    let mut todo=todo;let mut found: *mut Match=ptr::null_mut();let no_select=completion_flags() & host::popup_flags()[0]!=0 || (compl_state(|s| s.autocomplete.get()) && !reovim_ins_compl_has_preinsert());
    loop {
        todo-=1;if todo<0 {break;}let mut found_end;
        if compl_state(|s| s.shown_direction.get())==1 && !(*compl_shown_match()).next.is_null() {
            set_compl_shown_match(if compl_state(CompleteRuntimeState::has_popup_array) {reovim_find_next_match_in_menu()} else {(*compl_shown_match()).next});found_end= !compl_first_match().is_null() && ((*compl_shown_match()).next== compl_first_match() || compl_shown_match()== compl_first_match());
        } else if compl_state(|s| s.shown_direction.get())== -1 && !(*compl_shown_match()).previous.is_null() {
            found_end= compl_shown_match()== compl_first_match();set_compl_shown_match(if compl_state(CompleteRuntimeState::has_popup_array) {reovim_find_next_match_in_menu()} else {(*compl_shown_match()).previous});found_end |= compl_shown_match()== compl_first_match();
        } else {
            if !allow_expansion {
                if advance {
                    compl_state(|s| {
                        let delta = if s.shown_direction.get() == -1 { -(todo + 1) } else { todo + 1 };
                        s.pending.set(s.pending.get() + delta);
                    });
                }
                return -1;
            }
            if !no_select && advance {
                compl_state(|s| {
                    let delta = if s.shown_direction.get() == -1 { -1 } else { 1 };
                    s.pending.set(s.pending.get() + delta);
                });
            }
            *matches = reovim_ins_compl_get_exp(compl_state(|s| s.start_position.get()));
            while compl_state(|s| s.pending.get() != 0 && s.direction.get() == s.shown_direction.get()) && advance {
                let pending = compl_state(|s| s.pending.get());
                if pending > 0 && !(*compl_shown_match()).next.is_null() {
                    set_compl_shown_match((*compl_shown_match()).next);
                    compl_state(|s| s.pending.set(pending - 1));
                } else if pending < 0 && !(*compl_shown_match()).previous.is_null() {
                    set_compl_shown_match((*compl_shown_match()).previous);
                    compl_state(|s| s.pending.set(pending + 1));
                } else {
                    break;
                }
            }
            found_end=false;
        }
        let leader=reovim_get_leader_for_startcol(compl_shown_match(),false);
        if (*compl_shown_match()).flags & 1==0 && !(*leader).data.is_null() && !reovim_ins_compl_equal(compl_shown_match(),(*leader).data,(*leader).size) && !(fuzzy() && (*compl_shown_match()).score!=i32::MIN) {todo+=1;} else {found= compl_shown_match();}
        if found_end {if !found.is_null() {set_compl_shown_match(found);break;}todo=1;}
    }1
});
export!(safe reovim_ins_compl_next,(allow_expansion:bool,count:i32,insert_match:bool)->i32,{
    let mut matches= -1;let started= compl_state(|s| s.started.get());let original_buffer= *host::current_buffer();let flags=completion_flags();
    let no_insert=flags & host::popup_flags()[2]!=0 || (compl_state(|s| s.autocomplete.get()) && !reovim_ins_compl_has_preinsert());let preinsert=reovim_ins_compl_has_preinsert();let delay= compl_state(|s| s.autocomplete.get()) && *host::autocomplete_delay()>0;
    if compl_shown_match().is_null() {return -1;}
    if !(*host::leader()).data.is_null() && (*compl_shown_match()).flags & 1==0 && !fuzzy() {reovim_ins_compl_update_shown_match();}
    let saved_col = (*completion_cursor()).col;
    let mut skipped_orig_delete = false;
    if allow_expansion && insert_match && compl_state(|s| !s.get_longest.get() || s.used_match.get()) {
        if no_insert
            && !started
            && !preinsert
            && !preinsert_longest()
            && compl_state(|s| s.mode.get()) == 0
            && cpt_only_builtin_word_sources()
            && !(*host::original()).data.is_null()
            && compl_line_matches_at_word_end(core::slice::from_raw_parts((*host::original()).data, (*host::original()).size))
        {
            (*completion_cursor()).col = compl_state(|s| s.column.get());
            compl_state(|s| s.insertion_end.set(compl_state(|s| s.column.get())));
            host::completed_item(&mut *crate::value::reovim_tv_dict_alloc_lock(2));
            skipped_orig_delete = true;
        } else {
            reovim_ins_compl_delete(false);
        }
    }
    let mut advance=count!=1 || !allow_expansion || !compl_state(|s| s.get_longest.get());if compl_state(|s| s.restarting.replace(false)) {advance=false;}
    let _skip_guard = if skipped_orig_delete {
        SKIP_CURSOR_ORIG_MATCH.store(true, Ordering::Relaxed);
        Some(SkipCursorOrigGuard)
    } else {
        None
    };
    let found_rc = reovim_find_next_completion_match(allow_expansion,count,advance,&mut matches);
    drop(_skip_guard);
    if found_rc == -1 {
        if skipped_orig_delete && *host::current_buffer() == original_buffer {
            (*completion_cursor()).col = saved_col;
            compl_state(|s| s.insertion_end.set(saved_col));
        }
        return -1;
    }
    if *host::current_buffer()!=original_buffer {return -1;}
    if skipped_orig_delete {
        (*completion_cursor()).col = saved_col;
        compl_state(|s| s.insertion_end.set(saved_col));
    }
    if !started && preinsert_longest() {reovim_ins_compl_insert(true,true);if delay {crate::input::state::update_screen();}}
    else if no_insert && !started && !preinsert {
        if skipped_orig_delete && !(*host::original()).data.is_null() && compl_line_matches(core::slice::from_raw_parts((*host::original()).data, (*host::original()).size)) {
            compl_state(|s| s.insertion_end.set((*completion_cursor()).col));
            compl_state(|s| s.used_match.set(false));
        } else {
            reovim_ins_compl_insert_bytes((*host::original()).data.add(completion_length() as usize),-1);compl_state(|s| s.used_match.set(false));tail::reovim_restore_orig_extmarks();
        }
    }
    else if insert_match {
        if compl_state(|s| !s.get_longest.get() || s.used_match.get()) {let prefix=preinsert_longest() && (*compl_shown_match()).flags & 1!=0;reovim_ins_compl_insert(preinsert || prefix,prefix);}
        else {reovim_ins_compl_insert_bytes((*host::leader()).data.add(completion_length() as usize),-1);}
        if strings_equal(
            (!(*compl_shown_match()).text.data.is_null()).then(|| core::ffi::CStr::from_ptr((*compl_shown_match()).text.data.cast())),
            (!(*host::original()).data.is_null()).then(|| core::ffi::CStr::from_ptr((*host::original()).data.cast())),
        ) {tail::reovim_restore_orig_extmarks();}
    } else {compl_state(|s| s.used_match.set(false));}
    if !allow_expansion {crate::input::state::update_screen();if !delay {reovim_ins_compl_show_pum();}reovim_ins_compl_delete(false);}
    compl_state(|s| s.enter_selects.set(if no_insert && !started && (*compl_shown_match()).flags & 1==0 {true} else {!insert_match && s.has_popup_array()}));
    if !(*compl_shown_match()).filename.is_null() {reovim_ins_compl_show_filename();}matches
});

export!(safe reovim_ins_ctrl_x,()->(),{
    if compl_state(|s| s.mode.get())!=11 {
        if compl_state(|s| s.continuation.get()) & 4!=0 {compl_state(|s| s.or_continuation(6));} else {compl_state(|s| s.continuation.set(0));}
        compl_state(|s| s.mode.set(1));*host::submode()=crate::options::retired::translate(*host::ctrl_x_message()).cast_mut();*host::previous_submode()=ptr::null_mut();reovim_base::editor_globals::set_redraw_mode(true);
    } else {compl_state(|s| s.mode.set(17));}
    super::state::reovim_may_trigger_modechanged();
});
export!(safe reovim_check_compl_option,(dictionary:bool)->bool,{
    let index=usize::from(!dictionary);let local=field::<*mut u8>(*host::current_buffer(),host::dictionary_offsets()[index]);let global= *host::dictionary_globals()[index];
    let empty= *local==0 && *global==0 && if dictionary {field::<i32>(*crate::input::buffer::buffer_hf::current_window(),host::spell_offset())==0} else {*local_function(reovim_state::typed_refs::BufferRef::from_raw_unchecked(*host::current_buffer()),2)==0 && **host::global_thesaurus()==0};
    if empty {
        compl_state(|s| s.mode.set(0));*host::submode()=ptr::null_mut();let message=if dictionary {c"'dictionary' option is empty"} else {c"'thesaurus' option is empty"};crate::input::buffer::host::error(message);
        if *host::error_silent()==0 && !*host::assert_failure() {host::beep(host::completion_beep());crate::input::buffer::host::set_cursor();host::message_delay(2004,false);}false
    } else {true}
});
export!(reovim_get_next_dict_tsr_completion,(kind:i32,dictionary:*mut u8,flags:i32)->(),{
    let thesaurus=kind==266;
    if thesaurus && (*local_function(reovim_state::typed_refs::BufferRef::from_raw_unchecked(*host::current_buffer()),2)!=0 || **host::global_thesaurus()!=0) {reovim_expand_by_function(kind,compl_pattern().data,ptr::null_mut());}
    else {
        let index=usize::from(thesaurus);let local=field::<*mut u8>(*host::current_buffer(),host::dictionary_offsets()[index]);
        let source=if !dictionary.is_null() {dictionary} else if *local==0 {*host::dictionary_globals()[index]} else {local};
        reovim_ins_compl_dictionaries(source,compl_pattern().data,if dictionary.is_null() {0} else {flags},thesaurus);
    }
});
export!(safe reovim_ins_compl_show_filename,()->(),{
    let lead=crate::options::retired::translate(c"match in file".as_ptr().cast());let mut space= reovim_base::editor_globals::sc_col()-crate::input::string_width(lead)-2;if space<=0 {return;}
    let filename=(*compl_shown_match()).filename;let mut start=filename;let mut end=filename;let compose=crate::value::mbyte::retired::utf_composinglike;
    while *end!=0 {
        space-=crate::value::expression::text::reovim_ptr2cells(end);
        while space<0 {space+=crate::value::expression::text::reovim_ptr2cells(start);start=start.add(crate::grapheme::reovim_utfc_ptr2len(start,compose) as usize);}
        end=end.add(crate::grapheme::reovim_utfc_ptr2len(end,compose) as usize);
    }
    if !compl_state(|s| s.autocomplete.get()) {
        let _guard = MsgHistOffGuard::enter();
        let lead_bytes = if lead.is_null() { &[][..] } else { core::ffi::CStr::from_ptr(lead.cast()).to_bytes() };
        let start_bytes = if start.is_null() { &[][..] } else { core::ffi::CStr::from_ptr(start.cast()).to_bytes() };
        host::show_filename_message(lead_bytes, start > filename, start_bytes);
        drop(_guard);
        reovim_base::editor_globals::set_redraw_cmdline(false);
    }
});
export!(safe reovim_spell_back_to_badword,()->(),{
    let mut previous= *completion_cursor();compl_state(|s| s.spell_bad_len.set(host::spell_previous(*crate::input::buffer::buffer_hf::current_window())));
    if (*completion_cursor()).col!=previous.col {crate::input::edit::arrow::reovim_start_arrow(&mut previous);}
});
export!(safe reovim_get_next_tag_completion,()->(),{
    let old= *host::ignore_case();*host::ignore_case().cast_mut()=host::case_insensitive(core::ffi::CStr::from_ptr(compl_pattern().data.cast()));reovim_base::editor_globals::set_g_tag_at_cursor(1);
    let mut count=0;let mut matches=ptr::null_mut();let flags=host::tag_flags()[0]|if compl_state(|s| s.mode.get())!=0 {host::tag_flags()[1]} else {0};
    let filename=field::<*mut u8>(*host::current_buffer(),host::buffer_filename_offset());
    if host::find_tags(compl_pattern().data,&mut count,&mut matches,flags,host::tag_flags()[2],filename)==1 && count>0 {reovim_ins_compl_add_matches(count,matches,*host::ignore_case());}
    reovim_base::editor_globals::set_g_tag_at_cursor(0);*host::ignore_case().cast_mut()=old;
});

fn previous_character(line: &[u8], offset: usize) -> usize {
    if offset == 0 || offset > line.len() {
        return 0;
    }
    // SAFETY: `offset - 1 < line.len()` is within `line`; `reovim_utf_head_off` walks back within `line`.
    let back = unsafe {
        crate::value::mbyte::reovim_utf_head_off(line.as_ptr(), line.as_ptr().add(offset - 1))
            as usize
    };
    offset.saturating_sub(back + 1)
}
fn word_pointer(text: &core::ffi::CStr) -> bool {
    // SAFETY: `text` is NUL-terminated and `curbuf` is live on the main editor thread.
    unsafe {
        crate::value::expression::text::reovim_vim_iswordp_buf(
            text.as_ptr().cast(),
            *host::current_buffer(),
        )
    }
}
export!(reovim_get_normal_compl_info,(line:*mut u8,start:i32,column:i32)->i32,{
    let mut start=start;
    let quote_pattern = |prefix: &[u8], src: *const u8, len: usize, suffix: &[u8]| -> ApiString {
        let input = core::slice::from_raw_parts(src, len);
        let magic = crate::options::reovim_magic_isset();
        let dictionary = matches!(compl_state(|s| s.mode.get()), 265 | 266);
        let arabic = *crate::options::host::arabic_shape() != 0
            && *crate::options::host::terminal_bidi() == 0;
        let built = quote_meta_into(prefix, input, suffix, magic, dictionary, |slice| {
            crate::grapheme::reovim_cluster_len(
                slice.as_ptr(),
                0,
                false,
                crate::options::retired::utf8proc_grapheme_break_stateful,
                arabic,
            ) as usize
        });
        alloc_api_string(&built)
    };
    if compl_state(|s| s.continuation.get()) & 16!=0 || compl_state(|s| s.mode.get())==263 {
        if compl_state(|s| s.continuation.get()) & 1==0 {
            loop {start-=1;if start<0 || !host::identifier(*line.add(start as usize) as i32) {break;}}
            start += 1;
            compl_state(|s| s.column.set(s.column.get() + start));
            compl_state(|s| s.length.set(column - start));
        }
        if *host::ignore_case()!=0 {let text=host::fold_case(line.add(compl_state(|s| s.column.get()) as usize),compl_state(|s| s.length.get()),ptr::null_mut(),0);set_compl_pattern(ApiString{data:text,size:core::ffi::CStr::from_ptr(text.cast()).to_bytes().len()});}
        else {set_compl_pattern(alloc_api_string(core::slice::from_raw_parts(line.add(compl_state(|s| s.column.get()) as usize),compl_state(|s| s.length.get()) as usize)));}
    } else if compl_state(|s| s.continuation.get()) & 1!=0 {
        let line_bytes = core::ffi::CStr::from_ptr(line.cast()).to_bytes();
        let col_idx = compl_state(|s| s.column.get()) as usize;
        let prefix=if !word_pointer(core::ffi::CStr::from_ptr(line.add(col_idx).cast())) || (col_idx>0 && word_pointer(core::ffi::CStr::from_ptr(line.add(previous_character(line_bytes,col_idx)).cast()))) {&b""[..]} else {&b"\\<"[..]};
        set_compl_pattern(quote_pattern(prefix, line.add(col_idx), compl_state(|s| s.length.get()) as usize, &[]));
    } else {
        start-=1;
        let line_bytes = core::ffi::CStr::from_ptr(line.cast()).to_bytes();
        if start<0 || !word_pointer(core::ffi::CStr::from_ptr(line.add(previous_character(line_bytes,(start+1) as usize)).cast())) {
            set_compl_pattern(alloc_api_string(b"\\<\\k\\k"));
            compl_state(|s| {
                s.column.set(s.column.get() + column);
                s.length.set(0);
                s.nonkeyword.set(true);
            });
        } else {
            start-=crate::value::mbyte::reovim_utf_head_off(line,line.add(start as usize));
            let line_bytes = core::ffi::CStr::from_ptr(line.cast()).to_bytes();
            let class=host::word_class(&line_bytes[start as usize..]);
            loop {start-=1;if start<0 {break;}let offset=crate::value::mbyte::reovim_utf_head_off(line,line.add(start as usize));if class!=host::word_class(&line_bytes[(start-offset) as usize..]) {break;}start-=offset;}
            start += 1;
            compl_state(|s| s.column.set(s.column.get() + start));
            compl_state(|s| s.length.set(column - start));
            let col = compl_state(|s| s.column.get()) as usize;
            let len = compl_state(|s| s.length.get()) as usize;
            let suffix = if len == 1 { &b"\\k"[..] } else { &b""[..] };
            set_compl_pattern(quote_pattern(b"\\<", line.add(col), len, suffix));
        }
    }
    if compl_state(|s| s.mode.get())==0 && compl_state(|s| s.continuation.get()) & 32==0 {reovim_setup_cpt_sources();reovim_prepare_cpt_compl_funcs();}1
});
export!(reovim_get_filename_compl_info,(line:*mut u8,start:i32,column:i32)->i32,{
    let mut start=start;
    if start>0 {
        let original = line.add(start as usize);
        let line_bytes = core::ffi::CStr::from_ptr(line.cast()).to_bytes();
        let mut p_idx = previous_character(line_bytes, start as usize);
        while p_idx > 0 && host::filename(crate::utf8::reovim_utf_ptr2char(line.add(p_idx))) {p_idx = previous_character(line_bytes, p_idx);}
        let mut p = line.add(p_idx);
        let mut file_character=false;
        if host::windows() && p>line && host::drive_letter(core::slice::from_raw_parts(p.sub(1),original.offset_from(p.sub(1)) as usize)) {p=p.sub(if p==line.add(1) {1} else {2});file_character=true;}
        file_character |= host::filename(crate::utf8::reovim_utf_ptr2char(p));start=if p==line && file_character {0} else {p.offset_from(line) as i32+1};
    }
    compl_state(|s| s.column.set(s.column.get() + start));
    compl_state(|s| s.length.set(column - start));
    let text=crate::completion::reovim_addstar(line.add(compl_state(|s| s.column.get()) as usize),compl_state(|s| s.length.get()) as usize,host::expansion_modes()[0]);set_compl_pattern(ApiString{data:text,size:core::ffi::CStr::from_ptr(text.cast()).to_bytes().len()});1
});
export!(reovim_get_cmdline_compl_info,(line:*mut u8,column:i32)->i32,{
    set_compl_pattern(alloc_api_string(core::slice::from_raw_parts(line, column as usize)));let pat=compl_pattern();let xp=host::command_expansion();crate::completion::reovim_set_cmd_context(xp,pat.data,pat.size as i32,column,0);
    if field::<i32>(xp,crate::options::EXPAND_CONTEXT)==host::expansion_modes()[1] {host::expand_lua_pattern(xp);}
    let context=field::<i32>(xp,crate::options::EXPAND_CONTEXT);
    compl_state(|s| s.column.set(if context==host::expansion_modes()[2] || context==host::expansion_modes()[3] {column} else {field::<*mut u8>(xp,crate::options::EXPAND_PATTERN).offset_from(pat.data) as i32}));
    compl_state(|s| s.length.set(column-compl_state(|s| s.column.get())));1
});
export!(reovim_get_userdefined_compl_info,(column:i32,callback:*mut Callback,start_column:*mut i32)->i32,{
    let mut callback=callback;let is_source= !callback.is_null();let mode= *crate::input::state::state_hf::mode();
    if !is_source {
        let name=reovim_get_complete_funcname(compl_state(|s| s.mode.get()));if *name==0 {let option=if compl_state(|s| s.mode.get())==12 {c"completefunc"} else {c"omnifunc"};crate::input::argument_error(core::ffi::CStr::from_ptr(host::option_not_set().cast()),option);return 0;}callback=reovim_get_insert_callback(compl_state(|s| s.mode.get()));
    }
    let mut arguments=[Value{kind:1,lock:0,data:crate::value::Payload{number:1}},Value{kind:2,lock:0,data:crate::value::Payload{string:c"".as_ptr().cast_mut().cast()}},Value{kind:0,lock:0,data:crate::value::Payload{number:0}}];
    let position= *completion_cursor();*host::text_lock()+=1;let start=host::callback_number(callback,2,arguments.as_mut_ptr()) as i32;*host::text_lock()-=1;
    *crate::input::state::state_hf::mode().cast_mut()=mode;*completion_cursor()=position;host::check_cursor(reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::input::buffer::buffer_hf::current_window()));host::validate_cursor(*crate::input::buffer::buffer_hf::current_window());
    let cursor= *completion_cursor();if cursor.line!=position.line || cursor.col!=position.col || cursor.extra!=position.extra {crate::input::buffer::host::error(core::ffi::CStr::from_ptr(host::deleted_completion_error().cast()));return 0;}
    if !start_column.is_null() {*start_column=start;}
    if start== -2 || crate::options::retired::aborting() {return 0;}
    if start== -3 {if is_source {return 0;}compl_state(|s| s.mode.set(0));*host::submode()=ptr::null_mut();if !host::suppress_menu() {host::clear_command_line();}return 0;}
    compl_state(|s| s.refresh_always.set(false));if !is_source {reovim_set_compl_globals(start,column,false);}1
});
export!(reovim_compl_get_info,(line:*mut u8,start:i32,column:i32,line_invalid:*mut bool)->i32,{
    let mode= compl_state(|s| s.mode.get());let thesaurus=mode==266 && (*local_function(reovim_state::typed_refs::BufferRef::from_raw_unchecked(*host::current_buffer()),2)!=0 || **host::global_thesaurus()!=0);
    if matches!(mode,0|19) || (mode & 256!=0 && !thesaurus) {if reovim_get_normal_compl_info(line,start,column)!=1 {return 0;}*line_invalid=true;}
    else if matches!(mode,3|16) {return reovim_get_wholeline_compl_info(line,column);}
    else if mode==4 {return reovim_get_filename_compl_info(line,start,column);}
    else if mode==11 {return reovim_get_cmdline_compl_info(line,column);}
    else if matches!(mode,12|13) || thesaurus {if reovim_get_userdefined_compl_info(column,ptr::null_mut(),ptr::null_mut())!=1 {return 0;}*line_invalid=true;}
    else if mode==14 {if reovim_get_spell_compl_info(start,column)==0 {return 0;}*line_invalid=true;}
    else {host::internal_error(c"ins_complete()".as_ptr().cast());return 0;}1
});

export!(safe reovim_set_ctrl_x_mode,(character:i32)->bool,{
    let mut result=false;
    match character {
        5|25=>{
            compl_state(|s| s.mode.set(2));let message=if *crate::input::state::state_hf::mode() & 256==0 {c" (insert) Scroll (^E/^Y)"} else {c" (replace) Scroll (^E/^Y)"};
            *host::submode()=crate::options::retired::translate(message.as_ptr().cast()).cast_mut();*host::previous_submode()=ptr::null_mut();reovim_base::editor_globals::set_redraw_mode(true);
        },
        12=>compl_state(|s| s.mode.set(3)),
        6=>compl_state(|s| s.mode.set(4)),
        11=>compl_state(|s| s.mode.set(265)),
        18=>{if super::buffer::reovim_vpeekc()!=b'=' as i32 {compl_state(|s| s.mode.set(19));}},
        20=>compl_state(|s| s.mode.set(266)),
        21=>compl_state(|s| s.mode.set(12)),
        15=>compl_state(|s| s.mode.set(13)),
        115|19=>{compl_state(|s| s.mode.set(14));reovim_base::editor_globals::add_emsg_off(1);reovim_spell_back_to_badword();reovim_base::editor_globals::add_emsg_off(-1);},
        29=>compl_state(|s| s.mode.set(261)),
        9=>compl_state(|s| s.mode.set(262)),
        4=>compl_state(|s| s.mode.set(263)),
        22|17=>compl_state(|s| s.mode.set(11)),
        26=>{compl_state(|s| s.mode.set(0));*host::submode()=ptr::null_mut();reovim_base::editor_globals::set_redraw_mode(true);result=true;},
        key if key==host::mode_keys()[0]=>compl_state(|s| s.mode.set(262)),
        key=>{
            if matches!(key,16|14) {if compl_state(|s| s.continuation.get()) & 6==0 {compl_state(|s| s.or_continuation(32));} else if compl_state(|s| s.continuation_mode.get())!=0 {compl_state(|s| s.clear_continuation(32));}}
            if key==24 {if compl_state(|s| s.continuation_mode.get())!=0 {compl_state(|s| s.continuation.set(0));} else {compl_state(|s| s.continuation_mode.set(1));}}
            compl_state(|s| s.mode.set(0));*host::submode()=ptr::null_mut();reovim_base::editor_globals::set_redraw_mode(true);
        }
    }result
});
export!(safe reovim_ins_compl_stop,(character:i32,previous_mode:i32,result:bool)->bool,{
    let mut result=result;let window= *crate::input::buffer::buffer_hf::current_window();
    let active= compl_state(|s| s.started.get() && window == s.curr_win.get() && field::<*mut c_void>(window,host::window_scan_offsets()[1]) == s.curr_buf.get());
    if preinsert_effect() && active {reovim_ins_compl_delete(false);}
    if !compl_curr_match().is_null() || !(*host::leader()).data.is_null() || character==5 {
        let text=if !compl_curr_match().is_null() && compl_state(|s| s.used_match.get()) && character!=5 {(*compl_curr_match()).text.data} else {ptr::null_mut()};reovim_ins_compl_fixRedoBufForLeader(text);
    }
    let mut cindent=crate::input::edit::reovim_get_can_cindent() && crate::input::edit::controller::indent_on();
    if compl_state(|s| s.continuation_mode.get())==3 {if cindent {host::cindent();cindent=false;}}
    else if !compl_state(|s| s.autocomplete.get()) || compl_state(|s| s.used_match.get()) {
        let column=(*completion_cursor()).col;if column>0 {crate::cursor::reovim_dec_cursor();}
        if !reovim_base::editor_globals::arrow_used() && !crate::input::edit::reovim_ins_need_undo_get() && character!=5 {crate::input::edit::text::reovim_insertchar(0,0,-1);}
        if column>0 && *host::current_line().add((*completion_cursor()).col as usize)!=0 {crate::cursor::reovim_inc_cursor();}
    }
    let mut word=ptr::null_mut();
    if (character==25 || (compl_state(|s| s.enter_selects.get()) && (matches!(character,13|10) || character==host::mode_keys()[1]))) && host::popup_visible() {
        let text=(*compl_shown_match()).text.data;word=crate::input::save_string(text,core::ffi::CStr::from_ptr(text.cast()).to_bytes().len());result=true;host::redraw_line(*crate::input::buffer::buffer_hf::current_window(),(*completion_cursor()).line);
    }
    if word.is_null() && character!=5 && compl_state(|s| s.used_match.get()) && !compl_state(CompleteRuntimeState::has_popup_array) && !compl_curr_match().is_null() && !(*compl_curr_match()).text.data.is_null() {
        let text=(*compl_curr_match()).text.data;word=crate::input::save_string(text,core::ffi::CStr::from_ptr(text.cast()).to_bytes().len());
    }
    if character==5 {
        let text=if !(*host::leader()).data.is_null() {*host::leader()} else if !compl_first_match().is_null() {*host::original()} else {ApiString{data:ptr::null_mut(),size:0}};
        if !text.data.is_null() && compl_line_matches(core::slice::from_raw_parts(text.data, text.size)) {
            compl_state(|s| s.insertion_end.set((*completion_cursor()).col));
            host::completed_item(&mut *crate::value::reovim_tv_dict_alloc_lock(2));
        } else {
            reovim_ins_compl_delete(false);
            if !text.data.is_null() {let length=completion_length();if text.size as i32>length {reovim_ins_compl_insert_bytes(text.data.add(length as usize),text.size as i32-length);}}
        }
        tail::reovim_restore_orig_extmarks();result=true;
    }
    host::auto_format(false,true);compl_state(|s| s.mode.set(previous_mode));crate::input::edit::controller::reovim_ins_apply_autocmds(host::completion_events()[2]);
    reovim_ins_compl_free();compl_state(|s| s.started.set(false));compl_state(|s| s.matches.set(0));if !host::suppress_menu() {host::clear_command_line();}
    compl_state(|s| s.mode.set(0));compl_state(|s| {s.enter_selects.set(false);s.nonkeyword.set(false);});if !(*host::submode()).is_null() {*host::submode()=ptr::null_mut();reovim_base::editor_globals::set_redraw_mode(true);}
    compl_state(|s| s.autocomplete.set(false));compl_state(|s| s.best_count.set(0));compl_state(|s| s.insertion_end.set(0));
    if character==3 && reovim_base::editor_globals::cmdwin_type()!=0 {crate::input::state::update_screen();}
    if cindent && host::cinkeys(host::complete_key(),b' ' as i32,host::in_indent(0)) {host::cindent();}
    reovim_do_autocmd_completedone(character,previous_mode,word);crate::allocation::xfree(word.cast());result
});
export!(safe reovim_ins_compl_prep,(character:i32)->bool,{
    let mut result=false;let previous= compl_state(|s| s.mode.get());
    if character!=18 && reovim_vim_is_ctrl_x_key(character) {*host::extra_submode()=ptr::null_mut();}
    if host::ignore_prep_keys().contains(&character) {return false;}
    if compl_state(|s| s.mode.get())==17 && character!=24 {
        if matches!(character,22|17|26) || tail::reovim_ins_compl_pum_key(character) || !reovim_vim_is_ctrl_x_key(character) {compl_state(|s| s.mode.set(11));if character==26 {result=true;}}
        else {compl_state(|s| s.mode.set(11));reovim_ins_compl_prep(32);compl_state(|s| s.mode.set(1));}
    }
    if compl_state(|s| s.mode.get())==1 || (compl_state(|s| s.mode.get())==0 && !compl_state(|s| s.started.get())) {compl_state(|s| {s.get_longest.set(completion_flags() & host::longest_flag()!=0);s.used_match.set(true);});}
    if compl_state(|s| s.mode.get())==1 {result=reovim_set_ctrl_x_mode(character);}
    else if compl_state(|s| s.mode.get())!=0 {if !reovim_vim_is_ctrl_x_key(character) {compl_state(|s| s.mode.set(if compl_state(|s| s.mode.get())==2 {0} else {8}));*host::submode()=ptr::null_mut();}reovim_base::editor_globals::set_redraw_mode(true);}
    if compl_state(|s| s.started.get()) || compl_state(|s| s.mode.get())==8 {
        reovim_base::editor_globals::set_redraw_mode(true);
        if (compl_state(|s| s.mode.get())==0 && !matches!(character,14|16|18) && !tail::reovim_ins_compl_pum_key(character)) || compl_state(|s| s.mode.get())==8 {result=reovim_ins_compl_stop(character,previous,result);}
    } else if compl_state(|s| s.mode.get())==15 {reovim_do_autocmd_completedone(character,compl_state(|s| s.mode.get()),ptr::null_mut());}
    super::state::reovim_may_trigger_modechanged();
    if !reovim_vim_is_ctrl_x_key(character) {compl_state(|s| s.continuation.set(0));compl_state(|s| s.continuation_mode.set(0));}result
});

export!(safe reovim_ins_compl_start,()->i32,{
    let did_indent= reovim_base::editor_globals::did_ai();reovim_base::editor_globals::set_did_ai(false);reovim_base::editor_globals::set_did_si(false);reovim_base::editor_globals::set_can_si(false);reovim_base::editor_globals::set_can_si_back(false);
    if crate::input::edit::arrow::reovim_stop_arrow()==0 {reovim_base::editor_globals::set_did_ai(did_indent);return 0;}
    let mut line=host::current_line();let column=(*completion_cursor()).col;compl_state(|s| s.pending.set(0));compl_state(|s| s.completion_line.set((*completion_cursor()).line));
    if compl_state(|s| s.continuation.get()) & 6==6 && compl_state(|s| s.continuation_mode.get())== compl_state(|s| s.mode.get()) {reovim_ins_compl_continue_search(line);} else {compl_state(|s| s.continuation.set(s.continuation.get() & (32)));}
    let mut start=0;
    if compl_state(|s| s.continuation.get()) & 1==0 {
        compl_state(|s| s.continuation_mode.set(compl_state(|s| s.mode.get())));if compl_state(|s| s.mode.get())!=0 {compl_state(|s| s.continuation.set(0));}compl_state(|s| s.or_continuation(4));compl_state(|s| s.start_position.set(*completion_cursor()));start=column;compl_state(|s| s.column.set(0));
    }
    let mut invalid=false;
    if reovim_compl_get_info(line,start,column,&mut invalid)==0 {
        if matches!(compl_state(|s| s.mode.get()),12|13) || (compl_state(|s| s.mode.get())==266 && (*local_function(reovim_state::typed_refs::BufferRef::from_raw_unchecked(*host::current_buffer()),2)!=0 || **host::global_thesaurus()!=0)) {reovim_base::editor_globals::set_did_ai(did_indent);}return 0;
    }
    if invalid {line=host::current_line();}
    if compl_state(|s| s.continuation.get()) & 1!=0 {
        if !host::suppress_menu() {*host::previous_submode()=crate::options::retired::translate(c" Adding".as_ptr().cast()).cast_mut();}
        if matches!(compl_state(|s| s.mode.get()),3|16) {
            let buffer= *host::current_buffer();let comments=buffer.cast::<u8>().add(host::comments_offset()).cast::<*mut u8>();let old= *comments;*comments=c"".as_ptr().cast_mut().cast();
            compl_state(|s| s.update_start_position(|p| p.line = (*completion_cursor()).line));compl_state(|s| s.update_start_position(|p| p.col = compl_state(|s| s.column.get())));crate::input::edit::lifecycle::reovim_ins_eol(13);
            let comments=(*host::current_buffer()).cast::<u8>().add(host::comments_offset()).cast::<*mut u8>();*comments=old;
            compl_state(|s| s.length.set(0));compl_state(|s| s.column.set((*completion_cursor()).col));compl_state(|s| s.completion_line.set((*completion_cursor()).line));
        }
    } else {*host::previous_submode()=ptr::null_mut();compl_state(|s| s.update_start_position(|p| p.col = compl_state(|s| s.column.get())));}
    if !host::suppress_menu() && !compl_state(|s| s.autocomplete.get()) {let mode=if compl_state(|s| s.continuation.get()) & 32!=0 {15} else {compl_state(|s| s.mode.get()) & !256};*host::submode()=crate::options::retired::translate(*host::submode_messages().add(mode as usize)).cast_mut();}
    reovim_ins_compl_fixRedoBufForLeader(ptr::null_mut());clear_string(&mut *host::original());clear_extmarks();
    let size= compl_state(|s| s.length.get()) as usize;*host::original()=alloc_api_string(core::slice::from_raw_parts(line.add(compl_state(|s| s.column.get()) as usize),size));let text=(*host::original()).data;tail::reovim_save_orig_extmarks();
    let flags=1|if *host::ignore_case()!=0 {16} else {0};
    if reovim_ins_compl_add(text,size as i32,ptr::null_mut(),ptr::null(),false,ptr::null_mut(),0,flags,false,ptr::null(),i32::MIN)!=1 {compl_state(|s| clear_cell_api_string(&s.pattern));clear_string(&mut *host::original());clear_extmarks();reovim_base::editor_globals::set_did_ai(did_indent);return 0;}
    if !host::suppress_menu() && !compl_state(|s| s.autocomplete.get()) {*host::extra_submode()=crate::options::retired::translate(c"-- Searching...".as_ptr().cast()).cast_mut();reovim_base::editor_globals::set_edit_submode_highl(host::highlights()[2]);host::show_mode();*host::extra_submode()=ptr::null_mut();crate::input::buffer::host::flush_ui();}
    reovim_base::editor_globals::set_did_ai(did_indent);1
});
export!(safe reovim_ins_compl_show_statusmsg,()->(),{
    if (*compl_first_match()).next== compl_first_match() {let message=if compl_state(|s| s.continuation.get()) & 1!=0 && compl_state(|s| s.length.get())>1 {host::status_errors()[0]} else {host::status_errors()[1]};*host::extra_submode()=crate::options::retired::translate(message).cast_mut();reovim_base::editor_globals::set_edit_submode_highl(host::highlights()[0]);}
    if (*host::extra_submode()).is_null() {
        if (*compl_curr_match()).flags & 1!=0 {*host::extra_submode()=crate::options::retired::translate(c"Back at original".as_ptr().cast()).cast_mut();reovim_base::editor_globals::set_edit_submode_highl(host::highlights()[1]);}
        else if compl_state(|s| s.continuation.get()) & 8!=0 {*host::extra_submode()=crate::options::retired::translate(c"Word from other line".as_ptr().cast()).cast_mut();reovim_base::editor_globals::set_edit_submode_highl(host::highlights()[2]);}
        else if (*compl_curr_match()).next==(*compl_curr_match()).previous {*host::extra_submode()=crate::options::retired::translate(c"The only match".as_ptr().cast()).cast_mut();reovim_base::editor_globals::set_edit_submode_highl(host::highlights()[2]);(*compl_curr_match()).number=1;}
        else {
            if (*compl_curr_match()).number== -1 {reovim_ins_compl_update_sequence_numbers();}
            if (*compl_curr_match()).number!= -1 {host::format_reference((*compl_curr_match()).number,compl_state(|s| s.matches.get()));*host::extra_submode()=host::match_reference();reovim_base::editor_globals::set_edit_submode_highl(host::highlights()[3]);if reovim_base::editor_globals::dollar_vcol()>=0 {host::cursor_columns(*crate::input::buffer::buffer_hf::current_window(),0);}}
        }
    }
    reovim_base::editor_globals::set_redraw_mode(true);
    if !host::suppress_menu() {
        if !(*host::extra_submode()).is_null() {if *host::show_mode_option()==0 {reovim_base::editor_globals::set_msg_hist_off(true);crate::input::set_message_kind(c"completion".as_ptr().cast());let attribute=if reovim_base::editor_globals::edit_submode_highl()<host::highlights()[2] {reovim_base::editor_globals::edit_submode_highl()+1} else {0};crate::input::message(core::ffi::CStr::from_ptr((*host::extra_submode()).cast()),attribute);reovim_base::editor_globals::set_msg_hist_off(false);}}
        else {host::clear_command_line();}
    }
});
export!(safe reovim_ins_complete,(character:i32,enable_popup:bool)->i32,{
    let disable_delay= compl_state(|s| s.started.get()) && compl_state(|s| s.mode.get())==0 && (matches!(character,14|16|18) || tail::reovim_ins_compl_pum_key(character));
    compl_state(|s| s.direction.set(reovim_ins_compl_key2dir(character)));let insert=reovim_ins_compl_use_match(character);
    if !compl_state(|s| s.started.get()) {if reovim_ins_compl_start()==0 {return 0;}} else if insert && crate::input::edit::arrow::reovim_stop_arrow()==0 {return 0;}
    let mut started=0;if compl_state(|s| s.autocomplete.get()) && *host::autocomplete_delay()>0 && !disable_delay {started=host::clock();}
    let window= *crate::input::buffer::buffer_hf::current_window();let buf = field::<*mut c_void>(window,host::window_scan_offsets()[1]);compl_state(|s| {s.curr_win.set(window);s.curr_buf.set(buf);});set_compl_shown_match(compl_curr_match());compl_state(|s| s.shown_direction.set(compl_state(|s| s.direction.get())));compl_state(|s| s.best_count.set(0));
    let row=field::<i32>(window,host::window_scan_offsets()[3]);let left=field::<i32>(window,host::window_scan_offsets()[4]);
    let count=reovim_ins_compl_next(true,reovim_ins_compl_key2count(character),insert);
    if compl_state(|s| s.autocomplete.get()) {compl_state(|s| s.time_expired.set(false));}
    if count>1 {compl_state(|s| s.matches.set(count));}set_compl_curr_match(compl_shown_match());compl_state(|s| s.direction.set(compl_state(|s| s.shown_direction.get())));

    if *host::interrupted() && reovim_base::editor_globals::global_busy()==0 {super::buffer::reovim_vgetc();*host::interrupted().cast_mut()=false;}
    let no_matches=(*compl_first_match()).next== compl_first_match();
    if no_matches && (compl_state(|s| s.length.get())>1 || compl_state(|s| s.continuation.get()) & 1!=0 || (compl_state(|s| s.mode.get())!=0 && !matches!(compl_state(|s| s.mode.get()),262|263))) {compl_state(|s| s.continuation.set(s.continuation.get() & (!4)));}
    if (*compl_curr_match()).flags & 4!=0 {compl_state(|s| s.or_continuation(8));} else {compl_state(|s| s.continuation.set(s.continuation.get() & (!8)));}
    if !host::suppress_menu() && !compl_state(|s| s.autocomplete.get()) {reovim_ins_compl_show_statusmsg();}
    if compl_state(|s| s.autocomplete.get()) && *host::autocomplete_delay()>0 && !disable_delay && !no_matches && host::clock().wrapping_sub(started)/1_000_000<*host::autocomplete_delay() as u64 {
        crate::input::buffer::host::set_cursor();crate::input::buffer::host::flush_ui();
        loop {
            if super::buffer::reovim_char_avail() {
                let window= *crate::input::buffer::buffer_hf::current_window();let active= compl_state(|s| s.started.get() && window == s.curr_win.get() && field::<*mut c_void>(window,host::window_scan_offsets()[1]) == s.curr_buf.get());
                if preinsert_effect() && active {reovim_ins_compl_delete(false);compl_state(|s| s.insertion_end.set(compl_state(|s| s.column.get())));}
                reovim_ins_compl_restart();compl_state(|s| s.completion_interrupted.set(true));break;
            } else {host::delay(2,true);}
            if host::clock().wrapping_sub(started)/1_000_000>= *host::autocomplete_delay() as u64 {break;}
        }
    }
    let interrupted = compl_state(|s| s.completion_interrupted.replace(false));
    if enable_popup && !interrupted {reovim_show_pum(row,left);}compl_state(|s| s.was_interrupted.set(interrupted));1
});
export!(safe reovim_fuzzy_longest_match,()->(),{
    if compl_state(|s| s.best_count.get())==0 {return;}
    let next=(*(*compl_first_match()).next).next;let more= !next.is_null() && next!= compl_first_match();let mut entry=if compl_state(|s| s.mode.get())==3 {compl_first_match()} else {(*compl_first_match()).next};
    if compl_state(|s| s.best_count.get())==1 {if !more {reovim_ins_compl_longest_insert((*entry).text.data);compl_state(|s| s.best_count.set(0));}compl_state(|s| s.best_count.set(0));return;}
    let count= compl_state(|s| s.best_count.get()) as usize;if count>usize::MAX/core::mem::size_of::<*mut Match>() {return;}
    let mut matches = Vec::with_capacity(count);
    for _ in 0..count {if entry.is_null() {break;}matches.push(entry);entry=(*entry).next;}
    if matches.is_empty() {compl_state(|s| s.best_count.set(0));return;}
    let prefix=(*matches[0]).text.data;let mut length=(*matches[0]).text.size as i32;let compose=crate::value::mbyte::retired::utf_composinglike;
    for &item in &matches[1..] {
        let mut match_text=(*item).text.data;let mut text=prefix;let mut matched=0;
        while matched<length && *match_text!=0 && *text!=0 {
            let clen = crate::grapheme::reovim_utfc_ptr2len(text,compose) as usize;
            let a = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
            let b = core::ffi::CStr::from_ptr(match_text.cast()).to_bytes();
            if !prefix_eq_n(a,b,clen) {break;}
            text=text.add(advance_cluster(core::ffi::CStr::from_ptr(text.cast()).to_bytes()));match_text=match_text.add(advance_cluster(core::ffi::CStr::from_ptr(match_text.cast()).to_bytes()));matched+=1;
        }
        if matched>0 {length=matched;}
    }
    let leader=leader_text();
    if leader.size==0 || prefix_eq_n(core::ffi::CStr::from_ptr(prefix.cast()).to_bytes(),core::ffi::CStr::from_ptr(leader.data.cast()).to_bytes(),leader.size) {
        let mut buf = Vec::with_capacity(length as usize + 1);
        buf.extend_from_slice(core::slice::from_raw_parts(prefix, length as usize));
        buf.push(0);
        reovim_ins_compl_longest_insert(buf.as_mut_ptr());
    }
    compl_state(|s| s.best_count.set(0));
});

export!(safe reovim_get_register_completion,()->(),{
    let mut direction= compl_state(|s| s.direction.get());let adding= compl_state(|s| s.continuation.get()) & 1!=0;let compose=crate::value::mbyte::retired::utf_composinglike;
    for index in 0..39 {
        let name=super::register::name(index) as i32;if !super::register::reovim_valid_yank_reg(name,false) || name==95 {continue;}
        let register=super::register::reovim_copy_register(name);
        if (*register).lines.is_null() || (*register).count==0 {super::register::reovim_free_register(register);crate::allocation::xfree(register.cast());continue;}
        for index in 0..(*register).count {
            let text=(*(*register).lines.add(index)).data;if text.is_null() {continue;}
            let size=core::ffi::CStr::from_ptr(text.cast()).to_bytes().len();
            if adding {
                if size==0 {continue;}
                let original= *host::original();let equal=original.data.is_null() || if *host::ignore_case()!=0 {crate::text::case_compare::strncasecmp(text, original.data, original.size)==0} else {prefix_eq_n(core::ffi::CStr::from_ptr(text.cast()).to_bytes(),core::ffi::CStr::from_ptr(original.data.cast()).to_bytes(),original.size)};
                if equal && reovim_ins_compl_add_infercase(text,size as i32,*host::ignore_case()!=0,ptr::null_mut(),direction,false,i32::MIN)==1 {direction=1;}
            } else {
                let end=text.add(size);let mut p=text;
                while p<end && *p!=0 {
                    let old=p;p=reovim_find_word_start(p);if p>=end || *p==0 {break;}
                    let mut word_end=reovim_find_word_end(p);if word_end<=p {word_end=p.add(crate::grapheme::reovim_utfc_ptr2len(p,compose) as usize);}
    if word_end>end {word_end=end;}
                    let length=word_end.offset_from(p) as i32;let original= *host::original();
                    let equal=original.data.is_null() || if *host::ignore_case()!=0 {crate::text::case_compare::strncasecmp(p, original.data, original.size)==0} else {prefix_eq_n(core::ffi::CStr::from_ptr(p.cast()).to_bytes(),core::ffi::CStr::from_ptr(original.data.cast()).to_bytes(),original.size)};
                    if length>0 && equal && reovim_ins_compl_add_infercase(p,length,*host::ignore_case()!=0,ptr::null_mut(),direction,false,i32::MIN)==1 {direction=1;}
                    p=word_end;if p<=old {p=old.add(crate::grapheme::reovim_utfc_ptr2len(old,compose) as usize);}
                }
            }
        }
        super::register::reovim_free_register(register);crate::allocation::xfree(register.cast());
    }
});
export!(reovim_ins_compl_get_next_word_or_line,(buffer:*mut c_void,position:*mut crate::value::mbyte::Position,length:*mut i32,continued:*mut bool)->*mut u8,{
    let buf_ref = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer);
    *length=0;let mut text=host::buffer_line(buf_ref,(*position).line).add((*position).col as usize);let mut size=host::buffer_line_length(buffer,(*position).line)-(*position).col;
    let line_count=field::<i32>(buffer,LINE_COUNT_OFFSET);
    if matches!(compl_state(|s| s.mode.get()),3|16) {
        if compl_state(|s| s.continuation.get()) & 1!=0 {if (*position).line>=line_count {return ptr::null_mut();}text=host::buffer_line(buf_ref,(*position).line+1);size=host::buffer_line_length(buffer,(*position).line+1);
            if *host::paste_mode()==0 {let original=text;while matches!(*text,32|9) {text=text.add(1);}size-=text.offset_from(original) as i32;}
        }
    } else {
        let mut end=text;
        if compl_state(|s| s.continuation.get()) & 1!=0 && compl_state(|s| s.length.get())<=size {end=end.add(compl_state(|s| s.length.get()) as usize);if word_pointer(core::ffi::CStr::from_ptr(end.cast())) {return ptr::null_mut();}end=reovim_find_word_start(end);}
        end=reovim_find_word_end(end);size=end.offset_from(text) as i32;
        if compl_state(|s| s.continuation.get()) & 1!=0 && size== compl_state(|s| s.length.get()) {
            if (*position).line<line_count {
                let mut copied=0;while copied<size && *text.add(copied as usize)!=0 {*host::io_buffer().add(copied as usize)= *text.add(copied as usize);copied+=1;}ptr::write_bytes(host::io_buffer().add(copied as usize),0,(size-copied) as usize);
                text=host::buffer_line(buf_ref,(*position).line+1);while matches!(*text,32|9) {text=text.add(1);}end=reovim_find_word_start(text);end=reovim_find_word_end(end);
                if end>text {
                    if *text!=b')' && *host::io_buffer().add((size-1) as usize)!=9 {
                        if *host::io_buffer().add((size-1) as usize)!=32 {*host::io_buffer().add(size as usize)=32;size+=1;}
                        if *host::join_spaces()!=0 && matches!(*host::io_buffer().add((size-2) as usize),b'.'|b'?'|b'!') {*host::io_buffer().add(size as usize)=32;size+=1;}
                    }
                    if end.offset_from(text)>= (host::io_capacity()-size) as isize {end=text.add((host::io_capacity()-size-1) as usize);}
                    crate::input::string_copy(host::io_buffer().add(size as usize),text,(host::io_capacity()-size) as usize);size+=end.offset_from(text) as i32;*continued=true;
                }
                *host::io_buffer().add(size as usize)=0;text=host::io_buffer();
            }
            if size== compl_state(|s| s.length.get()) {return ptr::null_mut();}
        }
    }
    *length=size;text
});
export!(reovim_process_next_cpt_value,(state:*mut NextState,kind:*mut i32,start:*mut crate::value::mbyte::Position,fuzzy_collect:bool,advance:*mut bool)->i32,{
    let mut mode= -1;let mut result=1;let skip= compl_state(|s| s.autocomplete.get()) && compl_state(|s| s.nonkeyword.get());(*state).found_all=false;*advance=false;
    while matches!(*(*state).source,32|44) {(*state).source=(*state).source.add(1);}
    let source= *(*state).source;let current= *host::current_buffer();
    let expired = compl_state(|s| s.time_expired.get());
    if source==b'.' && !field::<bool>(current,host::buffer_scan_offsets()[1]) && !skip && !expired {
        (*state).buffer=current;(*state).first_position= *start;
        if compl_state(|s| s.mode.get())==0 && !fuzzy_collect && host::decrement(ptr::addr_of_mut!((*state).first_position))<0 {(*state).first_position.line=field::<i32>((*state).buffer,LINE_COUNT_OFFSET);(*state).first_position.col=host::buffer_line_length((*state).buffer,(*state).first_position.line);}
        (*state).last_position=(*state).first_position;mode=0;(*state).set_position=true;
    } else if !skip && !expired && matches!(source,b'b'|b'u'|b'w'|b'U') && {(*state).buffer=reovim_ins_compl_next_buf((*state).buffer,source as i32);(*state).buffer!= *host::current_buffer()} {
        let buffer=(*state).buffer;
        if !field::<*mut c_void>(buffer,host::buffer_scan_offsets()[3]).is_null() {compl_state(|s| s.started.set(true));(*state).first_position.col=0;(*state).last_position.col=0;(*state).first_position.line=field::<i32>(buffer,LINE_COUNT_OFFSET)+1;(*state).last_position.line=0;mode=0;}
        else {(*state).found_all=true;let name=field::<*mut u8>(buffer,host::buffer_name_offset());if name.is_null() {*kind=mode;return 2;}mode=265;(*state).dictionary=name;(*state).dictionary_flags=2;}
        if !host::suppress_scan() && !compl_state(|s| s.autocomplete.get()) {host::scan_buffer_message(reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer));}
    } else if source==0 {result=3;}
    else {
        if matches!(compl_state(|s| s.mode.get()),3|16) {} else if matches!(source,b'F'|b'o') {mode=12;(*state).callback=reovim_get_callback_if_cpt_func((*state).source,compl_state(|s| s.source_index.get()));if (*state).callback.is_null() {mode= -1;}}
        else if !skip {
            match source {
                b'k'|b's'=>{mode=if source==b'k' {265} else {266};(*state).source=(*state).source.add(1);if !matches!(*(*state).source,0|44) {(*state).dictionary=(*state).source;(*state).dictionary_flags=1;}},
                b'i'=>mode=262,b'd'=>mode=263,b'f'=>mode=18,b']'|b't'=>{mode=261;if !host::suppress_scan() && !compl_state(|s| s.autocomplete.get()) {host::scan_tags_message();}},_=>{}
            }
        }
        crate::options::reovim_copy_option_part(ptr::addr_of_mut!((*state).source),host::io_buffer(),host::io_capacity() as usize,c",".as_ptr().cast_mut().cast());*advance=reovim_may_advance_cpt_index((*state).source);(*state).found_all=true;if mode== -1 {result=2;}
    }
    *kind=mode;result
});
export!(reovim_get_next_default_completion,(state:*mut NextState,start:*mut crate::value::mbyte::Position)->i32,{
    let mut text=ptr::null_mut();let mut length=0;let fuzzy_collect= compl_state(|s| s.continuation.get()) & 1==0 && fuzzy() && compl_state(|s| s.length.get())>0;let leader=leader_text().data;let mut score=i32::MIN;let current=(*state).buffer== *host::current_buffer();
    let old_case= *host::smart_case();if field::<i32>((*state).buffer,host::buffer_infer_case_offset())!=0 {*host::smart_case()=0;}
    let old_wrap= *host::wrap_scan();if !current {*host::wrap_scan()=0;} else if *(*state).source==b'.' {*host::wrap_scan()=1;}
    // WS-M3 fast path: serve standard keyword / fuzzy buffer completion from per-buffer WordIndex.
    if compl_state(|s| s.mode.get()) == 0 && (compl_state(|s| s.continuation.get()) & (1 | 16)) == 0 {
        let leader_len = (compl_state(|s| s.length.get())).max(0) as usize;
        let leader_slice = if !leader.is_null() && leader_len > 0 {
            core::slice::from_raw_parts(leader, leader_len)
        } else {
            &[][..]
        };
        let eff_ic = *host::ignore_case() != 0
            && !(*host::smart_case() != 0 && leader_slice.iter().any(u8::is_ascii_uppercase));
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
            let wrap = *host::wrap_scan() != 0;
            let nearest = (compl_state(|s| s.autocomplete.get()) || completion_flags() & host::nearest() != 0)
                && !fuzzy()
                && current;
            let start_pos = if current {
                if compl_state(|s| s.autocomplete.get()) && nearest && (*start).col == 0 {
                    ((*start).line, -1)
                } else {
                    ((*start).line, (*start).col)
                }
            } else {
                (1, 0)
            };
            let skip_cursor = if current && SKIP_CURSOR_ORIG_MATCH.load(Ordering::Relaxed) {
                Some((compl_state(|s| s.completion_line.get()), compl_state(|s| s.column.get())))
            } else {
                None
            };
            let cur_line = (*completion_cursor()).line;
            let preinsert = reovim_ins_compl_has_preinsert();
            let filename = if current {
                ptr::null_mut()
            } else {
                field::<*mut u8>((*state).buffer, host::buffer_scan_offsets()[4])
            };
            let handled = super::word_index::with_buffer_matches((*state).buffer,
                *host::current_buffer(),
                leader_slice,
                min_word_len,
                min_word_chars,
                eff_ic,
                fuzzy_collect,
                if fuzzy_collect {
                    Some(|wptr: *const u8| host::fuzzy_string(wptr.cast_mut(), leader))
                } else {
                    None
                },
                current,
                start_pos,
                compl_state(|s| s.direction.get()),
                wrap,
                skip_cursor,
                |idx, hits| {
                    for (hit_i, hit) in hits.iter().enumerate() {
                        if (hit_i & 63) == 63 {
                            super::os::reovim_line_breakcheck();
                            reovim_ins_compl_check_keys(0, false);
                            if (compl_state(|s| s.autocomplete.get()) || *host::timeout_option() > 0)
                                && compl_state(|s| s.source_index.get()) >= 0
                                && compl_state(CompleteRuntimeState::has_sources)
                            {
                                reovim_check_elapsed_time();
                            }
                            if *host::interrupted()
                                || compl_state(|s| s.completion_interrupted.get())
                                || compl_state(|s| s.time_expired.get())
                            {
                                break;
                            }
                        }
                        let entry = &idx.entries[hit.entry_idx as usize];
                        let wptr = idx.word_ptr(entry).cast_mut();
                        let wlen = entry.len as i32;
                        if preinsert
                            && strings_equal(
                                (!wptr.is_null()).then(|| core::ffi::CStr::from_ptr(wptr.cast())),
                                (!leader.is_null()).then(|| core::ffi::CStr::from_ptr(leader.cast())),
                            )
                        {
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
                            *host::ignore_case() != 0,
                            filename,
                            0,
                            false,
                            s) != 2
                            && fuzzy_collect
                            && s == (*(*compl_first_match()).next).score
                        {
                            compl_state(|s| s.add_best_count(1));
                        }
                    }
                });
            if handled {
                *host::smart_case() = old_case;
                *host::wrap_scan() = old_wrap;
                return 0;
            }
        }
    }
    let mut looped=false;let mut result;
    loop {
        let mut continued=false;reovim_base::editor_globals::add_msg_silent(1);
        result=if fuzzy_collect {i32::from(host::fuzzy_search((*state).buffer,(*state).current_position,leader,compl_state(|s| s.direction.get()),start,&mut length,&mut text,&mut score))}
            else if matches!(compl_state(|s| s.mode.get()),3|16) || compl_state(|s| s.continuation.get()) & 16!=0 {host::exact_line_search((*state).buffer,(*state).current_position,compl_state(|s| s.direction.get()),compl_pattern().data)}
            else {let pat=compl_pattern();let pat_slice = if pat.data.is_null() { &[] } else { core::slice::from_raw_parts(pat.data, pat.size) };host::word_search(reovim_state::typed_refs::BufferRef::from_raw_unchecked((*state).buffer),&mut *(*state).current_position,compl_state(|s| s.direction.get()),pat_slice)};
        reovim_base::editor_globals::add_msg_silent(-(1));
        if !compl_state(|s| s.started.get()) || (*state).set_position {compl_state(|s| s.started.set(true));(*state).first_position= *(*state).current_position;(*state).last_position= *(*state).current_position;(*state).set_position=false;}
        else if (*state).first_position.line==(*state).last_position.line && (*state).first_position.col==(*state).last_position.col {result=0;}
        else {
            let previous=(*state).previous_position;let position= *(*state).current_position;
            let wrapped=if compl_state(|s| s.direction.get())==1 {previous.line>position.line || (previous.line==position.line && previous.col>=position.col)} else {previous.line<position.line || (previous.line==position.line && previous.col<=position.col)};
            if wrapped {if looped {result=0;} else {looped=true;}}
        }
        (*state).previous_position= *(*state).current_position;if result==0 {break;}
        if current
            && ((compl_state(|s| s.continuation.get()) & 1 != 0
                && (*start).line == (*(*state).current_position).line
                && (*start).col == (*(*state).current_position).col)
                || (SKIP_CURSOR_ORIG_MATCH.load(Ordering::Relaxed)
                    && compl_state(|s| s.completion_line.get()) == (*(*state).current_position).line
                    && (if fuzzy_collect {
                        (*(*state).current_position).col.saturating_sub(length)
                    } else {
                        (*(*state).current_position).col
                    }) == compl_state(|s| s.column.get())))
        {
            continue;
        }
        if !fuzzy_collect {text=reovim_ins_compl_get_next_word_or_line((*state).buffer,(*state).current_position,&mut length,&mut continued);}
        let cur_leader = leader_text().data;
        if text.is_null() || (reovim_ins_compl_has_preinsert() && strings_equal(Some(core::ffi::CStr::from_ptr(text.cast())), (!cur_leader.is_null()).then(|| core::ffi::CStr::from_ptr(cur_leader.cast())))) {continue;}
        if (compl_state(|s| s.autocomplete.get()) || completion_flags() & host::nearest()!=0) && !fuzzy() && current {score=(*(*state).current_position).line-(*completion_cursor()).line;if score<0 {score= -score;}}
        let filename=if current {ptr::null_mut()} else {field::<*mut u8>((*state).buffer,host::buffer_scan_offsets()[4])};
        if reovim_ins_compl_add_infercase(text,length,*host::ignore_case()!=0,filename,0,continued,score)!=2 {if fuzzy_collect && score==(*(*compl_first_match()).next).score {compl_state(|s| s.add_best_count(1));}result=1;break;}
    }
    *host::smart_case()=old_case;*host::wrap_scan()=old_wrap;result
});

export!(safe reovim_get_next_cmdline_completion,()->(),{
    let mut count=0;let mut matches=ptr::null_mut();
    let pat=compl_pattern();
    if crate::completion::reovim_expand_cmdline(host::command_expansion(),pat.data,pat.size as i32,&mut count,&mut matches)== -1 {reovim_ins_compl_add_matches(count,matches,0);}
});
export!(safe reovim_get_next_spell_completion,(line:i32)->(),{
    let mut matches=ptr::null_mut();let count=host::spelling_completion(line,compl_pattern().data,&mut matches);
    if count>0 {reovim_ins_compl_add_matches(count,matches,*host::ignore_case());} else {crate::allocation::xfree(matches.cast());}
});
export!(reovim_get_next_completion_match,(kind:i32,state:*mut NextState,start:*mut crate::value::mbyte::Position)->bool,{
    let mut found=0;
    match kind {
        -1=>{},262|263=>tail::reovim_get_next_include_file_completion(kind),
        265|266=>{reovim_get_next_dict_tsr_completion(kind,(*state).dictionary,(*state).dictionary_flags);(*state).dictionary=ptr::null_mut();},
        261=>reovim_get_next_tag_completion(),4=>reovim_get_next_filename_completion(),
        11|17=>reovim_get_next_cmdline_completion(),
        12=>{if compl_state(|s| s.mode.get())==0 {reovim_get_cpt_func_completion_matches((*state).callback);} else {reovim_expand_by_function(kind,compl_pattern().data,ptr::null_mut());}},
        13=>reovim_expand_by_function(kind,compl_pattern().data,ptr::null_mut()),
        14=>reovim_get_next_spell_completion((*state).first_position.line),18=>reovim_get_next_bufname_token(),19=>reovim_get_register_completion(),
        _=>{found=reovim_get_next_default_completion(state,start);if found==0 && (*state).buffer== *host::current_buffer() {(*state).found_all=true;}}
    }
    if kind!=0 && compl_curr_match() != compl_state(|s| s.old_match.get()) {found=1;}found!=0
});
export!(safe reovim_ins_compl_get_exp,(initial:crate::value::mbyte::Position)->i32,{
    let state=host::next_state();let mut kind= compl_state(|s| s.mode.get());let mut advance=false;let mut start= initial;
    if !compl_state(|s| s.started.get()) {
        let mut buffer= *host::first_buffer();while !buffer.is_null() {*buffer.cast::<u8>().add(host::buffer_scan_offsets()[1]).cast::<bool>()=false;buffer=field::<*mut c_void>(buffer,host::buffer_scan_offsets()[0]);}
        if !compl_state(|s| s.next_state_cleared.replace(true)) {ptr::write_bytes(state,0,1);}
        (*state).found_all=false;(*state).buffer= *host::current_buffer();crate::allocation::xfree((*state).source_copy.cast());
        let source=if compl_state(|s| s.continuation.get()) & 32!=0 {c".".as_ptr().cast_mut().cast()} else {field::<*mut u8>(*host::current_buffer(),host::complete_option_offset())};
        (*state).source_copy=crate::input::save_string(source,core::ffi::CStr::from_ptr(source.cast()).to_bytes().len());reovim_strip_caret_numbers_in_place((*state).source_copy);(*state).source=(*state).source_copy;
        let nearest=(compl_state(|s| s.autocomplete.get()) || completion_flags() & host::nearest()!=0) && !fuzzy();
        if compl_state(|s| s.autocomplete.get()) && nearest {start.line=(start.line-1000).max(1);start.col=0;}
        (*state).last_position=start;(*state).first_position=start;
    } else if (*state).buffer!= *host::current_buffer() && !host::buffer_valid((*state).buffer) {(*state).buffer= *host::current_buffer();}
    compl_state(|s| s.old_match.set(compl_curr_match()));(*state).current_position=if compl_state(|s| s.direction.get())==1 {ptr::addr_of_mut!((*state).last_position)} else {ptr::addr_of_mut!((*state).first_position)};
    let normal= compl_state(|s| s.mode.get())==0 && compl_state(|s| s.continuation.get()) & 32==0 && compl_state(CompleteRuntimeState::has_sources);
    if normal {compl_state(|s| s.source_index.set(0));if compl_state(|s| s.autocomplete.get()) || *host::timeout_option()>0 {reovim_compl_source_start_timer(0);compl_state(|s| {s.time_expired.set(false);s.timeout_ms.set(if compl_state(|s| s.autocomplete.get()) {(*host::autocomplete_timeout()).max(host::collection_timeouts()[0] as i64) as u64} else {*host::timeout_option() as u64});});}}
    let mut found;
    loop {
        found=false;(*state).set_position=false;
        if matches!(compl_state(|s| s.mode.get()),0|3|16) && (!compl_state(|s| s.started.get()) || (*state).found_all) {
            let result=reovim_process_next_cpt_value(state,&mut kind,&mut start,fuzzy(),&mut advance);if result==3 {break;}
            if result==2 {if advance {if reovim_advance_cpt_sources_index_safe()==0 {break;}reovim_compl_source_start_timer(compl_state(|s| s.source_index.get()));}continue;}
        }
        let _timeout_guard = (normal && kind==12 && (compl_state(|s| s.autocomplete.get()) || *host::timeout_option()>0)).then(|| {
            let idx = if compl_state(|s| s.nonkeyword.get()) {2} else {1};
            TimeoutOverrideGuard::push(host::collection_timeouts()[idx])
        });
        found=reovim_get_next_completion_match(kind,state,&mut start);
        if compl_pattern().data.is_null() {break;}
        if advance {if reovim_advance_cpt_sources_index_safe()==0 {break;}reovim_compl_source_start_timer(compl_state(|s| s.source_index.get()));}
        let special= compl_state(|s| s.mode.get())!=0 && !matches!(compl_state(|s| s.mode.get()),3|16);
        if special || found {
            if *host::interrupted() {break;}
    if kind!= -1 {reovim_ins_compl_check_keys(0,false);}
            if (compl_state(|s| s.mode.get())!=0 && !matches!(compl_state(|s| s.mode.get()),3|16)) || compl_state(|s| s.completion_interrupted.get()) {break;}compl_state(|s| s.started.set(!compl_state(|s| s.time_expired.get())));
        } else {
            if host::buffer_valid((*state).buffer) && matches!(kind,0|262) {*(*state).buffer.cast::<u8>().add(host::buffer_scan_offsets()[1]).cast::<bool>()=true;}compl_state(|s| s.started.set(false));
        }
        drop(_timeout_guard);
        if compl_state(|s| s.direction.get())!=1 {while !(*compl_curr_match()).previous.is_null() && (*(*compl_curr_match()).previous).flags & 1==0 {set_compl_curr_match((*compl_curr_match()).previous);}}
    }
    compl_state(|s| s.source_index.set(-1));compl_state(|s| s.started.set(true));
    if matches!(compl_state(|s| s.mode.get()),0|3|16) && *(*state).source==0 {found=false;}
    let mut count= -1;if !found || (compl_state(|s| s.mode.get())!=0 && !matches!(compl_state(|s| s.mode.get()),3|16)) {count=reovim_ins_compl_make_cyclic();}
    if fuzzy() && compl_state(|s| s.get_longest.get()) && compl_state(|s| s.best_count.get())>0 {reovim_fuzzy_longest_match();}
    let old = compl_state(|s| s.old_match.get());
    if !old.is_null() {set_compl_curr_match(if compl_state(|s| s.direction.get())==1 {(*old).next} else {(*old).previous});if compl_curr_match().is_null() {set_compl_curr_match(old);}}
    super::state::reovim_may_trigger_modechanged();
    if count>0 && compl_state(|s| s.mode.get())!=14 {
        if (compl_state(|s| s.autocomplete.get()) || completion_flags() & host::nearest()!=0) && !fuzzy() && !reovim_ins_compl_has_preinsert() {reovim_sort_compl_match_list(compare_nearest);}
        if fuzzy() && leader_text().size>0 {reovim_ins_compl_fuzzy_sort();}
    }count
});

export!(safe reovim_get_next_filename_completion,()->(),{
    let mut matches=ptr::null_mut();let mut count=0;let original=leader_text();let mut leader=original.data;let mut leader_length=original.size;
    let mut collect=fuzzy() && leader_length>0;let best=collect && compl_state(|s| s.get_longest.get());let mut maximum=0;let mut direction= compl_state(|s| s.direction.get());
    let slash_mode=if host::backslash_paths() {CompleteSlashMode::from_opt_byte(*field::<*mut u8>(*host::current_buffer(),host::complete_slash_offset()))} else {CompleteSlashMode::Default};
    let separator=slash_mode.separator(host::path_separator());
    if collect {
        if slash_mode != CompleteSlashMode::Default {
            let leader_slice = core::slice::from_raw_parts_mut(leader, leader_length);
            normalize_path_slashes_in_place(leader_slice, slash_mode);
        }
        let leader_bytes = core::slice::from_raw_parts(leader, leader_length);
        match split_fuzzy_file_leader(leader_bytes, separator) {
            FuzzyFileLeaderSplit::NoSeparator => {
                compl_state(|s| clear_cell_api_string(&s.pattern));
                set_compl_pattern(alloc_api_string(b"*"));
            }
            FuzzyFileLeaderSplit::TrailingSeparator => {
                collect = false;
            }
            FuzzyFileLeaderSplit::PrefixAndTail { prefix_len } => {
                let pattern = build_fuzzy_file_glob_pattern(&leader_bytes[..prefix_len]);
                compl_state(|s| clear_cell_api_string(&s.pattern));
                set_compl_pattern(alloc_api_string(&pattern));
                leader = leader.add(prefix_len);
                leader_length -= prefix_len;
            }
        }
    }
    let pat_data = compl_pattern().data;
    if host::expand_files(core::ffi::CStr::from_ptr(pat_data.cast()),&mut count,&mut matches)!=1 {return;}
    crate::completion::reovim_tilde_replace(pat_data,count,matches);
    if slash_mode != CompleteSlashMode::Default {
        for index in 0..count {
            let entry = *matches.add(index as usize);
            let len = core::ffi::CStr::from_ptr(entry.cast()).to_bytes().len();
            let slice = core::slice::from_raw_parts_mut(entry, len);
            normalize_path_slashes_in_place(slice, slash_mode);
        }
    }
    if collect {
        let mut indices: Vec<i32> = Vec::new();
        let mut scores = vec![0i32; count.max(0) as usize];
        for index in 0..count {
            let score = host::fuzzy_string(*matches.add(index as usize), leader);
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
                if reovim_ins_compl_add(text,-1,ptr::null_mut(),ptr::null(),false,ptr::null_mut(),direction,32 | if *host::file_ignore_case()!=0 || *host::wild_ignore_case()!=0 {16} else {0},false,ptr::null(),score)==1 {direction=1;}
                if best && (index==0 || score==maximum) {compl_state(|s| s.add_best_count(1));maximum=score;}
            }
            drop(host::WildMatches::from_raw(matches,count));
        } else if leader_length>0 {drop(host::WildMatches::from_raw(matches,count));}
        if compl_state(|s| s.best_count.get())>0 && compl_state(|s| s.get_longest.get()) {reovim_fuzzy_longest_match();}return;
    }
    if count>0 {reovim_ins_compl_add_matches(count,matches,i32::from(*host::file_ignore_case()!=0 || *host::wild_ignore_case()!=0));}
});

fn completion_flags() -> u32 {
    // SAFETY: Current buffer and global `completeopt` flags are live on the main thread.
    unsafe {
        let local = field::<u32>(*host::current_buffer(), host::local_flags_offset());
        if local != 0 {
            local
        } else {
            *host::global_flags()
        }
    }
}
pub mod retired;
pub mod tail;

fn clear_extmarks() {
    compl_state(CompleteRuntimeState::clear_orig_extmarks);
}

fn find_popup_item_index(items: &[PopupItem], text: *const u8, display0: *const u8) -> i32 {
    items
        .iter()
        .position(|item| item.text.cast_const() == text || item.text.cast_const() == display0)
        .map_or(-1, |idx| idx as i32)
}

fn build_fuzzy_file_glob_pattern(prefix: &[u8]) -> Vec<u8> {
    let mut pattern = Vec::with_capacity(prefix.len() + 1);
    pattern.extend_from_slice(prefix);
    pattern.push(b'*');
    pattern
}

fn clear_cached_cpt_callbacks() {
    let mut old = compl_state(|s| core::mem::take(&mut *s.cached_cpt_callbacks.borrow_mut()));
    for cb in &mut old {
        // SAFETY: Each cached `Callback` was initialized via `reovim_callback_copy` or zeroed.
        unsafe { free_callback(cb) };
    }
}

fn replace_cached_cpt_callbacks(source: &[Callback]) {
    if source.is_empty() {
        return;
    }
    clear_cached_cpt_callbacks();
    let mut next = vec![
        Callback {
            data: crate::value::CallbackPayload {
                pointer: ptr::null_mut(),
            },
            kind: 0,
        };
        source.len()
    ];
    for (src, dst) in source.iter().zip(next.iter_mut()) {
        if src.kind != 0 {
            // SAFETY: `src` is an initialized `Callback` and `dst` is a fresh zeroed slot.
            unsafe {
                crate::value::expression::reovim_callback_copy(
                    dst,
                    (src as *const Callback).cast_mut(),
                );
            }
        }
    }
    compl_state(|s| *s.cached_cpt_callbacks.borrow_mut() = next);
}

/// `'completeslash'` option mode for filename completion path normalization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CompleteSlashMode {
    Default,
    ForwardSlash,
    Backslash,
}

impl CompleteSlashMode {
    #[inline]
    const fn from_opt_byte(b: u8) -> Self {
        match b {
            b's' => Self::ForwardSlash,
            b'b' => Self::Backslash,
            _ => Self::Default,
        }
    }

    #[inline]
    const fn separator(self, default_sep: u8) -> u8 {
        match self {
            Self::ForwardSlash => b'/',
            Self::Backslash => b'\\',
            Self::Default => default_sep,
        }
    }
}

/// Pure Safe Rust in-place slash normalization (`\` <-> `/`) for UTF-8 path slices.
/// ASCII `\` (0x5c) and `/` (0x2f) never appear inside multibyte UTF-8 continuation bytes.
fn normalize_path_slashes_in_place(bytes: &mut [u8], mode: CompleteSlashMode) {
    match mode {
        CompleteSlashMode::ForwardSlash => {
            for b in bytes {
                if *b == b'\\' {
                    *b = b'/';
                }
            }
        }
        CompleteSlashMode::Backslash => {
            for b in bytes {
                if *b == b'/' {
                    *b = b'\\';
                }
            }
        }
        CompleteSlashMode::Default => {}
    }
}

/// Split result for fuzzy filename completion leader strings around the last path separator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FuzzyFileLeaderSplit {
    NoSeparator,
    TrailingSeparator,
    PrefixAndTail { prefix_len: usize },
}

fn split_fuzzy_file_leader(leader: &[u8], separator: u8) -> FuzzyFileLeaderSplit {
    let Some(last) = leader.iter().rposition(|&b| b == separator) else {
        return FuzzyFileLeaderSplit::NoSeparator;
    };
    if last + 1 >= leader.len() {
        FuzzyFileLeaderSplit::TrailingSeparator
    } else {
        FuzzyFileLeaderSplit::PrefixAndTail {
            prefix_len: last + 1,
        }
    }
}

/// Pure Safe Rust check and caret truncation for `'complete'` `F<func>[^N]` entries.
/// Returns `true` when `buf[..len]` is a named `F<func>` entry, NUL-terminating at the first `^`.
fn truncate_cpt_func_at_caret(buf: &mut [u8], len: usize) -> bool {
    let n = len.min(buf.len());
    if n < 2 || buf[0] != b'F' || buf[1] == 0 {
        return false;
    }
    if let Some(pos) = buf[..n].iter().position(|&b| b == b'^') {
        buf[pos] = 0;
    }
    true
}

/// Callback dispatch kind for a `'complete'` option entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CptCallbackKind {
    Omni,
    BufferCallback,
    CompleteFunc,
    None,
}

#[inline]
fn classify_cpt_callback_kind(bytes: &[u8]) -> CptCallbackKind {
    match bytes.first().copied() {
        Some(b'o') => CptCallbackKind::Omni,
        Some(b'F') => match bytes.get(1).copied() {
            None | Some(b',') => CptCallbackKind::CompleteFunc,
            Some(_) => CptCallbackKind::BufferCallback,
        },
        _ => CptCallbackKind::None,
    }
}

/// Pure Safe Rust longest-common-prefix byte length between `prefix` and `text`,
/// stepping by grapheme clusters with optional case folding.
fn longest_common_prefix_len(
    prefix: &[u8],
    text: &[u8],
    ignore_case: bool,
    decode_char: impl Fn(&[u8]) -> i32,
    tolower: impl Fn(i32) -> i32,
    cluster_len: impl Fn(&[u8]) -> usize,
) -> usize {
    let mut pi = 0usize;
    let mut ti = 0usize;
    while pi < prefix.len() && ti < text.len() {
        let mut left = decode_char(&prefix[pi..]);
        let mut right = decode_char(&text[ti..]);
        if ignore_case {
            left = tolower(left);
            right = tolower(right);
        }
        if left != right {
            break;
        }
        pi += cluster_len(&prefix[pi..]).max(1).min(prefix.len() - pi);
        ti += cluster_len(&text[ti..]).max(1).min(text.len() - ti);
    }
    pi
}

/// Resolves `(start_column, disable_refresh_always)` after a `'complete'` user-function refresh.
#[inline]
const fn resolve_cpt_refresh_start_col(result: i32, start: i32, cursor_col: i32) -> (i32, bool) {
    if result == 0 {
        if start == -3 { (-3, true) } else { (-2, false) }
    } else if start < 0 || start > cursor_col {
        (cursor_col, false)
    } else {
        (start, false)
    }
}

/// Counts leading ASCII space/tab indentation bytes in a line slice.
#[inline]
fn leading_indent_len(line: &[u8]) -> usize {
    line.iter()
        .take_while(|&&b| b == b' ' || b == b'\t')
        .count()
}

/// Counts grapheme clusters in `bytes` using the supplied cluster-length function.
fn count_clusters(bytes: &[u8], cluster_len: impl Fn(&[u8]) -> usize) -> i32 {
    let mut i = 0usize;
    let mut count = 0i32;
    while i < bytes.len() {
        let step = cluster_len(&bytes[i..]).max(1).min(bytes.len() - i);
        i += step;
        count += 1;
    }
    count
}

/// Computes `CP_CONT | CP_ICASE` flags for `reovim_ins_compl_add_infercase`.
#[inline]
const fn infercase_add_flags(continuation: bool, ignore_case: bool) -> i32 {
    (if continuation { 4 } else { 0 }) | (if ignore_case { 16 } else { 0 })
}

/// Pure Safe Rust scan for the end of a same-class word token (class > 1).
fn find_word_end_offset(
    bytes: &[u8],
    word_class: impl Fn(&[u8]) -> i32,
    cluster_len: impl Fn(&[u8]) -> usize,
) -> usize {
    if bytes.is_empty() {
        return 0;
    }
    let class = word_class(bytes);
    if class <= 1 {
        return 0;
    }
    let mut i = 0usize;
    while i < bytes.len() {
        let step = cluster_len(&bytes[i..]).max(1).min(bytes.len() - i);
        i += step;
        if i >= bytes.len() || word_class(&bytes[i..]) != class {
            break;
        }
    }
    i
}

/// Pure Safe Rust scan for a thesaurus word (multibyte chars or single-byte word chars).
fn thesaurus_word_len(
    bytes: &[u8],
    char_len: impl Fn(&[u8]) -> usize,
    is_word_byte: impl Fn(u8) -> bool,
) -> usize {
    let mut i = 0usize;
    while i < bytes.len() {
        let size = char_len(&bytes[i..]).max(1).min(bytes.len() - i);
        if size < 2 && !is_word_byte(bytes[i]) {
            break;
        }
        i += size;
    }
    i
}

/// Pure Safe Rust scan skipping non-word (`class <= 1`) characters up to `\n` or end of slice.
fn find_word_start_offset(
    bytes: &[u8],
    word_class: impl Fn(&[u8]) -> i32,
    char_len: impl Fn(&[u8]) -> usize,
) -> usize {
    let mut i = 0usize;
    while i < bytes.len() && bytes[i] != b'\n' && word_class(&bytes[i..]) <= 1 {
        let step = char_len(&bytes[i..]).max(1).min(bytes.len() - i);
        i += step;
    }
    i
}

/// Pure Safe Rust length of `bytes` excluding trailing `\r` and `\n` bytes.
#[inline]
fn trim_trailing_crlf_len(bytes: &[u8]) -> usize {
    let mut end = bytes.len();
    while end > 0 && matches!(bytes[end - 1], b'\n' | b'\r') {
        end -= 1;
    }
    end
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
mod safe_scanner_tests {
    use super::{classify_ctrl_x_key, parse_cpt_max_matches, strip_caret_numbers_slice};

    #[test]
    fn classify_ctrl_x_key_modes() {
        assert_eq!(classify_ctrl_x_key(0, 14), Some(true));
        assert_eq!(classify_ctrl_x_key(0, 15), Some(false));
        assert_eq!(classify_ctrl_x_key(2, 25), Some(true));
        assert_eq!(classify_ctrl_x_key(2, 14), Some(false));
        assert_eq!(classify_ctrl_x_key(13, 15), Some(true));
        assert_eq!(classify_ctrl_x_key(19, 18), Some(true));
        assert_eq!(classify_ctrl_x_key(999, 14), None);
    }

    #[test]
    fn strip_caret_numbers_slice_handles_lists_and_edge_cases() {
        let mut buf = *b".,w^5,b^12,u^,t^3x,i^0";
        let len = strip_caret_numbers_slice(&mut buf);
        assert_eq!(&buf[..len], b".,w,b,u^,t^3x,i");

        let mut single = *b"o^42";
        let len = strip_caret_numbers_slice(&mut single);
        assert_eq!(&single[..len], b"o");

        let mut empty = [];
        assert_eq!(strip_caret_numbers_slice(&mut empty), 0);
    }

    #[test]
    fn parse_cpt_max_matches_cases() {
        assert_eq!(parse_cpt_max_matches(b"w^10"), Some(10));
        assert_eq!(parse_cpt_max_matches(b"b^0"), Some(0));
        assert_eq!(parse_cpt_max_matches(b"o^ 25abc"), Some(25));
        assert_eq!(parse_cpt_max_matches(b"u^-3"), Some(-3));
        assert_eq!(parse_cpt_max_matches(b"w^"), Some(0));
        assert_eq!(parse_cpt_max_matches(b"w"), None);
        assert_eq!(parse_cpt_max_matches(b""), None);
    }
}

/// Copy `src` bytes into `out[pos..limit]` and return the updated cursor position.
fn append_bytes_bounded(out: &mut [u8], pos: usize, src: &[u8]) -> usize {
    let limit = out.len().saturating_sub(1);
    let avail = limit.saturating_sub(pos);
    let n = src.len().min(avail);
    out[pos..pos + n].copy_from_slice(&src[..n]);
    pos + n
}

/// Pure Safe Rust formatter for `"E684: List index out of range: <index>"`.
fn format_index_error_into<const N: usize>(out: &mut [u8; N], index: i32) -> usize {
    crate::message::format_into_stack_buf(
        out,
        format_args!("E684: List index out of range: {}", i64::from(index)),
    )
}

/// Pure Safe Rust byte-preserving formatter for `"<lead> [<]<name>"` completion filename status.
fn format_completion_filename_into(
    out: &mut [u8],
    lead: &[u8],
    truncated: bool,
    name: &[u8],
) -> usize {
    if out.is_empty() {
        return 0;
    }
    let mut pos = 0;
    pos = append_bytes_bounded(out, pos, lead);
    pos = append_bytes_bounded(out, pos, b" ");
    if truncated {
        pos = append_bytes_bounded(out, pos, b"<");
    }
    pos = append_bytes_bounded(out, pos, name);
    out[pos] = 0;
    pos
}

/// Pure Safe Rust byte-preserving formatter for completion scan progress messages.
fn format_scan_progress_into(out: &mut [u8], prefix: &[u8], name: Option<&[u8]>) -> usize {
    if out.is_empty() {
        return 0;
    }
    let mut pos = append_bytes_bounded(out, 0, prefix);
    if let Some(name) = name {
        pos = append_bytes_bounded(out, pos, name);
    }
    out[pos] = 0;
    pos
}

/// Pure Safe Rust formatter for the insert-completion status reference (`"match N of M"` or `"match N"`).
fn format_match_reference_into<const N: usize>(
    out: &mut [u8; N],
    number: i32,
    count: i32,
) -> usize {
    if count > 0 {
        crate::message::format_into_stack_buf(out, format_args!("match {number} of {count}"))
    } else {
        crate::message::format_into_stack_buf(out, format_args!("match {number}"))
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
            let got = arena.get_cstr(*p).unwrap();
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
        let got = arena.get_cstr(p).unwrap();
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
            assert_eq!(arena.get_match(m).unwrap().score, expected_score);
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

    #[test]
    fn prefix_eq_n_matches_strncmp_semantics() {
        assert!(prefix_eq_n(b"foobar", b"foobaz", 5));
        assert!(!prefix_eq_n(b"foobar", b"foobaz", 6));
        assert!(!prefix_eq_n(b"foo", b"foobar", 4));
        assert!(prefix_eq_n(b"foo", b"foo", 10));
        assert!(prefix_eq_n(b"", b"abc", 0));
    }

    #[test]
    fn count_and_validate_cpt_builtin_word_sources() {
        assert_eq!(count_cpt_sources_bytes(b".,w,b,u,t"), 5);
        assert_eq!(count_cpt_sources_bytes(b" , .,kfoo\\,bar, t "), 3);
        assert_eq!(count_cpt_sources_bytes(b""), 0);

        assert!(cpt_only_builtin_word_sources_bytes(
            b".,w,b,u,U,k/tmp/a\\,b,i,d,]",
            false,
            false
        ));
        assert!(cpt_only_builtin_word_sources_bytes(b".,t,s", false, false));
        assert!(!cpt_only_builtin_word_sources_bytes(b".,t", true, false));
        assert!(!cpt_only_builtin_word_sources_bytes(b".,s", false, true));
        assert!(!cpt_only_builtin_word_sources_bytes(b".,o", false, false));
    }

    #[test]
    fn common_utf8_prefix_and_compl_key_helpers() {
        assert_eq!(common_utf8_prefix_len(b"hello", b"help"), 3);
        assert_eq!(
            common_utf8_prefix_len("한글abc".as_bytes(), "한자abc".as_bytes()),
            3
        );
        assert_eq!(common_utf8_prefix_len(b"", b"abc"), 0);

        assert_eq!(compl_key_direction(0, true, 1, 3, false), -1);
        assert_eq!(compl_key_direction(0, true, 4, 3, false), 1);
        assert_eq!(compl_key_direction(16, false, 0, 0, false), -1);
        assert_eq!(compl_key_direction(14, false, 0, 0, false), 1);
        assert_eq!(compl_key_direction(0, false, 0, 0, true), -1);

        assert_eq!(compl_page_count(10), 8);
        assert_eq!(compl_page_count(3), 3);
        assert_eq!(compl_page_count(1), 1);
    }

    #[test]
    fn complete_slash_normalization_and_fuzzy_file_leader_split() {
        assert_eq!(
            CompleteSlashMode::from_opt_byte(b's').separator(b'\\'),
            b'/'
        );
        assert_eq!(
            CompleteSlashMode::from_opt_byte(b'b').separator(b'/'),
            b'\\'
        );
        assert_eq!(CompleteSlashMode::from_opt_byte(0).separator(b'/'), b'/');

        let mut p1 = *b"dir\\sub\\file";
        normalize_path_slashes_in_place(&mut p1, CompleteSlashMode::ForwardSlash);
        assert_eq!(&p1, b"dir/sub/file");

        let mut p2 = *b"dir/sub/file";
        normalize_path_slashes_in_place(&mut p2, CompleteSlashMode::Backslash);
        assert_eq!(&p2, b"dir\\sub\\file");

        assert_eq!(
            split_fuzzy_file_leader(b"main.rs", b'/'),
            FuzzyFileLeaderSplit::NoSeparator
        );
        assert_eq!(
            split_fuzzy_file_leader(b"src/", b'/'),
            FuzzyFileLeaderSplit::TrailingSeparator
        );
        assert_eq!(
            split_fuzzy_file_leader(b"src/input/comp", b'/'),
            FuzzyFileLeaderSplit::PrefixAndTail { prefix_len: 10 }
        );

        let mut buf = [0u8; 16];
        buf[..8].copy_from_slice(b"Fmyfn^10");
        assert!(truncate_cpt_func_at_caret(&mut buf, 8));
        assert_eq!(&buf[..6], b"Fmyfn\0");

        let mut bare = [0u8; 4];
        bare[0] = b'F';
        assert!(!truncate_cpt_func_at_caret(&mut bare, 1));

        assert_eq!(classify_cpt_callback_kind(b"o"), CptCallbackKind::Omni);
        assert_eq!(
            classify_cpt_callback_kind(b"F"),
            CptCallbackKind::CompleteFunc
        );
        assert_eq!(
            classify_cpt_callback_kind(b"F,w"),
            CptCallbackKind::CompleteFunc
        );
        assert_eq!(
            classify_cpt_callback_kind(b"Fmyfn"),
            CptCallbackKind::BufferCallback
        );
        assert_eq!(classify_cpt_callback_kind(b"w"), CptCallbackKind::None);
        assert_eq!(classify_cpt_callback_kind(b""), CptCallbackKind::None);

        let dec = |s: &[u8]| i32::from(s[0]);
        let low = |c: i32| i32::from((c as u8).to_ascii_lowercase());
        let step = |_: &[u8]| 1usize;
        assert_eq!(
            longest_common_prefix_len(b"HelloWorld", b"hellothere", true, dec, low, step),
            5
        );
        assert_eq!(
            longest_common_prefix_len(b"HelloWorld", b"hellothere", false, dec, low, step),
            0
        );
        assert_eq!(
            longest_common_prefix_len(b"abc", b"ab", false, dec, low, step),
            2
        );

        assert_eq!(resolve_cpt_refresh_start_col(0, -3, 10), (-3, true));
        assert_eq!(resolve_cpt_refresh_start_col(0, 5, 10), (-2, false));
        assert_eq!(resolve_cpt_refresh_start_col(1, -1, 10), (10, false));
        assert_eq!(resolve_cpt_refresh_start_col(1, 12, 10), (10, false));
        assert_eq!(resolve_cpt_refresh_start_col(1, 4, 10), (4, false));

        assert_eq!(leading_indent_len(b""), 0);
        assert_eq!(leading_indent_len(b"abc"), 0);
        assert_eq!(leading_indent_len(b" \t  abc"), 4);
        assert_eq!(leading_indent_len(b"\t\t"), 2);

        assert_eq!(count_clusters(b"", |_| 1), 0);
        assert_eq!(count_clusters(b"hello", |_| 1), 5);
        assert_eq!(
            count_clusters("한글a".as_bytes(), |s| {
                core::str::from_utf8(s)
                    .ok()
                    .and_then(|t| t.chars().next())
                    .map_or(1, char::len_utf8)
            }),
            3
        );
        assert_eq!(infercase_add_flags(false, false), 0);
        assert_eq!(infercase_add_flags(true, false), 4);
        assert_eq!(infercase_add_flags(false, true), 16);
        assert_eq!(infercase_add_flags(true, true), 20);

        let ascii_class = |s: &[u8]| {
            if s[0].is_ascii_alphanumeric() { 2 } else { 1 }
        };
        assert_eq!(find_word_end_offset(b"hello world", ascii_class, |_| 1), 5);
        assert_eq!(find_word_end_offset(b"  hello", ascii_class, |_| 1), 0);
        assert_eq!(find_word_end_offset(b"", ascii_class, |_| 1), 0);

        assert_eq!(
            thesaurus_word_len(
                b"alpha_1, beta",
                |_| 1,
                |b| b.is_ascii_alphanumeric() || b == b'_'
            ),
            7
        );
        assert_eq!(
            thesaurus_word_len(b",beta", |_| 1, |b| b.is_ascii_alphabetic()),
            0
        );

        assert_eq!(find_word_start_offset(b"  ,hello", ascii_class, |_| 1), 3);
        assert_eq!(find_word_start_offset(b"  \nhello", ascii_class, |_| 1), 2);
        assert_eq!(find_word_start_offset(b"", ascii_class, |_| 1), 0);

        assert_eq!(trim_trailing_crlf_len(b"hello\r\n"), 5);
        assert_eq!(trim_trailing_crlf_len(b"hello\n\r\n"), 5);
        assert_eq!(trim_trailing_crlf_len(b"\r\n"), 0);
        assert_eq!(trim_trailing_crlf_len(b"hello"), 5);
    }

    #[test]
    fn complete_runtime_state_guards_and_timeout_backoff() {
        let state = CompleteRuntimeState::new();
        assert!(!state.should_check_keys(3));
        assert!(!state.should_check_keys(3));
        assert!(state.should_check_keys(3));
        assert!(!state.should_check_keys(3));

        state.record_elapsed_ms(50);
        assert!(!state.time_expired.get());
        assert_eq!(state.timeout_ms.get(), 80);

        state.record_elapsed_ms(81);
        assert!(state.time_expired.get());
        assert_eq!(state.timeout_ms.get(), 40);

        state.timeout_ms.set(5);
        state.record_elapsed_ms(10);
        assert_eq!(state.timeout_ms.get(), 5);

        let g1 = CompletionEventGuard::try_enter().expect("first enter succeeds");
        assert!(CompletionEventGuard::try_enter().is_none());
        drop(g1);
        assert!(CompletionEventGuard::try_enter().is_some());

        compl_state(|s| s.timeout_ms.set(80));
        {
            let _t = TimeoutOverrideGuard::push(200);
            assert_eq!(compl_state(|s| s.timeout_ms.get()), 200);
        }
        assert_eq!(compl_state(|s| s.timeout_ms.get()), 80);
    }

    #[test]
    fn apply_infercase_handles_shorter_equal_longer_and_empty_completions() {
        let run = |text: &str, orig: &str| -> String {
            let mut wide: Vec<i32> = text.chars().map(|c| c as i32).collect();
            let orig_v: Vec<i32> = orig.chars().map(|c| c as i32).collect();
            apply_infercase(
                &mut wide,
                &orig_v,
                |c| char::from_u32(c as u32).is_some_and(char::is_lowercase),
                |c| char::from_u32(c as u32).is_some_and(char::is_uppercase),
                |c| {
                    char::from_u32(c as u32)
                        .and_then(|ch| ch.to_lowercase().next())
                        .map_or(c, |ch| ch as i32)
                },
                |c| {
                    char::from_u32(c as u32)
                        .and_then(|ch| ch.to_uppercase().next())
                        .map_or(c, |ch| ch as i32)
                },
            );
            wide.into_iter()
                .filter_map(|c| char::from_u32(c as u32))
                .collect()
        };

        // Bug #53: completion shorter than original word (orig.len() > wide.len()).
        assert_eq!(run("BIG", "verylongword"), "big");
        assert_eq!(run("big", "VERYLONGWORD"), "BIG");
        assert_eq!(run("BIG", "Verylongword"), "Big");

        // Completion longer than original word (orig.len() < wide.len()).
        assert_eq!(run("SUPERLONGWORD", "short"), "superlongword");
        assert_eq!(run("superlongword", "SHORT"), "SUPERLONGWORD");
        assert_eq!(run("SUPERLONGWORD", "Short"), "Superlongword");
        assert_eq!(run("superlongword", "Short"), "Superlongword");

        // Empty edge cases.
        assert_eq!(run("", "verylongword"), "");
        assert_eq!(run("BIG", ""), "BIG");
    }

    #[test]
    fn complete_runtime_state_positions_continuations_and_mode_predicates() {
        let state = CompleteRuntimeState::new();
        assert_eq!(state.direction.get(), 1);
        assert_eq!(state.shown_direction.get(), 1);
        assert_eq!(state.source_index.get(), -1);
        assert_eq!(state.selected.get(), -1);
        assert!(!state.started.get());
        assert!(!state.autocomplete.get());

        state.update_start_position(|p| {
            p.line = 12;
            p.col = 7;
        });
        assert_eq!(state.start_position.get().line, 12);
        assert_eq!(state.start_position.get().col, 7);

        state.or_continuation(1 | 16 | 32);
        assert_eq!(state.continuation.get(), 49);
        state.clear_continuation(16);
        assert_eq!(state.continuation.get(), 33);

        state.add_best_count(2);
        state.add_best_count(3);
        assert_eq!(state.best_count.get(), 5);

        // Verify safe public mode & continuation predicates on thread-local state.
        compl_state(|s| {
            s.mode.set(0);
            s.continuation.set(0);
            s.started.set(false);
            s.direction.set(1);
            s.shown_direction.set(1);
        });
        assert!(!reovim_ctrl_x_mode_not_default());
        assert!(tail::reovim_ctrl_x_mode_normal());
        assert!(tail::reovim_compl_dir_forward());
        assert!(tail::reovim_compl_shows_dir_forward());
        assert!(!tail::reovim_ins_compl_active());

        compl_state(|s| {
            s.mode.set(13);
            s.or_continuation(1 | 32);
            s.started.set(true);
            s.shown_direction.set(-1);
        });
        assert!(reovim_ctrl_x_mode_not_default());
        assert!(tail::reovim_ctrl_x_mode_omni());
        assert!(reovim_compl_status_local());
        assert!(tail::reovim_compl_status_adding());
        assert!(tail::reovim_ins_compl_active());
        assert!(tail::reovim_compl_shows_dir_backward());
        tail::reovim_compl_status_clear();
        assert!(!reovim_compl_status_local());
        assert!(!tail::reovim_compl_status_adding());

        // Restore defaults for sibling tests on the same thread.
        compl_state(|s| {
            s.mode.set(0);
            s.started.set(false);
            s.shown_direction.set(1);
        });
    }

    #[test]
    fn quote_meta_and_dict_pattern_builders_match_c_escaping() {
        assert!(should_quote_meta_byte(b'.', true, false));
        assert!(!should_quote_meta_byte(b'.', false, false));
        assert!(!should_quote_meta_byte(b'.', true, true));
        assert!(should_quote_meta_byte(b'\\', false, false));
        assert!(!should_quote_meta_byte(b'\\', true, true));
        assert!(should_quote_meta_byte(b'^', false, true));
        assert!(should_quote_meta_byte(b'$', false, true));

        let quoted = quote_meta_into(b"\\<", b"a.b*c^$", b"\\k", true, false, |_| 1);
        assert_eq!(quoted, b"\\<a\\.b\\*c\\^\\$\\k");

        let nomagic = quote_meta_into(b"", b"a.b\\c$", b"", false, false, |_| 1);
        assert_eq!(nomagic, b"a.b\\\\c\\$");

        let dict = quote_meta_into(b"", b"a.b\\c^$", b"", true, true, |_| 1);
        assert_eq!(dict, b"a.b\\c\\^\\$");

        // Multi-byte cluster stays intact without escaping interior bytes.
        let utf8_input = "é.".as_bytes();
        let utf8_quoted = quote_meta_into(b"\\<", utf8_input, b"", true, false, |s| {
            if s[0] >= 0x80 { 2 } else { 1 }
        });
        assert_eq!(utf8_quoted, b"\\<\xc3\xa9\\.");

        assert_eq!(
            build_whole_line_dict_pattern(b"foo\\\\bar"),
            b"^\\s*\\zs\\Vfoo\\\\bar\0"
        );
    }

    #[test]
    fn complete_runtime_state_sources_vec_lifecycle() {
        let state = CompleteRuntimeState::new();
        assert!(!state.has_sources());
        assert!(!state.any_source_refresh_always());
        assert_eq!(state.source_at(0), None);

        state.init_sources(vec![
            Source {
                refresh_always: false,
                start_column: 2,
                maximum_matches: 10,
                started: 100,
                flag: b'.' as i8,
            },
            Source {
                refresh_always: true,
                start_column: -3,
                maximum_matches: 0,
                started: 0,
                flag: b'F' as i8,
            },
        ]);
        assert!(state.has_sources());
        assert_eq!(state.source_count.get(), 2);
        assert!(state.any_source_refresh_always());
        assert_eq!(state.source_at(0).unwrap().maximum_matches, 10);
        assert_eq!(state.source_at(2), None);

        state.with_source_mut(1, |src| {
            src.refresh_always = false;
            src.start_column = 4;
        });
        assert!(!state.any_source_refresh_always());
        assert_eq!(state.source_at(1).unwrap().start_column, 4);

        state.clear_sources();
        assert!(!state.has_sources());
        assert_eq!(state.source_count.get(), 0);
        assert_eq!(state.source_index.get(), -1);
    }

    #[test]
    fn complete_runtime_state_popup_and_glob_helpers() {
        assert_eq!(build_fuzzy_file_glob_pattern(b"src/ui/"), b"src/ui/*");
        assert_eq!(build_fuzzy_file_glob_pattern(b""), b"*");

        let state = CompleteRuntimeState::new();
        assert!(!state.has_popup_array());

        let mut a = b"alpha\0".to_vec();
        let mut b = b"beta\0".to_vec();
        let mut c = b"gamma\0".to_vec();
        let mk = |p: *mut u8| PopupItem {
            text: p,
            kind: ptr::null_mut(),
            extra: ptr::null_mut(),
            info: ptr::null_mut(),
            source_index: 0,
            abbreviation_highlight: 0,
            kind_highlight: 0,
        };
        state.popup_items.borrow_mut().extend([
            mk(a.as_mut_ptr()),
            mk(b.as_mut_ptr()),
            mk(c.as_mut_ptr()),
        ]);
        state.popup_count.set(2);
        state.popup_active.set(true);

        assert!(state.has_popup_array());
        assert_eq!(state.find_popup_match_index(b.as_ptr(), ptr::null()), 1);
        assert_eq!(state.find_popup_match_index(ptr::null(), a.as_ptr()), 0);
        // Respects `popup_count` bound (2), so index 2 is not matched.
        assert_eq!(state.find_popup_match_index(c.as_ptr(), ptr::null()), -1);

        state.release_popup_items();
        assert!(!state.has_popup_array());
        assert!(state.popup_items.borrow().is_empty());
    }

    #[test]
    fn complete_runtime_state_match_and_window_cells_default_null() {
        let state = CompleteRuntimeState::new();
        assert!(state.first_match.get().is_null());
        assert!(state.curr_match.get().is_null());
        assert!(state.shown_match.get().is_null());
        assert!(state.old_match.get().is_null());
        assert!(state.curr_win.get().is_null());
        assert!(state.curr_buf.get().is_null());
        assert!(state.scan_window.get().is_null());
        assert!(state.pattern.get().data.is_null());
        assert_eq!(state.pattern.get().size, 0);
        assert!(state.source_pattern.get().data.is_null());
        assert_eq!(state.source_pattern.get().size, 0);
    }

    #[test]
    fn encode_wide_chars_into_vec_encodes_ascii_and_multibyte() {
        let encoded = encode_wide_chars_into_vec(&[b'H' as i32, 0x00E9, 0x1F600], |ch, dst| {
            let s = char::from_u32(ch as u32).unwrap().encode_utf8(dst);
            s.len()
        });
        assert_eq!(encoded, "Hé😀".as_bytes());
        assert!(encode_wide_chars_into_vec(&[], |_, _| 0).is_empty());
    }

    #[test]
    fn format_match_reference_and_empty_saved_event_are_safe() {
        let mut buf = [0xAAu8; 81];
        let n = format_match_reference_into(&mut buf, 3, 12);
        assert_eq!(&buf[..n], b"match 3 of 12");
        assert_eq!(buf[n], 0);

        let n2 = format_match_reference_into(&mut buf, 7, 0);
        assert_eq!(&buf[..n2], b"match 7");
        assert_eq!(buf[n2], 0);

        let mut tiny = [0xAAu8; 8];
        let n3 = format_match_reference_into(&mut tiny, 12, 34);
        assert_eq!(n3, 7);
        assert_eq!(&tiny[..8], b"match 1\0");

        let mut state = CompleteRuntimeState::new();
        assert!(state.leader.get_mut().data.is_null());
        assert!(state.orig_text.get_mut().data.is_null());
        assert!(state.adjusted_leader.get_mut().data.is_null());
        assert_eq!(state.cfu_cb.get_mut().kind, 0);
        assert_eq!(state.ofu_cb.get_mut().kind, 0);
        assert_eq!(state.tsrfu_cb.get_mut().kind, 0);
        assert_eq!(state.match_reference.get_mut()[0], 0);
        assert!(!state.next_state.get_mut().found_all);

        let ev = crate::input::empty_saved_event();
        assert!(!ev.saved);
        assert!(ev.table.array.is_null());
        assert!(ev.table.smallarray.iter().all(|slot| slot.is_empty()));
    }

    #[test]
    fn completion_message_formatters_preserve_bytes_and_truncate_safely() {
        let mut err = [0xAAu8; 64];
        let n = format_index_error_into(&mut err, -3);
        assert_eq!(&err[..n], b"E684: List index out of range: -3");
        assert_eq!(err[n], 0);

        let mut fname = [0xAAu8; 64];
        let n1 = format_completion_filename_into(&mut fname, b"match 1 of 2", false, b"foo.rs");
        assert_eq!(&fname[..n1], b"match 1 of 2 foo.rs");
        assert_eq!(fname[n1], 0);

        let n2 = format_completion_filename_into(&mut fname, b"match 1", true, b"bar/\xFF.rs");
        assert_eq!(&fname[..n2], b"match 1 <bar/\xFF.rs");
        assert_eq!(fname[n2], 0);

        let mut tiny = [0xAAu8; 10];
        let n3 = format_completion_filename_into(&mut tiny, b"match 1", true, b"longname");
        assert_eq!(n3, 9);
        assert_eq!(&tiny[..10], b"match 1 <\0");

        let mut scan = [0xAAu8; 64];
        let s1 = format_scan_progress_into(&mut scan, b"Scanning dictionary: ", Some(b"/tmp/d"));
        assert_eq!(&scan[..s1], b"Scanning dictionary: /tmp/d");
        assert_eq!(scan[s1], 0);

        let s2 = format_scan_progress_into(&mut scan, b"Scanning tags.", None);
        assert_eq!(&scan[..s2], b"Scanning tags.");
        assert_eq!(scan[s2], 0);
    }
}
