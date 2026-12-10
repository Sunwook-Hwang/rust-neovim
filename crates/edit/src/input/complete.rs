//! Insert completion predicates and match ownership borrow the native completion state.
// Native callbacks can change the interrupt flag through raw host pointers.
#![allow(clippy::while_immutable_condition)]
use crate::{
    cursor::{
        buf_line_count, buf_line_len, check_cursor, curbuf, cursor_pos, curwin, win_flags_and_not,
        win_redraw, with_cursor_mut,
    },
    decoration::ApiString,
    value::{Callback, Dict, DictMut, DictRef, EvalArgs, List, ListMut, Value, ValueMut, ValueRef},
};
use core::sync::atomic::{AtomicBool, Ordering};
use core::{
    cmp::Reverse,
    ffi::{CStr, c_void},
    hash::{BuildHasher, Hash, Hasher},
    ptr::{self, NonNull},
};
use reovim_state::typed_refs::{
    BufferIter, BufferRef, BufferTag, FieldOffset, LiveBuffer, LiveBufferMut, LiveRef, LiveRefMut,
    LiveWindow, TypedRef, WindowIter, WindowRef, WindowTag, buf, win,
};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap},
};

/// Safe interior-mutable cell exposing a stable `*mut T` slot for retired C/ABI bridges
/// while keeping typed Rust reads/writes 100% Safe Rust.
pub(super) struct StateCell<T>(Cell<T>);

impl<T> StateCell<T> {
    const fn new(value: T) -> Self {
        Self(Cell::new(value))
    }

    #[inline(always)]
    pub(super) fn get(&self) -> *mut T {
        self.0.as_ptr()
    }

    #[inline(always)]
    pub(super) fn read(&self) -> T
    where
        T: Copy,
    {
        self.0.get()
    }

    #[inline(always)]
    pub(super) fn write(&self, value: T) {
        self.0.set(value);
    }

    #[cfg(test)]
    pub(super) fn get_mut(&mut self) -> &mut T {
        self.0.get_mut()
    }
}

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
    pub(super) scan_window: Cell<Option<WindowRef>>,
    pub(super) first_match: Cell<*mut Match>,
    pub(super) curr_match: Cell<*mut Match>,
    pub(super) shown_match: Cell<*mut Match>,
    pub(super) old_match: Cell<*mut Match>,
    pub(super) pattern: Cell<ApiString>,
    pub(super) source_pattern: Cell<ApiString>,
    pub(super) leader: StateCell<ApiString>,
    pub(super) orig_text: StateCell<ApiString>,
    pub(super) adjusted_leader: StateCell<ApiString>,
    expand: StateCell<retired::Expand>,
    pub(super) cfu_cb: StateCell<Callback>,
    pub(super) ofu_cb: StateCell<Callback>,
    pub(super) tsrfu_cb: StateCell<Callback>,
    pub(super) next_state: StateCell<NextState>,
    next_source_buf: RefCell<Vec<u8>>,
    next_source_offset: Cell<usize>,
    next_dict_buf: RefCell<Option<Vec<u8>>>,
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
            scan_window: Cell::new(None),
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
            leader: StateCell::new(retired::EMPTY_STRING),
            orig_text: StateCell::new(retired::EMPTY_STRING),
            adjusted_leader: StateCell::new(retired::EMPTY_STRING),
            expand: StateCell::new(retired::Expand([0; retired::EXPAND_SIZE])),
            cfu_cb: StateCell::new(retired::EMPTY_CALLBACK),
            ofu_cb: StateCell::new(retired::EMPTY_CALLBACK),
            tsrfu_cb: StateCell::new(retired::EMPTY_CALLBACK),
            next_state: StateCell::new(NextState {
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
            next_source_buf: RefCell::new(Vec::new()),
            next_source_offset: Cell::new(0),
            next_dict_buf: RefCell::new(None),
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

    fn set_next_source(&self, bytes: Vec<u8>) {
        *self.next_source_buf.borrow_mut() = bytes;
        self.next_source_offset.set(0);
    }

    fn next_source_tail(&self) -> Vec<u8> {
        let off = self.next_source_offset.get();
        self.next_source_buf
            .borrow()
            .get(off..)
            .unwrap_or(&[])
            .to_vec()
    }

    fn next_source_first(&self) -> Option<u8> {
        let off = self.next_source_offset.get();
        self.next_source_buf.borrow().get(off).copied()
    }

    fn next_source_is_empty(&self) -> bool {
        self.next_source_offset.get() >= self.next_source_buf.borrow().len()
    }

    fn advance_next_source(&self, delta: usize) {
        self.next_source_offset
            .set(self.next_source_offset.get() + delta);
    }

    fn set_next_dict(&self, bytes: Option<Vec<u8>>) {
        *self.next_dict_buf.borrow_mut() = bytes;
    }

    fn take_next_dict(&self) -> Option<Vec<u8>> {
        self.next_dict_buf.borrow_mut().take()
    }

    fn set_active_target(&self, win: WindowRef, win_buf: Option<BufferRef>) {
        self.curr_win.set(win.as_ptr());
        self.curr_buf
            .set(win_buf.map_or(ptr::null_mut(), BufferRef::as_ptr));
    }

    fn clear_active_target(&self) {
        self.curr_win.set(ptr::null_mut());
        self.curr_buf.set(ptr::null_mut());
    }

    fn is_active_in(&self, win: WindowRef, win_buf: Option<BufferRef>) -> bool {
        self.started.get()
            && win.as_ptr() == self.curr_win.get()
            && win_buf.is_some_and(|b| b.as_ptr() == self.curr_buf.get())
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

#[inline]
fn api_bytes<'a>(string: ApiString) -> &'a [u8] {
    if string.data.is_null() || string.size == 0 {
        &[]
    } else {
        // SAFETY: `ApiString::data` points to `string.size` readable bytes while live.
        unsafe { core::slice::from_raw_parts(string.data, string.size) }
    }
}

/// # Safety
/// If `ptr` is non-null, it must point to a NUL-terminated C string valid for `'a`.
#[inline]
unsafe fn cstr_bytes_opt<'a>(ptr: *const u8) -> Option<&'a [u8]> {
    if ptr.is_null() {
        None
    } else {
        // SAFETY: Caller guarantees `ptr` points to a NUL-terminated C string valid for `'a`.
        Some(unsafe { CStr::from_ptr(ptr.cast()).to_bytes() })
    }
}

#[inline]
fn first_match() -> Option<LiveMatch> {
    LiveMatch::from_ptr(compl_first_match())
}

#[inline]
fn curr_match() -> Option<LiveMatch> {
    LiveMatch::from_ptr(compl_curr_match())
}

#[inline]
fn shown_match() -> Option<LiveMatch> {
    LiveMatch::from_ptr(compl_shown_match())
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

#[inline]
fn nul_trimmed(bytes: &[u8]) -> &[u8] {
    let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    &bytes[..len]
}

#[derive(Default)]
struct ComplIndex {
    by_text: HashMap<Box<[u8]>, *mut Match, FnvBuildHasher>,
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

fn compl_index_rebuild(first: Option<LiveMatch>) {
    COMPL_INDEX.with_borrow_mut(|idx| {
        idx.by_text.clear();
        idx.fuzzy_tails.clear();
        idx.fuzzy_valid = false;
        let mut cur = first;
        while let Some(node) = cur {
            if !node.is_original() {
                let key = nul_trimmed(node.text_bytes());
                if !idx.by_text.contains_key(key) {
                    idx.by_text
                        .insert(key.to_vec().into_boxed_slice(), node.as_ptr());
                }
            }
            cur = node.next();
            if cur == first {
                break;
            }
        }
    });
}

#[inline]
fn compl_index_find(bytes: &[u8]) -> Option<LiveMatch> {
    let key = nul_trimmed(bytes);
    COMPL_INDEX
        .with_borrow(|idx| idx.by_text.get(key).copied())
        .and_then(LiveMatch::from_ptr)
}

#[inline]
fn compl_index_insert_text(bytes: &[u8], entry: LiveMatch) {
    let key = nul_trimmed(bytes);
    COMPL_INDEX.with_borrow_mut(|idx| {
        if !idx.by_text.contains_key(key) {
            idx.by_text
                .insert(key.to_vec().into_boxed_slice(), entry.as_ptr());
        }
    });
}

/// Returns the node after which `entry` (with `score`) should be inserted to keep
/// the list after `first` sorted in descending `score` order (ties in insertion order),
/// and records `entry` as the new tail for `score`.
fn compl_index_fuzzy_insert_after(first: LiveMatch, score: i32, entry: LiveMatch) -> LiveMatch {
    COMPL_INDEX.with_borrow_mut(|idx| {
        if !idx.fuzzy_valid {
            idx.fuzzy_tails.clear();
            let mut cur = first.next();
            while let Some(node) = cur
                && node != first
            {
                idx.fuzzy_tails
                    .insert(Reverse(node.get().score), node.as_ptr());
                cur = node.next();
            }
            idx.fuzzy_valid = true;
        }
        let after = idx
            .fuzzy_tails
            .range(..=Reverse(score))
            .next_back()
            .and_then(|(_, &node)| LiveMatch::from_ptr(node))
            .unwrap_or(first);
        idx.fuzzy_tails.insert(Reverse(score), entry.as_ptr());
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

    fn locate(&self, ptr: *const Match) -> Option<(usize, usize)> {
        if ptr.is_null() {
            return None;
        }
        let addr = ptr as usize;
        let stride = core::mem::size_of::<Match>();
        for (chunk_idx, chunk) in self.chunks.iter().enumerate() {
            let start = chunk.as_ptr() as usize;
            let end = start + chunk.len() * stride;
            if addr >= start && addr < end && (addr - start).is_multiple_of(stride) {
                return Some((chunk_idx, (addr - start) / stride));
            }
        }
        None
    }

    fn get_match(&self, ptr: *const Match) -> Option<&Match> {
        let (chunk_idx, slot_idx) = self.locate(ptr)?;
        self.chunks.get(chunk_idx)?.get(slot_idx)
    }

    fn get_match_mut(&mut self, ptr: *const Match) -> Option<&mut Match> {
        let (chunk_idx, slot_idx) = self.locate(ptr)?;
        self.chunks.get_mut(chunk_idx)?.get_mut(slot_idx)
    }

    fn owns_match(&self, ptr: *const Match) -> bool {
        self.locate(ptr).is_some()
    }

    fn clear(&mut self) {
        self.clear_with(host::clear_tv);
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
    entry: LiveMatch,
    score: i32,
    orig_idx: u32,
}

thread_local! {
    static MATCH_ARENA: RefCell<MatchArena> = const { RefCell::new(MatchArena::new()) };
    static MATCH_SORT_BUF: RefCell<Vec<MatchSortItem>> = const { RefCell::new(Vec::new()) };
    static MATCH_SORT_SCRATCH: RefCell<Vec<MatchSortItem>> = const { RefCell::new(Vec::new()) };
    static ADD_TV_SCRATCH: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static INFERCASE_SCRATCH: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static NEXT_WORD_SCRATCH: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

const MAX_RETAINED_SCRATCH_CAP: usize = 4096;

fn clear_scratch_vec<T>(cell: &'static std::thread::LocalKey<RefCell<Vec<T>>>) {
    cell.with_borrow_mut(|buf| {
        buf.clear();
        if buf.capacity() > MAX_RETAINED_SCRATCH_CAP {
            buf.shrink_to(MAX_RETAINED_SCRATCH_CAP);
        }
    });
}

#[inline]
fn match_arena_clear() {
    MATCH_ARENA.with_borrow_mut(MatchArena::clear);
    clear_scratch_vec(&MATCH_SORT_BUF);
    clear_scratch_vec(&MATCH_SORT_SCRATCH);
    clear_scratch_vec(&ADD_TV_SCRATCH);
    clear_scratch_vec(&INFERCASE_SCRATCH);
    clear_scratch_vec(&NEXT_WORD_SCRATCH);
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
fn match_arena_alloc_match(item: Match) -> LiveMatch {
    let ptr = MATCH_ARENA.with_borrow_mut(|arena| arena.alloc_match(item));
    LiveMatch::from_ptr(ptr).expect("arena-allocated Match is non-null")
}

#[repr(C)]
#[derive(Clone, Copy)]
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
#[derive(Clone, Copy)]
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

impl NextState {
    const fn zeroed() -> Self {
        Self {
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
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct LiveMatch(NonNull<Match>);

enum MatchCstrSlot {
    Filename,
    Display(usize),
}

impl LiveMatch {
    #[inline]
    fn from_ptr(ptr: *mut Match) -> Option<Self> {
        NonNull::new(ptr).map(Self)
    }

    #[inline]
    fn as_ptr(self) -> *mut Match {
        self.0.as_ptr()
    }

    #[inline]
    fn get(self) -> Match {
        MATCH_ARENA.with_borrow(|arena| {
            *arena
                .get_match(self.0.as_ptr())
                .expect("LiveMatch must belong to MATCH_ARENA")
        })
    }

    #[inline]
    fn update(self, f: impl FnOnce(&mut Match)) {
        MATCH_ARENA.with_borrow_mut(|arena| {
            let slot = arena
                .get_match_mut(self.0.as_ptr())
                .expect("LiveMatch must belong to MATCH_ARENA");
            f(slot);
        });
    }

    #[inline]
    fn next(self) -> Option<Self> {
        Self::from_ptr(self.get().next)
    }

    #[inline]
    fn previous(self) -> Option<Self> {
        Self::from_ptr(self.get().previous)
    }

    #[inline]
    fn matched_next(self) -> Option<Self> {
        Self::from_ptr(self.get().matched_next)
    }

    #[inline]
    fn is_original(self) -> bool {
        self.get().flags & 1 != 0
    }

    #[inline]
    fn text_bytes<'a>(self) -> &'a [u8] {
        api_bytes(self.get().text)
    }

    #[inline]
    fn with_cstr_slot<R>(self, slot: MatchCstrSlot, f: impl FnOnce(&[u8]) -> R) -> R {
        MATCH_ARENA.with_borrow(|arena| {
            let m = arena
                .get_match(self.0.as_ptr())
                .expect("LiveMatch must belong to MATCH_ARENA");
            let ptr = match slot {
                MatchCstrSlot::Filename => m.filename,
                MatchCstrSlot::Display(idx) => m.display[idx],
            };
            f(arena.bytes.get_cstr(ptr).unwrap_or(&[]))
        })
    }

    #[inline]
    fn with_filename_bytes<R>(self, f: impl FnOnce(&[u8]) -> R) -> R {
        self.with_cstr_slot(MatchCstrSlot::Filename, f)
    }

    #[inline]
    fn with_display_bytes<R>(self, idx: usize, f: impl FnOnce(&[u8]) -> R) -> R {
        self.with_cstr_slot(MatchCstrSlot::Display(idx), f)
    }

    #[inline]
    fn set_next(self, next: Option<Self>) {
        self.update(|m| m.next = next.map_or(ptr::null_mut(), Self::as_ptr));
    }

    #[inline]
    fn set_previous(self, previous: Option<Self>) {
        self.update(|m| m.previous = previous.map_or(ptr::null_mut(), Self::as_ptr));
    }

    #[inline]
    fn set_matched_next(self, next: Option<Self>) {
        self.update(|m| m.matched_next = next.map_or(ptr::null_mut(), Self::as_ptr));
    }
}

#[derive(Clone, Copy)]
struct LiveNextState;

impl LiveNextState {
    #[inline]
    fn current() -> Self {
        Self
    }

    #[inline]
    fn get(self) -> NextState {
        compl_state(|s| s.next_state.read())
    }

    #[inline]
    fn update(self, f: impl FnOnce(&mut NextState)) {
        compl_state(|s| {
            let mut ns = s.next_state.read();
            f(&mut ns);
            s.next_state.write(ns);
        });
    }

    #[inline]
    fn cur_pos(self) -> crate::value::mbyte::Position {
        let ns = self.get();
        if compl_state(|s| s.direction.get()) == 1 {
            ns.last_position
        } else {
            ns.first_position
        }
    }

    #[inline]
    fn set_cur_pos(self, pos: crate::value::mbyte::Position) {
        let forward = compl_state(|s| s.direction.get()) == 1;
        self.update(|ns| {
            if forward {
                ns.last_position = pos;
            } else {
                ns.first_position = pos;
            }
        });
    }
}

pub(crate) mod host {
    pub use super::retired::host_retired::*;
    use super::*;

    pub(crate) use crate::cursor::check_cursor;
    pub(crate) use crate::input::mapping::host::dictionary_string;

    #[derive(Clone, Copy)]
    pub(super) struct ComplGlobals {
        pub(super) ignore_case: bool,
        pub(super) smart_case: i32,
        pub(super) wrap_scan: i32,
        pub(super) infer_case: bool,
        pub(super) interrupted: bool,
        pub(super) autocomplete_delay: i64,
        pub(super) global_autocomplete: bool,
        pub(super) timeout_option: i64,
        pub(super) autocomplete_timeout: i64,
        pub(super) global_flags: u32,
        pub(super) file_ignore_case: bool,
        pub(super) wild_ignore_case: bool,
        pub(super) show_mode_option: i32,
        pub(super) paste_mode: bool,
        pub(super) join_spaces: bool,
        pub(super) error_silent: bool,
        pub(super) assert_failure: bool,
        pub(super) did_error: bool,
        pub(super) requested: i32,
        pub(super) popup_wants_active: bool,
        pub(super) popup_wants_insert: bool,
        pub(super) redraw_disabled: i32,
        pub(super) text_lock: i32,
        pub(super) input_mode: i32,
        pub(super) global_dict_bytes: &'static [u8],
        pub(super) global_tsr_bytes: &'static [u8],
        pub(super) global_thesaurus_bytes: &'static [u8],
        pub(super) global_tfu_nonempty: bool,
        pub(super) global_tsrfu_nonempty: bool,
        pub(super) disable_available: bool,
        pub(super) key_typed: bool,
        pub(super) first_ignored_key: i32,
    }

    impl ComplGlobals {
        #[inline]
        pub(super) fn read() -> Self {
            // SAFETY: Single-threaded editor runtime; all host option/state globals are initialized
            // and this snapshot is not held across option mutations.
            unsafe {
                let g_tfu = *crate::startup::globals_retired::p_tfu
                    .get()
                    .cast_const()
                    .cast::<*const u8>();
                let g_tsrfu = *global_thesaurus();
                let pum_want = reovim_base::editor_globals::PUM_WANT.get();
                Self {
                    ignore_case: *ignore_case() != 0,
                    smart_case: *smart_case(),
                    wrap_scan: *wrap_scan(),
                    infer_case: *infer_case() != 0,
                    interrupted: reovim_base::editor_globals::got_int(),
                    autocomplete_delay: *autocomplete_delay(),
                    global_autocomplete: *global_autocomplete() != 0,
                    timeout_option: *timeout_option(),
                    autocomplete_timeout: *autocomplete_timeout(),
                    global_flags: *global_flags(),
                    file_ignore_case: *file_ignore_case() != 0,
                    wild_ignore_case: *wild_ignore_case() != 0,
                    show_mode_option: *show_mode_option(),
                    paste_mode: *paste_mode() != 0,
                    join_spaces: *join_spaces() != 0,
                    error_silent: reovim_base::editor_globals::emsg_silent() != 0,
                    assert_failure: reovim_base::editor_globals::in_assert_fails(),
                    did_error: reovim_base::editor_globals::did_emsg() != 0,
                    requested: pum_want.item,
                    popup_wants_active: pum_want.active,
                    popup_wants_insert: pum_want.insert,
                    redraw_disabled: reovim_base::editor_globals::redrawing_disabled(),
                    text_lock: *text_lock(),
                    input_mode: *crate::input::state::state_hf::mode(),
                    global_dict_bytes: cstr_bytes_opt(*dictionary_globals()[0]).unwrap_or(&[]),
                    global_tsr_bytes: cstr_bytes_opt(*dictionary_globals()[1]).unwrap_or(&[]),
                    global_thesaurus_bytes: cstr_bytes_opt(g_tsrfu).unwrap_or(&[]),
                    global_tfu_nonempty: !g_tfu.is_null() && *g_tfu != 0,
                    global_tsrfu_nonempty: !g_tsrfu.is_null() && *g_tsrfu != 0,
                    disable_available: *crate::input::buffer::buffer_hf::disable_available(),
                    key_typed: reovim_base::editor_globals::key_typed(),
                    first_ignored_key: crate::input::buffer::buffer_hf::ignored_keys()[0],
                }
            }
        }
    }

    #[derive(Clone, Copy)]
    pub(super) enum GlobalI32 {
        SmartCase,
        WrapScan,
        TextLock,
        RedrawDisabled,
        InputMode,
        IgnoreCase,
    }

    #[inline]
    pub(super) fn set_global_i32(slot: GlobalI32, value: i32) {
        // SAFETY: Single-threaded editor runtime; target slot points to a live global `i32`.
        unsafe {
            match slot {
                GlobalI32::SmartCase => *smart_case() = value,
                GlobalI32::WrapScan => *wrap_scan() = value,
                GlobalI32::TextLock => *text_lock() = value,
                GlobalI32::RedrawDisabled => {
                    reovim_base::editor_globals::set_redrawing_disabled(value)
                }
                GlobalI32::InputMode => {
                    *crate::input::state::state_hf::mode().cast_mut() = value;
                }
                GlobalI32::IgnoreCase => *ignore_case().cast_mut() = value,
            }
        }
    }

    #[inline]
    pub(super) fn leader_api() -> ApiString {
        compl_state(|s| s.leader.read())
    }

    #[inline]
    pub(super) fn set_leader_api(value: ApiString) {
        compl_state(|s| s.leader.write(value));
    }

    #[inline]
    pub(super) fn clear_leader_api() {
        let mut s = leader_api();
        clear_string(&mut s);
        set_leader_api(s);
    }

    #[inline]
    pub(super) fn original_api() -> ApiString {
        compl_state(|s| s.orig_text.read())
    }

    #[inline]
    pub(super) fn set_original_api(value: ApiString) {
        compl_state(|s| s.orig_text.write(value));
    }

    #[inline]
    pub(super) fn clear_original_api() {
        let mut s = original_api();
        clear_string(&mut s);
        set_original_api(s);
    }

    #[inline]
    pub(super) fn adjusted_leader_api() -> ApiString {
        compl_state(|s| s.adjusted_leader.read())
    }

    #[inline]
    pub(super) fn set_adjusted_leader_api(value: ApiString) {
        compl_state(|s| s.adjusted_leader.write(value));
    }

    #[inline]
    pub(super) fn clear_adjusted_leader_api() {
        let mut s = adjusted_leader_api();
        clear_string(&mut s);
        set_adjusted_leader_api(s);
    }

    #[inline]
    pub(super) fn buf_cpt() -> FieldOffset<BufferTag, *mut u8> {
        FieldOffset::new(complete_option_offset())
    }

    #[inline]
    pub(super) fn buf_scanned() -> FieldOffset<BufferTag, bool> {
        FieldOffset::new(buffer_scan_offsets()[1])
    }

    #[inline]
    pub(super) fn buf_ffname() -> FieldOffset<BufferTag, *mut u8> {
        FieldOffset::new(buffer_filename_offset())
    }

    #[inline]
    pub(super) fn buf_local_ac() -> FieldOffset<BufferTag, i32> {
        FieldOffset::new(local_autocomplete_offset())
    }

    #[inline]
    pub(super) fn buf_handle() -> FieldOffset<BufferTag, i32> {
        FieldOffset::new(buffer_handle_offset())
    }

    #[inline]
    pub(super) fn buf_dict() -> FieldOffset<BufferTag, *mut u8> {
        FieldOffset::new(dictionary_offsets()[0])
    }

    #[inline]
    pub(super) fn buf_tsr() -> FieldOffset<BufferTag, *mut u8> {
        FieldOffset::new(dictionary_offsets()[1])
    }

    #[inline]
    pub(super) fn buf_tagfunc() -> FieldOffset<BufferTag, *mut u8> {
        FieldOffset::new(10328)
    }

    #[inline]
    pub(super) fn buf_func_str(index: usize) -> FieldOffset<BufferTag, *mut u8> {
        FieldOffset::new(function_offsets()[index])
    }

    #[inline]
    pub(super) fn buf_func_cb(index: usize) -> FieldOffset<BufferTag, Callback> {
        FieldOffset::new(callback_offsets()[index])
    }

    #[inline]
    pub(super) fn buf_cpt_cbs() -> FieldOffset<BufferTag, *mut Callback> {
        FieldOffset::new(buffer_callbacks_offset())
    }

    #[inline]
    pub(super) fn buf_cpt_cb_count() -> FieldOffset<BufferTag, i32> {
        FieldOffset::new(buffer_callback_count_offset())
    }

    #[inline]
    pub(super) fn buf_infer_case() -> FieldOffset<BufferTag, i32> {
        FieldOffset::new(buffer_infer_case_offset())
    }

    #[inline]
    pub(super) fn buf_memline() -> FieldOffset<BufferTag, *mut c_void> {
        FieldOffset::new(buffer_scan_offsets()[3])
    }

    #[inline]
    pub(super) fn win_spell() -> FieldOffset<WindowTag, i32> {
        FieldOffset::new(spell_offset())
    }

    #[inline]
    pub(super) fn win_preview_scan() -> FieldOffset<WindowTag, bool> {
        FieldOffset::new(window_scan_offsets()[2])
    }

    #[inline]
    pub(super) fn win_row_scan() -> FieldOffset<WindowTag, i32> {
        FieldOffset::new(window_scan_offsets()[3])
    }

    #[inline]
    pub(super) fn win_col_scan() -> FieldOffset<WindowTag, i32> {
        FieldOffset::new(window_scan_offsets()[4])
    }

    #[inline]
    pub(super) fn live_ref<'a, Tag>(r: TypedRef<Tag>) -> LiveRef<'a, Tag> {
        // SAFETY: `TypedRef<Tag>` carries a live native editor pointer on the main thread.
        unsafe { r.as_live() }
    }

    #[inline]
    pub(super) fn live_ref_mut<'a, Tag>(r: TypedRef<Tag>) -> LiveRefMut<'a, Tag> {
        // SAFETY: `TypedRef<Tag>` carries a live writable native editor pointer on the main thread.
        unsafe { r.as_live_mut() }
    }

    #[inline]
    pub(super) fn live_curbuf<'a>() -> LiveBuffer<'a> {
        crate::value::window::host::curbuf_live().expect("curbuf is live")
    }

    #[inline]
    pub(super) fn live_curbuf_mut<'a>() -> LiveBufferMut<'a> {
        crate::value::window::host::curbuf_live_mut().expect("curbuf is live")
    }

    #[inline]
    pub(super) fn live_curwin<'a>() -> LiveWindow<'a> {
        crate::value::window::host::curwin_live().expect("curwin is live")
    }

    #[inline]
    pub(super) fn all_buffers<'a>() -> impl Iterator<Item = LiveBuffer<'a>> {
        crate::value::window::host::buffers_live_iter()
    }

    #[inline]
    pub(super) fn is_buffer_valid(buf: *mut c_void) -> bool {
        !buf.is_null() && crate::value::window::reovim_buf_valid(buf)
    }

    #[inline]
    pub(super) fn has_changed_event() -> bool {
        // SAFETY: Single-threaded editor runtime; autocmd registry is initialized.
        unsafe { crate::autocmd::dispatch::reovim_autocmd_has_event(completion_events()[0]) }
    }

    #[inline]
    pub(crate) fn display_popup(items: &[PopupItem], selected: i32, changed: bool, cmdline: i32) {
        let ptr = if items.is_empty() {
            ptr::null_mut()
        } else {
            items.as_ptr().cast_mut().cast()
        };
        // SAFETY: `ptr` is either null (when `items` is empty) or valid for `items.len()` items.
        unsafe {
            crate::upcalls_l6_grid::reovim_upcall_l6g_pum_display(
                ptr,
                items.len() as i32,
                selected,
                changed,
                cmdline,
            );
        }
    }

    #[inline]
    pub(super) fn expand_wildcards_one(
        pattern: &CStr,
        count: &mut i32,
        matches: &mut *mut *mut u8,
        flags: i32,
    ) -> i32 {
        let mut pat = pattern.as_ptr().cast_mut().cast::<u8>();
        // SAFETY: `pattern` is NUL-terminated and `count`/`matches` are valid mutable out-refs.
        unsafe { crate::paths::native::expand_wildcards(1, &mut pat, count, matches, flags) }
    }

    #[inline]
    pub(crate) fn expand_dictionary(name: &CStr, count: &mut i32, files: &mut *mut *mut u8) -> i32 {
        expand_wildcards_one(name, count, files, 0x02 | 0x20)
    }

    /// Safe Rust NUL-termination helper using a 256-byte stack buffer with heap fallback.
    #[inline]
    pub(super) fn with_nul_terminated<R>(bytes: &[u8], f: impl FnOnce(&CStr) -> R) -> R {
        let trimmed = super::nul_trimmed(bytes);
        if trimmed.is_empty() {
            return f(c"");
        }
        let mut stack = [0u8; 256];
        if trimmed.len() < stack.len() {
            stack[..trimmed.len()].copy_from_slice(trimmed);
            stack[trimmed.len()] = 0;
            let cstr = CStr::from_bytes_with_nul(&stack[..=trimmed.len()])
                .expect("nul_trimmed guarantees no interior NUL");
            f(cstr)
        } else {
            let mut heap = Vec::with_capacity(trimmed.len() + 1);
            heap.extend_from_slice(trimmed);
            heap.push(0);
            let cstr =
                CStr::from_bytes_with_nul(&heap).expect("nul_trimmed guarantees no interior NUL");
            f(cstr)
        }
    }

    #[inline]
    pub(crate) fn expand_files_bytes(
        pattern: &[u8],
        count: &mut i32,
        matches: &mut *mut *mut u8,
    ) -> i32 {
        with_nul_terminated(pattern, |cstr| {
            expand_wildcards_one(cstr, count, matches, 0x02 | 0x01 | 0x08 | 0x20)
        })
    }

    #[inline]
    pub(crate) fn word_search(
        buffer: BufferRef,
        position: &mut crate::value::mbyte::Position,
        direction: i32,
        pattern: &[u8],
    ) -> i32 {
        let pat_ptr = if pattern.is_empty() {
            ptr::null_mut()
        } else {
            pattern.as_ptr().cast_mut()
        };
        // SAFETY: `buffer` is a live `BufferRef`, `position` is valid, and `pattern` is bounded by `pattern.len()`.
        unsafe {
            crate::search::patterns::reovim_searchit(
                ptr::null_mut(),
                buffer.as_ptr(),
                position,
                ptr::null_mut(),
                direction,
                pat_ptr,
                pattern.len(),
                1,
                search_options(),
                last_pattern(),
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
        buffer: BufferRef,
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
        let pat_ptr = if pattern.is_empty() {
            ptr::null_mut()
        } else {
            pattern.as_ptr().cast_mut()
        };
        // SAFETY: `pattern` is bounded by `pattern.len()` on the main editor thread.
        unsafe {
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
        if let Ok(msg) = CStr::from_bytes_until_nul(&buf) {
            crate::input::buffer::host::error(msg);
        }
    }

    #[inline]
    pub(crate) fn show_filename_message(lead: &[u8], truncated: bool, name: &[u8]) {
        let mut buf = [0u8; 1025];
        let _ = super::format_completion_filename_into(&mut buf, lead, truncated, name);
        if let Ok(msg) = CStr::from_bytes_until_nul(&buf) {
            crate::input::message(msg, 0);
        }
    }

    #[inline]
    pub(crate) fn show_match_reference(number: i32, count: i32) {
        let mut out = [0u8; 81];
        let _ = super::format_match_reference_into(&mut out, number, count);
        let text = CStr::from_bytes_until_nul(&out).unwrap_or(c"");
        reovim_base::editor_globals::set_edit_submode(
            reovim_base::editor_globals::EditSubmode::Extra,
            Some(text),
        );
    }

    #[inline]
    pub(crate) fn scan_message(name: &[u8]) {
        let mut buf = [0u8; 1025];
        let _ = super::format_scan_progress_into(&mut buf, b"Scanning dictionary: ", Some(name));
        if let Ok(msg) = CStr::from_bytes_until_nul(&buf) {
            emit_scan_progress(msg);
        }
    }

    #[inline]
    fn buf_spname_bytes<'a>(buffer: BufferRef) -> &'a [u8] {
        // SAFETY: `BufferRef` guarantees `buffer` is a live `buf_T`; `buf_spname` returns NUL-terminated or null.
        unsafe {
            cstr_bytes_opt(crate::value::window::reovim_buf_spname(buffer.as_ptr())).unwrap_or(&[])
        }
    }

    #[inline]
    pub(crate) fn scan_buffer_message(buffer: BufferRef) {
        let mut buf = [0u8; 1025];
        let lb = live_ref(buffer);
        let name = lb.read_cstr_bytes(buf::FNAME);
        let short = lb.read_cstr_bytes(buf::SFNAME);
        let name_bytes = if name.is_empty() && lb.read(buf::FNAME).is_null() {
            buf_spname_bytes(buffer)
        } else if lb.read(buf::SFNAME).is_null() {
            name
        } else {
            short
        };
        let _ = super::format_scan_progress_into(&mut buf, b"Scanning: ", Some(name_bytes));
        if let Ok(msg) = CStr::from_bytes_until_nul(&buf) {
            emit_scan_progress(msg);
        }
    }

    #[inline]
    pub(crate) fn scan_tags_message() {
        let mut buf = [0u8; 1025];
        let _ = super::format_scan_progress_into(&mut buf, b"Scanning tags.", None);
        if let Ok(msg) = CStr::from_bytes_until_nul(&buf) {
            emit_scan_progress(msg);
        }
    }

    #[inline]
    fn emit_scan_progress(message: &CStr) {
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
        crate::value::indent_options::get_indent()
    }

    #[inline]
    pub(super) fn case_insensitive_bytes(pattern: &[u8]) -> i32 {
        let g = ComplGlobals::read();
        with_nul_terminated(pattern, |cstr| {
            // SAFETY: `cstr` is a valid NUL-terminated copy of `pattern` and `ic`/`scs` globals are live.
            unsafe {
                crate::search::patterns::reovim_ignorecase_opt(
                    cstr.as_ptr().cast_mut().cast(),
                    i32::from(g.ignore_case),
                    g.smart_case,
                )
            }
        })
    }

    #[inline]
    pub(super) fn undo_allowed_curbuf() -> bool {
        let buf = curbuf().as_ptr();
        // SAFETY: `curbuf` is a live `buf_T` on the main editor thread.
        unsafe { crate::storage::undo::reovim_undo_allowed(buf) }
    }

    #[inline]
    pub(super) fn preview_window_live<'a>() -> Option<LiveWindow<'a>> {
        let mut cur = crate::value::window::host::lastwin_live();
        while let Some(w) = cur {
            if !w.is_floating() {
                break;
            }
            if w.read(win::FLOAT_INFO) {
                return Some(w);
            }
            cur = w.prev();
        }
        None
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

        #[inline]
        pub(super) fn len(&self) -> usize {
            if self.ptr.is_null() { 0 } else { self.count }
        }

        #[inline]
        pub(super) fn is_empty(&self) -> bool {
            self.len() == 0
        }

        #[inline]
        pub(super) fn bytes_at(&self, index: usize) -> &[u8] {
            if index >= self.len() {
                return &[];
            }
            // SAFETY: `self.ptr` holds `self.count` NUL-terminated C string pointers until `Drop`.
            unsafe { cstr_bytes_opt(*self.ptr.add(index)).unwrap_or(&[]) }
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
    fn shortmess(flag: i32) -> bool {
        // SAFETY: Main-thread editor state is live for `'shortmess'` query.
        unsafe { crate::options::reovim_shortmess(flag) }
    }

    #[inline]
    pub(crate) fn suppress_scan() -> bool {
        shortmess(short_message_flags()[0])
    }

    #[inline]
    pub(crate) fn suppress_menu() -> bool {
        shortmess(short_message_flags()[1])
    }

    #[inline]
    pub(crate) fn message_delay(msec: u64, ignoreinput: bool) {
        // SAFETY: Main-thread message delay service is initialized.
        unsafe { crate::message::reovim_msg_delay(msec, ignoreinput) }
    }
    pub(crate) use crate::value::cindent::retired::native_do_c_expr_indent as cindent;
    pub(crate) use crate::value::cindent::retired::native_in_cinkeys as cinkeys;
    pub(crate) use crate::value::indent::reovim_inindent as in_indent;
    pub(crate) use crate::value::textformat::retired::entry_auto_format as auto_format;

    #[inline]
    pub(super) fn redraw_line(win: WindowRef, line: i32) {
        // SAFETY: `win` is a live `WindowRef` and `line` is a 1-based line number in its buffer.
        unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_winline(win.as_ptr(), line) }
    }

    #[inline]
    pub(super) fn changed_line(win: WindowRef) {
        win_flags_and_not(win, 1 | 2 | 4 | 16 | 8 | 128);
    }

    #[inline]
    pub(super) fn drive_letter(text: &[u8]) -> bool {
        drive_letter_platform() && crate::paths::drive_bytes(text)
    }

    #[inline]
    pub(crate) fn fuzzy_string(text: *mut u8, pattern: *const u8) -> i32 {
        // SAFETY: Callers pass live NUL-terminated strings (`text`, `pattern`).
        unsafe { crate::upcalls_l4_display::reovim_upcall_l4d_fuzzy_match_str(text, pattern) }
    }

    #[inline]
    fn has_chartab_flag(c: i32, mask: u32, multi: bool) -> bool {
        // SAFETY: `chartab()` points to the initialized 256-byte `g_chartab` table.
        unsafe {
            crate::text::reovim_text_chartab(
                c,
                crate::value::expression::text::chartab(),
                mask,
                multi,
            )
        }
    }

    #[inline]
    pub(crate) fn identifier(c: i32) -> bool {
        has_chartab_flag(c, 32, false)
    }

    #[inline]
    pub(crate) fn filename(c: i32) -> bool {
        has_chartab_flag(c, 64, true)
    }

    #[inline]
    pub(crate) fn separator(c: i32) -> bool {
        crate::paths::reovim_path_separator(c, crate::value::abi_types::PATH_FLAGS, false)
    }

    #[inline]
    pub(crate) fn printable(c: i32) -> bool {
        c > 0 && crate::value::mbyte::isprintc_direct(c)
    }

    #[inline]
    pub(crate) fn word(c: i32) -> bool {
        let tab = live_curbuf().read(buf::CHARTAB);
        crate::unicode::isword_with(c, &tab, |ch| {
            crate::input::edit::reovim_input_unicode_property(ch)
        })
    }

    #[inline]
    pub(crate) fn word_class(text: &[u8]) -> i32 {
        let tab = live_curbuf().read(buf::CHARTAB);
        crate::unicode::mb_class_slice(text, &tab, |ch| {
            crate::input::edit::reovim_input_unicode_property(ch)
        })
    }

    #[inline]
    pub(super) fn with_current_line<R>(f: impl FnOnce(&[u8]) -> R) -> R {
        crate::cursor::with_buf_line(curbuf(), cursor_pos(curwin()).line, f)
    }

    #[inline]
    pub(super) fn with_buf_line<R>(buffer: BufferRef, line: i32, f: impl FnOnce(&[u8]) -> R) -> R {
        crate::cursor::with_buf_line(buffer, line, f)
    }

    pub(crate) use crate::value::mbyte::reovim_mb_islower as is_lower;
    pub(crate) use crate::value::mbyte::reovim_mb_isupper as is_upper;

    #[inline]
    pub(crate) fn completed_item(dict: *mut Dict) {
        if !dict.is_null() {
            // SAFETY: `dict` is a non-null mutable `Dict` on the main editor thread.
            unsafe {
                crate::value::expression::evaluator::reovim_set_vim_var_dict(
                    completed_item_index(),
                    dict,
                )
            }
        }
    }

    #[inline]
    pub(super) fn clear_completed_item() {
        completed_item(dict_alloc_lock(2));
    }

    #[inline]
    pub(crate) fn completion_event(changed: bool) {
        if changed {
            let buf = curbuf().as_ptr();
            // SAFETY: Single-threaded editor runtime; `buf` is the live current buffer.
            unsafe {
                crate::input::edit::controller::autocommands(
                    completion_events()[0],
                    ptr::null_mut(),
                    ptr::null_mut(),
                    false,
                    buf,
                );
            }
        } else {
            crate::input::edit::controller::reovim_ins_apply_autocmds(completion_events()[1]);
        }
    }

    #[inline]
    pub(crate) fn window_valid(window: Option<WindowRef>) -> bool {
        let Some(win) = window else {
            return false;
        };
        crate::value::window::host::curtab_live().is_some()
            && crate::value::window::host::windows_live_iter().any(|w| w.raw() == win)
    }

    #[inline]
    pub(crate) fn popup_visible() -> bool {
        // SAFETY: Main-thread popup menu state is live.
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_pum_visible() }
    }

    #[inline]
    pub(super) fn popup_height() -> i32 {
        // SAFETY: Main-thread popup menu state is live.
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_pum_get_height() }
    }

    #[inline]
    pub(super) fn clear_popup() {
        // SAFETY: Main-thread popup menu state is live.
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_pum_clear() }
    }

    #[inline]
    pub(super) fn undisplay(force: bool) {
        // SAFETY: Main-thread popup menu state is live.
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_pum_undisplay(force) }
    }

    #[inline]
    pub(super) fn popup_event_info(dict: *mut Dict) {
        // SAFETY: `dict` is a live `Dict` on the main editor thread.
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_pum_set_event_info(dict) }
    }

    #[inline]
    pub(super) fn show_mode() {
        // SAFETY: Main-thread UI runtime is live.
        unsafe {
            let _ = crate::upcalls_l6_screen::reovim_upcall_l6s_showmode();
        }
    }

    #[inline]
    pub(super) fn beep() {
        // SAFETY: Main-thread UI runtime is live.
        unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(completion_beep()) }
    }

    #[inline]
    pub(super) fn clear_command_line() {
        // SAFETY: Main-thread message state is live.
        unsafe { crate::message::reovim_msg_clr_cmdline() }
    }

    #[inline]
    pub(super) fn set_message_kind(kind: &CStr) {
        crate::input::msg_ext_set_kind(kind);
    }

    #[inline]
    pub(super) fn string_width_cstr(text: &CStr) -> i32 {
        // SAFETY: `text` is a NUL-terminated translated string.
        unsafe { crate::input::string_width(text.as_ptr().cast_mut().cast()) }
    }

    #[inline]
    pub(super) fn translate_cstr(msg: &CStr) -> &'static CStr {
        // SAFETY: `msg` is a static NUL-terminated string; `translate` returns a static NUL-terminated string.
        unsafe {
            let ptr = crate::options::retired::translate(msg.as_ptr().cast());
            if ptr.is_null() {
                c""
            } else {
                CStr::from_ptr(ptr.cast())
            }
        }
    }

    #[inline]
    pub(super) fn translate_cstr_bytes(msg: &CStr) -> &'static [u8] {
        translate_cstr(msg).to_bytes()
    }

    #[inline]
    pub(super) fn clock() -> u64 {
        crate::runtime_rs::uv::os::hrtime_ns()
    }

    #[inline]
    pub(super) fn delay(ms: u64, ignore_input: bool) {
        // SAFETY: Main-thread delay service is initialized.
        unsafe { crate::os_time::entry_os_delay(ms, ignore_input) }
    }

    #[inline]
    pub(super) fn xfree(ptr: *mut c_void) {
        if !ptr.is_null() {
            // SAFETY: Caller passes an `xmalloc`-owned pointer (or null, handled above).
            unsafe { crate::allocation::xfree(ptr) }
        }
    }

    #[inline]
    pub(super) fn xcalloc_callbacks_slice<'a>(count: usize) -> &'a mut [Callback] {
        if count == 0 {
            return &mut [];
        }
        // SAFETY: `count` zeroed `Callback` entries fit editor allocation limits and remain live until freed.
        unsafe {
            let ptr = crate::allocation::xcalloc(count, core::mem::size_of::<Callback>())
                .cast::<Callback>();
            if ptr.is_null() {
                &mut []
            } else {
                core::slice::from_raw_parts_mut(ptr, count)
            }
        }
    }

    #[inline]
    pub(super) fn magic_isset() -> bool {
        // SAFETY: Main-thread options runtime is live.
        unsafe { crate::options::reovim_magic_isset() }
    }

    #[inline]
    pub(super) fn internal_error(where_: &CStr) {
        // SAFETY: `where_` is a static NUL-terminated function label.
        unsafe {
            crate::message::reovim_internal_error(where_.as_ptr().cast());
        }
    }

    #[inline]
    pub(super) fn allow_backspace(kind: i32) -> bool {
        // SAFETY: Single-threaded editor runtime; `'backspace'` option state is initialized.
        unsafe { crate::options::reovim_can_bs(kind) }
    }

    #[inline]
    pub(super) fn aborting() -> bool {
        crate::ex_eval::reovim_aborting()
    }

    #[inline]
    pub(super) fn dict_alloc_lock(lock: i32) -> *mut Dict {
        // SAFETY: Main-thread Vimscript dict allocator is live.
        unsafe { crate::value::reovim_tv_dict_alloc_lock(lock) }
    }

    pub(super) enum DictField<'a> {
        Bytes(&'a [u8]),
        Bool(bool),
        Tv(*const Value),
        Dict(*mut Dict),
    }

    #[inline]
    pub(super) fn dict_set(dict: *mut Dict, key: &CStr, field: DictField<'_>) -> i32 {
        let key_ptr = key.as_ptr().cast();
        let key_len = key.count_bytes();
        // SAFETY: `dict` is a live `Dict`, `key` is NUL-terminated, and each variant's payload is valid.
        unsafe {
            match field {
                DictField::Bytes(bytes) => {
                    let (p, len) = if bytes.is_empty() {
                        (c"".as_ptr().cast(), 0)
                    } else {
                        (bytes.as_ptr(), bytes.len() as i32)
                    };
                    crate::value::reovim_tv_dict_add_str_len(dict, key_ptr, key_len, p, len)
                }
                DictField::Bool(v) => {
                    crate::value::reovim_tv_dict_add_bool(dict, key_ptr, key_len, i32::from(v))
                }
                DictField::Tv(tv) => {
                    crate::value::reovim_tv_dict_add_tv(dict, key_ptr, key_len, tv)
                }
                DictField::Dict(sub) => {
                    crate::value::reovim_tv_dict_add_dict(dict, key_ptr, key_len, sub)
                }
            }
        }
    }

    #[inline]
    pub(super) fn dict_get_tv(dict: *mut Dict, key: &CStr, out: &mut Value) {
        // SAFETY: `dict` is a live `Dict`, `key` is NUL-terminated, and `out` is initialized.
        unsafe { crate::value::reovim_tv_dict_get_tv(dict, key.as_ptr().cast(), out) };
    }

    #[inline]
    pub(super) fn dict_set_readonly(dict: *mut Dict) {
        // SAFETY: `dict` is a live `Dict` on the main editor thread.
        unsafe { crate::value::reovim_tv_dict_set_keys_readonly(dict) }
    }

    #[inline]
    pub(super) fn buf_cpt_callbacks_slice<'a>(buffer: BufferRef) -> &'a mut [Callback] {
        let lb = live_ref(buffer);
        let ptr = lb.read(buf_cpt_cbs());
        let count = lb.read(buf_cpt_cb_count()).max(0) as usize;
        if ptr.is_null() || count == 0 {
            return &mut [];
        }
        // SAFETY: `buffer` owns `count` `Callback` entries at `b_cpt_cb` until cleared or reallocated.
        unsafe { core::slice::from_raw_parts_mut(ptr, count) }
    }

    #[inline]
    pub(super) fn for_each_list_value(list: *mut List, mut f: impl FnMut(&mut Value) -> bool) {
        if list.is_null() {
            return;
        }
        // SAFETY: `list` is a live doubly-linked `List` of `ListItem`s on the main thread.
        unsafe {
            let mut item = (*list).first;
            while !item.is_null() {
                let next = (*item).next;
                if !f(&mut (*item).value) {
                    break;
                }
                item = next;
            }
        }
    }

    #[inline]
    pub(super) fn clear_tv(tv: &mut Value) {
        reovim_features::safe_facade::TypvalMut::from_mut(tv).clear();
    }

    #[inline]
    pub(super) fn clear_callback(cb: *mut Callback) {
        if !cb.is_null() {
            // SAFETY: `cb` points to an initialized `Callback`.
            unsafe { free_callback(cb) }
        }
    }

    #[inline]
    pub(super) fn copy_cb(dst: &mut Callback, src: &Callback) {
        // SAFETY: `dst` and `src` are valid `Callback` slots.
        unsafe {
            crate::value::expression::reovim_callback_copy(
                dst,
                (src as *const Callback).cast_mut(),
            );
        }
    }

    #[inline]
    pub(super) fn set_ref_in_callback(cb: *mut Callback, copy_id: i32) -> bool {
        if cb.is_null() {
            return false;
        }
        // SAFETY: `cb` is a live `Callback` slot during GC mark pass.
        unsafe {
            crate::value::expression::evaluator::reovim_set_ref_in_callback(
                cb,
                copy_id,
                ptr::null_mut(),
                ptr::null_mut(),
            )
        }
    }

    #[inline]
    pub(super) fn set_ref_in_callbacks(cbs: &mut [Callback], copy_id: i32) -> bool {
        cbs.iter_mut().any(|cb| set_ref_in_callback(cb, copy_id))
    }

    #[inline]
    pub(super) fn set_callback_func(name_cstr: &[u8], dst: *mut Callback) -> i32 {
        let ptr = if name_cstr.is_empty() {
            c"".as_ptr().cast_mut().cast()
        } else {
            name_cstr.as_ptr().cast_mut()
        };
        // SAFETY: `ptr` is NUL-terminated and `dst` is a writable `Callback` slot.
        unsafe { crate::options::reovim_option_set_callback_func(ptr, dst) }
    }

    #[inline]
    pub(super) fn set_callback_func_bytes(name: &[u8], dst: *mut Callback) -> i32 {
        with_nul_terminated(name, |cstr| {
            set_callback_func(cstr.to_bytes_with_nul(), dst)
        })
    }

    #[inline]
    pub(super) fn callback_call(cb: *mut Callback, args: &mut [Value], result: &mut Value) -> bool {
        // SAFETY: `cb` is a live `Callback`, `args` ends with `UNKNOWN`, and `result` is initialized.
        unsafe {
            crate::value::expression::evaluator::reovim_callback_call(
                cb,
                (args.len().saturating_sub(1)) as i32,
                args.as_mut_ptr(),
                result,
            )
        }
    }

    #[inline]
    pub(super) fn callback_number(cb: *mut Callback, args: &mut [Value]) -> i32 {
        // SAFETY: `cb` is a live `Callback` and `args` ends with `UNKNOWN`.
        unsafe {
            crate::value::expression::evaluator::userfunc::reovim_user_callback_call_retnr(
                cb,
                (args.len().saturating_sub(1)) as i32,
                args.as_mut_ptr(),
            ) as i32
        }
    }

    #[inline]
    pub(super) fn change_insert_bytes(bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        // SAFETY: `bytes` is readable for `bytes.len()` bytes on the main editor thread.
        unsafe {
            crate::storage::change::reovim_change_insert_bytes(
                bytes.as_ptr().cast_mut(),
                bytes.len(),
            );
        }
    }

    #[inline]
    pub(super) fn change_insert_character_bytes(bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        // SAFETY: `bytes` is readable for `bytes.len()` bytes on the main editor thread.
        unsafe {
            crate::storage::change::reovim_change_insert_character_bytes(
                bytes.as_ptr().cast_mut(),
                bytes.len(),
            );
        }
    }

    #[inline]
    pub(super) fn change_insert_character(ch: i32) {
        // SAFETY: Main-thread change buffer is live.
        unsafe { crate::storage::change::reovim_change_insert_character(ch) }
    }

    #[inline]
    pub(super) fn change_insert_string(bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        // SAFETY: `bytes` is readable for `bytes.len()` bytes on the main editor thread.
        unsafe {
            crate::storage::change::reovim_change_insert_string(
                bytes.as_ptr().cast_mut(),
                bytes.len(),
            );
        }
    }

    #[inline]
    pub(super) fn change_open_line(dir: i32, flags: i32, indent: i32) {
        // SAFETY: Main-thread change/memline state is live.
        unsafe {
            crate::storage::change::open::reovim_change_open_line(
                dir,
                flags,
                indent,
                ptr::null_mut(),
            );
        }
    }

    #[inline]
    pub(super) fn change_line_marks(line: i32, count: i32, delete: bool) {
        // SAFETY: Main-thread mark/change state is live.
        unsafe { crate::storage::change::reovim_change_line_marks(line, count, delete) }
    }

    #[inline]
    pub(super) fn ml_delete_current(line: i32, flags: i32) -> i32 {
        // SAFETY: `line` is a valid line number in `curbuf`.
        unsafe { crate::storage::memline::reovim_ml_delete_current(line, flags) }
    }

    #[inline]
    pub(super) fn ml_decrement(pos: &mut crate::value::mbyte::Position) -> i32 {
        // SAFETY: `pos` is a valid mutable `Position` on the main editor thread.
        unsafe { crate::storage::memline::reovim_ml_decrement(pos) }
    }

    #[inline]
    pub(super) fn append_redobuff_lit(bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        // SAFETY: `bytes` is readable for `bytes.len()` bytes.
        unsafe {
            super::super::buffer::reovim_AppendToRedobuffLit(bytes.as_ptr(), bytes.len() as i32)
        }
    }

    #[inline]
    pub(super) fn start_arrow(pos: &mut crate::value::mbyte::Position) {
        // SAFETY: `pos` is a valid mutable `Position` on the main editor thread.
        unsafe { crate::input::edit::arrow::reovim_start_arrow(pos) }
    }

    #[inline]
    pub(super) fn addstar(bytes: &[u8], mode: i32) -> ApiString {
        let ptr = if bytes.is_empty() {
            c"".as_ptr().cast_mut().cast()
        } else {
            bytes.as_ptr().cast_mut()
        };
        // SAFETY: `ptr` is valid for `bytes.len()` bytes (or static `c""` when empty); returns xmalloc C string.
        unsafe {
            let out = crate::completion::reovim_addstar(ptr, bytes.len(), mode);
            ApiString {
                data: out,
                size: cstr_bytes_opt(out).map_or(0, <[u8]>::len),
            }
        }
    }

    #[inline]
    pub(super) fn cmdline_complete_expand(pat: ApiString, column: i32) -> (i32, i32) {
        let xp = command_expansion();
        let pat_ptr = if pat.data.is_null() {
            c"".as_ptr().cast_mut().cast()
        } else {
            pat.data
        };
        // SAFETY: `xp` is the thread-local `Expand` struct and `pat_ptr` holds `pat.size` bytes.
        unsafe {
            crate::completion::reovim_set_cmd_context(xp, pat_ptr, pat.size as i32, column, 0);
            let ctx0 = crate::cursor::load::<i32>(xp, crate::options::EXPAND_CONTEXT);
            if ctx0 == expansion_modes()[1] {
                crate::upcalls::reovim_lua_expand_pat(xp);
            }
            let context = crate::cursor::load::<i32>(xp, crate::options::EXPAND_CONTEXT);
            let col = if context == expansion_modes()[2] || context == expansion_modes()[3] {
                column
            } else {
                crate::cursor::load::<*mut u8>(xp, crate::options::EXPAND_PATTERN)
                    .offset_from(pat.data) as i32
            };
            (context, col)
        }
    }

    #[inline]
    pub(super) fn expand_cmdline(
        pat: ApiString,
        count: &mut i32,
        matches: &mut *mut *mut u8,
    ) -> i32 {
        let ptr = if pat.data.is_null() {
            c"".as_ptr().cast_mut().cast()
        } else {
            pat.data
        };
        // SAFETY: `command_expansion()` is initialized and `ptr` is valid for `pat.size` bytes.
        unsafe {
            crate::completion::reovim_expand_cmdline(
                command_expansion(),
                ptr,
                pat.size as i32,
                count,
                matches,
            )
        }
    }

    #[inline]
    pub(super) fn tilde_replace(pat: *mut u8, count: i32, matches: *mut *mut u8) {
        // SAFETY: `pat` is NUL-terminated and `matches` holds `count` C strings.
        unsafe { crate::completion::reovim_tilde_replace(pat, count, matches) }
    }

    #[inline]
    pub(super) fn fold_case_api(bytes: &[u8]) -> ApiString {
        if bytes.is_empty() {
            return super::alloc_api_string(&[]);
        }
        let folded = super::fold_case_bytes(bytes);
        super::alloc_api_string(&folded)
    }

    pub(super) use crate::cursor::ptr2cells_slice;

    #[inline]
    pub(super) fn fuzzy_string_bytes(text_ptr: *const u8, pattern: &[u8]) -> i32 {
        if text_ptr.is_null() {
            return i32::MIN;
        }
        with_nul_terminated(pattern, |pat| {
            fuzzy_string(text_ptr.cast_mut(), pat.as_ptr().cast())
        })
    }

    #[inline]
    pub(super) fn fuzzy_string_slice(text: &[u8], pattern: &[u8]) -> i32 {
        if text.is_empty() {
            return i32::MIN;
        }
        with_nul_terminated(text, |t_cstr| {
            fuzzy_string_bytes(t_cstr.as_ptr().cast(), pattern)
        })
    }

    #[inline]
    pub(super) fn compile_regex(pattern: &mut [u8], magic: bool) -> *mut crate::regex::Prog {
        let ptr = if pattern.is_empty() {
            c"".as_ptr().cast_mut().cast()
        } else {
            pattern.as_mut_ptr()
        };
        // SAFETY: `ptr` is NUL-terminated on the main editor thread.
        unsafe { crate::input::compile(ptr, i32::from(magic)) }
    }

    #[inline]
    pub(super) fn free_regex(prog: *mut crate::regex::Prog) {
        if !prog.is_null() {
            // SAFETY: `prog` was allocated by `compile_regex`.
            unsafe { crate::regex::entry_vim_regfree(prog) }
        }
    }

    #[inline]
    pub(super) fn validate_cursor(win: WindowRef) {
        crate::cursor::viewport::validate_cursor_win(win);
    }

    #[inline]
    pub(super) fn cursor_columns(win: WindowRef, may_scroll: i32) {
        // SAFETY: `win` is a live `WindowRef` on the main editor thread.
        unsafe { crate::cursor::viewport::scroll::reovim_curs_columns(win.as_ptr(), may_scroll) }
    }

    #[inline]
    pub(super) fn flush_ui() {
        // SAFETY: Main-thread UI runtime is live.
        unsafe { crate::input::buffer::host::flush_ui() }
    }

    #[inline]
    pub(super) fn set_cursor() {
        // SAFETY: Main-thread UI runtime is live.
        unsafe { crate::input::buffer::host::set_cursor() }
    }

    #[inline]
    pub(super) fn update_screen() {
        // SAFETY: Main-thread screen runtime is live.
        unsafe {
            let _ = crate::input::state::update_screen();
        }
    }

    #[inline]
    pub(super) fn highlight_bytes(bytes: &[u8]) -> i32 {
        if bytes.is_empty() {
            return 0;
        }
        with_nul_terminated(bytes, |cstr| {
            // SAFETY: `cstr` is a valid NUL-terminated highlight group name.
            unsafe {
                reovim_display::highlight_group::boundary::reovim_group_syn_name2attr(
                    cstr.as_ptr().cast(),
                )
            }
        })
    }

    pub(super) struct DictionaryReader(std::io::BufReader<std::fs::File>);

    #[inline]
    pub(super) fn open_dictionary_bytes(name: &[u8]) -> Option<DictionaryReader> {
        if name.is_empty() {
            return None;
        }
        #[cfg(unix)]
        let path = {
            use std::os::unix::ffi::OsStrExt;
            std::path::Path::new(std::ffi::OsStr::from_bytes(name))
        };
        #[cfg(not(unix))]
        let path = std::path::Path::new(core::str::from_utf8(name).ok()?);
        let file = std::fs::File::open(path).ok()?;
        Some(DictionaryReader(std::io::BufReader::new(file)))
    }

    #[inline]
    pub(super) fn read_dictionary_line(reader: &mut DictionaryReader, buffer: &mut [u8]) -> bool {
        super::read_dictionary_line_from(&mut reader.0, buffer)
    }

    #[inline]
    pub(super) fn find_tags(
        pat: ApiString,
        count: &mut i32,
        matches: &mut *mut *mut u8,
        flags: i32,
        mincount: i32,
        buf_fname: *mut u8,
    ) -> i32 {
        let pat_ptr = if pat.data.is_null() {
            c"".as_ptr().cast_mut().cast()
        } else {
            pat.data
        };
        // SAFETY: `pat_ptr` and `buf_fname` (if non-null) are NUL-terminated; `count`/`matches` are out-refs.
        unsafe {
            super::retired::host_retired::find_tags(
                pat_ptr, count, matches, flags, mincount, buf_fname,
            )
        }
    }

    #[inline]
    pub(super) fn spell_previous(win: WindowRef) -> usize {
        // SAFETY: `win` is a live `WindowRef` on the main editor thread.
        unsafe { crate::spell::incoming::reovim_spell_previous_direct(win.as_ptr()) }
    }

    #[inline]
    pub(super) fn spell_start(col: i32) -> i32 {
        // SAFETY: Main-thread spell/cursor state is live.
        unsafe { crate::spell::incoming::reovim_spell_word_start_direct(col) }
    }

    #[inline]
    pub(super) fn spell_capital(col: i32) {
        // SAFETY: Main-thread spell/cursor state is live.
        unsafe { crate::spell::incoming::reovim_spell_expand_cap_direct(col) }
    }

    #[inline]
    pub(super) fn spell_expand(line: i32, pat: ApiString, matches: &mut *mut *mut u8) -> i32 {
        let pat_ptr = if pat.data.is_null() {
            c"".as_ptr().cast_mut().cast()
        } else {
            pat.data
        };
        // SAFETY: `pat_ptr` is NUL-terminated and `matches` is a valid out-pointer.
        unsafe { crate::spell::incoming::reovim_spell_expand_direct(line, pat_ptr, matches) }
    }

    #[inline]
    pub(super) fn spell_dump(pat: &[u8], ic: bool, direction: &mut i32) {
        with_nul_terminated(pat, |cstr| {
            // SAFETY: `cstr` is NUL-terminated and `direction` is a valid mutable ref.
            unsafe {
                crate::spell::incoming::reovim_spell_dump_direct(
                    cstr.as_ptr().cast_mut().cast(),
                    i32::from(ic),
                    direction,
                    0,
                );
            }
        });
    }

    #[inline]
    pub(super) fn exact_line_search(
        buffer: BufferRef,
        pos: &mut crate::value::mbyte::Position,
        direction: i32,
        pat: ApiString,
    ) -> i32 {
        let ptr = if pat.data.is_null() {
            c"".as_ptr().cast_mut().cast()
        } else {
            pat.data
        };
        // SAFETY: `buffer` is live, `pos` is writable, and `ptr` is NUL-terminated.
        unsafe {
            crate::search::patterns::reovim_search_for_exact_line(
                buffer.as_ptr(),
                pos,
                direction,
                ptr,
            )
        }
    }

    #[inline]
    pub(super) fn fuzzy_in_line_match(
        line: &[u8],
        offset: &mut usize,
        leader: &[u8],
        score: &mut i32,
    ) -> Option<(usize, usize)> {
        super::fuzzy_in_line_match_with(
            line,
            offset,
            leader,
            score,
            super::FuzzyLineScanner {
                word_start: super::find_word_start_bytes,
                word_end: super::find_word_end_bytes,
                is_word: word,
                score_word: |w: &[u8]| fuzzy_string_slice(w, leader),
            },
        )
    }

    #[inline]
    pub(super) fn fuzzy_search_buf(
        buffer: BufferRef,
        pos: &mut crate::value::mbyte::Position,
        leader: &[u8],
        direction: i32,
        start: crate::value::mbyte::Position,
        length: &mut i32,
        score: &mut i32,
    ) -> bool {
        if leader.is_empty() {
            return false;
        }
        let mut current = *pos;
        let mut looped = false;
        let whole = super::compl_state(|s| s.mode.get()) == 3;
        let line_count = buf_line_count(buffer);
        let end = if buffer == curbuf() {
            start
        } else {
            crate::value::mbyte::Position {
                line: line_count,
                col: 0,
                extra: 0,
            }
        };
        if whole && start.line != pos.line {
            current.line += direction;
        }
        let wrap_scan = ComplGlobals::read().wrap_scan != 0;
        loop {
            if looped
                && (if whole {
                    current.line == end.line
                } else {
                    super::pos_eq(current, end)
                })
            {
                break;
            }
            if current.line >= 1 && current.line <= line_count {
                enum LineOutcome {
                    Found,
                    Break,
                    Continue,
                }
                let outcome = with_buf_line(buffer, current.line, |line| {
                    if !whole {
                        let col = current.col.max(0) as usize;
                        let Some(tail) = line.get(col..) else {
                            return LineOutcome::Continue;
                        };
                        if tail.is_empty() {
                            return LineOutcome::Continue;
                        }
                        let mut offset = 0usize;
                        if let Some((word_start, word_len)) =
                            fuzzy_in_line_match(tail, &mut offset, leader, score)
                        {
                            let word = &tail[word_start..word_start + word_len];
                            super::NEXT_WORD_SCRATCH.with_borrow_mut(|scratch| {
                                scratch.clear();
                                scratch.extend_from_slice(word);
                            });
                            current.col += (word_start + word_len) as i32;
                            *pos = current;
                            *length = word_len as i32;
                            return LineOutcome::Found;
                        }
                        if looped && current.line == end.line {
                            return LineOutcome::Break;
                        }
                    } else if !line.is_empty() && fuzzy_string_slice(line, leader) != i32::MIN {
                        super::NEXT_WORD_SCRATCH.with_borrow_mut(|scratch| {
                            scratch.clear();
                            scratch.extend_from_slice(line);
                        });
                        *pos = current;
                        *length = line.len() as i32;
                        return LineOutcome::Found;
                    }
                    LineOutcome::Continue
                });
                match outcome {
                    LineOutcome::Found => return true,
                    LineOutcome::Break => break,
                    LineOutcome::Continue => {}
                }
            }
            if direction == 1 {
                current.line += 1;
                if current.line > line_count {
                    if wrap_scan {
                        current.line = 1;
                        looped = true;
                    } else {
                        break;
                    }
                }
            } else {
                current.line -= 1;
                if current.line < 1 {
                    if wrap_scan {
                        current.line = line_count;
                        looped = true;
                    } else {
                        break;
                    }
                }
            }
            current.col = 0;
        }
        false
    }

    #[inline]
    pub(super) fn regex_match_start_offset(
        expr: &crate::regex::Match,
        line_buf: &[u8],
    ) -> Option<usize> {
        let start = expr.start[0];
        if start.is_null() {
            return None;
        }
        let off = (start as usize).checked_sub(line_buf.as_ptr() as usize)?;
        (off <= line_buf.len()).then_some(off)
    }

    #[inline]
    pub(super) fn free_register(reg: *mut super::super::register::YankRegister) {
        if !reg.is_null() {
            // SAFETY: `reg` was returned by `reovim_copy_register`.
            unsafe { super::super::register::reovim_free_register(reg) }
        }
    }

    #[inline]
    pub(super) fn register_lines<'a>(
        reg: *mut super::super::register::YankRegister,
    ) -> &'a [ApiString] {
        if reg.is_null() {
            return &[];
        }
        // SAFETY: `reg` is a live `YankRegister` returned by `reovim_copy_register`.
        unsafe {
            if (*reg).lines.is_null() || (*reg).count == 0 {
                &[]
            } else {
                core::slice::from_raw_parts((*reg).lines, (*reg).count)
            }
        }
    }

    #[inline]
    pub(super) fn option_value_is_word(bytes: &[u8]) -> bool {
        let Some(&b) = bytes.first() else {
            return false;
        };
        let c = if crate::utf8::lead_length(b) > 1 {
            crate::utf8::decode_with_length_slice(bytes).1
        } else {
            i32::from(b)
        };
        word(c)
    }

    const CTRL_X_MODE_NAMES: [&[u8]; 20] = [
        b"keyword",
        b"ctrl_x",
        b"scroll",
        b"whole_line",
        b"files",
        b"tags",
        b"path_patterns",
        b"path_defines",
        b"unknown",
        b"dictionary",
        b"thesaurus",
        b"cmdline",
        b"function",
        b"omni",
        b"spell",
        b"",
        b"eval",
        b"cmdline",
        b"",
        b"register",
    ];

    const CTRL_X_MSGS: [Option<&CStr>; 20] = [
        Some(c" Keyword completion (^N^P)"),
        Some(c" ^X mode (^]^D^E^F^I^K^L^N^O^P^Rs^U^V^Y)"),
        None,
        Some(c" Whole line completion (^L^N^P)"),
        Some(c" File name completion (^F^N^P)"),
        Some(c" Tag completion (^]^N^P)"),
        Some(c" Path pattern completion (^N^P)"),
        Some(c" Definition completion (^D^N^P)"),
        None,
        Some(c" Dictionary completion (^K^N^P)"),
        Some(c" Thesaurus completion (^T^N^P)"),
        Some(c" Command-line completion (^V^N^P)"),
        Some(c" User defined completion (^U^N^P)"),
        Some(c" Omni completion (^O^N^P)"),
        Some(c" Spelling suggestion (^S^N^P)"),
        Some(c" Keyword Local completion (^N^P)"),
        None,
        Some(c" Command-line completion (^V^N^P)"),
        None,
        Some(c" Register completion (^N^P)"),
    ];

    #[inline]
    pub(super) fn mode_name_bytes(mode: i32) -> &'static [u8] {
        let idx = (mode & !256).max(0) as usize;
        CTRL_X_MODE_NAMES.get(idx).copied().unwrap_or(&[])
    }

    #[inline]
    pub(super) fn submode_message_translated(mode: usize) -> Option<&'static CStr> {
        CTRL_X_MSGS.get(mode).copied().flatten().map(translate_cstr)
    }

    #[inline]
    pub(super) fn win_id(win: LiveWindow<'_>) -> i32 {
        let id_off = FieldOffset::<WindowTag, i32>::new(
            crate::input::buffer::buffer_hf::window_mouse_offsets()[1],
        );
        win.read(id_off)
    }

    #[inline]
    pub(super) fn message_cstr_ptr(ptr: *const u8, attr: i32) {
        if ptr.is_null() {
            return;
        }
        // SAFETY: `ptr` points to a NUL-terminated message buffer.
        let cstr = unsafe { CStr::from_ptr(ptr.cast()) };
        crate::input::message(cstr, attr);
    }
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

/// Unwind-safe RAII guard saving and restoring a global `i32` option/flag.
struct GlobalI32Guard {
    slot: host::GlobalI32,
    saved: i32,
}

impl GlobalI32Guard {
    fn save(slot: host::GlobalI32, saved: i32) -> Self {
        Self { slot, saved }
    }
}

impl Drop for GlobalI32Guard {
    fn drop(&mut self) {
        host::set_global_i32(self.slot, self.saved);
    }
}

/// Unwind-safe RAII guard managing `v:event` save/restore around autocommands.
struct VEventGuard {
    saved: crate::value::expression::evaluator::parser::SavedEvent,
    event: *mut Dict,
}

impl VEventGuard {
    fn enter() -> Self {
        let mut saved = crate::input::empty_saved_event();
        // SAFETY: `saved` is initialized and `reovim_get_v_event` returns the live `v:event` Dict.
        let event =
            unsafe { crate::value::expression::evaluator::parser::reovim_get_v_event(&mut saved) };
        Self { saved, event }
    }
}

impl Drop for VEventGuard {
    fn drop(&mut self) {
        // SAFETY: Paired with `VEventGuard::enter()` on the main editor thread.
        unsafe {
            crate::value::expression::evaluator::parser::reovim_restore_v_event(
                self.event,
                &mut self.saved,
            );
        }
    }
}

/// Safe Rust single-pass UTF-8 case-folding helper (`fold_case_api`).
fn fold_case_bytes(source: &[u8]) -> Vec<u8> {
    let input = nul_trimmed(source);
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0usize;
    let mut enc = [0u8; 7];
    while i < input.len() {
        let rest = &input[i..];
        let (old_raw, c) = crate::utf8::decode_with_length_slice(rest);
        let old = old_raw.max(1).min(rest.len());
        let cluster = advance_cluster(rest).max(old).min(rest.len());
        let lower = crate::value::mbyte::reovim_mb_tolower(c);
        if (c < 128 || old > 1) && c != lower {
            let new = crate::unicode::char2bytes_slice(lower, &mut enc);
            out.extend_from_slice(&enc[..new]);
            out.extend_from_slice(&rest[old..cluster]);
        } else {
            out.extend_from_slice(&rest[..cluster]);
        }
        i += cluster;
    }
    out
}

/// Safe Rust bounded line reader matching C `vim_fgets` (caps stored bytes at `line_buf.len() - 1`
/// and discards the rest of an overlong line up to `\n` or EOF).
fn read_dictionary_line_from<R: std::io::BufRead>(reader: &mut R, line_buf: &mut [u8]) -> bool {
    if line_buf.is_empty() {
        return false;
    }
    let max_bytes = line_buf.len() - 1;
    let mut written = 0usize;
    let mut saw_newline = false;
    loop {
        let avail = match reader.fill_buf() {
            Ok(buf) => buf,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => {
                line_buf[written] = 0;
                return false;
            }
        };
        if avail.is_empty() {
            break;
        }
        let nl = avail.iter().position(|&b| b == b'\n');
        let chunk_len = nl.map_or(avail.len(), |pos| pos + 1);
        if written < max_bytes {
            let take = chunk_len.min(max_bytes - written);
            line_buf[written..written + take].copy_from_slice(&avail[..take]);
            written += take;
        }
        reader.consume(chunk_len);
        if nl.is_some() {
            saw_newline = true;
            break;
        }
    }
    if written == 0 && !saw_newline {
        return false;
    }
    line_buf[written] = 0;
    true
}

struct FuzzyLineScanner<Ws, We, Iw, Sw> {
    word_start: Ws,
    word_end: We,
    is_word: Iw,
    score_word: Sw,
}

/// Safe Rust word-by-word fuzzy line scanner matching `reovim_fuzzy_match_str_in_line`.
fn fuzzy_in_line_match_with<Ws, We, Iw, Sw>(
    line: &[u8],
    offset: &mut usize,
    leader: &[u8],
    score: &mut i32,
    mut scanner: FuzzyLineScanner<Ws, We, Iw, Sw>,
) -> Option<(usize, usize)>
where
    Ws: FnMut(&[u8]) -> usize,
    We: FnMut(&[u8]) -> usize,
    Iw: FnMut(i32) -> bool,
    Sw: FnMut(&[u8]) -> i32,
{
    let end = trim_trailing_crlf_len(line);
    if leader.is_empty() || *offset >= end {
        *offset = end;
        return None;
    }
    let mut cursor = *offset;
    while cursor < end {
        let start = cursor + (scanner.word_start)(&line[cursor..end]);
        if start >= end {
            break;
        }
        let word_len = (scanner.word_end)(&line[start..end]);
        let stop = start + word_len;
        let word_score = (scanner.score_word)(&line[start..stop]);
        *score = word_score;
        if word_score != i32::MIN {
            *offset = start;
            return Some((start, word_len));
        }
        cursor = stop;
        while cursor < end {
            let rem = &line[cursor..end];
            let (_, ch) = crate::utf8::decode_with_length_slice(rem);
            if (scanner.is_word)(ch) {
                break;
            }
            cursor += advance_cluster(rem).max(1).min(rem.len());
        }
    }
    *offset = end;
    None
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

pub fn reovim_vim_is_ctrl_x_key(key: i32) -> bool {
    if key == 18 && compl_state(|s| s.mode.get()) != 19 {
        return true;
    }
    if tail::reovim_ins_compl_pum_key(key) {
        return true;
    }
    match classify_ctrl_x_key(compl_state(|s| s.mode.get()), key) {
        Some(matched) => matched,
        None => {
            host::internal_error(c"vim_is_ctrl_x_key()");
            false
        }
    }
}

pub fn reovim_ins_compl_accept_char(character: i32) -> bool {
    if compl_state(|s| s.autocomplete.get()) && compl_state(|s| s.nonkeyword.get()) {
        return false;
    }
    let mode = compl_state(|s| s.mode.get());
    if mode & 256 != 0 {
        return host::identifier(character);
    }
    match mode {
        4 => host::filename(character) && !host::separator(character),
        11 | 17 | 13 => host::printable(character) && !matches!(character, 32 | 9),
        3 => host::printable(character),
        _ => host::word(character),
    }
}

fn ins_compl_equal(entry: LiveMatch, text: &[u8]) -> bool {
    let m = entry.get();
    if m.flags & 8 != 0 || text.is_empty() {
        return true;
    }
    let entry_bytes = entry.text_bytes();
    if entry_bytes.as_ptr() == text.as_ptr() {
        return true;
    }
    if m.flags & 16 != 0 {
        crate::text::case_compare::strncasecmp_bytes(entry_bytes, text, text.len()) == 0
    } else {
        prefix_eq_n(entry_bytes, text, text.len())
    }
}

fn prepend_startcol_text(source: &[u8], start: i32) -> ApiString {
    let col = compl_state(|s| s.column.get());
    let prefix_len = (col - start).max(0) as usize;
    let start_idx = start.max(0) as usize;
    host::with_current_line(|line| {
        let prefix = line
            .get(start_idx..start_idx.saturating_add(prefix_len).min(line.len()))
            .unwrap_or(&[]);
        let mut out = Vec::with_capacity(prefix.len() + source.len());
        out.extend_from_slice(prefix);
        out.extend_from_slice(source);
        alloc_api_string(&out)
    })
}

fn find_word_end_bytes(bytes: &[u8]) -> usize {
    find_word_end_offset(bytes, host::word_class, advance_cluster)
}

/// # Safety
/// `text` must point to a valid NUL-terminated C string (or be null).
#[inline]
unsafe fn cstr_offset_by(text: *mut u8, find: fn(&[u8]) -> usize) -> *mut u8 {
    if text.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Caller guarantees `text` is a valid NUL-terminated C string; `find` returns `<= bytes.len()`.
    unsafe {
        let bytes = CStr::from_ptr(text.cast()).to_bytes();
        let offset = find(bytes);
        text.add(offset)
    }
}

/// # Safety
/// `text` must point to a valid NUL-terminated string.
pub unsafe fn reovim_find_word_end(text: *mut u8) -> *mut u8 {
    // SAFETY: Caller guarantees `text` is a valid NUL-terminated C string.
    unsafe { cstr_offset_by(text, find_word_end_bytes) }
}

fn strip_caret_numbers_nul(bytes: &[u8]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(bytes.len() + 1);
    buf.extend_from_slice(bytes);
    let new_len = strip_caret_numbers_slice(&mut buf);
    buf.truncate(new_len);
    buf.push(0);
    buf
}

fn ins_compl_key2dir(key: i32) -> i32 {
    let g = host::ComplGlobals::read();
    compl_key_direction(
        key,
        host::deferred_keys().contains(&key),
        g.requested,
        compl_state(|s| s.selected.get()),
        host::backward_keys().contains(&key),
    )
}

fn ins_compl_key2count(key: i32) -> i32 {
    if host::deferred_keys().contains(&key) {
        let requested = host::ComplGlobals::read().requested;
        return (requested - compl_state(|s| s.selected.get())).wrapping_abs();
    }
    if tail::reovim_ins_compl_pum_key(key) && !host::vertical_keys().contains(&key) {
        compl_page_count(host::popup_height())
    } else {
        1
    }
}

fn ins_compl_item_free(entry: LiveMatch) {
    let mut m = entry.get();
    if m.user_data.kind != 0 {
        host::clear_tv(&mut m.user_data);
    }
    m.user_data.kind = 0;
    m.text = retired::EMPTY_STRING;
    m.filename = ptr::null_mut();
    m.display = [ptr::null_mut(); 4];
    entry.update(|slot| *slot = m);
}

fn ins_compl_make_cyclic() -> i32 {
    let Some(first) = first_match() else {
        return 0;
    };
    let mut entry = first;
    let mut count = 0;
    while let Some(next) = entry.next() {
        if next == first {
            break;
        }
        entry = next;
        count += 1;
    }
    entry.set_next(Some(first));
    first.set_previous(Some(entry));
    count
}

fn get_cpt_sources_count() -> i32 {
    let source = host::live_curbuf().read_cstr_bytes(host::buf_cpt());
    if source.is_empty() {
        return 0;
    }
    count_cpt_sources_bytes(source)
}

fn populate_match_dict(dict: *mut Dict, entry: LiveMatch, include_match: Option<bool>) {
    let m = entry.get();
    host::dict_set(dict, c"word", host::DictField::Bytes(api_bytes(m.text)));
    for (slot_idx, key) in [(0usize, c"abbr"), (2, c"menu"), (1, c"kind"), (3, c"info")] {
        entry.with_display_bytes(slot_idx, |bytes| {
            host::dict_set(dict, key, host::DictField::Bytes(bytes));
        });
    }
    if let Some(in_array) = include_match {
        host::dict_set(dict, c"match", host::DictField::Bool(in_array));
    }
    if m.user_data.kind == 0 {
        host::dict_set(dict, c"user_data", host::DictField::Bytes(&[]));
    } else {
        host::dict_set(
            dict,
            c"user_data",
            host::DictField::Tv(&raw const m.user_data),
        );
    }
}

fn ins_compl_dict_alloc(entry: LiveMatch) -> *mut crate::value::Dict {
    let dict = host::dict_alloc_lock(2);
    if !dict.is_null() {
        populate_match_dict(dict, entry, None);
    }
    dict
}

fn clear_string(string: &mut ApiString) {
    let data = string.data;
    debug_assert!(
        !match_arena_owns_bytes(data),
        "clear_string must not heap-free a ByteArena-owned pointer"
    );
    if !data.is_null() && !match_arena_owns_bytes(data) {
        host::xfree(data.cast());
    }
    string.data = ptr::null_mut();
    string.size = 0;
}

fn ins_compl_free() {
    compl_state(|s| clear_cell_api_string(&s.pattern));
    host::clear_leader_api();
    compl_index_clear();
    let Some(first) = first_match() else {
        match_arena_clear();
        return;
    };
    ins_compl_del_pum();
    compl_state(CompleteRuntimeState::release_popup_items);
    host::clear_popup();
    debug_assert!(match_arena_owns(first.as_ptr()));
    match_arena_clear();
    set_compl_first_match(ptr::null_mut());
    set_compl_curr_match(ptr::null_mut());
    set_compl_shown_match(ptr::null_mut());
    compl_state(|s| s.old_match.set(ptr::null_mut()));
}

pub(super) fn reovim_ins_compl_has_preinsert() -> bool {
    let flags = completion_flags();
    let g = host::ComplGlobals::read();
    if compl_state(|s| s.autocomplete.get()) && g.ignore_case && !g.infer_case {
        return false;
    }
    if !compl_state(|s| s.autocomplete.get()) {
        flags & (host::preinsert() | retired::host_retired::fuzzy() | host::menu_one())
            == host::preinsert() | host::menu_one()
    } else {
        flags & (host::preinsert() | retired::host_retired::fuzzy()) == host::preinsert()
    }
}

fn pum_enough_matches() -> bool {
    let mut entry = first_match();
    let mut count = 0;
    while let Some(m) = entry {
        if !m.is_original() {
            count += 1;
            if count == 2 {
                break;
            }
        }
        let next = m.next();
        if next == first_match() {
            break;
        }
        entry = next;
    }
    if completion_flags() & host::menu_one() != 0 || compl_state(|s| s.autocomplete.get()) {
        count >= 1
    } else {
        count >= 2
    }
}

pub fn reovim_compl_match_curr_select(selected: i32) -> bool {
    if selected < 0 {
        return false;
    }
    let curr_num = curr_match().map(|c| c.get().number);
    let mut entry = first_match();
    let mut selected_index = -1;
    let mut index = 0;
    while let Some(m) = entry {
        let info = m.get();
        if info.flags & 1 == 0 {
            if curr_num == Some(info.number) {
                selected_index = index;
                break;
            }
            index += 1;
        }
        let next = m.next();
        if next == first_match() {
            break;
        }
        entry = next;
    }
    selected == selected_index
}

fn ins_compl_set_original_text(bytes: &[u8]) {
    let Some(first) = first_match() else {
        return;
    };
    let entry = if first.is_original() {
        first
    } else if let Some(prev) = first.previous().filter(|p| p.is_original()) {
        prev
    } else {
        return;
    };
    let copy = match_arena_alloc_cstr(bytes);
    entry.update(|m| {
        m.text = ApiString {
            data: copy,
            size: bytes.len(),
        }
    });
}

fn ins_compl_update_sequence_numbers() {
    let forward = compl_state(|s| s.direction.get()) == 1;
    debug_assert!(forward || compl_state(|s| s.direction.get()) == -1);
    let Some(curr) = curr_match() else {
        return;
    };
    let mut entry = if forward {
        curr.previous()
    } else {
        curr.next()
    };
    let mut number = 0;
    while let Some(node) = entry {
        if Some(node) == first_match() {
            break;
        }
        let n = node.get().number;
        if n != -1 {
            number = n;
            break;
        }
        entry = if forward {
            node.previous()
        } else {
            node.next()
        };
    }
    if let Some(found) = entry {
        let mut cursor = if forward {
            found.next()
        } else {
            found.previous()
        };
        while let Some(node) = cursor {
            if node.get().number != -1 {
                break;
            }
            number += 1;
            node.update(|m| m.number = number);
            cursor = if forward {
                node.next()
            } else {
                node.previous()
            };
        }
    }
}

fn local_callback(buffer: BufferRef, index: usize) -> *mut Callback {
    host::live_ref_mut(buffer).field_ptr(host::buf_func_cb(index))
}

pub(super) fn local_function(buffer: BufferRef, index: usize) -> *mut u8 {
    host::live_ref(buffer).read(host::buf_func_str(index))
}

fn local_function_bytes<'a>(buffer: BufferRef, index: usize) -> &'a [u8] {
    host::live_ref(buffer).read_cstr_bytes(host::buf_func_str(index))
}

use crate::value::expression::reovim_callback_free as free_callback;

/// # Safety
/// If `callbacks` and `*callbacks` are non-null, `*callbacks` must point to `count` initialized `Callback`s allocated via `xcalloc`.
pub unsafe fn reovim_clear_cpt_callbacks(callbacks: *mut *mut Callback, count: i32) {
    if callbacks.is_null() {
        return;
    }
    // SAFETY: Caller guarantees `callbacks` is readable/writable and `*callbacks` holds `count` callbacks.
    unsafe {
        let arr = *callbacks;
        if arr.is_null() {
            return;
        }
        let slice = core::slice::from_raw_parts_mut(arr, count.max(0) as usize);
        for cb in slice {
            host::clear_callback(cb);
        }
        host::xfree(arr.cast());
        *callbacks = ptr::null_mut();
    }
}

fn clear_buffer_cpt_callbacks(lb: &mut LiveBufferMut<'_>) {
    let ptr = lb.read(host::buf_cpt_cbs());
    for cb in host::buf_cpt_callbacks_slice(lb.raw()) {
        host::clear_callback(cb);
    }
    host::xfree(ptr.cast());
    lb.write(host::buf_cpt_cbs(), ptr::null_mut());
    lb.write(host::buf_cpt_cb_count(), 0);
}

fn copy_cpt_callbacks(buf_ref: BufferRef, source: &[Callback]) {
    if source.is_empty() {
        return;
    }
    let mut lb = host::live_ref_mut(buf_ref);
    clear_buffer_cpt_callbacks(&mut lb);
    let arr = host::xcalloc_callbacks_slice(source.len());
    lb.write(host::buf_cpt_cbs(), arr.as_mut_ptr());
    lb.write(host::buf_cpt_cb_count(), arr.len() as i32);
    for (dst, cb) in arr.iter_mut().zip(source.iter()) {
        if cb.kind != 0 {
            host::copy_cb(dst, cb);
        }
    }
}

fn copy_global_to_buflocal_cb(buffer: BufferRef, index: usize) {
    let global = compl_state(|s| match index {
        0 => s.cfu_cb.read(),
        1 => s.ofu_cb.read(),
        _ => s.tsrfu_cb.read(),
    });
    let mut local = host::live_ref(buffer).read(host::buf_func_cb(index));
    host::clear_callback(&mut local);
    if global.kind != 0 {
        host::copy_cb(&mut local, &global);
    }
    host::live_ref_mut(buffer).write(host::buf_func_cb(index), local);
}

/// # Safety
/// `buffer` must be a valid non-null native `buf_T` pointer.
pub unsafe fn reovim_set_buflocal_cfu_callback(buffer: *mut c_void) {
    let Some(buf_ref) = BufferRef::from_raw(buffer) else {
        return;
    };
    copy_global_to_buflocal_cb(buf_ref, 0);
}

/// # Safety
/// `buffer` must be a valid non-null native `buf_T` pointer.
pub unsafe fn reovim_set_buflocal_ofu_callback(buffer: *mut c_void) {
    let Some(buf_ref) = BufferRef::from_raw(buffer) else {
        return;
    };
    copy_global_to_buflocal_cb(buf_ref, 1);
}

/// # Safety
/// `buffer` must be null or a valid native `buf_T` pointer.
pub unsafe fn reovim_set_buflocal_cpt_callbacks(buffer: *mut c_void) {
    let Some(buf_ref) = BufferRef::from_raw(buffer) else {
        return;
    };
    let cached = compl_state(|s| core::mem::take(&mut *s.cached_cpt_callbacks.borrow_mut()));
    if !cached.is_empty() {
        copy_cpt_callbacks(buf_ref, &cached);
    }
    compl_state(|s| *s.cached_cpt_callbacks.borrow_mut() = cached);
}

struct OptionSetView<'a> {
    buffer: Option<BufferRef>,
    flags: i32,
    new_string: &'a [u8],
}

fn option_set_view<'a>(args: *mut crate::options::OptionSet) -> Option<OptionSetView<'a>> {
    if args.is_null() {
        return None;
    }
    // SAFETY: Caller guarantees non-null `args` is a live `OptionSet` with valid `new.string`.
    unsafe {
        let a = &*args;
        Some(OptionSetView {
            buffer: BufferRef::from_raw(a.buffer),
            flags: a.flags,
            new_string: cstr_bytes_opt(a.new.string.data).unwrap_or(&[]),
        })
    }
}

fn set_option_callback(args: *mut crate::options::OptionSet, index: usize) -> *const u8 {
    let Some(view) = option_set_view(args) else {
        return host::invalid_argument();
    };
    let Some(buffer) = view.buffer else {
        return host::invalid_argument();
    };
    let result = if view.flags & 2 != 0 {
        host::set_callback_func_bytes(view.new_string, local_callback(buffer, index))
    } else {
        let res = host::set_callback_func_bytes(view.new_string, host::global_callbacks()[index]);
        if res == 1 && view.flags & 1 == 0 {
            copy_global_to_buflocal_cb(buffer, index);
        }
        res
    };
    if result == 0 {
        host::invalid_argument()
    } else {
        ptr::null()
    }
}

/// # Safety
/// `args` must point to a valid `OptionSet`.
pub unsafe fn reovim_did_set_completefunc(args: *mut crate::options::OptionSet) -> *const u8 {
    set_option_callback(args, 0)
}

/// # Safety
/// `args` must point to a valid `OptionSet`.
pub unsafe fn reovim_did_set_omnifunc(args: *mut crate::options::OptionSet) -> *const u8 {
    set_option_callback(args, 1)
}

/// # Safety
/// `args` must point to a valid `OptionSet`.
pub unsafe fn reovim_did_set_thesaurusfunc(args: *mut crate::options::OptionSet) -> *const u8 {
    let Some(view) = option_set_view(args) else {
        return host::invalid_argument();
    };
    let Some(buffer) = view.buffer else {
        return host::invalid_argument();
    };
    let flags = view.flags;
    let result = if flags & 2 != 0 {
        let local_bytes = local_function_bytes(buffer, 2);
        host::set_callback_func_bytes(local_bytes, local_callback(buffer, 2))
    } else {
        let global_bytes = host::ComplGlobals::read().global_thesaurus_bytes;
        let res = host::set_callback_func_bytes(global_bytes, host::global_callbacks()[2]);
        if res == 1 && flags & 1 == 0 {
            host::clear_callback(local_callback(buffer, 2));
        }
        res
    };
    if result == 0 {
        host::invalid_argument()
    } else {
        ptr::null()
    }
}

/// # Safety
/// `args` must point to a valid `OptionSet`.
pub unsafe fn reovim_set_cpt_callbacks(args: *mut crate::options::OptionSet) -> i32 {
    let Some(mut lb) = crate::value::window::host::curbuf_live_mut() else {
        return 0;
    };
    clear_buffer_cpt_callbacks(&mut lb);
    let source_count = get_cpt_sources_count();
    if source_count == 0 {
        return 1;
    }
    let new_arr = host::xcalloc_callbacks_slice(source_count as usize);
    lb.write(host::buf_cpt_cbs(), new_arr.as_mut_ptr());
    lb.write(host::buf_cpt_cb_count(), new_arr.len() as i32);
    let source_bytes = host::live_curbuf()
        .read_cstr_bytes(host::buf_cpt())
        .to_vec();
    let mut pos = 0usize;
    let mut index = 0usize;
    let mut text = [0u8; 512];
    while pos < source_bytes.len() {
        while pos < source_bytes.len() && matches!(source_bytes[pos], b',' | b' ') {
            pos += 1;
        }
        if pos >= source_bytes.len() {
            break;
        }
        let (length, consumed) =
            crate::text::copy_option_part_bytes(&source_bytes[pos..], b",", &mut text);
        pos += consumed;
        if truncate_cpt_func_at_caret(&mut text, length)
            && index < new_arr.len()
            && host::set_callback_func(&text[1..=length], &mut new_arr[index]) != 1
        {
            new_arr[index].kind = 0;
        }
        index += 1;
    }
    let opt_flags = option_set_view(args).map_or(0, |v| v.flags);
    if opt_flags & 2 == 0 {
        replace_cached_cpt_callbacks(new_arr);
    }
    1
}

/// # Safety
/// If `callbacks` is non-null, it must point to `count` valid `Callback` entries.
pub unsafe fn reovim_set_ref_in_cpt_callbacks(
    callbacks: *mut Callback,
    count: i32,
    copy_id: i32,
) -> bool {
    if callbacks.is_null() || count <= 0 {
        return false;
    }
    // SAFETY: Caller guarantees `callbacks` points to `count` valid mutable `Callback`s.
    let slice = unsafe { core::slice::from_raw_parts_mut(callbacks, count as usize) };
    host::set_ref_in_callbacks(slice, copy_id)
}

pub fn reovim_set_ref_in_insexpand_funcs(copy_id: i32) -> bool {
    for callback in host::global_callbacks() {
        if host::set_ref_in_callback(callback, copy_id) {
            return true;
        }
    }
    let mut cached = compl_state(|s| core::mem::take(&mut *s.cached_cpt_callbacks.borrow_mut()));
    let found = host::set_ref_in_callbacks(&mut cached, copy_id);
    compl_state(|s| *s.cached_cpt_callbacks.borrow_mut() = cached);
    found
}

fn get_complete_funcname_nonempty(kind: i32) -> bool {
    let index = match kind {
        12 => 0,
        13 => 1,
        266 => 2,
        _ => return false,
    };
    let local = host::live_curbuf().read_cstr_bytes(host::buf_func_str(index));
    if index == 2 && local.is_empty() {
        host::ComplGlobals::read().global_tsrfu_nonempty
    } else {
        !local.is_empty()
    }
}

fn get_insert_callback(kind: i32) -> *mut Callback {
    let index = match kind {
        12 => 0,
        13 => 1,
        _ => 2,
    };
    if index == 2
        && host::live_curbuf()
            .read_cstr_bytes(host::buf_func_str(index))
            .is_empty()
    {
        host::global_callbacks()[2]
    } else {
        host::live_curbuf_mut().field_ptr(host::buf_func_cb(index))
    }
}

fn value_list_ptr(v: ValueRef<'_>) -> Option<*mut List> {
    (v.kind() == 4).then(|| {
        // SAFETY: `v.kind() == 4` selects the `data.list` union variant of `Value`.
        unsafe { (*v.as_ptr()).data.list }
    })
}

fn value_as_dict(v: ValueRef<'_>) -> Option<(DictRef<'_>, *mut Dict)> {
    if v.kind() != 5 {
        return None;
    }
    // SAFETY: `v.kind() == 5` selects the `data.dict` union variant of `Value`,
    // which is either null or a live `Dict` for the lifetime of `v`.
    unsafe {
        let raw = (*v.as_ptr()).data.dict;
        DictRef::from_raw(raw).map(|dref| (dref, raw))
    }
}

fn ins_compl_add_list(list: *mut List) {
    let mut direction = compl_state(|s| s.direction.get());
    host::for_each_list_value(list, |val| {
        let rc = ins_compl_add_value(ValueRef::from_value(val), direction, true);
        if rc == 1 {
            direction = 1;
        } else if host::ComplGlobals::read().did_error {
            return false;
        }
        true
    });
}

fn ins_compl_add_dict(dref: DictRef<'_>) {
    compl_state(|s| s.refresh_always.set(false));
    if let Some(refresh) = dref.find_value(b"refresh")
        && refresh.kind() == 2
    {
        let mut numbuf = [0u8; 65];
        if refresh.str_bytes(&mut numbuf) == Some(b"always") {
            compl_state(|s| s.refresh_always.set(true));
        }
    }
    if let Some(words) = dref.find_value(b"words")
        && let Some(list) = value_list_ptr(words)
    {
        ins_compl_add_list(list);
    }
}

fn ins_compl_make_linear() {
    let Some(first) = first_match() else {
        return;
    };
    let Some(prev) = first.previous() else {
        return;
    };
    prev.set_next(None);
    first.set_previous(None);
}

pub fn reovim_ins_compl_addfrommatch() {
    let length = cursor_pos(curwin()).col - compl_state(|s| s.column.get());
    let shown = shown_match().expect("shown_match is non-null in ins_compl_addfrommatch");
    let mut text_bytes = shown.text_bytes();
    if text_bytes.len() as i32 <= length {
        if !shown.is_original() {
            return;
        }
        let leader = api_bytes(host::leader_api());
        let mut found: Option<&[u8]> = None;
        let mut entry = shown.next();
        while let Some(node) = entry {
            if Some(node) == first_match() {
                break;
            }
            if leader.is_empty() || ins_compl_equal(node, leader) {
                found = Some(node.text_bytes());
                break;
            }
            entry = node.next();
        }
        let Some(next_bytes) = found else {
            return;
        };
        if next_bytes.len() as i32 <= length {
            return;
        }
        text_bytes = next_bytes;
    }
    let start = length.max(0) as usize;
    if let Some(rest) = text_bytes.get(start..) {
        let (_, ch) = crate::utf8::decode_with_length_slice(rest);
        reovim_ins_compl_addleader(ch);
    }
}

fn ins_compl_fix_redo_buf_for_leader(arg: Option<&[u8]>) {
    let leader_api = host::leader_api();
    let text = match arg {
        Some(b) => b,
        None => {
            if leader_api.data.is_null() {
                return;
            }
            api_bytes(leader_api)
        }
    };
    let orig_api = host::original_api();
    let mut length = 0usize;
    if !orig_api.data.is_null() {
        let orig_bytes = api_bytes(orig_api);
        length = common_utf8_prefix_len(orig_bytes, text);
        let mut idx = length;
        while idx < orig_bytes.len() {
            super::buffer::reovim_AppendCharToRedobuff(host::backspace());
            let step = advance_cluster(&orig_bytes[idx..]).max(1);
            idx += step;
        }
    }
    if length < text.len() {
        host::append_redobuff_lit(&text[length..]);
    }
}

fn get_leader_for_startcol(entry: Option<LiveMatch>, cached: bool) -> ApiString {
    let Some(entry) = entry else {
        host::clear_adjusted_leader_api();
        return retired::EMPTY_STRING;
    };
    let src_idx = entry.get().source_index;
    let Some(start) = (src_idx >= 0)
        .then(|| compl_state(|s| s.source_at(src_idx as usize).map(|src| src.start_column)))
        .flatten()
    else {
        return host::leader_api();
    };
    let leader = host::leader_api();
    let col = compl_state(|s| s.column.get());
    if leader.data.is_null() {
        return if start < 0 || start >= col {
            host::original_api()
        } else {
            leader
        };
    }
    if col <= 0 {
        return leader;
    }
    if start >= 0 && start < col {
        let length = (col - start) as usize + leader.size;
        let adj = host::adjusted_leader_api();
        if cached && length == adj.size && !adj.data.is_null() {
            return adj;
        }
        host::clear_adjusted_leader_api();
        let next_adj = prepend_startcol_text(api_bytes(leader), start);
        host::set_adjusted_leader_api(next_adj);
        return next_adj;
    }
    leader
}

fn set_fuzzy_score() {
    let Some(first) = first_match() else {
        return;
    };
    let leader_api = host::leader_api();
    let use_leader = !leader_api.data.is_null() && leader_api.size > 0;
    let mut pattern_api = if use_leader {
        leader_api
    } else {
        let orig = host::original_api();
        if orig.data.is_null() || orig.size == 0 {
            return;
        }
        orig
    };
    if use_leader {
        get_leader_for_startcol(None, true);
    }
    let leader_slice = if use_leader {
        api_bytes(leader_api)
    } else {
        &[]
    };
    let skip_missed = use_leader
        && LAST_FUZZY_SCORE.with_borrow(|last| {
            last.as_ref()
                .is_some_and(|last| leader_slice.starts_with(last))
        });
    let mut entry = Some(first);
    while let Some(node) = entry {
        if use_leader {
            pattern_api = get_leader_for_startcol(Some(node), true);
        }
        let m = node.get();
        if !(skip_missed && m.score == i32::MIN) {
            let pat_bytes = api_bytes(pattern_api);
            let score = host::fuzzy_string_bytes(m.text.data, pat_bytes);
            node.update(|slot| slot.score = score);
        }
        let next = node.next();
        if next == Some(first) {
            break;
        }
        entry = next;
    }
    LAST_FUZZY_SCORE.with_borrow_mut(|last| *last = use_leader.then(|| leader_slice.to_vec()));
}

thread_local! {
    /// The leader of the last fuzzy scoring. A fuzzy pattern matches as a subsequence,
    /// so a leader that extends it cannot match an entry it missed: those keep
    /// `i32::MIN` without a new match. Adding a match forgets it.
    static LAST_FUZZY_SCORE: core::cell::RefCell<Option<Vec<u8>>> = const { core::cell::RefCell::new(None) };
}

fn ins_compl_update_shown_match() {
    get_leader_for_startcol(None, true);
    let Some(mut shown) = shown_match() else {
        return;
    };
    let mut leader = get_leader_for_startcol(Some(shown), true);
    while !ins_compl_equal(shown, api_bytes(leader)) {
        let Some(next) = shown.next() else {
            break;
        };
        if Some(next) == first_match() {
            break;
        }
        shown = next;
        set_compl_shown_match(shown.as_ptr());
        leader = get_leader_for_startcol(Some(shown), true);
    }
    let at_end = shown.next().is_none() || shown.next() == first_match();
    if compl_state(|s| s.shown_direction.get()) == -1
        && !ins_compl_equal(shown, api_bytes(leader))
        && at_end
    {
        while !ins_compl_equal(shown, api_bytes(leader)) {
            let Some(prev) = shown.previous() else {
                break;
            };
            if Some(prev) == first_match() {
                break;
            }
            shown = prev;
            set_compl_shown_match(shown.as_ptr());
            leader = get_leader_for_startcol(Some(shown), true);
        }
    }
}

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

/// Allocates a NUL-terminated `ApiString` owned by the native completion state.
fn alloc_api_string(bytes: &[u8]) -> ApiString {
    ApiString {
        data: crate::value::duplicate_bytes(bytes),
        size: bytes.len(),
    }
}

fn advance_cluster(text: &[u8]) -> usize {
    if text.is_empty() {
        return 0;
    }
    crate::grapheme::cluster_len_slice::<true>(
        text,
        crate::value::mbyte::arabic_shaping(),
        |c1, c2, st| reovim_base::utf8proc::grapheme_break_stateful(c1, c2, Some(st)),
    )
    .min(text.len())
}

fn advance_cluster_unbounded(text: &[u8]) -> usize {
    if text.is_empty() {
        return 0;
    }
    crate::grapheme::cluster_len_slice::<false>(
        text,
        crate::value::mbyte::arabic_shaping(),
        |c1, c2, st| reovim_base::utf8proc::grapheme_break_stateful(c1, c2, Some(st)),
    )
    .min(text.len())
}

fn ins_compl_longest_match(entry: LiveMatch) {
    let cur_col = cursor_pos(curwin()).col;
    let entry_text = entry.get().text;
    let leader_api = host::leader_api();
    if leader_api.data.is_null() {
        let new_leader = if !entry_text.data.is_null() {
            alloc_api_string(api_bytes(entry_text))
        } else {
            entry_text
        };
        host::set_leader_api(new_leader);
        let had_match = cur_col > compl_state(|s| s.column.get());
        ins_compl_longest_insert(api_bytes(new_leader));
        if !had_match {
            ins_compl_delete(false);
        }
        compl_state(|s| s.used_match.set(false));
        return;
    }
    let leader_slice = api_bytes(leader_api);
    let text_slice = api_bytes(entry_text);
    let new_len = longest_common_prefix_len(
        leader_slice,
        text_slice,
        entry.get().flags & 16 != 0,
        |s| crate::utf8::decode_with_length_slice(s).1,
        |c| crate::value::mbyte::reovim_mb_tolower(c),
        advance_cluster,
    );
    if new_len < leader_slice.len() {
        let updated = leader_slice[..new_len].to_vec();
        host::clear_leader_api();
        host::set_leader_api(alloc_api_string(&updated));
        let had_match = cur_col > compl_state(|s| s.column.get());
        ins_compl_longest_insert(&updated);
        if !had_match {
            ins_compl_delete(false);
        }
    }
    compl_state(|s| s.used_match.set(false));
}

pub(super) fn fuzzy() -> bool {
    completion_flags() & retired::host_retired::fuzzy() != 0 && compl_state(|s| s.mode.get()) != 266
}

struct ComplAdd<'a> {
    text: &'a [u8],
    filename: Option<&'a [u8]>,
    display: [Option<&'a [u8]>; 4],
    user_data: Value,
    direction: i32,
    flags: i32,
    allow_duplicate: bool,
    highlight: [i32; 2],
    score: i32,
}

impl<'a> ComplAdd<'a> {
    #[inline]
    fn new(text: &'a [u8], flags: i32) -> Self {
        Self {
            text,
            filename: None,
            display: [None; 4],
            user_data: Value::unknown(),
            direction: 0,
            flags,
            allow_duplicate: false,
            highlight: [-1; 2],
            score: i32::MIN,
        }
    }
}

fn ins_compl_add(args: ComplAdd<'_>) -> i32 {
    let ComplAdd {
        text,
        filename,
        display,
        user_data,
        direction,
        mut flags,
        allow_duplicate,
        highlight,
        score,
    } = args;
    let direction = if direction == 0 {
        compl_state(|s| s.direction.get())
    } else {
        direction
    };
    if flags & 32 != 0 {
        super::os::reovim_fast_breakcheck();
    } else {
        super::os::reovim_os_breakcheck();
    }
    if host::ComplGlobals::read().interrupted {
        return 0;
    }
    if first_match().is_none() {
        compl_index_clear();
        match_arena_clear();
    } else if !allow_duplicate && let Some(entry) = compl_index_find(text) {
        if (compl_state(|s| s.autocomplete.get()) || completion_flags() & host::nearest() != 0)
            && !fuzzy()
            && score > 0
            && score < entry.get().score
        {
            entry.update(|m| m.score = score);
        }
        return 2;
    }
    ins_compl_del_pum();
    LAST_PUM_FILTER.with_borrow_mut(|last| *last = None);
    let text_ptr = match_arena_alloc_cstr(text);
    let current = curr_match();
    let filename_ptr = if let Some(fname) = filename {
        let reused = current.and_then(|cur| {
            let cur_fn = cur.get().filename;
            (!cur_fn.is_null() && cur.with_filename_bytes(|b| b == fname)).then_some(cur_fn)
        });
        match reused {
            Some(ptr) => ptr,
            None => {
                flags |= 2;
                match_arena_alloc_cstr(fname)
            }
        }
    } else {
        ptr::null_mut()
    };
    let mut display_ptrs = [ptr::null_mut(); 4];
    for (slot, maybe_bytes) in display_ptrs.iter_mut().zip(display) {
        if let Some(bytes) = maybe_bytes
            && !bytes.is_empty()
        {
            *slot = match_arena_alloc_cstr(bytes);
        }
    }
    let entry = match_arena_alloc_match(Match {
        next: ptr::null_mut(),
        previous: ptr::null_mut(),
        matched_next: ptr::null_mut(),
        text: ApiString {
            data: text_ptr,
            size: text.len(),
        },
        display: display_ptrs,
        user_data,
        filename: filename_ptr,
        flags,
        number: if flags & 1 != 0 { 0 } else { -1 },
        score,
        in_array: false,
        abbreviation_highlight: highlight[0],
        kind_highlight: highlight[1],
        source_index: compl_state(|s| s.source_index.get()),
    });
    LAST_FUZZY_SCORE.with_borrow_mut(|last| *last = None);
    if flags & 1 == 0 {
        compl_index_insert_text(entry.text_bytes(), entry);
    }
    if let Some(first) = first_match() {
        if fuzzy() && score != i32::MIN && compl_state(|s| s.get_longest.get()) {
            let after = compl_index_fuzzy_insert_after(first, score, entry);
            let next = after.next().unwrap_or(first);
            entry.set_previous(Some(after));
            entry.set_next(Some(next));
        } else {
            if flags & 1 == 0 {
                compl_index_invalidate_fuzzy();
            }
            if let Some(cur) = current {
                if direction == 1 {
                    entry.set_next(cur.next());
                    entry.set_previous(Some(cur));
                } else {
                    entry.set_next(Some(cur));
                    entry.set_previous(cur.previous());
                }
            }
        }
    }
    if let Some(next) = entry.next() {
        next.set_previous(Some(entry));
    }
    if let Some(prev) = entry.previous() {
        prev.set_next(Some(entry));
    } else {
        set_compl_first_match(entry.as_ptr());
    }
    set_compl_curr_match(entry.as_ptr());
    if compl_state(|s| s.get_longest.get())
        && flags & 1 == 0
        && !fuzzy()
        && !preinsert_longest()
        && compl_state(|s| s.mode.get()) != 266
    {
        ins_compl_longest_match(entry);
    }
    1
}

/// # Safety
/// `value` must point to a valid Vimscript `Value`.
pub unsafe fn reovim_ins_compl_add_tv(value: *mut Value, direction: i32, fast: bool) -> i32 {
    // SAFETY: Caller guarantees `value` is a live `Value` pointer when non-null.
    let Some(vref) = (unsafe { ValueRef::from_raw(value) }) else {
        return 0;
    };
    ins_compl_add_value(vref, direction, fast)
}

fn ins_compl_add_value(vref: ValueRef<'_>, direction: i32, fast: bool) -> i32 {
    let mut flags = if fast { 32 } else { 0 };
    let mut highlight = [-1i32; 2];
    let mut user_data = Value::unknown();
    let mut numbuf = [0u8; 65];
    if let Some((dref, dict_ptr)) = value_as_dict(vref) {
        let Some(word_val) = dref.find_value(b"word") else {
            return 0;
        };
        let empty = dref.get_number_or(b"empty", 0) != 0;
        let wb = word_val.str_bytes(&mut numbuf).unwrap_or(&[]);
        if !empty && wb.is_empty() {
            return 0;
        }
        let mut word_range = (0usize, 0usize);
        let mut disp_ranges: [Option<(usize, usize)>; 4] = [None; 4];
        ADD_TV_SCRATCH.with_borrow_mut(|scratch| {
            scratch.clear();
            word_range = (0, wb.len());
            scratch.extend_from_slice(wb);
            let mut fbuf = [0u8; 65];
            for (slot, key) in [
                (0usize, &b"abbr"[..]),
                (2usize, b"menu"),
                (1usize, b"kind"),
                (3usize, b"info"),
            ] {
                if let Some(val) = dref.find_value(key) {
                    let sb = val.str_bytes(&mut fbuf).unwrap_or(&[]);
                    if !sb.is_empty() {
                        let start = scratch.len();
                        scratch.extend_from_slice(sb);
                        disp_ranges[slot] = Some((start, scratch.len()));
                    }
                }
            }
        });
        for (index, key) in [&b"abbr_hlgroup"[..], b"kind_hlgroup"]
            .into_iter()
            .enumerate()
        {
            if let Some(val) = dref.find_value(key) {
                let nb = val.str_bytes(&mut numbuf).unwrap_or(&[]);
                if !nb.is_empty() {
                    highlight[index] = host::highlight_bytes(nb);
                }
            }
        }
        host::dict_get_tv(dict_ptr, c"user_data", &mut user_data);
        if dref.get_number_or(b"icase", 0) != 0 {
            flags |= 16;
        }
        let allow_duplicate = dref.get_number_or(b"dup", 0) != 0;
        if dref.get_number(b"equal").is_some_and(|n| n != 0) {
            flags |= 8;
        }
        let result = ADD_TV_SCRATCH.with_borrow(|scratch| {
            let word_slice = &scratch[word_range.0..word_range.1];
            let display = [
                disp_ranges[0].map(|(a, b)| &scratch[a..b]),
                disp_ranges[1].map(|(a, b)| &scratch[a..b]),
                disp_ranges[2].map(|(a, b)| &scratch[a..b]),
                disp_ranges[3].map(|(a, b)| &scratch[a..b]),
            ];
            ins_compl_add(ComplAdd {
                display,
                user_data,
                direction,
                allow_duplicate,
                highlight,
                ..ComplAdd::new(word_slice, flags)
            })
        });
        if result != 1 {
            host::clear_tv(&mut user_data);
        }
        return result;
    }
    let mut numbuf = [0u8; 65];
    let Some(word) = vref.str_bytes(&mut numbuf) else {
        return 0;
    };
    if word.is_empty() {
        return 0;
    }
    let result = ins_compl_add(ComplAdd {
        user_data,
        direction,
        highlight,
        ..ComplAdd::new(word, flags)
    });
    if result != 1 {
        host::clear_tv(&mut user_data);
    }
    result
}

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

fn infercase_into_scratch(text: &[u8], char_count: usize, orig_count: usize) {
    let mut wide = Vec::with_capacity(char_count);
    let mut pos = 0usize;
    for _ in 0..char_count {
        let rest = text.get(pos..).unwrap_or(&[]);
        wide.push(crate::utf8::decode_with_length_slice(rest).1);
        pos += advance_cluster(rest).max(1);
    }
    let mut orig = Vec::with_capacity(orig_count);
    let orig_api = host::original_api();
    if !orig_api.data.is_null() {
        let orig_bytes = api_bytes(orig_api);
        let mut orig_pos = 0usize;
        for _ in 0..orig_count {
            let rest = orig_bytes.get(orig_pos..).unwrap_or(&[]);
            orig.push(crate::utf8::decode_with_length_slice(rest).1);
            orig_pos += advance_cluster(rest).max(1);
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
    INFERCASE_SCRATCH.with_borrow_mut(|out| {
        out.clear();
        let mut buf = [0u8; 7];
        for &ch in &wide {
            let n = crate::unicode::char2bytes_slice(ch, &mut buf);
            out.extend_from_slice(&buf[..n]);
        }
    });
}

fn ins_compl_add_infercase_bytes(
    text: &[u8],
    ignore_case: bool,
    filename: Option<&[u8]>,
    direction: i32,
    continuation: bool,
    score: i32,
) -> i32 {
    let g = host::ComplGlobals::read();
    let infer =
        g.ignore_case && host::live_curbuf().read(host::buf_infer_case()) != 0 && !text.is_empty();
    let flags = infercase_add_flags(continuation, ignore_case);
    if infer {
        let count = count_clusters(text, advance_cluster) as usize;
        let orig_api = host::original_api();
        let orig_bytes = api_bytes(orig_api);
        let original_count = count_clusters(orig_bytes, advance_cluster) as usize;
        infercase_into_scratch(text, count, original_count);
        return INFERCASE_SCRATCH.with_borrow(|buf| {
            ins_compl_add(ComplAdd {
                filename,
                direction,
                score,
                ..ComplAdd::new(buf, flags)
            })
        });
    }
    ins_compl_add(ComplAdd {
        filename,
        direction,
        score,
        ..ComplAdd::new(text, flags)
    })
}

/// # Safety
/// `text` must be readable for `length` bytes (or NUL-terminated when `length < 0`); `filename` must be null or NUL-terminated.
pub unsafe fn reovim_ins_compl_add_infercase(
    text: *mut u8,
    length: i32,
    ignore_case: bool,
    filename: *mut u8,
    direction: i32,
    continuation: bool,
    score: i32,
) -> i32 {
    // SAFETY: Caller guarantees `text` covers `length` bytes (or is NUL-terminated when `length < 0`) and `filename` is NUL-terminated or null.
    let (text_bytes, fname_bytes) = unsafe {
        let tb = if text.is_null() || length == 0 {
            &[][..]
        } else if length < 0 {
            core::ffi::CStr::from_ptr(text.cast()).to_bytes()
        } else {
            core::slice::from_raw_parts(text, length as usize)
        };
        (tb, cstr_bytes_opt(filename))
    };
    ins_compl_add_infercase_bytes(
        text_bytes,
        ignore_case,
        fname_bytes,
        direction,
        continuation,
        score,
    )
}

fn add_wild_matches(wm: &host::WildMatches, slash_mode: CompleteSlashMode, ic: bool) {
    let mut direction = compl_state(|s| s.direction.get());
    let flags = 32 | if ic { 16 } else { 0 };
    let mut scratch = Vec::new();
    for index in 0..wm.len() {
        let raw = wm.bytes_at(index);
        let bytes = if slash_mode == CompleteSlashMode::Default {
            raw
        } else {
            scratch.clear();
            scratch.extend_from_slice(raw);
            normalize_path_slashes_in_place(&mut scratch, slash_mode);
            &scratch
        };
        let result = ins_compl_add(ComplAdd {
            direction,
            ..ComplAdd::new(bytes, flags)
        });
        if result == 0 {
            break;
        }
        if result == 1 {
            direction = 1;
        }
    }
}

pub fn reovim_cpt_sources_clear() {
    compl_state(CompleteRuntimeState::clear_sources);
}

fn setup_cpt_sources() {
    reovim_cpt_sources_clear();
    let count = get_cpt_sources_count();
    if count == 0 {
        return;
    }
    let mut sources = vec![Source::default(); count as usize];
    let source_bytes = host::live_curbuf()
        .read_cstr_bytes(host::buf_cpt())
        .to_vec();
    let mut pos = 0usize;
    let mut index = 0usize;
    let mut text = [0u8; 512];
    while pos < source_bytes.len() {
        while pos < source_bytes.len() && matches!(source_bytes[pos], b',' | b' ') {
            pos += 1;
        }
        if pos >= source_bytes.len() {
            break;
        }
        sources[index].flag = source_bytes[pos] as i8;
        let (length, consumed) =
            crate::text::copy_option_part_bytes(&source_bytes[pos..], b",", &mut text);
        pos += consumed;
        if length > 0
            && let Some(max_matches) = parse_cpt_max_matches(&text[..length])
        {
            sources[index].maximum_matches = max_matches;
        }
        index += 1;
    }
    compl_state(|s| s.init_sources(sources));
}

fn get_callback_if_cpt_func(bytes: &[u8], index: i32) -> *mut Callback {
    let cur = curbuf();
    match classify_cpt_callback_kind(bytes) {
        CptCallbackKind::Omni => local_callback(cur, 1),
        CptCallbackKind::BufferCallback => host::buf_cpt_callbacks_slice(cur)
            .get_mut(index.max(0) as usize)
            .filter(|cb| cb.kind != 0)
            .map_or(ptr::null_mut(), ptr::from_mut),
        CptCallbackKind::CompleteFunc => local_callback(cur, 0),
        CptCallbackKind::None => ptr::null_mut(),
    }
}

fn prepare_cpt_compl_funcs() {
    let original = host::live_curbuf()
        .read_cstr_bytes(host::buf_cpt())
        .to_vec();
    let text_buf = strip_caret_numbers_nul(&original);
    let bytes = &text_buf[..text_buf.len().saturating_sub(1)];
    let mut pos = 0usize;
    let mut index = 0i32;
    let mut scratch = [0u8; 512];
    while pos < bytes.len() {
        while pos < bytes.len() && matches!(bytes[pos], b' ' | b',') {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        let callback = get_callback_if_cpt_func(&bytes[pos..], index);
        if !callback.is_null() {
            let cur_col = cursor_pos(curwin()).col;
            let mut start = 0;
            let result = get_userdefined_compl_info(cur_col, callback, Some(&mut start));
            if result == 0 {
                if start == -3 {
                    compl_state(|s| {
                        s.with_source_mut(index as usize, |src| src.refresh_always = false)
                    });
                } else {
                    start = -2;
                }
            } else {
                // User completion may replace the current window.
                let new_col = cursor_pos(curwin()).col;
                if start < 0 || start > new_col {
                    start = new_col;
                }
            }
            compl_state(|s| s.with_source_mut(index as usize, |src| src.start_column = start));
        } else {
            compl_state(|s| s.with_source_mut(index as usize, |src| src.start_column = -3));
        }
        let (_, consumed) = crate::text::copy_option_part_bytes(&bytes[pos..], b",", &mut scratch);
        pos += consumed;
        index += 1;
    }
}

fn ins_compl_use_match(key: i32) -> bool {
    if host::navigation_keys().contains(&key) {
        return false;
    }
    if host::deferred_keys().contains(&key) {
        let g = host::ComplGlobals::read();
        g.popup_wants_active && g.popup_wants_insert
    } else {
        true
    }
}

pub fn reovim_ins_compl_clear() {
    compl_state(|s| {
        s.continuation.set(0);
        s.started.set(false);
        s.matches.set(0);
        s.selected.set(-1);
        s.insertion_end.set(0);
        s.clear_active_target();
        clear_cell_api_string(&s.pattern);
        s.enter_selects.set(false);
        s.nonkeyword.set(false);
        s.autocomplete.set(false);
        s.best_count.set(0);
    });
    host::clear_leader_api();
    reovim_base::editor_globals::set_edit_submode(
        reovim_base::editor_globals::EditSubmode::Extra,
        None,
    );
    clear_extmarks();
    host::clear_original_api();
    reovim_cpt_sources_clear();
    host::clear_completed_item();
}

fn ins_compl_restart() {
    host::update_screen();
    ins_compl_free();
    compl_state(|s| {
        s.started.set(false);
        s.continuation.set(0);
        s.matches.set(0);
        s.continuation_mode.set(0);
        s.autocomplete.set(false);
        s.nonkeyword.set(false);
        s.best_count.set(0);
    });
    reovim_cpt_sources_clear();
}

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
    cursor_pos(curwin()).col < compl_state(|s| s.insertion_end.get())
}

pub fn reovim_ins_compl_addleader(character: i32) {
    if preinsert_effect() {
        ins_compl_delete(false);
    }
    if crate::input::edit::arrow::reovim_stop_arrow() == 0 {
        return;
    }
    let mut bytes = [0u8; 7];
    let length = crate::unicode::char2bytes_slice(character, &mut bytes);
    if length > 1 {
        host::change_insert_character_bytes(&bytes[..length]);
    } else {
        host::change_insert_character(character);
    }
    if compl_state(|s| {
        s.was_interrupted.get() || (matches!(s.mode.get(), 12 | 13) && s.refresh_always.get())
    }) {
        ins_compl_restart();
    }
    host::clear_leader_api();
    let start_col = compl_state(|s| s.column.get()).max(0) as usize;
    let cur_col = cursor_pos(curwin()).col.max(0) as usize;
    let new_leader = host::with_current_line(|line| {
        alloc_api_string(line.get(start_col..cur_col.min(line.len())).unwrap_or(&[]))
    });
    host::set_leader_api(new_leader);
    ins_compl_new_leader();
}

pub fn reovim_ins_compl_col_range_attr(line: i32, column: i32) -> i32 {
    let has_preinsert = reovim_ins_compl_has_preinsert() || preinsert_longest();
    if fuzzy() || (!compl_state(|s| s.highlight_longest.get()) && preinsert_longest()) {
        return -1;
    }
    let name = if has_preinsert {
        c"PreInsert"
    } else {
        c"ComplMatchIns"
    };
    let attribute = host::highlight_bytes(name.to_bytes());
    if attribute == 0 {
        return -1;
    }
    let leader_api = host::leader_api();
    let leader = if !leader_api.data.is_null() {
        leader_api
    } else {
        host::original_api()
    };
    let start = compl_state(|s| s.column.get()) + leader.size as i32;
    let Some(shown) = shown_match() else {
        return -1;
    };
    if !shown.text_bytes().contains(&b'\n') {
        return if column >= start && column < compl_state(|s| s.insertion_end.get()) {
            attribute
        } else {
            -1
        };
    }
    let cur_line = cursor_pos(curwin()).line;
    let compl_line = compl_state(|s| s.completion_line.get());
    let ins_end = compl_state(|s| s.insertion_end.get());
    if (line == compl_line && column >= start && column < host::maximum_column())
        || (line > compl_line && line < cur_line)
        || (line == cur_line && column <= ins_end)
    {
        attribute
    } else {
        -1
    }
}
fn do_autocmd_completedone(key: i32, mode: i32, word: Option<&[u8]>) {
    let guard = VEventGuard::enter();
    let mode_name = host::mode_name_bytes(mode);
    host::dict_set(
        guard.event,
        c"complete_word",
        host::DictField::Bytes(word.unwrap_or(&[])),
    );
    host::dict_set(
        guard.event,
        c"complete_type",
        host::DictField::Bytes(mode_name),
    );
    let reason: &[u8] = if key == 25 || word.is_some() {
        b"accept"
    } else if key == 5 {
        b"cancel"
    } else {
        b"discard"
    };
    host::dict_set(guard.event, c"reason", host::DictField::Bytes(reason));
    host::dict_set_readonly(guard.event);
    host::completion_event(false);
}

fn trigger_complete_changed_event(current: i32) {
    let Some(_guard) = CompletionEventGuard::try_enter() else {
        return;
    };
    let item = if current < 0 {
        DictMut::alloc().map_or(ptr::null_mut(), DictMut::into_raw)
    } else if let Some(curr) = curr_match() {
        ins_compl_dict_alloc(curr)
    } else {
        DictMut::alloc().map_or(ptr::null_mut(), DictMut::into_raw)
    };
    let vevent = VEventGuard::enter();
    host::dict_set(vevent.event, c"completed_item", host::DictField::Dict(item));
    host::popup_event_info(vevent.event);
    host::dict_set_readonly(vevent.event);
    let saved_lock = host::ComplGlobals::read().text_lock;
    let _lock_guard = GlobalI32Guard::save(host::GlobalI32::TextLock, saved_lock);
    host::set_global_i32(host::GlobalI32::TextLock, saved_lock + 1);
    host::completion_event(true);
}

use crate::cursor::load as field;

fn ins_compl_next_buf(buffer: *mut c_void, flag: i32) -> Option<BufferRef> {
    let cur_buf = curbuf();
    let cur_win = curwin();
    if flag == b'w' as i32 {
        let scan_win = compl_state(|s| s.scan_window.get());
        if buffer == cur_buf.as_ptr() || !host::window_valid(scan_win) {
            compl_state(|s| s.scan_window.set(Some(cur_win)));
        }
        loop {
            let cur_scan = compl_state(|s| s.scan_window.get());
            let next_win = cur_scan
                .and_then(|w| host::live_ref(w).next())
                .map(|w| w.raw())
                .or_else(|| {
                    crate::value::window::host::windows_live_iter()
                        .next()
                        .map(|w| w.raw())
                });
            compl_state(|s| s.scan_window.set(next_win));
            let Some(next_win) = next_win else {
                break;
            };
            let lw = host::live_ref(next_win);
            let win_buf = lw.buffer();
            let scanned = win_buf.is_some_and(|b| b.read(host::buf_scanned()));
            if next_win == cur_win || (!scanned && lw.read(host::win_preview_scan())) {
                return win_buf.map(|b| b.raw());
            }
        }
        return None;
    }
    let mut cur = BufferRef::from_raw(buffer);
    loop {
        let next = cur
            .and_then(|b| host::live_ref(b).next())
            .or_else(|| host::all_buffers().next())
            .map(|b| b.raw());
        cur = next;
        let bref = cur?;
        if bref == cur_buf {
            return Some(bref);
        }
        let lb = host::live_ref(bref);
        let listed = lb.read(buf::LISTED) != 0;
        let memline_null = lb.read(host::buf_memline()).is_null();
        let skip = if flag == b'U' as i32 {
            listed
        } else {
            !listed || memline_null != (flag == b'u' as i32)
        };
        if !skip && !lb.read(host::buf_scanned()) {
            return Some(bref);
        }
    }
}

fn get_next_bufname_token() {
    let g = host::ComplGlobals::read();
    let orig_bytes = api_bytes(host::original_api());
    let add_flags = if g.ignore_case { 16 } else { 0 };
    for lb in host::all_buffers() {
        if lb.read(buf::LISTED) != 0 && !lb.read(buf::SFNAME).is_null() {
            let name_bytes = lb.read_cstr_bytes(buf::SFNAME);
            let tail =
                crate::paths::tail_bytes(name_bytes, crate::value::abi_types::PATH_FLAGS, |b| {
                    b.is_ascii_alphabetic()
                });
            if prefix_eq_n(tail, orig_bytes, orig_bytes.len()) {
                ins_compl_add(ComplAdd::new(tail, add_flags));
            }
        }
    }
}

fn ins_compl_expand_multiple(text: &[u8]) {
    let indent = host::indentation();
    for (idx, chunk) in text.split(|&b| b == b'\n').enumerate() {
        if idx > 0 {
            host::change_open_line(1, host::open_line_flags(), indent);
        }
        if !chunk.is_empty() {
            host::change_insert_character_bytes(chunk);
        }
    }
    compl_state(|s| s.insertion_end.set(cursor_pos(curwin()).col));
}

fn ins_compl_insert_bytes(text: &[u8]) {
    host::change_insert_bytes(text);
    compl_state(|s| s.insertion_end.set(cursor_pos(curwin()).col));
}

fn get_wholeline_compl_info(line: &[u8], column: i32) -> i32 {
    let white = leading_indent_len(line);
    compl_state(|s| {
        s.column.set(white as i32);
        s.length.set((column - white as i32).max(0));
    });
    let len = compl_state(|s| s.length.get()) as usize;
    let slice = line
        .get(white..white.saturating_add(len).min(line.len()))
        .unwrap_or(&[]);
    let pat = if host::ComplGlobals::read().ignore_case {
        host::fold_case_api(slice)
    } else {
        alloc_api_string(slice)
    };
    set_compl_pattern(pat);
    1
}

fn get_spell_compl_info(start: i32, column: i32) -> i32 {
    let bad_len = compl_state(|s| s.spell_bad_len.get());
    let start_col = if bad_len > 0 {
        assert!(bad_len <= i32::MAX as usize);
        column - bad_len as i32
    } else {
        host::spell_start(start)
    };
    compl_state(|s| s.column.set(start_col));
    if start_col >= start {
        compl_state(|s| {
            s.length.set(0);
            s.column.set(column);
        });
    } else {
        host::spell_capital(start_col);
        compl_state(|s| s.length.set(column - start_col));
    }
    let col = compl_state(|s| s.column.get()).max(0) as usize;
    let len = compl_state(|s| s.length.get()).max(0) as usize;
    let pat = host::with_current_line(|line| {
        alloc_api_string(
            line.get(col..col.saturating_add(len).min(line.len()))
                .unwrap_or(&[]),
        )
    });
    set_compl_pattern(pat);
    1
}

fn set_compl_globals(start: i32, column: i32, source_completion: bool) {
    if source_completion {
        compl_state(|s| clear_cell_api_string(&s.source_pattern));
        let orig = host::original_api();
        if start < compl_state(|s| s.column.get()) {
            let pat = prepend_startcol_text(api_bytes(orig), start);
            set_compl_source_pattern(pat);
            return;
        }
        let pat = if orig.data.is_null() {
            orig
        } else {
            alloc_api_string(api_bytes(orig))
        };
        set_compl_source_pattern(pat);
    } else {
        let clamped = if start < 0 || start > column {
            column
        } else {
            start
        };
        let length = column - clamped;
        let s_idx = clamped.max(0) as usize;
        let len_u = length.max(0) as usize;
        let pat = host::with_current_line(|line| {
            alloc_api_string(
                line.get(s_idx..s_idx.saturating_add(len_u).min(line.len()))
                    .unwrap_or(&[]),
            )
        });
        set_compl_pattern(pat);
        compl_state(|s| {
            s.column.set(clamped);
            s.length.set(length);
        });
    }
}

fn show_pum(previous_row: i32, previous_left: i32) {
    let disabled = host::ComplGlobals::read().redraw_disabled;
    let _redraw_guard = GlobalI32Guard::save(host::GlobalI32::RedrawDisabled, disabled);
    host::set_global_i32(host::GlobalI32::RedrawDisabled, 0);
    host::set_cursor();
    let lw = host::live_curwin();
    if previous_row != lw.read(host::win_row_scan())
        || previous_left != lw.read(host::win_col_scan())
    {
        ins_compl_del_pum();
    }
    reovim_ins_compl_show_pum();
    host::set_cursor();
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MatchSortOrder {
    Fuzzy,
    Nearest,
}

fn compare_match_nodes(order: MatchSortOrder, a: LiveMatch, b: LiveMatch) -> i32 {
    let sa = a.get().score;
    let sb = b.get().score;
    match order {
        MatchSortOrder::Fuzzy => sb.cmp(&sa) as i32,
        MatchSortOrder::Nearest => {
            if sa == i32::MIN || sb == i32::MIN {
                0
            } else {
                sa.cmp(&sb) as i32
            }
        }
    }
}

/// Pure Safe Rust stable bottom-up merge sort matching C `reovim_mergesort_list` behavior
/// even when the comparator uses `i32::MIN` as an intransitive wildcard sentinel.
fn bottom_up_merge_sort<T: Copy>(
    items: &mut [T],
    scratch: &mut Vec<T>,
    mut cmp: impl FnMut(T, T) -> i32,
) {
    let len = items.len();
    if len <= 1 {
        return;
    }
    scratch.clear();
    scratch.resize(len, items[0]);
    let mut width = 1usize;
    while width < len {
        let mut left = 0usize;
        while left < len {
            let mid = (left + width).min(len);
            let right = (left + width * 2).min(len);
            let (mut i, mut j, mut k) = (left, mid, left);
            while i < mid && j < right {
                if cmp(items[i], items[j]) <= 0 {
                    scratch[k] = items[i];
                    i += 1;
                } else {
                    scratch[k] = items[j];
                    j += 1;
                }
                k += 1;
            }
            if i < mid {
                scratch[k..k + (mid - i)].copy_from_slice(&items[i..mid]);
            } else if j < right {
                scratch[k..k + (right - j)].copy_from_slice(&items[j..right]);
            }
            left += width * 2;
        }
        items.copy_from_slice(&scratch[..len]);
        width *= 2;
    }
}

fn sort_compl_match_list(order: MatchSortOrder) {
    let Some(first) = first_match() else {
        return;
    };
    if first.next() == Some(first) {
        return;
    }
    let Some(last) = first.previous() else {
        return;
    };
    ins_compl_make_linear();
    let forward = compl_state(|s| s.shown_direction.get()) == 1;
    let start = if forward { first.next() } else { Some(first) };
    let stop = if forward { None } else { Some(last) };
    MATCH_SORT_BUF.with_borrow_mut(|buf| {
        buf.clear();
        let mut cur = start;
        let mut idx = 0u32;
        let mut has_min_score = false;
        while let Some(node) = cur {
            if Some(node) == stop {
                break;
            }
            let score = node.get().score;
            if score == i32::MIN {
                has_min_score = true;
            }
            buf.push(MatchSortItem {
                entry: node,
                score,
                orig_idx: idx,
            });
            idx = idx.wrapping_add(1);
            cur = node.next();
        }
        if buf.len() <= 1 {
            return;
        }
        match order {
            MatchSortOrder::Fuzzy => {
                buf.sort_unstable_by(|a, b| {
                    b.score
                        .cmp(&a.score)
                        .then_with(|| a.orig_idx.cmp(&b.orig_idx))
                });
            }
            MatchSortOrder::Nearest if !has_min_score => {
                buf.sort_unstable_by(|a, b| {
                    a.score
                        .cmp(&b.score)
                        .then_with(|| a.orig_idx.cmp(&b.orig_idx))
                });
            }
            MatchSortOrder::Nearest => {
                MATCH_SORT_SCRATCH.with_borrow_mut(|scratch| {
                    bottom_up_merge_sort(buf, scratch, |a, b| {
                        compare_match_nodes(order, a.entry, b.entry)
                    });
                });
            }
        }
        for i in 0..buf.len() {
            let node = buf[i].entry;
            let prev = if i == 0 {
                if forward { Some(first) } else { None }
            } else {
                Some(buf[i - 1].entry)
            };
            let next = if i + 1 == buf.len() {
                if forward { None } else { Some(last) }
            } else {
                Some(buf[i + 1].entry)
            };
            node.set_previous(prev);
            node.set_next(next);
        }
        if forward {
            first.set_next(Some(buf[0].entry));
        } else {
            set_compl_first_match(buf[0].entry.as_ptr());
            last.set_previous(Some(buf[buf.len() - 1].entry));
        }
    });
    ins_compl_make_cyclic();
    compl_index_invalidate_fuzzy();
}

fn ins_compl_del_pum() {
    if !compl_state(CompleteRuntimeState::has_popup_array) {
        return;
    }
    host::undisplay(false);
    compl_state(|s| s.popup_active.set(false));
}

pub fn reovim_pum_wanted() -> bool {
    completion_flags() & (host::popup_flags()[3] | host::menu_one()) != 0
        || compl_state(|s| s.autocomplete.get())
}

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

fn ins_compl_build_pum() -> i32 {
    compl_state(|s| s.popup_count.set(0));
    if reovim_ins_compl_need_restart() {
        host::clear_leader_api();
    }
    let leader_api = host::leader_api();
    let leader_opt = (!leader_api.data.is_null()).then(|| api_bytes(leader_api));
    let ignore_case = leader_opt.is_some_and(|b| host::case_insensitive_bytes(b) != 0);
    let (mode, flags) = (compl_state(|s| s.mode.get()), completion_flags());
    let narrow = !fuzzy()
        && LAST_PUM_FILTER.with_borrow(|last| {
            last.as_ref().is_some_and(|last| {
                last.mode == mode
                    && last.flags == flags
                    && (last.ignore_case || !ignore_case)
                    && leader_opt.is_some_and(|text| text.starts_with(&last.leader))
            })
        });
    let mut truncated = false;
    let no_select = completion_flags() & host::popup_flags()[0] != 0
        || (compl_state(|s| s.autocomplete.get()) && !reovim_ins_compl_has_preinsert());
    let mut head: Option<LiveMatch> = None;
    let mut tail: Option<LiveMatch> = None;
    let forward = compl_state(|s| s.shown_direction.get()) == 1;
    let source_completion = compl_state(CompleteRuntimeState::has_sources);
    let first = first_match().expect("first_match is non-null in ins_compl_build_pum");
    let mut shown_node = shown_match();
    let mut shown_ok = shown_node.is_some_and(LiveMatch::is_original);
    let orig_api = host::original_api();
    let orig_opt = (!orig_api.data.is_null()).then(|| api_bytes(orig_api));
    if leader_opt == orig_opt && !shown_ok {
        let target = if no_select {
            first
        } else {
            first.next().unwrap_or(first)
        };
        set_compl_shown_match(target.as_ptr());
        shown_node = Some(target);
    }
    let mut found_shown = false;
    let mut shown: Option<LiveMatch> = None;
    let mut index = 0;
    let mut current = -1;
    let mut counts = if source_completion {
        vec![0i32; compl_state(|s| s.source_count.get()).max(0) as usize]
    } else {
        Vec::new()
    };
    get_leader_for_startcol(None, true);
    let infer_case = host::ComplGlobals::read().infer_case;
    let mut entry = Some(first);
    while let Some(node) = entry {
        let m = node.get();
        let was_shown = m.in_array;
        node.update(|slot| slot.in_array = false);
        let leader = get_leader_for_startcol(Some(node), true);
        let leader_bytes = api_bytes(leader);
        if mode == 0
            && !infer_case
            && !leader.data.is_null()
            && host::case_insensitive_bytes(leader_bytes) == 0
            && !fuzzy()
        {
            node.update(|slot| slot.flags &= !16);
        }
        let matches_filter = leader.data.is_null()
            || ((!narrow || was_shown) && ins_compl_equal(node, leader_bytes))
            || (fuzzy() && m.score != i32::MIN);
        if m.flags & 1 == 0 && matches_filter {
            let source = m.source_index;
            let mut exceeded = false;
            if forward && source != -1 && source_completion {
                counts[source as usize] += 1;
                let maximum = compl_state(|s| {
                    s.source_at(source as usize)
                        .map_or(0, |src| src.maximum_matches)
                });
                exceeded = maximum > 0 && counts[source as usize] > maximum;
                truncated |= exceeded;
            }
            if !exceeded {
                compl_state(|s| s.popup_count.set(s.popup_count.get() + 1));
                node.update(|slot| slot.in_array = true);
                if head.is_none() {
                    head = Some(node);
                } else if let Some(t) = tail {
                    t.set_matched_next(Some(node));
                }
                tail = Some(node);
                if !shown_ok && !fuzzy() {
                    if Some(node) == shown_node || found_shown {
                        set_compl_shown_match(node.as_ptr());
                        shown_node = Some(node);
                        found_shown = true;
                        shown_ok = true;
                    } else {
                        shown = Some(node);
                    }
                    current = index;
                } else if fuzzy() {
                    if index == 0 {
                        shown = Some(node);
                    }
                    if !shown_ok && Some(node) == shown_node {
                        current = index;
                        shown_ok = true;
                    }
                }
                index += 1;
            }
        }
        if Some(node) == shown_node && !fuzzy() {
            found_shown = true;
            if m.flags & 1 != 0 {
                shown_ok = true;
            }
            if !shown_ok && let Some(s_node) = shown {
                set_compl_shown_match(s_node.as_ptr());
                shown_node = Some(s_node);
                shown_ok = true;
            }
        }
        let next = node.next();
        if next == Some(first) {
            break;
        }
        entry = next;
    }
    let filter = (!fuzzy() && !truncated).then(|| PumFilter {
        leader: leader_opt.unwrap_or_default().to_vec(),
        mode,
        flags,
        ignore_case,
    });
    LAST_PUM_FILTER.with_borrow_mut(|last| *last = filter);
    if compl_state(|s| s.popup_count.get()) == 0 {
        return -1;
    }
    if fuzzy() && !no_select && !shown_ok {
        if let Some(s_node) = shown {
            set_compl_shown_match(s_node.as_ptr());
        }
        shown_ok = true;
        current = 0;
    }
    compl_state(|s| {
        let mut items = s.popup_items.borrow_mut();
        items.clear();
        items.reserve(s.popup_count.get() as usize);
        let mut cur = head;
        while let Some(node) = cur {
            let m = node.get();
            items.push(PopupItem {
                text: if !m.display[0].is_null() {
                    m.display[0]
                } else {
                    m.text.data
                },
                kind: m.display[1],
                extra: if !m.display[2].is_null() {
                    m.display[2]
                } else {
                    m.filename
                },
                info: m.display[3],
                source_index: m.source_index,
                abbreviation_highlight: m.abbreviation_highlight,
                kind_highlight: m.kind_highlight,
            });
            let next = node.matched_next();
            node.set_matched_next(None);
            cur = next;
        }
        s.popup_active.set(!items.is_empty());
    });
    if shown_ok { current } else { -1 }
}

pub fn reovim_ins_compl_show_pum() {
    if !reovim_pum_wanted() || !pum_enough_matches() {
        return;
    }
    host::update_screen();
    let changed = !compl_state(CompleteRuntimeState::has_popup_array);
    let current = if changed {
        ins_compl_build_pum()
    } else if let Some(shown) = shown_match() {
        let m = shown.get();
        compl_state(|s| s.find_popup_match_index(m.text.data, m.display[0]))
    } else {
        -1
    };
    if !compl_state(CompleteRuntimeState::has_popup_array) {
        if compl_state(|s| s.started.get()) && host::has_changed_event() {
            trigger_complete_changed_event(current);
        }
        return;
    }
    reovim_base::editor_globals::set_dollar_vcol(-1);
    let win = curwin();
    let column = cursor_pos(win).col;
    let compl_col = compl_state(|s| s.column.get());
    with_cursor_mut(win, |c| c.col = compl_col);
    compl_state(|s| s.selected.set(current));
    compl_state(|s| {
        let items = s.popup_items.borrow();
        let count = s.popup_count.get().max(0) as usize;
        let slice = &items[..count.min(items.len())];
        host::display_popup(slice, current, changed, 0);
    });
    with_cursor_mut(curwin(), |c| c.col = column);
    if compl_state(|s| s.started.get()) && compl_curr_match() != compl_shown_match() {
        set_compl_curr_match(compl_shown_match());
    }
    if host::has_changed_event() {
        trigger_complete_changed_event(current);
    }
}

fn ins_compl_fuzzy_sort() {
    let flags = completion_flags();
    set_fuzzy_score();
    if flags & host::popup_flags()[1] == 0 {
        sort_compl_match_list(MatchSortOrder::Fuzzy);
        if flags & (host::popup_flags()[2] | host::popup_flags()[0]) == host::popup_flags()[2]
            && let Some(first) = first_match()
        {
            let forward = compl_state(|s| s.shown_direction.get()) == 1;
            let none = shown_match()
                == if forward {
                    Some(first)
                } else {
                    first.previous()
                };
            if !none {
                let target = if !compl_state(|s| s.autocomplete.get()) && forward {
                    first.next().unwrap_or(first)
                } else {
                    first
                };
                set_compl_shown_match(target.as_ptr());
            }
        }
    }
}

use crate::value::cindent::cursor as completion_cursor;

fn leader_text() -> ApiString {
    let leader = host::leader_api();
    if leader.data.is_null() {
        host::original_api()
    } else {
        leader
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
    (cursor_pos(curwin()).col - compl_state(|s| s.column.get())).max(0)
}

fn compl_line_matches(expected: &[u8]) -> bool {
    if preinsert_effect() {
        return false;
    }
    let cur = cursor_pos(curwin());
    if cur.line != compl_state(|s| s.completion_line.get()) {
        return false;
    }
    let start = compl_state(|s| s.column.get());
    let cur_col = cur.col;
    if start < 0 || cur_col < start || (cur_col - start) as usize != expected.len() {
        return false;
    }
    host::with_current_line(|line| {
        if (cur_col as usize) > line.len() {
            return false;
        }
        line.get(start as usize..cur_col as usize) == Some(expected)
    })
}

fn cpt_only_builtin_word_sources() -> bool {
    let cur = curbuf();
    let lb = host::live_curbuf();
    let source = lb.read(host::buf_cpt());
    if source.is_null() {
        return false;
    }
    let cpt = lb.read_cstr_bytes(host::buf_cpt());
    let g = host::ComplGlobals::read();
    let has_tagfunc = !lb.read_cstr_bytes(host::buf_tagfunc()).is_empty() || g.global_tfu_nonempty;
    let has_thesaurusfunc = !local_function_bytes(cur, 2).is_empty() || g.global_tsrfu_nonempty;
    cpt_only_builtin_word_sources_bytes(cpt, has_tagfunc, has_thesaurusfunc)
}

fn compl_line_matches_at_word_end(expected: &[u8]) -> bool {
    if !compl_line_matches(expected) {
        return false;
    }
    let cur_col = cursor_pos(curwin()).col.max(0) as usize;
    host::with_current_line(|line| {
        if cur_col >= line.len() {
            return true;
        }
        !host::option_value_is_word(&line[cur_col..])
    })
}

pub fn reovim_ins_compl_refresh_always() -> bool {
    matches!(compl_state(|s| s.mode.get()), 12 | 13) && compl_state(|s| s.refresh_always.get())
}

pub fn reovim_ins_compl_has_autocomplete() -> bool {
    let local = host::live_curbuf().read(host::buf_local_ac());
    if local >= 0 {
        local != 0
    } else {
        host::ComplGlobals::read().global_autocomplete
    }
}

fn ins_compl_has_multiple() -> bool {
    shown_match().is_some_and(|m| m.text_bytes().contains(&b'\n'))
}

pub fn reovim_ins_compl_lnum_in_range(line: i32) -> bool {
    ins_compl_has_multiple()
        && line >= compl_state(|s| s.completion_line.get())
        && line <= cursor_pos(curwin()).line
}

pub fn reovim_is_cpt_func_refresh_always() -> bool {
    compl_state(CompleteRuntimeState::any_source_refresh_always)
}

fn find_word_start_bytes(bytes: &[u8]) -> usize {
    find_word_start_offset(bytes, host::word_class, advance_cluster_unbounded)
}

/// # Safety
/// `text` must point to a valid NUL-terminated string.
pub unsafe fn reovim_find_word_start(text: *mut u8) -> *mut u8 {
    // SAFETY: Caller guarantees `text` is a valid NUL-terminated C string.
    unsafe { cstr_offset_by(text, find_word_start_bytes) }
}

/// # Safety
/// `text` must point to a valid NUL-terminated string.
pub unsafe fn reovim_find_line_end(text: *mut u8) -> *mut u8 {
    // SAFETY: Caller guarantees `text` is a valid NUL-terminated C string.
    unsafe { cstr_offset_by(text, trim_trailing_crlf_len) }
}

fn remove_old_matches() {
    let Some(first) = first_match() else {
        return;
    };
    let forward = first.get().source_index < 0;
    let source = compl_state(|s| s.source_index.get());
    if source < 0 {
        return;
    }
    let dir = if forward { 1 } else { -1 };
    compl_state(|s| {
        s.direction.set(dir);
        s.shown_direction.set(dir);
    });
    let mut removed = false;
    let mut current = Some(first);
    while let Some(node) = current {
        let next = node.next();
        if node.get().source_index == source {
            if !removed && shown_match() == Some(node) {
                removed = true;
            }
            if Some(node) == first_match() {
                set_compl_first_match(next.map_or(ptr::null_mut(), LiveMatch::as_ptr));
                if let Some(n) = next {
                    n.set_previous(None);
                }
            } else if let Some(prev) = node.previous() {
                prev.set_next(next);
                if let Some(n) = next {
                    n.set_previous(Some(prev));
                }
            }
            ins_compl_item_free(node);
        }
        current = next;
    }
    if removed {
        if forward {
            set_compl_shown_match(compl_first_match());
        } else if let Some(mut last) = first_match() {
            while let Some(n) = last.next() {
                last = n;
            }
            set_compl_shown_match(last.as_ptr());
        }
    }
    set_compl_curr_match(compl_first_match());
    let mut cur = first_match();
    while let Some(node) = cur {
        let sidx = node.get().source_index;
        let matches_side = if forward {
            sidx < source
        } else {
            sidx > source
        };
        if !matches_side {
            break;
        }
        let target = if forward { Some(node) } else { node.next() };
        set_compl_curr_match(target.map_or(ptr::null_mut(), LiveMatch::as_ptr));
        cur = node.next();
    }
    compl_index_rebuild(first_match());
}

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

fn find_common_prefix_bytes(current_buffer_only: bool) -> Option<&'static [u8]> {
    if !compl_state(CompleteRuntimeState::has_sources) {
        return None;
    }
    let head = first_match()?;
    let mut counts = vec![0i32; compl_state(|s| s.source_count.get()).max(0) as usize];
    get_leader_for_startcol(None, true);
    let infer_case = host::ComplGlobals::read().infer_case;
    let mode = compl_state(|s| s.mode.get());
    let mut first_slice: Option<&'static [u8]> = None;
    let mut first_length = 0usize;
    let mut length: Option<usize> = None;
    let mut entry = Some(head);
    while let Some(node) = entry {
        let leader = get_leader_for_startcol(Some(node), true);
        let leader_bytes = api_bytes(leader);
        if mode == 0
            && !infer_case
            && !leader.data.is_null()
            && host::case_insensitive_bytes(leader_bytes) == 0
        {
            node.update(|slot| slot.flags &= !16);
        }
        let m = node.get();
        if m.flags & 1 == 0 && (leader.data.is_null() || ins_compl_equal(node, leader_bytes)) {
            let source = m.source_index;
            let mut exceeded = false;
            let src_info = (source != -1)
                .then(|| compl_state(|s| s.source_at(source as usize)))
                .flatten();
            if let Some(src) = src_info {
                counts[source as usize] += 1;
                let maximum = src.maximum_matches;
                exceeded = maximum > 0 && counts[source as usize] > maximum;
            }
            if !exceeded
                && (!current_buffer_only || src_info.is_some_and(|src| src.flag == b'.' as i8))
            {
                let original = leader_text();
                let orig_bytes = api_bytes(original);
                let entry_bytes = node.text_bytes();
                if first_slice.is_none() && prefix_eq_n(orig_bytes, entry_bytes, orig_bytes.len()) {
                    first_slice = Some(entry_bytes);
                    first_length = entry_bytes.len();
                    length = Some(first_length);
                } else if let (Some(fb), Some(cur_len)) = (first_slice, length) {
                    let mut count = 0usize;
                    let mut a_off = 0usize;
                    let mut b_off = 0usize;
                    while count < cur_len && a_off < fb.len() && b_off < entry_bytes.len() {
                        let size = crate::utf8::lead_length(fb[a_off]);
                        if size != crate::utf8::lead_length(entry_bytes[b_off]) {
                            break;
                        }
                        let Some(used) =
                            common_char_bytes(&fb[a_off..], &entry_bytes[b_off..], size)
                        else {
                            break;
                        };
                        count += used;
                        a_off += advance_cluster_unbounded(&fb[a_off..]).max(1);
                        b_off += advance_cluster_unbounded(&entry_bytes[b_off..]).max(1);
                    }
                    length = Some(count);
                    if count == 0 {
                        break;
                    }
                }
            }
        }
        let next = node.next();
        if next == Some(head) {
            break;
        }
        entry = next;
    }
    let leader = leader_text();
    let fb = first_slice?;
    let mut len = length?;
    if len > leader.size {
        if len == first_length {
            let cur_col = cursor_pos(curwin()).col.max(0) as usize;
            host::with_current_line(|line| {
                let rest = line.get(cur_col..).unwrap_or(&[]);
                if !rest.is_empty() && !matches!(rest[0], b' ' | b'\t') {
                    let text_length = find_word_end_bytes(rest);
                    if text_length > 0 && text_length < len - leader.size {
                        let tail_first = &fb[len - text_length..len];
                        if prefix_eq_n(tail_first, rest, text_length) {
                            len -= text_length;
                        }
                    }
                }
            });
        }
        return Some(&fb[..len]);
    }
    None
}

pub fn reovim_ins_compl_delete(new_leader: bool) {
    ins_compl_delete(new_leader);
}

fn ins_compl_delete(new_leader: bool) {
    let mut original_column = 0i32;
    if new_leader {
        let orig_bytes = api_bytes(host::original_api());
        let leader_bytes = api_bytes(leader_text());
        original_column = common_utf8_prefix_len(orig_bytes, leader_bytes) as i32;
    }
    let column = compl_state(|s| {
        s.column.get()
            + if s.continuation.get() & 1 != 0 {
                s.length.get()
            } else {
                original_column
            }
    });
    let column = if preinsert_effect() {
        let ins_end = compl_state(|s| s.insertion_end.get());
        with_cursor_mut(curwin(), |c| c.col = ins_end);
        column + leader_text().size as i32
    } else {
        column
    };
    let mut remaining: Option<Vec<u8>> = None;
    let compl_line = compl_state(|s| s.completion_line.get());
    if cursor_pos(curwin()).line > compl_line {
        let cur_col = cursor_pos(curwin()).col.max(0) as usize;
        remaining = host::with_current_line(|line_bytes| {
            (cur_col < line_bytes.len()).then(|| line_bytes[cur_col..].to_vec())
        });
        while cursor_pos(curwin()).line > compl_line {
            let line = cursor_pos(curwin()).line;
            if host::ml_delete_current(line, 0) == 0 {
                return;
            }
            host::change_line_marks(line, 1, true);
            with_cursor_mut(curwin(), |c| c.line -= 1);
        }
        let end_col = buf_line_len(curbuf(), cursor_pos(curwin()).line);
        with_cursor_mut(curwin(), |c| c.col = end_col);
    }
    if cursor_pos(curwin()).col > column {
        if crate::input::edit::arrow::reovim_stop_arrow() == 0 {
            return;
        }
        crate::input::edit::lifecycle::reovim_backspace_until_column(column);
        compl_state(|s| s.insertion_end.set(cursor_pos(curwin()).col));
    }
    if let Some(rem) = remaining {
        let saved_col = cursor_pos(curwin()).col;
        host::change_insert_string(&rem);
        with_cursor_mut(curwin(), |c| c.col = saved_col);
    }
    host::changed_line(curwin());
    host::clear_completed_item();
}

pub fn reovim_ins_compl_insert(move_cursor: bool, insert_prefix: bool) {
    ins_compl_insert(move_cursor, insert_prefix);
}

fn ins_compl_insert(move_cursor: bool, insert_prefix: bool) {
    let length = completion_length();
    let preinsert = reovim_ins_compl_has_preinsert();
    let Some(shown) = shown_match() else {
        return;
    };
    let leader_length = leader_text().size;
    let multiple = ins_compl_has_multiple();
    let mut text_slice = shown.text_bytes();
    if insert_prefix {
        if let Some(prefix) =
            find_common_prefix_bytes(false).or_else(|| find_common_prefix_bytes(true))
        {
            text_slice = prefix;
        }
    } else {
        let index = shown.get().source_index;
        let col = compl_state(|s| s.column.get());
        if index >= 0
            && col >= 0
            && let Some(src) = compl_state(|s| s.source_at(index as usize))
        {
            let start = src.start_column;
            if start >= 0 && start < col {
                let skip = (col - start) as usize;
                if skip <= text_slice.len() {
                    text_slice = &text_slice[skip..];
                }
            }
        }
    }
    if length < (text_slice.len() as i32) {
        let tail = &text_slice[length.max(0) as usize..];
        if multiple {
            ins_compl_expand_multiple(tail);
        } else {
            ins_compl_insert_bytes(tail);
            if (preinsert || insert_prefix) && move_cursor {
                let back = text_slice.len().wrapping_sub(leader_length) as i32;
                with_cursor_mut(curwin(), |c| c.col -= back);
            }
        }
    }
    compl_state(|s| {
        s.used_match
            .set(!(shown.is_original() || (preinsert && !insert_prefix)));
        s.highlight_longest.set(insert_prefix && move_cursor);
    });
    let dictionary = ins_compl_dict_alloc(shown);
    host::completed_item(dictionary);
}

fn ins_compl_longest_insert(prefix: &[u8]) {
    ins_compl_delete(false);
    let len = completion_length().max(0) as usize;
    if len <= prefix.len() {
        ins_compl_insert_bytes(&prefix[len..]);
    }
    crate::input::edit::redraw::reovim_ins_redraw(false);
}

pub fn reovim_ins_compl_bs() -> i32 {
    if preinsert_effect() {
        ins_compl_delete(false);
    }
    let offset = host::with_current_line(|line| {
        let cur_col = cursor_pos(curwin()).col.max(0) as usize;
        previous_character(line, cur_col.min(line.len()))
    });
    let start_col = compl_state(|s| s.column.get());
    let relative = offset as i32 - start_col;
    let mode = compl_state(|s| s.mode.get());
    let compl_len = compl_state(|s| s.length.get());
    if relative < 0
        || (relative == 0 && mode != 13)
        || mode == 16
        || (!host::allow_backspace(b's' as i32) && relative - compl_len < 0)
    {
        return host::backspace();
    }
    if cursor_pos(curwin()).col <= start_col + compl_len || reovim_ins_compl_need_restart() {
        ins_compl_restart();
    }
    let new_leader = host::with_current_line(|line| {
        let s_idx = start_col.max(0) as usize;
        alloc_api_string(line.get(s_idx..offset.min(line.len())).unwrap_or(&[]))
    });
    host::clear_leader_api();
    host::set_leader_api(new_leader);
    if compl_state(|s| s.autocomplete.get())
        && !reovim_ins_compl_has_preinsert()
        && let Some(first) = first_match()
    {
        set_compl_shown_match(first.as_ptr());
    }
    ins_compl_new_leader();
    if let Some(shown) = shown_match() {
        set_compl_curr_match(shown.as_ptr());
    }
    0
}

fn ins_compl_new_leader() {
    ins_compl_del_pum();
    let leader = host::leader_api();
    if !leader.data.is_null() && compl_line_matches(api_bytes(leader)) {
        compl_state(|s| s.insertion_end.set(cursor_pos(curwin()).col));
        host::clear_completed_item();
    } else {
        ins_compl_delete(true);
        let lbytes = api_bytes(host::leader_api());
        let len = completion_length().max(0) as usize;
        if len <= lbytes.len() {
            ins_compl_insert_bytes(&lbytes[len..]);
        }
    }
    compl_state(|s| s.used_match.set(false));
    if host::ComplGlobals::read().autocomplete_delay > 0 {
        host::undisplay(true);
        win_redraw(curwin(), host::redraw_valid_kind());
        host::update_screen();
        host::flush_ui();
    }
    if compl_state(|s| s.started.get()) {
        ins_compl_set_original_text(api_bytes(host::leader_api()));
        if reovim_is_cpt_func_refresh_always() {
            cpt_compl_refresh();
        }
        if fuzzy() {
            ins_compl_fuzzy_sort();
        }
    } else {
        compl_state(|s| {
            s.spell_bad_len.set(0);
            s.restarting.set(true);
        });
        let has_ac = reovim_ins_compl_has_autocomplete();
        compl_state(|s| {
            s.autocomplete.set(has_ac);
            if has_ac {
                s.get_longest.set(false);
            }
        });
        if reovim_ins_complete(14, true) == 0 {
            compl_state(|s| s.continuation.set(0));
        }
        compl_state(|s| s.restarting.set(false));
    }
    compl_state(|s| {
        s.enter_selects
            .set(!s.used_match.get() && s.selected.get() != -1)
    });
    reovim_ins_compl_show_pum();
    if !compl_state(CompleteRuntimeState::has_popup_array) {
        compl_state(|s| s.enter_selects.set(false));
    } else if reovim_ins_compl_has_preinsert() && host::leader_api().size > 0 {
        ins_compl_insert(true, false);
    } else if compl_state(|s| s.started.get())
        && preinsert_longest()
        && host::leader_api().size > 0
        && !preinsert_effect()
    {
        ins_compl_insert(true, true);
    }
    if reovim_ins_compl_refresh_always() {
        compl_state(|s| s.enter_selects.set(false));
    }
}

fn ins_compl_mode_bytes<'a>() -> &'a [u8] {
    let mode = compl_state(|s| s.mode.get());
    if matches!(mode, 1 | 2) || compl_state(|s| s.started.get()) {
        host::mode_name_bytes(mode)
    } else {
        &[]
    }
}

fn collect_complete_info_items(
    mut list: Option<&mut ListMut<'_>>,
    items: bool,
    matches: bool,
) -> i32 {
    let mut selected = -1;
    let Some(first) = first_match() else {
        return selected;
    };
    let curr_num = curr_match().map(|c| c.get().number);
    let mut index = 0;
    let mut entry = Some(first);
    while let Some(node) = entry {
        let m = node.get();
        if m.flags & 1 == 0 {
            if let Some(ref mut out) = list
                && (items || (matches && m.in_array))
                && let Some(mut d) = DictMut::alloc()
            {
                let raw = d.as_ptr();
                out.append_dict(d);
                populate_match_dict(raw, node, (matches && items).then_some(m.in_array));
            }
            if curr_num == Some(m.number) {
                selected = index;
            }
            if !matches || m.in_array {
                index += 1;
            }
        }
        let next = node.next();
        if next == Some(first) {
            break;
        }
        entry = next;
    }
    selected
}

fn get_complete_info(what: *mut List, mut dict: DictMut<'_>) {
    let mut flags = 255 & !(32 | 16);
    if !what.is_null() {
        flags = 0;
        host::for_each_list_value(what, |val| {
            let mut buffer = [0u8; 65];
            let name = ValueRef::from_value(val)
                .str_bytes(&mut buffer)
                .unwrap_or(&[]);
            flags |= match name {
                b"mode" => 1,
                b"pum_visible" => 2,
                b"items" => 4,
                b"selected" => 8,
                b"completed" => 16,
                b"matches" => 32,
                b"preinserted_text" => 64,
                _ => 0,
            };
            true
        });
    }
    let mut result = 1;
    if flags & 1 != 0 {
        result = host::dict_set(
            dict.as_ptr(),
            c"mode",
            host::DictField::Bytes(ins_compl_mode_bytes()),
        );
    }
    if result == 1 && flags & 2 != 0 {
        result = dict.add_number(b"pum_visible", i64::from(host::popup_visible()));
    }
    if result == 1 && flags & 64 != 0 {
        let cur_col = cursor_pos(curwin()).col.max(0) as usize;
        let end_col = compl_state(|s| s.insertion_end.get()).max(0) as usize;
        result = host::with_current_line(|line| {
            let preinserted = if end_col > cur_col && cur_col <= line.len() {
                &line[cur_col..end_col.min(line.len())]
            } else {
                &[]
            };
            host::dict_set(
                dict.as_ptr(),
                c"preinserted_text",
                host::DictField::Bytes(preinserted),
            )
        });
    }
    if result == 1 && flags & (4 | 8 | 32 | 16) != 0 {
        let mut selected = -1;
        let items = flags & 4 != 0;
        let matches = flags & 32 != 0;
        let completed = flags & 16 != 0;
        if flags & 8 != 0 && curr_match().is_some_and(|c| c.get().number == -1) {
            ins_compl_update_sequence_numbers();
        }
        if items || matches {
            let key: &[u8] = if matches && !items {
                b"matches"
            } else {
                b"items"
            };
            result = dict.add_new_list(key, -3, |list| {
                selected = collect_complete_info_items(Some(list), items, matches);
            });
        } else {
            selected = collect_complete_info_items(None, false, false);
        }
        if result == 1 && flags & 8 != 0 {
            result = dict.add_number(b"selected", selected as i64);
            if let Some(win) = host::preview_window_live() {
                let handle = host::win_id(win);
                let number = win.buffer().map_or(0, |b| b.read(host::buf_handle()));
                dict.add_number(b"preview_winid", handle as i64);
                dict.add_number(b"preview_bufnr", number as i64);
            }
        }
        if result == 1
            && selected != -1
            && completed
            && let Some(curr) = curr_match()
            && let Some(d) = DictMut::alloc()
        {
            let raw = d.into_raw();
            populate_match_dict(raw, curr, None);
            host::dict_set(dict.as_ptr(), c"completed", host::DictField::Dict(raw));
        }
    }
}

/// # Safety
/// `arguments` and `result` must satisfy the Vimscript builtin `complete_info()` ABI.
pub unsafe fn reovim_f_complete_info(
    arguments: *mut Value,
    result: *mut Value,
    _function: super::HistoryFunctionData,
) {
    if result.is_null() {
        return;
    }
    // SAFETY: Caller guarantees non-null `result` points to a valid writable `Value` slot.
    let mut r = unsafe { ValueMut::from_raw(result) };
    let Some(dict) = r.alloc_dict() else {
        return;
    };
    // SAFETY: Caller guarantees `arguments` is an `UNKNOWN`-terminated Vimscript arg array.
    let args = unsafe { EvalArgs::from_raw(arguments) };
    let mut what = ptr::null_mut();
    if let Some(arg0) = args.get(0)
        && arg0.kind() != 0
    {
        let Some(list) = value_list_ptr(arg0) else {
            crate::input::buffer::host::error(c"E714: List required");
            return;
        };
        what = list;
    }
    get_complete_info(what, dict);
}

fn set_completion(start: i32, list: *mut List) {
    let flags = completion_flags();
    let longest = flags & host::longest_flag() != 0;
    let no_insert = flags & host::popup_flags()[2] != 0;
    let no_select = flags & host::popup_flags()[0] != 0;
    if compl_state(|s| s.mode.get()) != 0 {
        reovim_ins_compl_prep(32);
    }
    reovim_ins_compl_clear();
    ins_compl_free();
    compl_state(|s| {
        s.get_longest.set(longest);
        s.direction.set(1);
    });
    let cur = cursor_pos(curwin());
    let start = start.min(cur.col);
    compl_state(|s| {
        s.column.set(start);
        s.completion_line.set(cur.line);
        s.length.set(cur.col - start);
    });
    let s_idx = start.max(0) as usize;
    let len_u = compl_state(|s| s.length.get()).max(0) as usize;
    let (orig_api, add_rc) = host::with_current_line(|line| {
        let orig_slice = line
            .get(s_idx..s_idx.saturating_add(len_u).min(line.len()))
            .unwrap_or(&[]);
        let orig_api = alloc_api_string(orig_slice);
        let match_flags = 1
            | 32
            | if host::ComplGlobals::read().ignore_case {
                16
            } else {
                0
            };
        let rc = ins_compl_add(ComplAdd::new(orig_slice, match_flags));
        (orig_api, rc)
    });
    host::set_original_api(orig_api);
    tail::reovim_save_orig_extmarks();
    if add_rc != 1 {
        return;
    }
    compl_state(|s| s.mode.set(16));
    ins_compl_add_list(list);
    let cyc = ins_compl_make_cyclic();
    compl_state(|s| {
        s.matches.set(cyc);
        s.used_match.set(true);
        s.started.set(true);
        s.continuation.set(0);
    });
    let lw = host::live_curwin();
    let row = lw.read(host::win_row_scan());
    let left = lw.read(host::win_col_scan());
    set_compl_curr_match(compl_first_match());
    let none = no_select || longest;
    if no_insert || none {
        reovim_ins_complete(host::vertical_keys()[1], false);
        if none {
            reovim_ins_complete(host::vertical_keys()[0], false);
        }
    } else {
        reovim_ins_complete(14, false);
    }
    compl_state(|s| s.enter_selects.set(no_insert));
    if !compl_state(|s| s.completion_interrupted.get()) {
        show_pum(row, left);
    }
    super::state::reovim_may_trigger_modechanged();
    host::flush_ui();
}

/// # Safety
/// `arguments` must satisfy the Vimscript builtin `complete()` ABI.
pub unsafe fn reovim_f_complete(
    arguments: *mut Value,
    _result: *mut Value,
    _function: super::HistoryFunctionData,
) {
    if host::ComplGlobals::read().input_mode & 16 == 0 {
        crate::input::buffer::host::error(c"E785: complete() can only be used in Insert mode");
        return;
    }
    if !host::undo_allowed_curbuf() {
        return;
    }
    // SAFETY: Caller guarantees `arguments` is an `UNKNOWN`-terminated Vimscript arg array.
    let args = unsafe { EvalArgs::from_raw(arguments) };
    let Some(arg1) = args.get(1) else {
        crate::input::buffer::host::error(c"E474: Invalid argument");
        return;
    };
    if let Some(list) = value_list_ptr(arg1) {
        if let Some(arg0) = args.get(0) {
            let start = arg0.number_strict() as i32;
            if start > 0 {
                set_completion(start - 1, list);
            }
        }
    } else {
        crate::input::buffer::host::error(c"E474: Invalid argument");
    }
}

/// # Safety
/// `result` must point to a valid writable Vimscript `Value`.
pub unsafe fn reovim_f_complete_check(
    _arguments: *mut Value,
    result: *mut Value,
    _function: super::HistoryFunctionData,
) {
    let previous = host::ComplGlobals::read().redraw_disabled;
    let _redraw_guard = GlobalI32Guard::save(host::GlobalI32::RedrawDisabled, previous);
    host::set_global_i32(host::GlobalI32::RedrawDisabled, 0);
    reovim_ins_compl_check_keys(0, true);
    let stopped = compl_state(|s| s.completion_interrupted.get() || s.time_expired.get());
    if result.is_null() {
        return;
    }
    // SAFETY: Caller guarantees non-null `result` points to a valid `Value` return slot.
    unsafe { ValueMut::from_raw(result) }.set_number(i64::from(stopped));
}

fn thesaurus_add_words_in_line(
    filename: Option<&[u8]>,
    line: &[u8],
    pos: &mut usize,
    direction: i32,
    skip_offset: usize,
) -> i32 {
    let mut status = 1;
    let ic = host::ComplGlobals::read().ignore_case;
    while !host::ComplGlobals::read().interrupted {
        if *pos >= line.len() {
            break;
        }
        *pos += find_word_start_bytes(&line[*pos..]);
        if *pos >= line.len() || line[*pos] == b'\n' {
            break;
        }
        let start = *pos;
        let word_len = thesaurus_word_len(&line[start..], advance_cluster_unbounded, |b| {
            host::word(i32::from(b))
        });
        *pos = start + word_len;
        if start != skip_offset {
            status = ins_compl_add_infercase_bytes(
                &line[start..start + word_len],
                ic,
                filename,
                direction,
                false,
                i32::MIN,
            );
            if status == 0 {
                break;
            }
        }
    }
    status
}

fn ins_compl_files(
    files: &[&[u8]],
    thesaurus: bool,
    flags: i32,
    expression: &mut Option<crate::regex::Match>,
    line_buf: &mut [u8],
    direction: &mut i32,
) {
    let leader_api = if fuzzy() {
        leader_text()
    } else {
        retired::EMPTY_STRING
    };
    let mode = compl_state(|s| s.mode.get());
    for &filename in files {
        let g = host::ComplGlobals::read();
        if g.interrupted || compl_state(|s| s.completion_interrupted.get()) {
            break;
        }
        let Some(mut file) = host::open_dictionary_bytes(filename) else {
            if flags != 2 && !host::suppress_scan() && !compl_state(|s| s.autocomplete.get()) {
                host::scan_message(filename);
            }
            continue;
        };
        if flags != 2 && !host::suppress_scan() && !compl_state(|s| s.autocomplete.get()) {
            host::scan_message(filename);
        }
        while !host::ComplGlobals::read().interrupted
            && !compl_state(|s| s.completion_interrupted.get())
            && host::read_dictionary_line(&mut file, line_buf)
        {
            let ic = host::ComplGlobals::read().ignore_case;
            let nul_pos = line_buf
                .iter()
                .position(|&b| b == 0)
                .unwrap_or(line_buf.len());
            let mut offset = 0usize;
            if fuzzy() && !leader_api.data.is_null() && leader_api.size > 0 {
                let line = &line_buf[..nul_pos];
                let end = trim_trailing_crlf_len(line);
                let leader_bytes = api_bytes(leader_api);
                while offset < end {
                    let mut score = 0;
                    let Some((word_start, word_len)) =
                        host::fuzzy_in_line_match(line, &mut offset, leader_bytes, &mut score)
                    else {
                        break;
                    };
                    let tail = &line[word_start..];
                    let len = if matches!(mode, 3 | 16) {
                        trim_trailing_crlf_len(tail)
                    } else {
                        word_len
                    };
                    let added = ins_compl_add_infercase_bytes(
                        &tail[..len],
                        ic,
                        Some(filename),
                        *direction,
                        false,
                        score,
                    );
                    if added == 0 {
                        break;
                    }
                    offset += len.max(1);
                    if compl_state(|s| s.get_longest.get())
                        && mode == 0
                        && let Some(second) = first_match().and_then(LiveMatch::next)
                        && score == second.get().score
                    {
                        compl_state(|s| s.add_best_count(1));
                    }
                }
            } else if let Some(expr) = expression.as_mut()
                && let Ok(line_cstr) = core::ffi::CStr::from_bytes_until_nul(line_buf)
            {
                while crate::input::execute(expr, line_cstr, offset as i32) {
                    let Some(start_off) =
                        host::regex_match_start_offset(expr, &line_buf[..nul_pos])
                    else {
                        break;
                    };
                    let tail = &line_buf[start_off..nul_pos];
                    let match_len = if matches!(mode, 3 | 16) {
                        trim_trailing_crlf_len(tail)
                    } else {
                        find_word_end_bytes(tail)
                    };
                    offset = start_off + match_len;
                    let mut added = ins_compl_add_infercase_bytes(
                        &tail[..match_len],
                        ic,
                        Some(filename),
                        *direction,
                        false,
                        i32::MIN,
                    );
                    if thesaurus {
                        offset = 0;
                        added = thesaurus_add_words_in_line(
                            Some(filename),
                            &line_buf[..nul_pos],
                            &mut offset,
                            *direction,
                            start_off,
                        );
                    }
                    if added == 1 {
                        *direction = 1;
                    } else if added == 0 {
                        break;
                    }
                    if line_buf.get(offset) == Some(&b'\n')
                        || host::ComplGlobals::read().interrupted
                    {
                        break;
                    }
                }
            }
            super::os::reovim_line_breakcheck();
            reovim_ins_compl_check_keys(50, false);
        }
    }
}

fn escape_backslashes(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for &b in bytes {
        if b == b'\\' {
            out.push(b'\\');
        }
        out.push(b);
    }
    out
}

fn ins_compl_dictionaries(start: &[u8], pattern: &[u8], flags: i32, thesaurus: bool) {
    let mut dict_bytes = start;
    let mut direction = compl_state(|s| s.direction.get());
    if dict_bytes.is_empty() {
        if !thesaurus && host::live_curwin().read(host::win_spell()) != 0 {
            dict_bytes = b"spell";
        } else {
            return;
        }
    }
    let mut buffer = vec![0u8; host::dictionary_capacity() as usize];
    let g = host::ComplGlobals::read();
    let _smart_guard = GlobalI32Guard::save(host::GlobalI32::SmartCase, g.smart_case);
    if host::live_curbuf().read(host::buf_infer_case()) != 0 {
        host::set_global_i32(host::GlobalI32::SmartCase, 0);
    }
    let mode = compl_state(|s| s.mode.get());
    let prog = if matches!(mode, 3 | 16) {
        let escaped = escape_backslashes(pattern);
        let mut dict_pat = build_whole_line_dict_pattern(&escaped);
        host::compile_regex(&mut dict_pat, true)
    } else {
        let mut pat_nul = [pattern, &[0]].concat();
        host::compile_regex(&mut pat_nul, host::magic_isset())
    };
    if !prog.is_null() {
        let ic = host::case_insensitive_bytes(pattern) != 0;
        let mut expression = Some(crate::regex::Match {
            prog,
            start: [ptr::null_mut(); 10],
            end: [ptr::null_mut(); 10],
            col: 0,
            ic,
        });
        let mut pos = 0usize;
        while pos < dict_bytes.len()
            && !host::ComplGlobals::read().interrupted
            && !compl_state(|s| s.completion_interrupted.get())
        {
            if flags == 2 {
                ins_compl_files(
                    &[dict_bytes],
                    thesaurus,
                    flags,
                    &mut expression,
                    &mut buffer,
                    &mut direction,
                );
                break;
            }
            let (written, consumed) =
                crate::text::copy_option_part_bytes(&dict_bytes[pos..], b",", &mut buffer);
            pos += consumed;
            if pos < dict_bytes.len() && dict_bytes[pos] == b',' {
                pos += 1;
            }
            let part = &buffer[..written];
            if !thesaurus && part == b"spell" {
                let text = pattern.strip_prefix(b"\\<").unwrap_or(pattern);
                host::spell_dump(text, ic, &mut direction);
            } else if !part.contains(&b'`')
                && let Ok(part_cstr) = core::ffi::CStr::from_bytes_until_nul(&buffer)
            {
                let mut count = 0;
                let mut files = ptr::null_mut();
                if host::expand_dictionary(part_cstr, &mut count, &mut files) == 1 && count > 0 {
                    let wm = host::WildMatches::from_raw(files, count);
                    let mut file_slices: Vec<&[u8]> = Vec::with_capacity(wm.len());
                    for i in 0..wm.len() {
                        file_slices.push(wm.bytes_at(i));
                    }
                    ins_compl_files(
                        &file_slices,
                        thesaurus,
                        flags,
                        &mut expression,
                        &mut buffer,
                        &mut direction,
                    );
                }
            }
            if flags != 0 {
                break;
            }
        }
        host::free_regex(prog);
    }
}

fn may_advance_cpt_index(rest: &[u8]) -> bool {
    if compl_state(|s| s.source_index.get()) == -1 {
        return false;
    }
    rest.iter().any(|&b| !matches!(b, b' ' | b','))
}

fn compl_source_start_timer(index: i32) {
    if compl_state(|s| s.autocomplete.get()) || host::ComplGlobals::read().timeout_option > 0 {
        let now = host::clock();
        compl_state(|s| {
            s.with_source_mut(index as usize, |src| src.started = now);
            s.time_expired.set(false);
        });
    }
}

fn advance_cpt_sources_index_safe() -> i32 {
    let idx = compl_state(|s| s.source_index.get());
    if idx >= 0 && idx < compl_state(|s| s.source_count.get()) - 1 {
        compl_state(|s| s.source_index.set(idx + 1));
        1
    } else {
        host::index_error(idx);
        0
    }
}

fn check_elapsed_time() {
    let start = compl_state(|s| {
        s.source_at(s.source_index.get() as usize)
            .map_or(0, |src| src.started)
    });
    let elapsed = host::clock().wrapping_sub(start) / 1_000_000;
    compl_state(|s| s.record_elapsed_ms(elapsed));
}

pub fn reovim_ins_compl_check_keys(frequency: i32, in_function: bool) {
    if !in_function
        && (crate::input::buffer::retired::with_getchar_state(|s| s.curscript >= 0)
            || reovim_base::editor_globals::ex_normal_busy() != 0)
    {
        return;
    }
    if !compl_state(|s| s.should_check_keys(frequency)) {
        return;
    }
    let mut character = super::buffer::reovim_vpeekc_any();
    let g = host::ComplGlobals::read();
    if character != 0 && !g.disable_available {
        if reovim_vim_is_ctrl_x_key(character) && !matches!(character, 24 | 18) {
            character = super::buffer::reovim_safe_vgetc();
            compl_state(|s| s.shown_direction.set(ins_compl_key2dir(character)));
            ins_compl_next(
                false,
                ins_compl_key2count(character),
                !host::vertical_keys().contains(&character),
            );
        } else {
            character = super::buffer::reovim_safe_vgetc();
            if character != g.first_ignored_key {
                if character != 18 && g.key_typed {
                    compl_state(|s| s.completion_interrupted.set(true));
                }
                super::buffer::reovim_vungetc(character);
            }
        }
    } else {
        let normal = compl_state(|s| {
            s.mode.get() == 0
                && s.continuation.get() & 32 == 0
                && s.has_sources()
                && s.source_index.get() >= 0
        });
        if normal
            && (compl_state(|s| s.autocomplete.get())
                || host::ComplGlobals::read().timeout_option > 0)
        {
            check_elapsed_time();
        }
    }
    let g = host::ComplGlobals::read();
    if compl_state(|s| s.pending.get()) != 0
        && !g.interrupted
        && g.global_flags & (host::popup_flags()[2] | retired::host_retired::fuzzy()) == 0
        && (!compl_state(|s| s.autocomplete.get()) || reovim_ins_compl_has_preinsert())
    {
        let todo = compl_state(|s| s.pending.get()).wrapping_abs();
        compl_state(|s| s.pending.set(0));
        ins_compl_next(false, todo, true);
    }
}

fn ins_compl_continue_search(line: &[u8]) {
    compl_state(|s| s.continuation.set(s.continuation.get() & !6));
    let mode = compl_state(|s| s.mode.get());
    if matches!(mode, 0 | 262 | 263) {
        let cur = cursor_pos(curwin());
        if compl_state(|s| s.start_position.get().line) != cur.line {
            let new_col = leading_indent_len(line) as i32;
            compl_state(|s| {
                s.column.set(new_col);
                s.update_start_position(|p| {
                    p.col = new_col;
                    p.line = cur.line;
                });
                s.continuation.set(s.continuation.get() & !16);
            });
        } else {
            if compl_state(|s| s.continuation.get()) & 8 != 0 {
                compl_state(|s| s.or_continuation(16));
                let start_off =
                    compl_state(|s| s.length.get() + s.start_position.get().col).max(0) as usize;
                let ws = leading_indent_len(line.get(start_off..).unwrap_or(&[]));
                let new_col = (start_off + ws) as i32;
                compl_state(|s| s.update_start_position(|pos| pos.col = new_col));
            }
            compl_state(|s| s.column.set(s.start_position.get().col));
        }
        compl_state(|s| s.length.set(cur.col - s.column.get()));
        if compl_state(|s| s.length.get()) > host::io_capacity() - 75 {
            let capped = host::io_capacity() - 75;
            compl_state(|s| {
                s.continuation.set(s.continuation.get() & !16);
                s.length.set(capped);
                s.column.set(cur.col - capped);
            });
        }
        compl_state(|s| {
            s.or_continuation(1 | 4);
            if s.length.get() < 1 {
                s.continuation.set(s.continuation.get() & 32);
            }
        });
    } else if matches!(mode, 3 | 16 | 19) {
        compl_state(|s| s.continuation.set(1 | 4));
    } else {
        compl_state(|s| s.continuation.set(0));
    }
}

fn expand_by_function(kind: i32, base: ApiString, mut callback: *mut Callback) {
    let original_mode = host::ComplGlobals::read().input_mode;
    if callback.is_null() {
        if !get_complete_funcname_nonempty(kind) {
            return;
        }
        callback = get_insert_callback(kind);
    }
    let base_ptr = if base.data.is_null() {
        c"".as_ptr().cast_mut().cast()
    } else {
        base.data
    };
    let mut arguments = [
        Value {
            kind: 1,
            lock: 0,
            data: crate::value::Payload { number: 0 },
        },
        Value {
            kind: 2,
            lock: 0,
            data: crate::value::Payload { string: base_ptr },
        },
        Value::unknown(),
    ];
    let position = cursor_pos(curwin());
    let saved_lock = host::ComplGlobals::read().text_lock;
    let _lock_guard = GlobalI32Guard::save(host::GlobalI32::TextLock, saved_lock);
    host::set_global_i32(host::GlobalI32::TextLock, saved_lock + 1);
    let mut result = Value::unknown();
    let call_ok = host::callback_call(callback, &mut arguments, &mut result);
    drop(_lock_guard);
    with_cursor_mut(curwin(), |c| *c = position);
    host::check_cursor(curwin());
    host::validate_cursor(curwin());
    let cur = cursor_pos(curwin());
    if cur.line != position.line || cur.col != position.col || cur.extra != position.extra {
        crate::input::buffer::host::error(c"E840: Completion function deleted text");
    } else if call_ok {
        let vref = ValueRef::from_value(&result);
        if let Some(list) = value_list_ptr(vref) {
            ins_compl_add_list(list);
        } else if let Some((dref, _)) = value_as_dict(vref) {
            ins_compl_add_dict(dref);
        }
    }
    host::set_global_i32(host::GlobalI32::InputMode, original_mode);
    host::clear_tv(&mut result);
}

fn get_cpt_func_completion_matches(callback: *mut Callback) {
    let index = compl_state(|s| s.source_index.get()) as usize;
    let Some(src) = compl_state(|s| s.source_at(index)) else {
        return;
    };
    let start = src.start_column;
    if matches!(start, -2 | -3) {
        return;
    }
    set_compl_globals(start, cursor_pos(curwin()).col, true);
    if !src.refresh_always {
        ins_compl_insert_bytes(api_bytes(leader_text()));
    }
    expand_by_function(0, compl_source_pattern(), callback);
    if compl_state(|s| s.source_at(index).is_some_and(|s| !s.refresh_always)) {
        ins_compl_delete(false);
    }
    let refresh = compl_state(|s| s.refresh_always.replace(false));
    compl_state(|s| s.with_source_mut(index, |s| s.refresh_always = refresh));
}
fn cpt_compl_refresh() {
    ins_compl_make_linear();
    let original = host::live_curbuf()
        .read_cstr_bytes(host::buf_cpt())
        .to_vec();
    let source_buf = strip_caret_numbers_nul(&original);
    let source_bytes = &source_buf[..source_buf.len().saturating_sub(1)];
    compl_state(|s| s.source_index.set(0));
    let mut pos = 0usize;
    let mut scratch = [0u8; 512];
    while pos < source_bytes.len() {
        while pos < source_bytes.len() && matches!(source_bytes[pos], b' ' | b',') {
            pos += 1;
        }
        if pos >= source_bytes.len() {
            break;
        }
        let index = compl_state(|s| s.source_index.get()) as usize;
        if compl_state(|s| s.source_at(index).is_some_and(|src| src.refresh_always)) {
            let callback = get_callback_if_cpt_func(&source_bytes[pos..], index as i32);
            if !callback.is_null() {
                remove_old_matches();
                let mut start = 0;
                let cur_col = cursor_pos(curwin()).col;
                let result = get_userdefined_compl_info(cur_col, callback, Some(&mut start));
                let (resolved_start, disable_refresh) =
                    resolve_cpt_refresh_start_col(result, start, cursor_pos(curwin()).col);
                compl_state(|s| {
                    s.with_source_mut(index, |src| {
                        if disable_refresh {
                            src.refresh_always = false;
                        }
                        src.start_column = resolved_start;
                    })
                });
                if result == 1 {
                    compl_source_start_timer(index as i32);
                    get_cpt_func_completion_matches(callback);
                }
            }
        }
        let (_, consumed) =
            crate::text::copy_option_part_bytes(&source_bytes[pos..], b",", &mut scratch);
        pos += consumed;
        if may_advance_cpt_index(&source_bytes[pos..]) {
            advance_cpt_sources_index_safe();
        }
    }
    compl_state(|s| s.source_index.set(-1));
    let cyc = ins_compl_make_cyclic();
    compl_state(|s| s.matches.set(cyc));
}

fn find_next_match_in_menu() -> Option<LiveMatch> {
    let forward = compl_state(|s| s.shown_direction.get()) == 1;
    let mut entry = shown_match()?;
    loop {
        entry = if forward {
            entry.next()
        } else {
            entry.previous()
        }?;
        let m = entry.get();
        if m.next.is_null() || m.in_array || m.flags & 1 != 0 {
            return Some(entry);
        }
    }
}

fn find_next_completion_match(allow_expansion: bool, mut todo: i32, advance: bool) -> Option<i32> {
    let mut found: Option<LiveMatch> = None;
    let no_select = completion_flags() & host::popup_flags()[0] != 0
        || (compl_state(|s| s.autocomplete.get()) && !reovim_ins_compl_has_preinsert());
    let mut matches_out = -1;
    loop {
        todo -= 1;
        if todo < 0 {
            break;
        }
        let shown = shown_match()?;
        let dir = compl_state(|s| s.shown_direction.get());
        let found_end = if dir == 1 && shown.next().is_some() {
            let next = if compl_state(CompleteRuntimeState::has_popup_array) {
                find_next_match_in_menu().unwrap_or(shown)
            } else {
                shown.next().unwrap_or(shown)
            };
            set_compl_shown_match(next.as_ptr());
            first_match().is_some() && (next.next() == first_match() || Some(next) == first_match())
        } else if dir == -1 && shown.previous().is_some() {
            let mut fe = Some(shown) == first_match();
            let prev = if compl_state(CompleteRuntimeState::has_popup_array) {
                find_next_match_in_menu().unwrap_or(shown)
            } else {
                shown.previous().unwrap_or(shown)
            };
            set_compl_shown_match(prev.as_ptr());
            fe |= Some(prev) == first_match();
            fe
        } else {
            if !allow_expansion {
                if advance {
                    compl_state(|s| {
                        let delta = if s.shown_direction.get() == -1 {
                            -(todo + 1)
                        } else {
                            todo + 1
                        };
                        s.pending.set(s.pending.get() + delta);
                    });
                }
                return None;
            }
            if !no_select && advance {
                compl_state(|s| {
                    let delta = if s.shown_direction.get() == -1 { -1 } else { 1 };
                    s.pending.set(s.pending.get() + delta);
                });
            }
            matches_out = ins_compl_get_exp(compl_state(|s| s.start_position.get()));
            while compl_state(|s| {
                s.pending.get() != 0 && s.direction.get() == s.shown_direction.get()
            }) && advance
            {
                let pending = compl_state(|s| s.pending.get());
                let cur_shown = shown_match()?;
                if pending > 0
                    && let Some(next) = cur_shown.next()
                {
                    set_compl_shown_match(next.as_ptr());
                    compl_state(|s| s.pending.set(pending - 1));
                } else if pending < 0
                    && let Some(prev) = cur_shown.previous()
                {
                    set_compl_shown_match(prev.as_ptr());
                    compl_state(|s| s.pending.set(pending + 1));
                } else {
                    break;
                }
            }
            false
        };
        let cur_shown = shown_match()?;
        let leader = get_leader_for_startcol(Some(cur_shown), false);
        let m = cur_shown.get();
        if m.flags & 1 == 0
            && !leader.data.is_null()
            && !ins_compl_equal(cur_shown, api_bytes(leader))
            && !(fuzzy() && m.score != i32::MIN)
        {
            todo += 1;
        } else {
            found = Some(cur_shown);
        }
        if found_end {
            if let Some(f) = found {
                set_compl_shown_match(f.as_ptr());
                break;
            }
            todo = 1;
        }
    }
    Some(matches_out)
}

fn ins_compl_next(allow_expansion: bool, count: i32, insert_match: bool) -> i32 {
    let started = compl_state(|s| s.started.get());
    let original_buffer = curbuf();
    let flags = completion_flags();
    let no_insert = flags & host::popup_flags()[2] != 0
        || (compl_state(|s| s.autocomplete.get()) && !reovim_ins_compl_has_preinsert());
    let preinsert = reovim_ins_compl_has_preinsert();
    let g = host::ComplGlobals::read();
    let delay = compl_state(|s| s.autocomplete.get()) && g.autocomplete_delay > 0;
    let Some(shown) = shown_match() else {
        return -1;
    };
    if !host::leader_api().data.is_null() && !shown.is_original() && !fuzzy() {
        ins_compl_update_shown_match();
    }
    let saved_col = cursor_pos(curwin()).col;
    let mut skipped_orig_delete = false;
    if allow_expansion
        && insert_match
        && compl_state(|s| !s.get_longest.get() || s.used_match.get())
    {
        let orig = host::original_api();
        if no_insert
            && !started
            && !preinsert
            && !preinsert_longest()
            && compl_state(|s| s.mode.get()) == 0
            && cpt_only_builtin_word_sources()
            && !orig.data.is_null()
            && compl_line_matches_at_word_end(api_bytes(orig))
        {
            let compl_col = compl_state(|s| s.column.get());
            with_cursor_mut(curwin(), |c| c.col = compl_col);
            compl_state(|s| s.insertion_end.set(compl_col));
            host::clear_completed_item();
            skipped_orig_delete = true;
        } else {
            ins_compl_delete(false);
        }
    }
    let mut advance = count != 1 || !allow_expansion || !compl_state(|s| s.get_longest.get());
    if compl_state(|s| s.restarting.replace(false)) {
        advance = false;
    }
    let _skip_guard = if skipped_orig_delete {
        SKIP_CURSOR_ORIG_MATCH.store(true, Ordering::Relaxed);
        Some(SkipCursorOrigGuard)
    } else {
        None
    };
    let found_matches = find_next_completion_match(allow_expansion, count, advance);
    drop(_skip_guard);
    let Some(matches) = found_matches else {
        if skipped_orig_delete && curbuf() == original_buffer {
            with_cursor_mut(curwin(), |c| c.col = saved_col);
            compl_state(|s| s.insertion_end.set(saved_col));
        }
        return -1;
    };
    if curbuf() != original_buffer {
        return -1;
    }
    if skipped_orig_delete {
        with_cursor_mut(curwin(), |c| c.col = saved_col);
        compl_state(|s| s.insertion_end.set(saved_col));
    }
    if !started && preinsert_longest() {
        ins_compl_insert(true, true);
        if delay {
            host::update_screen();
        }
    } else if no_insert && !started && !preinsert {
        let orig = host::original_api();
        if skipped_orig_delete && !orig.data.is_null() && compl_line_matches(api_bytes(orig)) {
            compl_state(|s| s.insertion_end.set(cursor_pos(curwin()).col));
            compl_state(|s| s.used_match.set(false));
        } else {
            let orig_bytes = api_bytes(orig);
            let len = completion_length().max(0) as usize;
            if len <= orig_bytes.len() {
                ins_compl_insert_bytes(&orig_bytes[len..]);
            }
            compl_state(|s| s.used_match.set(false));
            tail::reovim_restore_orig_extmarks();
        }
    } else if insert_match {
        let cur_shown =
            shown_match().expect("shown_match is live after find_next_completion_match");
        if compl_state(|s| !s.get_longest.get() || s.used_match.get()) {
            let prefix = preinsert_longest() && cur_shown.is_original();
            ins_compl_insert(preinsert || prefix, prefix);
        } else {
            let lbytes = api_bytes(host::leader_api());
            let len = completion_length().max(0) as usize;
            if len <= lbytes.len() {
                ins_compl_insert_bytes(&lbytes[len..]);
            }
        }
        let orig = host::original_api();
        if !cur_shown.get().text.data.is_null()
            && !orig.data.is_null()
            && cur_shown.text_bytes() == api_bytes(orig)
        {
            tail::reovim_restore_orig_extmarks();
        }
    } else {
        compl_state(|s| s.used_match.set(false));
    }
    if !allow_expansion {
        host::update_screen();
        if !delay {
            reovim_ins_compl_show_pum();
        }
        ins_compl_delete(false);
    }
    let post_shown = shown_match();
    compl_state(|s| {
        s.enter_selects.set(
            if no_insert && !started && post_shown.is_some_and(|m| !m.is_original()) {
                true
            } else {
                !insert_match && s.has_popup_array()
            },
        )
    });
    if post_shown.is_some_and(|m| !m.get().filename.is_null()) {
        ins_compl_show_filename();
    }
    matches
}

pub fn reovim_ins_ctrl_x() {
    if compl_state(|s| s.mode.get()) != 11 {
        if compl_state(|s| s.continuation.get()) & 4 != 0 {
            compl_state(|s| s.or_continuation(6));
        } else {
            compl_state(|s| s.continuation.set(0));
        }
        compl_state(|s| s.mode.set(1));
        reovim_base::editor_globals::set_edit_submode(
            reovim_base::editor_globals::EditSubmode::Mode,
            host::submode_message_translated(1),
        );
        reovim_base::editor_globals::set_edit_submode(
            reovim_base::editor_globals::EditSubmode::Pre,
            None,
        );
        reovim_base::editor_globals::set_redraw_mode(true);
    } else {
        compl_state(|s| s.mode.set(17));
    }
    super::state::reovim_may_trigger_modechanged();
}

pub fn reovim_check_compl_option(dictionary: bool) -> bool {
    let cur = curbuf();
    let lb = host::live_curbuf();
    let local_empty = if dictionary {
        lb.read_cstr_bytes(host::buf_dict()).is_empty()
    } else {
        lb.read_cstr_bytes(host::buf_tsr()).is_empty()
    };
    let g = host::ComplGlobals::read();
    let global_bytes = if dictionary {
        g.global_dict_bytes
    } else {
        g.global_tsr_bytes
    };
    let global_empty = global_bytes.is_empty();
    let fallback_empty = if dictionary {
        host::live_curwin().read(host::win_spell()) == 0
    } else {
        local_function_bytes(cur, 2).is_empty() && !g.global_tsrfu_nonempty
    };
    if local_empty && global_empty && fallback_empty {
        compl_state(|s| s.mode.set(0));
        reovim_base::editor_globals::set_edit_submode(
            reovim_base::editor_globals::EditSubmode::Mode,
            None,
        );
        let message = if dictionary {
            c"'dictionary' option is empty"
        } else {
            c"'thesaurus' option is empty"
        };
        crate::input::buffer::host::error(message);
        if !g.error_silent && !g.assert_failure {
            host::beep();
            host::set_cursor();
            host::message_delay(2004, false);
        }
        false
    } else {
        true
    }
}

fn get_next_dict_tsr_completion(kind: i32, dictionary: Option<&[u8]>, flags: i32) {
    let thesaurus = kind == 266;
    let cur = curbuf();
    let g = host::ComplGlobals::read();
    if thesaurus && (!local_function_bytes(cur, 2).is_empty() || g.global_tsrfu_nonempty) {
        expand_by_function(kind, compl_pattern(), ptr::null_mut());
        return;
    }
    let lb = host::live_curbuf();
    let local_bytes = if thesaurus {
        lb.read_cstr_bytes(host::buf_tsr())
    } else {
        lb.read_cstr_bytes(host::buf_dict())
    };
    let global_bytes = if thesaurus {
        g.global_tsr_bytes
    } else {
        g.global_dict_bytes
    };
    let source = match dictionary {
        Some(d) => d,
        None if local_bytes.is_empty() => global_bytes,
        None => local_bytes,
    };
    let eff_flags = if dictionary.is_none() { 0 } else { flags };
    ins_compl_dictionaries(source, api_bytes(compl_pattern()), eff_flags, thesaurus);
}

fn truncate_filename_start(
    filename: &[u8],
    mut space: i32,
    mut ptr2cells: impl FnMut(&[u8]) -> i32,
    mut cluster_len: impl FnMut(&[u8]) -> usize,
) -> usize {
    let mut start = 0usize;
    let mut end = 0usize;
    while end < filename.len() {
        space -= ptr2cells(&filename[end..]);
        while space < 0 && start < filename.len() {
            space += ptr2cells(&filename[start..]);
            start += cluster_len(&filename[start..]).max(1);
        }
        end += cluster_len(&filename[end..]).max(1);
    }
    start
}

fn ins_compl_show_filename() {
    let lead = host::translate_cstr(c"match in file");
    let space = reovim_base::editor_globals::sc_col() - host::string_width_cstr(lead) - 2;
    if space <= 0 {
        return;
    }
    let Some(shown) = shown_match() else {
        return;
    };
    shown.with_filename_bytes(|filename| {
        let start = truncate_filename_start(
            filename,
            space,
            host::ptr2cells_slice,
            advance_cluster_unbounded,
        );
        if !compl_state(|s| s.autocomplete.get()) {
            let _guard = MsgHistOffGuard::enter();
            host::show_filename_message(lead.to_bytes(), start > 0, &filename[start..]);
            drop(_guard);
            reovim_base::editor_globals::set_redraw_cmdline(false);
        }
    });
}

fn spell_back_to_badword() {
    let mut previous = cursor_pos(curwin());
    compl_state(|s| s.spell_bad_len.set(host::spell_previous(curwin())));
    if cursor_pos(curwin()).col != previous.col {
        host::start_arrow(&mut previous);
    }
}

fn get_next_tag_completion() {
    let pat = compl_pattern();
    let old_ic = host::ComplGlobals::read().ignore_case;
    let new_ic = host::case_insensitive_bytes(api_bytes(pat));
    host::set_global_i32(host::GlobalI32::IgnoreCase, new_ic);
    reovim_base::editor_globals::set_g_tag_at_cursor(1);
    let mut count = 0;
    let mut matches = ptr::null_mut();
    let flags = host::tag_flags()[0]
        | if compl_state(|s| s.mode.get()) != 0 {
            host::tag_flags()[1]
        } else {
            0
        };
    let filename = host::live_curbuf().read(host::buf_ffname());
    if host::find_tags(
        pat,
        &mut count,
        &mut matches,
        flags,
        host::tag_flags()[2],
        filename,
    ) == 1
        && count > 0
    {
        let wm = host::WildMatches::from_raw(matches, count);
        add_wild_matches(&wm, CompleteSlashMode::Default, new_ic != 0);
    }
    reovim_base::editor_globals::set_g_tag_at_cursor(0);
    host::set_global_i32(host::GlobalI32::IgnoreCase, i32::from(old_ic));
}

fn previous_character(line: &[u8], offset: usize) -> usize {
    if offset == 0 || offset > line.len() {
        return 0;
    }
    let back = crate::value::mbyte::utf_head_off_slice(line, offset - 1);
    offset.saturating_sub(back + 1)
}

fn normal_compl_identifier_start(
    line: &[u8],
    mut start: i32,
    mut is_ident: impl FnMut(i32) -> bool,
) -> i32 {
    loop {
        start -= 1;
        if start < 0 || !is_ident(i32::from(line[start as usize])) {
            break;
        }
    }
    start + 1
}

fn get_normal_compl_info(line: &[u8], start: i32, column: i32) -> i32 {
    let quote_pattern = |prefix: &[u8], input: &[u8], suffix: &[u8]| -> ApiString {
        let magic = host::magic_isset();
        let dictionary = matches!(compl_state(|s| s.mode.get()), 265 | 266);
        let built = quote_meta_into(
            prefix,
            input,
            suffix,
            magic,
            dictionary,
            advance_cluster_unbounded,
        );
        alloc_api_string(&built)
    };
    let cont = compl_state(|s| s.continuation.get());
    let mode = compl_state(|s| s.mode.get());
    if cont & 16 != 0 || mode == 263 {
        if cont & 1 == 0 {
            let next_start = normal_compl_identifier_start(line, start, host::identifier);
            compl_state(|s| {
                s.column.set(s.column.get() + next_start);
                s.length.set(column - next_start);
            });
        }
        let col = compl_state(|s| s.column.get()).max(0) as usize;
        let len = compl_state(|s| s.length.get()).max(0) as usize;
        let slice = line
            .get(col..col.saturating_add(len).min(line.len()))
            .unwrap_or(&[]);
        let pat = if host::ComplGlobals::read().ignore_case {
            host::fold_case_api(slice)
        } else {
            alloc_api_string(slice)
        };
        set_compl_pattern(pat);
    } else if cont & 1 != 0 {
        let col_idx = (compl_state(|s| s.column.get()).max(0) as usize).min(line.len());
        let len = compl_state(|s| s.length.get()).max(0) as usize;
        let prefix = if !host::option_value_is_word(&line[col_idx..])
            || (col_idx > 0
                && host::option_value_is_word(&line[previous_character(line, col_idx)..]))
        {
            &b""[..]
        } else {
            &b"\\<"[..]
        };
        let slice = line
            .get(col_idx..col_idx.saturating_add(len).min(line.len()))
            .unwrap_or(&[]);
        set_compl_pattern(quote_pattern(prefix, slice, &[]));
    } else {
        let mut s = start - 1;
        let prev_ok = s >= 0 && {
            let prev = previous_character(line, (s + 1) as usize);
            host::option_value_is_word(&line[prev..])
        };
        if !prev_ok {
            set_compl_pattern(alloc_api_string(b"\\<\\k\\k"));
            compl_state(|st| {
                st.column.set(st.column.get() + column);
                st.length.set(0);
                st.nonkeyword.set(true);
            });
        } else {
            s -= crate::value::mbyte::utf_head_off_slice(line, s as usize) as i32;
            let class = host::word_class(&line[s as usize..]);
            loop {
                s -= 1;
                if s < 0 {
                    break;
                }
                let offset = crate::value::mbyte::utf_head_off_slice(line, s as usize) as i32;
                if class != host::word_class(&line[(s - offset) as usize..]) {
                    break;
                }
                s -= offset;
            }
            s += 1;
            compl_state(|st| {
                st.column.set(st.column.get() + s);
                st.length.set(column - s);
            });
            let col = compl_state(|st| st.column.get()).max(0) as usize;
            let len = compl_state(|st| st.length.get()).max(0) as usize;
            let suffix = if len == 1 { &b"\\k"[..] } else { &b""[..] };
            let slice = line
                .get(col..col.saturating_add(len).min(line.len()))
                .unwrap_or(&[]);
            set_compl_pattern(quote_pattern(b"\\<", slice, suffix));
        }
    }
    if mode == 0 && cont & 32 == 0 {
        setup_cpt_sources();
        prepare_cpt_compl_funcs();
    }
    1
}

fn get_filename_compl_info(line: &[u8], start: i32, column: i32) -> i32 {
    let mut start = start;
    if start > 0 {
        let orig_idx = (start as usize).min(line.len());
        let mut p_idx = previous_character(line, orig_idx);
        while p_idx > 0 && host::filename(crate::utf8::decode_with_length_slice(&line[p_idx..]).1) {
            p_idx = previous_character(line, p_idx);
        }
        let mut file_character = false;
        if host::windows() && p_idx > 0 && host::drive_letter(&line[p_idx - 1..orig_idx]) {
            p_idx -= if p_idx == 1 { 1 } else { 2 };
            file_character = true;
        }
        file_character |= host::filename(crate::utf8::decode_with_length_slice(&line[p_idx..]).1);
        start = if p_idx == 0 && file_character {
            0
        } else {
            p_idx as i32 + 1
        };
    }
    compl_state(|s| {
        s.column.set(s.column.get() + start);
        s.length.set(column - start);
    });
    let col = compl_state(|s| s.column.get()).max(0) as usize;
    let len = compl_state(|s| s.length.get()).max(0) as usize;
    let slice = line
        .get(col..col.saturating_add(len).min(line.len()))
        .unwrap_or(&[]);
    set_compl_pattern(host::addstar(slice, host::expansion_modes()[0]));
    1
}

fn get_cmdline_compl_info(line: &[u8], column: i32) -> i32 {
    let pat = alloc_api_string(&line[..(column.max(0) as usize).min(line.len())]);
    set_compl_pattern(pat);
    let (_context, col) = host::cmdline_complete_expand(compl_pattern(), column);
    compl_state(|s| {
        s.column.set(col);
        s.length.set(column - col);
    });
    1
}

fn get_userdefined_compl_info(
    column: i32,
    mut callback: *mut Callback,
    start_column: Option<&mut i32>,
) -> i32 {
    let is_source = !callback.is_null();
    let mode = host::ComplGlobals::read().input_mode;
    if !is_source {
        let cmode = compl_state(|s| s.mode.get());
        if !get_complete_funcname_nonempty(cmode) {
            let option = if cmode == 12 {
                c"completefunc"
            } else {
                c"omnifunc"
            };
            crate::input::argument_error(c"E764: Option '%s' is not set", option);
            return 0;
        }
        callback = get_insert_callback(cmode);
    }
    let mut arguments = [
        Value {
            kind: 1,
            lock: 0,
            data: crate::value::Payload { number: 1 },
        },
        Value {
            kind: 2,
            lock: 0,
            data: crate::value::Payload {
                string: c"".as_ptr().cast_mut().cast(),
            },
        },
        Value::unknown(),
    ];
    let position = cursor_pos(curwin());
    let saved_lock = host::ComplGlobals::read().text_lock;
    let lock_guard = GlobalI32Guard::save(host::GlobalI32::TextLock, saved_lock);
    host::set_global_i32(host::GlobalI32::TextLock, saved_lock + 1);
    let start = host::callback_number(callback, &mut arguments);
    drop(lock_guard);
    host::set_global_i32(host::GlobalI32::InputMode, mode);
    with_cursor_mut(curwin(), |c| *c = position);
    host::check_cursor(curwin());
    host::validate_cursor(curwin());
    let cur = cursor_pos(curwin());
    if cur.line != position.line || cur.col != position.col || cur.extra != position.extra {
        crate::input::buffer::host::error(c"E840: Completion function deleted text");
        return 0;
    }
    if let Some(out) = start_column {
        *out = start;
    }
    if start == -2 || host::aborting() {
        return 0;
    }
    if start == -3 {
        if is_source {
            return 0;
        }
        compl_state(|s| s.mode.set(0));
        reovim_base::editor_globals::set_edit_submode(
            reovim_base::editor_globals::EditSubmode::Mode,
            None,
        );
        if !host::suppress_menu() {
            host::clear_command_line();
        }
        return 0;
    }
    compl_state(|s| s.refresh_always.set(false));
    if !is_source {
        set_compl_globals(start, column, false);
    }
    1
}

fn compl_get_info(start: i32, column: i32) -> (i32, bool) {
    let mode = compl_state(|s| s.mode.get());
    let thesaurus = mode == 266
        && (!local_function_bytes(curbuf(), 2).is_empty()
            || host::ComplGlobals::read().global_tsrfu_nonempty);
    if matches!(mode, 0 | 19) || (mode & 256 != 0 && !thesaurus) {
        let ok = host::with_current_line(|line| get_normal_compl_info(line, start, column) == 1);
        if !ok {
            return (0, false);
        }
        (1, true)
    } else if matches!(mode, 3 | 16) {
        (
            host::with_current_line(|line| get_wholeline_compl_info(line, column)),
            false,
        )
    } else if mode == 4 {
        (
            host::with_current_line(|line| get_filename_compl_info(line, start, column)),
            false,
        )
    } else if mode == 11 {
        (
            host::with_current_line(|line| get_cmdline_compl_info(line, column)),
            false,
        )
    } else if matches!(mode, 12 | 13) || thesaurus {
        if get_userdefined_compl_info(column, ptr::null_mut(), None) != 1 {
            return (0, false);
        }
        (1, true)
    } else if mode == 14 {
        if get_spell_compl_info(start, column) == 0 {
            return (0, false);
        }
        (1, true)
    } else {
        host::internal_error(c"ins_complete()");
        (0, false)
    }
}

fn set_ctrl_x_mode(character: i32) -> bool {
    let mut result = false;
    match character {
        5 | 25 => {
            compl_state(|s| s.mode.set(2));
            let message = if host::ComplGlobals::read().input_mode & 256 == 0 {
                c" (insert) Scroll (^E/^Y)"
            } else {
                c" (replace) Scroll (^E/^Y)"
            };
            reovim_base::editor_globals::set_edit_submode(
                reovim_base::editor_globals::EditSubmode::Mode,
                Some(host::translate_cstr(message)),
            );
            reovim_base::editor_globals::set_edit_submode(
                reovim_base::editor_globals::EditSubmode::Pre,
                None,
            );
            reovim_base::editor_globals::set_redraw_mode(true);
        }
        12 => compl_state(|s| s.mode.set(3)),
        6 => compl_state(|s| s.mode.set(4)),
        11 => compl_state(|s| s.mode.set(265)),
        18 => {
            if super::buffer::reovim_vpeekc() != b'=' as i32 {
                compl_state(|s| s.mode.set(19));
            }
        }
        20 => compl_state(|s| s.mode.set(266)),
        21 => compl_state(|s| s.mode.set(12)),
        15 => compl_state(|s| s.mode.set(13)),
        115 | 19 => {
            compl_state(|s| s.mode.set(14));
            reovim_base::editor_globals::add_emsg_off(1);
            spell_back_to_badword();
            reovim_base::editor_globals::add_emsg_off(-1);
        }
        29 => compl_state(|s| s.mode.set(261)),
        9 => compl_state(|s| s.mode.set(262)),
        4 => compl_state(|s| s.mode.set(263)),
        22 | 17 => compl_state(|s| s.mode.set(11)),
        26 => {
            compl_state(|s| s.mode.set(0));
            reovim_base::editor_globals::set_edit_submode(
                reovim_base::editor_globals::EditSubmode::Mode,
                None,
            );
            reovim_base::editor_globals::set_redraw_mode(true);
            result = true;
        }
        key if key == host::mode_keys()[0] => compl_state(|s| s.mode.set(262)),
        key => {
            if matches!(key, 16 | 14) {
                if compl_state(|s| s.continuation.get()) & 6 == 0 {
                    compl_state(|s| s.or_continuation(32));
                } else if compl_state(|s| s.continuation_mode.get()) != 0 {
                    compl_state(|s| s.clear_continuation(32));
                }
            }
            if key == 24 {
                if compl_state(|s| s.continuation_mode.get()) != 0 {
                    compl_state(|s| s.continuation.set(0));
                } else {
                    compl_state(|s| s.continuation_mode.set(1));
                }
            }
            compl_state(|s| s.mode.set(0));
            reovim_base::editor_globals::set_edit_submode(
                reovim_base::editor_globals::EditSubmode::Mode,
                None,
            );
            reovim_base::editor_globals::set_redraw_mode(true);
        }
    }
    result
}

pub fn reovim_ins_compl_stop(character: i32, previous_mode: i32, mut result: bool) -> bool {
    let win = curwin();
    let win_buf = host::live_curwin().buffer().map(|b| b.raw());
    let active = compl_state(|s| s.is_active_in(win, win_buf));
    if preinsert_effect() && active {
        ins_compl_delete(false);
    }
    if curr_match().is_some() || !host::leader_api().data.is_null() || character == 5 {
        let text = if let Some(curr) = curr_match()
            && compl_state(|s| s.used_match.get())
            && character != 5
        {
            Some(curr.text_bytes())
        } else {
            None
        };
        ins_compl_fix_redo_buf_for_leader(text);
    }
    let mut cindent =
        crate::input::edit::reovim_get_can_cindent() && crate::input::edit::controller::indent_on();
    if compl_state(|s| s.continuation_mode.get()) == 3 {
        if cindent {
            host::cindent();
            cindent = false;
        }
    } else if !compl_state(|s| s.autocomplete.get()) || compl_state(|s| s.used_match.get()) {
        let column = cursor_pos(curwin()).col;
        if column > 0 {
            crate::cursor::reovim_dec_cursor();
        }
        if !reovim_base::editor_globals::arrow_used()
            && !crate::input::edit::reovim_ins_need_undo_get()
            && character != 5
        {
            crate::input::edit::text::reovim_insertchar(0, 0, -1);
        }
        if column > 0 {
            let cur_col = cursor_pos(curwin()).col.max(0) as usize;
            if host::with_current_line(|line| line.get(cur_col).is_some()) {
                crate::cursor::reovim_inc_cursor();
            }
        }
    }
    let mut word: Option<Vec<u8>> = None;
    if (character == 25
        || (compl_state(|s| s.enter_selects.get())
            && (matches!(character, 13 | 10) || character == host::mode_keys()[1])))
        && host::popup_visible()
        && let Some(shown) = shown_match()
    {
        word = Some(shown.text_bytes().to_vec());
        result = true;
        host::redraw_line(curwin(), cursor_pos(curwin()).line);
    }
    if word.is_none()
        && character != 5
        && compl_state(|s| s.used_match.get())
        && !compl_state(CompleteRuntimeState::has_popup_array)
        && let Some(curr) = curr_match()
        && !curr.get().text.data.is_null()
    {
        word = Some(curr.text_bytes().to_vec());
    }
    if character == 5 {
        let leader_api = host::leader_api();
        let text = if !leader_api.data.is_null() {
            leader_api
        } else if first_match().is_some() {
            host::original_api()
        } else {
            retired::EMPTY_STRING
        };
        let tbytes = api_bytes(text);
        if !text.data.is_null() && compl_line_matches(tbytes) {
            compl_state(|s| s.insertion_end.set(cursor_pos(curwin()).col));
            host::clear_completed_item();
        } else {
            ins_compl_delete(false);
            if !text.data.is_null() {
                let len = completion_length().max(0) as usize;
                if len < tbytes.len() {
                    ins_compl_insert_bytes(&tbytes[len..]);
                }
            }
        }
        tail::reovim_restore_orig_extmarks();
        result = true;
    }
    host::auto_format(false, true);
    compl_state(|s| s.mode.set(previous_mode));
    crate::input::edit::controller::reovim_ins_apply_autocmds(host::completion_events()[2]);
    ins_compl_free();
    compl_state(|s| {
        s.started.set(false);
        s.matches.set(0);
    });
    if !host::suppress_menu() {
        host::clear_command_line();
    }
    compl_state(|s| {
        s.mode.set(0);
        s.enter_selects.set(false);
        s.nonkeyword.set(false);
        s.autocomplete.set(false);
        s.best_count.set(0);
        s.insertion_end.set(0);
    });
    if reovim_base::editor_globals::has_edit_submode(reovim_base::editor_globals::EditSubmode::Mode)
    {
        reovim_base::editor_globals::set_edit_submode(
            reovim_base::editor_globals::EditSubmode::Mode,
            None,
        );
        reovim_base::editor_globals::set_redraw_mode(true);
    }
    if character == 3 && reovim_base::editor_globals::cmdwin_type() != 0 {
        host::update_screen();
    }
    if cindent && host::cinkeys(host::complete_key(), b' ' as i32, host::in_indent(0)) {
        host::cindent();
    }
    do_autocmd_completedone(character, previous_mode, word.as_deref());
    result
}

pub fn reovim_ins_compl_prep(character: i32) -> bool {
    let mut result = false;
    let previous = compl_state(|s| s.mode.get());
    if character != 18 && reovim_vim_is_ctrl_x_key(character) {
        reovim_base::editor_globals::set_edit_submode(
            reovim_base::editor_globals::EditSubmode::Extra,
            None,
        );
    }
    if host::ignore_prep_keys().contains(&character) {
        return false;
    }
    if compl_state(|s| s.mode.get()) == 17 && character != 24 {
        if matches!(character, 22 | 17 | 26)
            || tail::reovim_ins_compl_pum_key(character)
            || !reovim_vim_is_ctrl_x_key(character)
        {
            compl_state(|s| s.mode.set(11));
            if character == 26 {
                result = true;
            }
        } else {
            compl_state(|s| s.mode.set(11));
            reovim_ins_compl_prep(32);
            compl_state(|s| s.mode.set(1));
        }
    }
    let m0 = compl_state(|s| s.mode.get());
    if m0 == 1 || (m0 == 0 && !compl_state(|s| s.started.get())) {
        compl_state(|s| {
            s.get_longest
                .set(completion_flags() & host::longest_flag() != 0);
            s.used_match.set(true);
        });
    }
    let m1 = compl_state(|s| s.mode.get());
    if m1 == 1 {
        result = set_ctrl_x_mode(character);
    } else if m1 != 0 {
        if !reovim_vim_is_ctrl_x_key(character) {
            compl_state(|s| s.mode.set(if m1 == 2 { 0 } else { 8 }));
            reovim_base::editor_globals::set_edit_submode(
                reovim_base::editor_globals::EditSubmode::Mode,
                None,
            );
        }
        reovim_base::editor_globals::set_redraw_mode(true);
    }
    let m2 = compl_state(|s| s.mode.get());
    if compl_state(|s| s.started.get()) || m2 == 8 {
        reovim_base::editor_globals::set_redraw_mode(true);
        if (m2 == 0
            && !matches!(character, 14 | 16 | 18)
            && !tail::reovim_ins_compl_pum_key(character))
            || m2 == 8
        {
            result = reovim_ins_compl_stop(character, previous, result);
        }
    } else if m2 == 15 {
        do_autocmd_completedone(character, m2, None);
    }
    super::state::reovim_may_trigger_modechanged();
    if !reovim_vim_is_ctrl_x_key(character) {
        compl_state(|s| {
            s.continuation.set(0);
            s.continuation_mode.set(0);
        });
    }
    result
}

fn ins_compl_start() -> i32 {
    let did_indent = reovim_base::editor_globals::did_ai();
    reovim_base::editor_globals::set_did_ai(false);
    reovim_base::editor_globals::set_did_si(false);
    reovim_base::editor_globals::set_can_si(false);
    reovim_base::editor_globals::set_can_si_back(false);
    if crate::input::edit::arrow::reovim_stop_arrow() == 0 {
        reovim_base::editor_globals::set_did_ai(did_indent);
        return 0;
    }
    let cur = cursor_pos(curwin());
    let column = cur.col;
    compl_state(|s| {
        s.pending.set(0);
        s.completion_line.set(cur.line);
    });
    let mode = compl_state(|s| s.mode.get());
    if compl_state(|s| s.continuation.get()) & 6 == 6
        && compl_state(|s| s.continuation_mode.get()) == mode
    {
        host::with_current_line(ins_compl_continue_search);
    } else {
        compl_state(|s| s.continuation.set(s.continuation.get() & 32));
    }
    let mut start = 0;
    if compl_state(|s| s.continuation.get()) & 1 == 0 {
        compl_state(|s| {
            s.continuation_mode.set(mode);
            if mode != 0 {
                s.continuation.set(0);
            }
            s.or_continuation(4);
            s.start_position.set(cur);
            s.column.set(0);
        });
        start = column;
    }
    let (rc, _invalid) = compl_get_info(start, column);
    if rc == 0 {
        let g = host::ComplGlobals::read();
        if matches!(mode, 12 | 13)
            || (mode == 266
                && (!local_function_bytes(curbuf(), 2).is_empty() || g.global_tsrfu_nonempty))
        {
            reovim_base::editor_globals::set_did_ai(did_indent);
        }
        return 0;
    }
    if compl_state(|s| s.continuation.get()) & 1 != 0 {
        if !host::suppress_menu() {
            reovim_base::editor_globals::set_edit_submode(
                reovim_base::editor_globals::EditSubmode::Pre,
                Some(host::translate_cstr(c" Adding")),
            );
        }
        if matches!(mode, 3 | 16) {
            let old_comments = host::live_curbuf().read(buf::COMMENTS);
            host::live_curbuf_mut().write(buf::COMMENTS, c"".as_ptr().cast_mut().cast());
            let c1 = cursor_pos(curwin());
            compl_state(|s| {
                s.update_start_position(|p| {
                    p.line = c1.line;
                    p.col = s.column.get();
                })
            });
            crate::input::edit::lifecycle::reovim_ins_eol(13);
            host::live_curbuf_mut().write(buf::COMMENTS, old_comments);
            let c2 = cursor_pos(curwin());
            compl_state(|s| {
                s.length.set(0);
                s.column.set(c2.col);
                s.completion_line.set(c2.line);
            });
        }
    } else {
        reovim_base::editor_globals::set_edit_submode(
            reovim_base::editor_globals::EditSubmode::Pre,
            None,
        );
        compl_state(|s| {
            let col = s.column.get();
            s.update_start_position(|p| p.col = col);
        });
    }
    if !host::suppress_menu() && !compl_state(|s| s.autocomplete.get()) {
        let msg_mode = if compl_state(|s| s.continuation.get()) & 32 != 0 {
            15
        } else {
            (mode & !256).max(0) as usize
        };
        reovim_base::editor_globals::set_edit_submode(
            reovim_base::editor_globals::EditSubmode::Mode,
            host::submode_message_translated(msg_mode),
        );
    }
    ins_compl_fix_redo_buf_for_leader(None);
    host::clear_original_api();
    clear_extmarks();
    let col = compl_state(|s| s.column.get()).max(0) as usize;
    let size = compl_state(|s| s.length.get()).max(0) as usize;
    let (orig_api, add_rc) = host::with_current_line(|line_now| {
        let orig_slice = line_now
            .get(col..col.saturating_add(size).min(line_now.len()))
            .unwrap_or(&[]);
        let orig_api = alloc_api_string(orig_slice);
        let add_flags = 1 | if host::ComplGlobals::read().ignore_case {
            16
        } else {
            0
        };
        let rc = ins_compl_add(ComplAdd::new(orig_slice, add_flags));
        (orig_api, rc)
    });
    host::set_original_api(orig_api);
    tail::reovim_save_orig_extmarks();
    if add_rc != 1 {
        compl_state(|s| clear_cell_api_string(&s.pattern));
        host::clear_original_api();
        clear_extmarks();
        reovim_base::editor_globals::set_did_ai(did_indent);
        return 0;
    }
    if !host::suppress_menu() && !compl_state(|s| s.autocomplete.get()) {
        reovim_base::editor_globals::set_edit_submode(
            reovim_base::editor_globals::EditSubmode::Extra,
            Some(host::translate_cstr(c"-- Searching...")),
        );
        reovim_base::editor_globals::set_edit_submode_highl(host::highlights()[2]);
        host::show_mode();
        reovim_base::editor_globals::set_edit_submode(
            reovim_base::editor_globals::EditSubmode::Extra,
            None,
        );
        host::flush_ui();
    }
    reovim_base::editor_globals::set_did_ai(did_indent);
    1
}

fn ins_compl_show_statusmsg() {
    if first_match().is_some_and(|f| f.next() == Some(f)) {
        let message = if compl_state(|s| s.continuation.get() & 1 != 0 && s.length.get() > 1) {
            c"Hit end of paragraph"
        } else {
            c"Pattern not found"
        };
        reovim_base::editor_globals::set_edit_submode(
            reovim_base::editor_globals::EditSubmode::Extra,
            Some(host::translate_cstr(message)),
        );
        reovim_base::editor_globals::set_edit_submode_highl(host::highlights()[0]);
    }
    if !reovim_base::editor_globals::has_edit_submode(
        reovim_base::editor_globals::EditSubmode::Extra,
    ) && let Some(curr) = curr_match()
    {
        if curr.is_original() {
            reovim_base::editor_globals::set_edit_submode(
                reovim_base::editor_globals::EditSubmode::Extra,
                Some(host::translate_cstr(c"Back at original")),
            );
            reovim_base::editor_globals::set_edit_submode_highl(host::highlights()[1]);
        } else if compl_state(|s| s.continuation.get()) & 8 != 0 {
            reovim_base::editor_globals::set_edit_submode(
                reovim_base::editor_globals::EditSubmode::Extra,
                Some(host::translate_cstr(c"Word from other line")),
            );
            reovim_base::editor_globals::set_edit_submode_highl(host::highlights()[2]);
        } else if curr.next() == curr.previous() {
            reovim_base::editor_globals::set_edit_submode(
                reovim_base::editor_globals::EditSubmode::Extra,
                Some(host::translate_cstr(c"The only match")),
            );
            reovim_base::editor_globals::set_edit_submode_highl(host::highlights()[2]);
            curr.update(|m| m.number = 1);
        } else {
            if curr.get().number == -1 {
                ins_compl_update_sequence_numbers();
            }
            let n = curr.get().number;
            if n != -1 {
                host::show_match_reference(n, compl_state(|s| s.matches.get()));
                reovim_base::editor_globals::set_edit_submode_highl(host::highlights()[3]);
                if reovim_base::editor_globals::dollar_vcol() >= 0 {
                    host::cursor_columns(curwin(), 0);
                }
            }
        }
    }
    reovim_base::editor_globals::set_redraw_mode(true);
    let g = host::ComplGlobals::read();
    if !host::suppress_menu() {
        if let Some(extra) = reovim_base::editor_globals::edit_submode(
            reovim_base::editor_globals::EditSubmode::Extra,
        ) {
            if g.show_mode_option == 0 {
                let _guard = MsgHistOffGuard::enter();
                host::set_message_kind(c"completion");
                let hi = reovim_base::editor_globals::edit_submode_highl();
                let attribute = if hi < host::highlights()[2] {
                    hi + 1
                } else {
                    0
                };
                host::message_cstr_ptr(extra.as_ptr().cast_mut().cast(), attribute);
            }
        } else {
            host::clear_command_line();
        }
    }
}

pub fn reovim_ins_complete(character: i32, enable_popup: bool) -> i32 {
    let disable_delay = compl_state(|s| s.started.get())
        && compl_state(|s| s.mode.get()) == 0
        && (matches!(character, 14 | 16 | 18) || tail::reovim_ins_compl_pum_key(character));
    compl_state(|s| s.direction.set(ins_compl_key2dir(character)));
    let insert = ins_compl_use_match(character);
    if !compl_state(|s| s.started.get()) {
        if ins_compl_start() == 0 {
            return 0;
        }
    } else if insert && crate::input::edit::arrow::reovim_stop_arrow() == 0 {
        return 0;
    }
    let ac_delay = host::ComplGlobals::read().autocomplete_delay;
    let started = if compl_state(|s| s.autocomplete.get()) && ac_delay > 0 && !disable_delay {
        host::clock()
    } else {
        0
    };
    let win = curwin();
    let lw = host::live_curwin();
    let win_buf = lw.buffer().map(|b| b.raw());
    let row = lw.read(host::win_row_scan());
    let left = lw.read(host::win_col_scan());
    compl_state(|s| {
        s.set_active_target(win, win_buf);
        s.shown_direction.set(s.direction.get());
        s.best_count.set(0);
    });
    set_compl_shown_match(compl_curr_match());
    let count = ins_compl_next(true, ins_compl_key2count(character), insert);
    if compl_state(|s| s.autocomplete.get()) {
        compl_state(|s| s.time_expired.set(false));
    }
    if count > 1 {
        compl_state(|s| s.matches.set(count));
    }
    set_compl_curr_match(compl_shown_match());
    compl_state(|s| s.direction.set(s.shown_direction.get()));
    if host::ComplGlobals::read().interrupted && reovim_base::editor_globals::global_busy() == 0 {
        super::buffer::reovim_vgetc();
        reovim_base::editor_globals::set_got_int(false);
    }
    let no_matches = first_match().is_some_and(|f| f.next() == Some(f));
    let mode = compl_state(|s| s.mode.get());
    if no_matches
        && (compl_state(|s| s.length.get()) > 1
            || compl_state(|s| s.continuation.get()) & 1 != 0
            || (mode != 0 && !matches!(mode, 262 | 263)))
    {
        compl_state(|s| s.continuation.set(s.continuation.get() & !4));
    }
    if curr_match().is_some_and(|c| c.get().flags & 4 != 0) {
        compl_state(|s| s.or_continuation(8));
    } else {
        compl_state(|s| s.continuation.set(s.continuation.get() & !8));
    }
    if !host::suppress_menu() && !compl_state(|s| s.autocomplete.get()) {
        ins_compl_show_statusmsg();
    }
    let cur_delay = host::ComplGlobals::read().autocomplete_delay;
    if compl_state(|s| s.autocomplete.get())
        && cur_delay > 0
        && !disable_delay
        && !no_matches
        && host::clock().wrapping_sub(started) / 1_000_000 < cur_delay as u64
    {
        host::set_cursor();
        host::flush_ui();
        loop {
            if super::buffer::reovim_char_avail() {
                let w = curwin();
                let wb = host::live_curwin().buffer().map(|b| b.raw());
                let active = compl_state(|s| s.is_active_in(w, wb));
                if preinsert_effect() && active {
                    ins_compl_delete(false);
                    compl_state(|s| s.insertion_end.set(s.column.get()));
                }
                ins_compl_restart();
                compl_state(|s| s.completion_interrupted.set(true));
                break;
            } else {
                host::delay(2, true);
            }
            if host::clock().wrapping_sub(started) / 1_000_000 >= cur_delay as u64 {
                break;
            }
        }
    }
    let interrupted = compl_state(|s| s.completion_interrupted.replace(false));
    if enable_popup && !interrupted {
        show_pum(row, left);
    }
    compl_state(|s| s.was_interrupted.set(interrupted));
    1
}

fn fuzzy_longest_match() {
    let best_count = compl_state(|s| s.best_count.get());
    if best_count == 0 {
        return;
    }
    let Some(first) = first_match() else {
        return;
    };
    let next = first.next().and_then(LiveMatch::next);
    let more = next.is_some_and(|n| n != first);
    let mut entry = if compl_state(|s| s.mode.get()) == 3 {
        Some(first)
    } else {
        first.next()
    };
    if best_count == 1 {
        if !more && let Some(e) = entry {
            ins_compl_longest_insert(e.text_bytes());
        }
        compl_state(|s| s.best_count.set(0));
        return;
    }
    let count = best_count as usize;
    if count > usize::MAX / core::mem::size_of::<*mut Match>() {
        return;
    }
    let mut matches = Vec::with_capacity(count);
    for _ in 0..count {
        let Some(node) = entry else {
            break;
        };
        matches.push(node);
        entry = node.next();
    }
    if matches.is_empty() {
        compl_state(|s| s.best_count.set(0));
        return;
    }
    let prefix_bytes = matches[0].text_bytes();
    let mut length = prefix_bytes.len();
    for &item in &matches[1..] {
        let item_bytes = item.text_bytes();
        let mut p_off = 0usize;
        let mut m_off = 0usize;
        let mut matched = 0usize;
        while matched < length && m_off < item_bytes.len() && p_off < prefix_bytes.len() {
            let clen = advance_cluster_unbounded(&prefix_bytes[p_off..]).max(1);
            if !prefix_eq_n(&prefix_bytes[p_off..], &item_bytes[m_off..], clen) {
                break;
            }
            p_off += advance_cluster(&prefix_bytes[p_off..]).max(1);
            m_off += advance_cluster(&item_bytes[m_off..]).max(1);
            matched += 1;
        }
        if matched > 0 {
            length = matched;
        }
    }
    let leader_bytes = api_bytes(leader_text());
    if leader_bytes.is_empty() || prefix_eq_n(prefix_bytes, leader_bytes, leader_bytes.len()) {
        ins_compl_longest_insert(&prefix_bytes[..length.min(prefix_bytes.len())]);
    }
    compl_state(|s| s.best_count.set(0));
}

fn get_register_completion() {
    let mut direction = compl_state(|s| s.direction.get());
    let adding = compl_state(|s| s.continuation.get()) & 1 != 0;
    let ic = host::ComplGlobals::read().ignore_case;
    let orig_bytes = api_bytes(host::original_api());
    let matches_orig = |candidate: &[u8]| -> bool {
        if orig_bytes.is_empty() && host::original_api().data.is_null() {
            return true;
        }
        if ic {
            crate::text::case_compare::strncasecmp_bytes(candidate, orig_bytes, orig_bytes.len())
                == 0
        } else {
            prefix_eq_n(candidate, orig_bytes, orig_bytes.len())
        }
    };
    struct CopiedRegister(*mut super::register::YankRegister);
    impl Drop for CopiedRegister {
        fn drop(&mut self) {
            host::free_register(self.0);
            host::xfree(self.0.cast());
        }
    }
    for index in 0..39 {
        let name = super::register::name(index) as i32;
        if !super::register::reovim_valid_yank_reg(name, false) || name == 95 {
            continue;
        }
        let register = CopiedRegister(super::register::reovim_copy_register(name));
        let lines = host::register_lines(register.0);
        if lines.is_empty() {
            continue;
        }
        for line_api in lines {
            if line_api.data.is_null() {
                continue;
            }
            let bytes = api_bytes(*line_api);
            if adding {
                if bytes.is_empty() {
                    continue;
                }
                if matches_orig(bytes)
                    && ins_compl_add_infercase_bytes(bytes, ic, None, direction, false, i32::MIN)
                        == 1
                {
                    direction = 1;
                }
            } else {
                let mut pos = 0usize;
                while pos < bytes.len() {
                    let old = pos;
                    pos += find_word_start_bytes(&bytes[pos..]);
                    if pos >= bytes.len() {
                        break;
                    }
                    let mut wlen = find_word_end_bytes(&bytes[pos..]);
                    if wlen == 0 {
                        wlen = advance_cluster_unbounded(&bytes[pos..]).min(bytes.len() - pos);
                    }
                    let word = &bytes[pos..pos + wlen];
                    if !word.is_empty()
                        && matches_orig(word)
                        && ins_compl_add_infercase_bytes(word, ic, None, direction, false, i32::MIN)
                            == 1
                    {
                        direction = 1;
                    }
                    pos += wlen;
                    if pos <= old {
                        pos = old + advance_cluster_unbounded(&bytes[old..]).max(1);
                    }
                }
            }
        }
    }
}

fn build_continued_word_into(
    out: &mut Vec<u8>,
    first_word: &[u8],
    next_line: &[u8],
    join_spaces: bool,
    cap: usize,
    word_start: impl FnOnce(&[u8]) -> usize,
    word_end: impl FnOnce(&[u8]) -> usize,
) -> bool {
    out.clear();
    out.extend_from_slice(first_word);
    let ws = leading_indent_len(next_line);
    let next_tail = &next_line[ws..];
    let w_start = word_start(next_tail);
    let w_end_rel = word_end(&next_tail[w_start..]);
    let joined_len = w_start + w_end_rel;
    if joined_len == 0 {
        return false;
    }
    if next_tail[0] != b')' && out.last() != Some(&b'\t') {
        if out.last() != Some(&b' ') {
            out.push(b' ');
        }
        if join_spaces && out.len() >= 2 && matches!(out[out.len() - 2], b'.' | b'?' | b'!') {
            out.push(b' ');
        }
    }
    let avail = cap.saturating_sub(1).saturating_sub(out.len());
    let copy_len = joined_len.min(avail);
    out.extend_from_slice(&next_tail[..copy_len]);
    true
}

fn with_next_word_or_line<R>(
    buffer: BufferRef,
    position: crate::value::mbyte::Position,
    f: impl FnOnce(&[u8], bool) -> R,
) -> Option<R> {
    let col = position.col.max(0) as usize;
    let line_count = buf_line_count(buffer);
    let mode = compl_state(|s| s.mode.get());
    let cont = compl_state(|s| s.continuation.get());
    let g = host::ComplGlobals::read();
    if matches!(mode, 3 | 16) {
        if cont & 1 != 0 {
            if position.line >= line_count {
                return None;
            }
            return Some(host::with_buf_line(
                buffer,
                position.line + 1,
                |next_line| {
                    let skip = if !g.paste_mode {
                        leading_indent_len(next_line)
                    } else {
                        0
                    };
                    f(&next_line[skip..], false)
                },
            ));
        }
        return Some(host::with_buf_line(buffer, position.line, |line_bytes| {
            let tail = line_bytes.get(col..).unwrap_or(&[]);
            f(tail, false)
        }));
    }
    let compl_len = compl_state(|s| s.length.get()).max(0) as usize;
    enum NextWordAction<R> {
        Done,
        Immediate(R),
        ContinueFrom(Vec<u8>),
    }
    let mut f = Some(f);
    let action = host::with_buf_line(buffer, position.line, |line_bytes| {
        let tail = line_bytes.get(col..).unwrap_or(&[]);
        let mut end_off = 0usize;
        if cont & 1 != 0 && compl_len <= tail.len() {
            end_off = compl_len;
            if host::option_value_is_word(&tail[end_off..]) {
                return NextWordAction::Done;
            }
            end_off += find_word_start_bytes(&tail[end_off..]);
        }
        end_off += find_word_end_bytes(&tail[end_off..]);
        let word = &tail[..end_off];
        if cont & 1 != 0 && word.len() == compl_len {
            if position.line < line_count {
                return NextWordAction::ContinueFrom(word.to_vec());
            }
            return NextWordAction::Done;
        }
        NextWordAction::Immediate((f.take().expect("single call"))(word, false))
    });
    match action {
        NextWordAction::Done => None,
        NextWordAction::Immediate(r) => Some(r),
        NextWordAction::ContinueFrom(first_word) => {
            let did_continue = host::with_buf_line(buffer, position.line + 1, |next_line| {
                let cap = host::io_capacity().max(1) as usize;
                NEXT_WORD_SCRATCH.with_borrow_mut(|scratch| {
                    build_continued_word_into(
                        scratch,
                        &first_word,
                        next_line,
                        g.join_spaces,
                        cap,
                        find_word_start_bytes,
                        find_word_end_bytes,
                    )
                })
            });
            NEXT_WORD_SCRATCH.with_borrow(|scratch| {
                (scratch.len() != compl_len)
                    .then(|| (f.take().expect("single call"))(scratch, did_continue))
            })
        }
    }
}

fn process_next_cpt_value(
    state: LiveNextState,
    kind: &mut i32,
    start: &mut crate::value::mbyte::Position,
    fuzzy_collect: bool,
    advance: &mut bool,
) -> i32 {
    let mut mode = -1;
    let mut result = 1;
    let skip = compl_state(|s| s.autocomplete.get() && s.nonkeyword.get());
    state.update(|ns| ns.found_all = false);
    *advance = false;
    let src_bytes = compl_state(CompleteRuntimeState::next_source_tail);
    let ws = src_bytes
        .iter()
        .take_while(|&&b| matches!(b, b' ' | b','))
        .count();
    if ws > 0 {
        compl_state(|s| s.advance_next_source(ws));
    }
    let rem_bytes = compl_state(CompleteRuntimeState::next_source_tail);
    let source = rem_bytes.first().copied().unwrap_or(0);
    let cur = curbuf();
    let expired = compl_state(|s| s.time_expired.get());
    if source == b'.' && !host::live_curbuf().read(host::buf_scanned()) && !skip && !expired {
        let mut first_pos = *start;
        if compl_state(|s| s.mode.get()) == 0
            && !fuzzy_collect
            && host::ml_decrement(&mut first_pos) < 0
        {
            first_pos.line = buf_line_count(cur);
            first_pos.col = buf_line_len(cur, first_pos.line);
        }
        state.update(|ns| {
            ns.buffer = cur.as_ptr();
            ns.first_position = first_pos;
            ns.last_position = first_pos;
            ns.set_position = true;
        });
        mode = 0;
    } else if !skip && !expired && matches!(source, b'b' | b'u' | b'w' | b'U') {
        let next_buf = ins_compl_next_buf(state.get().buffer, i32::from(source));
        state.update(|ns| ns.buffer = next_buf.map_or(ptr::null_mut(), |b| b.as_ptr()));
        if next_buf == Some(cur) {
            let mut scratch = [0u8; 512];
            let (_, consumed) = crate::text::copy_option_part_bytes(&rem_bytes, b",", &mut scratch);
            compl_state(|s| s.advance_next_source(consumed));
            *advance = may_advance_cpt_index(&rem_bytes[consumed..]);
            state.update(|ns| ns.found_all = true);
            result = 2;
        } else if let Some(bref) = next_buf {
            let lb = host::live_ref(bref);
            if !lb.read(host::buf_memline()).is_null() {
                compl_state(|s| s.started.set(true));
                let lcount = buf_line_count(bref);
                state.update(|ns| {
                    ns.first_position.col = 0;
                    ns.last_position.col = 0;
                    ns.first_position.line = lcount + 1;
                    ns.last_position.line = 0;
                });
                mode = 0;
            } else {
                state.update(|ns| ns.found_all = true);
                if lb.read(buf::FNAME).is_null() {
                    *kind = mode;
                    return 2;
                }
                mode = 265;
                let fname = lb.read_cstr_bytes(buf::FNAME).to_vec();
                compl_state(|s| s.set_next_dict(Some(fname)));
                state.update(|ns| ns.dictionary_flags = 2);
            }
            if !host::suppress_scan() && !compl_state(|s| s.autocomplete.get()) {
                host::scan_buffer_message(bref);
            }
        } else {
            result = 2;
        }
    } else if source == 0 {
        result = 3;
    } else {
        let cmode = compl_state(|s| s.mode.get());
        let mut extra_skip = 0usize;
        if !matches!(cmode, 3 | 16) && matches!(source, b'F' | b'o') {
            mode = 12;
            let cb = get_callback_if_cpt_func(&rem_bytes, compl_state(|s| s.source_index.get()));
            state.update(|ns| ns.callback = cb);
            if cb.is_null() {
                mode = -1;
            }
        } else if !matches!(cmode, 3 | 16) && !skip {
            match source {
                b'k' | b's' => {
                    mode = if source == b'k' { 265 } else { 266 };
                    extra_skip = 1;
                    let after = &rem_bytes[1..];
                    if after.first().is_some_and(|&b| b != 0 && b != b',') {
                        compl_state(|s| s.set_next_dict(Some(after.to_vec())));
                        state.update(|ns| ns.dictionary_flags = 1);
                    }
                }
                b'i' => mode = 262,
                b'd' => mode = 263,
                b'f' => mode = 18,
                b']' | b't' => {
                    mode = 261;
                    if !host::suppress_scan() && !compl_state(|s| s.autocomplete.get()) {
                        host::scan_tags_message();
                    }
                }
                _ => {}
            }
        }
        if extra_skip > 0 {
            compl_state(|s| s.advance_next_source(extra_skip));
        }
        let after_bytes = compl_state(CompleteRuntimeState::next_source_tail);
        let mut scratch = [0u8; 512];
        let (_, consumed) = crate::text::copy_option_part_bytes(&after_bytes, b",", &mut scratch);
        compl_state(|s| s.advance_next_source(consumed));
        *advance = may_advance_cpt_index(&after_bytes[consumed..]);
        state.update(|ns| ns.found_all = true);
        if mode == -1 {
            result = 2;
        }
    }
    *kind = mode;
    result
}

fn pos_eq(a: crate::value::mbyte::Position, b: crate::value::mbyte::Position) -> bool {
    a.line == b.line && a.col == b.col && a.extra == b.extra
}

fn get_next_default_completion(
    state: LiveNextState,
    start: &mut crate::value::mbyte::Position,
) -> i32 {
    let Some(buf_ref) = BufferRef::from_raw(state.get().buffer) else {
        return 0;
    };
    let cur = curbuf();
    let current = buf_ref == cur;
    let fuzzy_collect =
        compl_state(|s| s.continuation.get() & 1 == 0 && fuzzy() && s.length.get() > 0);
    let leader_api = leader_text();
    let leader_bytes = api_bytes(leader_api);
    let g = host::ComplGlobals::read();
    let _smart_guard = GlobalI32Guard::save(host::GlobalI32::SmartCase, g.smart_case);
    if host::live_ref(buf_ref).read(host::buf_infer_case()) != 0 {
        host::set_global_i32(host::GlobalI32::SmartCase, 0);
    }
    let _wrap_guard = GlobalI32Guard::save(host::GlobalI32::WrapScan, g.wrap_scan);
    if !current {
        host::set_global_i32(host::GlobalI32::WrapScan, 0);
    } else if compl_state(|s| s.next_source_first()) == Some(b'.') {
        host::set_global_i32(host::GlobalI32::WrapScan, 1);
    }
    let g_eff = host::ComplGlobals::read();
    // WS-M3 fast path: serve standard keyword / fuzzy buffer completion from per-buffer WordIndex.
    if compl_state(|s| s.mode.get()) == 0 && (compl_state(|s| s.continuation.get()) & (1 | 16)) == 0
    {
        let leader_len = compl_state(|s| s.length.get()).max(0) as usize;
        let leader_slice = if !leader_api.data.is_null() && leader_len > 0 {
            &leader_bytes[..leader_len.min(leader_bytes.len())]
        } else {
            &[]
        };
        let eff_ic = g_eff.ignore_case
            && !(g_eff.smart_case != 0 && leader_slice.iter().any(u8::is_ascii_uppercase));
        let leader_eligible = if fuzzy_collect {
            !leader_api.data.is_null() && leader_len > 0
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
            let wrap = g_eff.wrap_scan != 0;
            let nearest = (compl_state(|s| s.autocomplete.get())
                || completion_flags() & host::nearest() != 0)
                && !fuzzy()
                && current;
            let start_pos = if current {
                if compl_state(|s| s.autocomplete.get()) && nearest && start.col == 0 {
                    (start.line, -1)
                } else {
                    (start.line, start.col)
                }
            } else {
                (1, 0)
            };
            let skip_cursor = if current && SKIP_CURSOR_ORIG_MATCH.load(Ordering::Relaxed) {
                Some((
                    compl_state(|s| s.completion_line.get()),
                    compl_state(|s| s.column.get()),
                ))
            } else {
                None
            };
            let cur_line = cursor_pos(curwin()).line;
            let preinsert = reovim_ins_compl_has_preinsert();
            let filename_opt: Option<&[u8]> = if current {
                None
            } else {
                let lb = host::live_ref(buf_ref);
                (!lb.read(buf::SFNAME).is_null()).then(|| lb.read_cstr_bytes(buf::SFNAME))
            };
            let handled = super::word_index::with_buffer_matches(
                buf_ref.as_ptr(),
                cur.as_ptr(),
                leader_slice,
                min_word_len,
                min_word_chars,
                eff_ic,
                fuzzy_collect,
                if fuzzy_collect {
                    Some(|wptr: *const u8| host::fuzzy_string(wptr.cast_mut(), leader_api.data))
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
                            if (compl_state(|s| s.autocomplete.get())
                                || host::ComplGlobals::read().timeout_option > 0)
                                && compl_state(|s| s.source_index.get()) >= 0
                                && compl_state(CompleteRuntimeState::has_sources)
                            {
                                check_elapsed_time();
                            }
                            if host::ComplGlobals::read().interrupted
                                || compl_state(|s| {
                                    s.completion_interrupted.get() || s.time_expired.get()
                                })
                            {
                                break;
                            }
                        }
                        let entry = &idx.entries[hit.entry_idx as usize];
                        let wbytes = idx.word_bytes(entry);
                        if preinsert && !leader_api.data.is_null() && wbytes == leader_bytes {
                            continue;
                        }
                        let s = if fuzzy_collect {
                            hit.score
                        } else if nearest {
                            (hit.lnum - cur_line).abs()
                        } else {
                            i32::MIN
                        };
                        if ins_compl_add_infercase_bytes(
                            wbytes,
                            g_eff.ignore_case,
                            filename_opt,
                            0,
                            false,
                            s,
                        ) != 2
                            && fuzzy_collect
                            && let Some(second) = first_match().and_then(LiveMatch::next)
                            && s == second.get().score
                        {
                            compl_state(|s| s.add_best_count(1));
                        }
                    }
                },
            );
            if handled {
                return 0;
            }
        }
    }
    let mut length = 0;
    let mut score = i32::MIN;
    let mut looped = false;
    let mut result;
    let dir = compl_state(|s| s.direction.get());
    let mode = compl_state(|s| s.mode.get());
    let cont = compl_state(|s| s.continuation.get());
    loop {
        let mut cur_pos = state.cur_pos();
        reovim_base::editor_globals::add_msg_silent(1);
        result = if fuzzy_collect {
            i32::from(host::fuzzy_search_buf(
                buf_ref,
                &mut cur_pos,
                leader_bytes,
                dir,
                *start,
                &mut length,
                &mut score,
            ))
        } else if matches!(mode, 3 | 16) || cont & 16 != 0 {
            host::exact_line_search(buf_ref, &mut cur_pos, dir, compl_pattern())
        } else {
            host::word_search(buf_ref, &mut cur_pos, dir, api_bytes(compl_pattern()))
        };
        reovim_base::editor_globals::add_msg_silent(-1);
        state.set_cur_pos(cur_pos);
        if !compl_state(|s| s.started.get()) || state.get().set_position {
            compl_state(|s| s.started.set(true));
            state.update(|ns| {
                ns.first_position = cur_pos;
                ns.last_position = cur_pos;
                ns.set_position = false;
            });
        } else if state.get().first_position.line == state.get().last_position.line
            && state.get().first_position.col == state.get().last_position.col
        {
            result = 0;
        } else {
            let previous = state.get().previous_position;
            let wrapped = if dir == 1 {
                previous.line > cur_pos.line
                    || (previous.line == cur_pos.line && previous.col >= cur_pos.col)
            } else {
                previous.line < cur_pos.line
                    || (previous.line == cur_pos.line && previous.col <= cur_pos.col)
            };
            if wrapped {
                if looped {
                    result = 0;
                } else {
                    looped = true;
                }
            }
        }
        state.update(|ns| ns.previous_position = cur_pos);
        if result == 0 {
            break;
        }
        if current
            && ((cont & 1 != 0 && start.line == cur_pos.line && start.col == cur_pos.col)
                || (SKIP_CURSOR_ORIG_MATCH.load(Ordering::Relaxed)
                    && compl_state(|s| s.completion_line.get()) == cur_pos.line
                    && (if fuzzy_collect {
                        cur_pos.col.saturating_sub(length)
                    } else {
                        cur_pos.col
                    }) == compl_state(|s| s.column.get())))
        {
            continue;
        }
        let filename_opt: Option<&[u8]> = if current {
            None
        } else {
            let lb = host::live_ref(buf_ref);
            (!lb.read(buf::SFNAME).is_null()).then(|| lb.read_cstr_bytes(buf::SFNAME))
        };
        let ic_now = host::ComplGlobals::read().ignore_case;
        let cur_leader = leader_text();
        let preinsert_now = reovim_ins_compl_has_preinsert();
        let add_candidate = |bytes: &[u8], score_val: i32, is_continued: bool| -> i32 {
            if preinsert_now && !cur_leader.data.is_null() && bytes == api_bytes(cur_leader) {
                return 2;
            }
            ins_compl_add_infercase_bytes(bytes, ic_now, filename_opt, 0, is_continued, score_val)
        };
        if (compl_state(|s| s.autocomplete.get()) || completion_flags() & host::nearest() != 0)
            && !fuzzy()
            && current
        {
            score = (cur_pos.line - cursor_pos(curwin()).line).abs();
        }
        let added = if !fuzzy_collect {
            let Some(res) = with_next_word_or_line(buf_ref, cur_pos, |bytes, is_continued| {
                add_candidate(bytes, score, is_continued)
            }) else {
                continue;
            };
            res
        } else {
            NEXT_WORD_SCRATCH.with_borrow(|scratch| {
                if scratch.is_empty() {
                    2
                } else {
                    add_candidate(scratch, score, false)
                }
            })
        };
        if added != 2 {
            if fuzzy_collect
                && let Some(second) = first_match().and_then(LiveMatch::next)
                && score == second.get().score
            {
                compl_state(|s| s.add_best_count(1));
            }
            result = 1;
            break;
        }
    }
    result
}

fn get_next_cmdline_completion() {
    let mut count = 0;
    let mut matches = ptr::null_mut();
    if host::expand_cmdline(compl_pattern(), &mut count, &mut matches) == -1 {
        let wm = host::WildMatches::from_raw(matches, count);
        add_wild_matches(&wm, CompleteSlashMode::Default, false);
    }
}

fn get_next_spell_completion(line: i32) {
    let mut matches = ptr::null_mut();
    let count = host::spell_expand(line, compl_pattern(), &mut matches);
    if count > 0 {
        let ic = host::ComplGlobals::read().ignore_case;
        let wm = host::WildMatches::from_raw(matches, count);
        add_wild_matches(&wm, CompleteSlashMode::Default, ic);
    } else {
        host::xfree(matches.cast());
    }
}

fn get_next_completion_match(
    kind: i32,
    state: LiveNextState,
    start: &mut crate::value::mbyte::Position,
) -> bool {
    let mut found = 0;
    match kind {
        -1 => {}
        262 | 263 => tail::reovim_get_next_include_file_completion(kind),
        265 | 266 => {
            let dict_opt = compl_state(CompleteRuntimeState::take_next_dict);
            let flags = state.get().dictionary_flags;
            get_next_dict_tsr_completion(kind, dict_opt.as_deref(), flags);
        }
        261 => get_next_tag_completion(),
        4 => get_next_filename_completion(),
        11 | 17 => get_next_cmdline_completion(),
        12 => {
            if compl_state(|s| s.mode.get()) == 0 {
                get_cpt_func_completion_matches(state.get().callback);
            } else {
                expand_by_function(kind, compl_pattern(), ptr::null_mut());
            }
        }
        13 => expand_by_function(kind, compl_pattern(), ptr::null_mut()),
        14 => get_next_spell_completion(state.get().first_position.line),
        18 => get_next_bufname_token(),
        19 => get_register_completion(),
        _ => {
            found = get_next_default_completion(state, start);
            if found == 0 && state.get().buffer == curbuf().as_ptr() {
                state.update(|ns| ns.found_all = true);
            }
        }
    }
    if kind != 0 && compl_curr_match() != compl_state(|s| s.old_match.get()) {
        found = 1;
    }
    found != 0
}

fn ins_compl_get_exp(initial: crate::value::mbyte::Position) -> i32 {
    let state = LiveNextState::current();
    let mut kind = compl_state(|s| s.mode.get());
    let mut advance = false;
    let mut start = initial;
    if !compl_state(|s| s.started.get()) {
        for lb in host::all_buffers() {
            host::live_ref_mut(lb.raw()).write(host::buf_scanned(), false);
        }
        if !compl_state(|s| s.next_state_cleared.replace(true)) {
            state.update(|ns| *ns = NextState::zeroed());
        }
        let src_bytes = if compl_state(|s| s.continuation.get()) & 32 != 0 {
            b".".to_vec()
        } else {
            host::live_curbuf()
                .read_cstr_bytes(host::buf_cpt())
                .to_vec()
        };
        let mut stripped = strip_caret_numbers_nul(&src_bytes);
        stripped.pop();
        compl_state(|s| {
            s.set_next_source(stripped);
            s.set_next_dict(None);
        });
        let nearest = (compl_state(|s| s.autocomplete.get())
            || completion_flags() & host::nearest() != 0)
            && !fuzzy();
        if compl_state(|s| s.autocomplete.get()) && nearest {
            start.line = (start.line - 1000).max(1);
            start.col = 0;
        }
        state.update(|ns| {
            ns.found_all = false;
            ns.buffer = curbuf().as_ptr();
            ns.last_position = start;
            ns.first_position = start;
        });
    } else if state.get().buffer != curbuf().as_ptr() && !host::is_buffer_valid(state.get().buffer)
    {
        state.update(|ns| ns.buffer = curbuf().as_ptr());
    }
    compl_state(|s| s.old_match.set(compl_curr_match()));
    let normal =
        compl_state(|s| s.mode.get() == 0 && s.continuation.get() & 32 == 0 && s.has_sources());
    if normal {
        compl_state(|s| s.source_index.set(0));
        let g = host::ComplGlobals::read();
        if compl_state(|s| s.autocomplete.get()) || g.timeout_option > 0 {
            compl_source_start_timer(0);
            compl_state(|s| {
                s.time_expired.set(false);
                s.timeout_ms.set(if s.autocomplete.get() {
                    g.autocomplete_timeout
                        .max(host::collection_timeouts()[0] as i64) as u64
                } else {
                    g.timeout_option as u64
                });
            });
        }
    }
    let mut found;
    loop {
        found = false;
        state.update(|ns| ns.set_position = false);
        let cmode = compl_state(|s| s.mode.get());
        if matches!(cmode, 0 | 3 | 16)
            && (!compl_state(|s| s.started.get()) || state.get().found_all)
        {
            let result =
                process_next_cpt_value(state, &mut kind, &mut start, fuzzy(), &mut advance);
            if result == 3 {
                break;
            }
            if result == 2 {
                if advance {
                    if advance_cpt_sources_index_safe() == 0 {
                        break;
                    }
                    compl_source_start_timer(compl_state(|s| s.source_index.get()));
                }
                continue;
            }
        }
        let g = host::ComplGlobals::read();
        let _timeout_guard = (normal
            && kind == 12
            && (compl_state(|s| s.autocomplete.get()) || g.timeout_option > 0))
            .then(|| {
                let idx = if compl_state(|s| s.nonkeyword.get()) {
                    2
                } else {
                    1
                };
                TimeoutOverrideGuard::push(host::collection_timeouts()[idx])
            });
        found = get_next_completion_match(kind, state, &mut start);
        if compl_pattern().data.is_null() {
            break;
        }
        if advance {
            if advance_cpt_sources_index_safe() == 0 {
                break;
            }
            compl_source_start_timer(compl_state(|s| s.source_index.get()));
        }
        let cmode_now = compl_state(|s| s.mode.get());
        let special = cmode_now != 0 && !matches!(cmode_now, 3 | 16);
        if special || found {
            if host::ComplGlobals::read().interrupted {
                break;
            }
            if kind != -1 {
                reovim_ins_compl_check_keys(0, false);
            }
            if special || compl_state(|s| s.completion_interrupted.get()) {
                break;
            }
            compl_state(|s| s.started.set(!s.time_expired.get()));
        } else {
            if let Some(bref) = BufferRef::from_raw(state.get().buffer)
                && host::is_buffer_valid(bref.as_ptr())
                && matches!(kind, 0 | 262)
            {
                host::live_ref_mut(bref).write(host::buf_scanned(), true);
            }
            compl_state(|s| s.started.set(false));
        }
        drop(_timeout_guard);
        if compl_state(|s| s.direction.get()) != 1 {
            while let Some(curr) = curr_match()
                && let Some(prev) = curr.previous()
                && !prev.is_original()
            {
                set_compl_curr_match(prev.as_ptr());
            }
        }
    }
    compl_state(|s| {
        s.source_index.set(-1);
        s.started.set(true);
    });
    if matches!(compl_state(|s| s.mode.get()), 0 | 3 | 16)
        && compl_state(CompleteRuntimeState::next_source_is_empty)
    {
        found = false;
    }
    let mut count = -1;
    let cmode_final = compl_state(|s| s.mode.get());
    if !found || (cmode_final != 0 && !matches!(cmode_final, 3 | 16)) {
        count = ins_compl_make_cyclic();
    }
    if fuzzy() && compl_state(|s| s.get_longest.get()) && compl_state(|s| s.best_count.get()) > 0 {
        fuzzy_longest_match();
    }
    if let Some(old) = LiveMatch::from_ptr(compl_state(|s| s.old_match.get())) {
        let next = if compl_state(|s| s.direction.get()) == 1 {
            old.next()
        } else {
            old.previous()
        };
        set_compl_curr_match(next.unwrap_or(old).as_ptr());
    }
    super::state::reovim_may_trigger_modechanged();
    if count > 0 && cmode_final != 14 {
        if (compl_state(|s| s.autocomplete.get()) || completion_flags() & host::nearest() != 0)
            && !fuzzy()
            && !reovim_ins_compl_has_preinsert()
        {
            sort_compl_match_list(MatchSortOrder::Nearest);
        }
        if fuzzy() && leader_text().size > 0 {
            ins_compl_fuzzy_sort();
        }
    }
    count
}

fn get_next_filename_completion() {
    let mut matches = ptr::null_mut();
    let mut count = 0;
    let original = leader_text();
    let slash_mode = if host::backslash_paths() {
        let slash_off = FieldOffset::<BufferTag, *mut u8>::new(host::complete_slash_offset());
        let b = host::live_curbuf().read_cstr_bytes(slash_off);
        CompleteSlashMode::from_opt_byte(b.first().copied().unwrap_or(0))
    } else {
        CompleteSlashMode::Default
    };
    let separator = slash_mode.separator(host::path_separator());
    let mut leader_vec = if !original.data.is_null() && original.size > 0 {
        api_bytes(original).to_vec()
    } else {
        Vec::new()
    };
    let mut collect = fuzzy() && !leader_vec.is_empty();
    let best = collect && compl_state(|s| s.get_longest.get());
    let mut maximum = 0;
    let mut direction = compl_state(|s| s.direction.get());
    let mut tail_offset = 0usize;
    if collect {
        if slash_mode != CompleteSlashMode::Default {
            normalize_path_slashes_in_place(&mut leader_vec, slash_mode);
        }
        match split_fuzzy_file_leader(&leader_vec, separator) {
            FuzzyFileLeaderSplit::NoSeparator => {
                compl_state(|s| clear_cell_api_string(&s.pattern));
                set_compl_pattern(alloc_api_string(b"*"));
            }
            FuzzyFileLeaderSplit::TrailingSeparator => {
                collect = false;
            }
            FuzzyFileLeaderSplit::PrefixAndTail { prefix_len } => {
                let pattern = build_fuzzy_file_glob_pattern(&leader_vec[..prefix_len]);
                compl_state(|s| clear_cell_api_string(&s.pattern));
                set_compl_pattern(alloc_api_string(&pattern));
                tail_offset = prefix_len;
            }
        }
    }
    let pat = compl_pattern();
    if host::expand_files_bytes(api_bytes(pat), &mut count, &mut matches) != 1 {
        return;
    }
    host::tilde_replace(pat.data, count, matches);
    let wm = host::WildMatches::from_raw(matches, count);
    let g = host::ComplGlobals::read();
    let ic = g.file_ignore_case || g.wild_ignore_case;
    if collect {
        let tail_leader = &leader_vec[tail_offset..];
        let mut indices: Vec<i32> = Vec::new();
        let mut scores = vec![0i32; wm.len()];
        let mut scratch = Vec::new();
        for (index, slot) in scores.iter_mut().enumerate().take(wm.len()) {
            let raw = wm.bytes_at(index);
            let score = if slash_mode == CompleteSlashMode::Default {
                host::fuzzy_string_slice(raw, tail_leader)
            } else {
                scratch.clear();
                scratch.extend_from_slice(raw);
                normalize_path_slashes_in_place(&mut scratch, slash_mode);
                host::fuzzy_string_slice(&scratch, tail_leader)
            };
            if score != i32::MIN {
                indices.push(index as i32);
                *slot = score;
            }
        }
        if !indices.is_empty() {
            indices.sort_unstable_by(|&a, &b| {
                scores[b as usize]
                    .cmp(&scores[a as usize])
                    .then_with(|| a.cmp(&b))
            });
            let flags = 32 | if ic { 16 } else { 0 };
            for (idx, &matched) in indices.iter().enumerate() {
                let raw = wm.bytes_at(matched as usize);
                let text = if slash_mode == CompleteSlashMode::Default {
                    raw
                } else {
                    scratch.clear();
                    scratch.extend_from_slice(raw);
                    normalize_path_slashes_in_place(&mut scratch, slash_mode);
                    &scratch
                };
                let score = scores[matched as usize];
                if ins_compl_add(ComplAdd {
                    direction,
                    score,
                    ..ComplAdd::new(text, flags)
                }) == 1
                {
                    direction = 1;
                }
                if best && (idx == 0 || score == maximum) {
                    compl_state(|s| s.add_best_count(1));
                    maximum = score;
                }
            }
        }
        if compl_state(|s| s.best_count.get() > 0 && s.get_longest.get()) {
            fuzzy_longest_match();
        }
        return;
    }
    if !wm.is_empty() {
        add_wild_matches(&wm, slash_mode, ic);
    }
}

fn completion_flags() -> u32 {
    let local = host::live_curbuf().read(buf::COMPLETE_FLAGS);
    if local != 0 {
        local
    } else {
        host::ComplGlobals::read().global_flags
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
        host::clear_callback(cb);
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
            host::copy_cb(dst, src);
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

        // Positive owns_match / get_match / get_match_mut across chunks + intact contents.
        for &(m, expected_score) in &ptrs {
            assert!(arena.owns_match(m));
            assert_eq!(arena.get_match(m).unwrap().score, expected_score);
            arena.get_match_mut(m).unwrap().score = expected_score + 1;
            assert_eq!(arena.get_match(m).unwrap().score, expected_score + 1);
        }

        // Negative owns_match / get_match_mut cases: null and stack-allocated Match.
        assert!(!arena.owns_match(ptr::null()));
        assert!(arena.get_match_mut(ptr::null()).is_none());
        let stack_match = dummy_match(ptr::null_mut(), 0, 99);
        assert!(!arena.owns_match(&raw const stack_match));
        assert!(arena.get_match_mut(&raw const stack_match).is_none());

        arena.clear_with(|_| {});
        assert_eq!(arena.chunks.len(), 1);
        assert_eq!(arena.chunks[0].len(), 0);
        // Previously owned pointers are no longer owned after clear().
        assert!(!arena.owns_match(ptrs[0].0));
    }

    #[test]
    fn live_match_reads_and_mutates_arena_entries_without_unsafe() {
        match_arena_clear();
        let fname = match_arena_alloc_cstr(b"src/lib.rs");
        let abbr = match_arena_alloc_cstr(b"foo()");
        let mut item = dummy_match(match_arena_alloc_cstr(b"foo"), 3, 7);
        item.filename = fname;
        item.display[0] = abbr;
        let lm = match_arena_alloc_match(item);
        assert_eq!(lm.get().score, 7);
        lm.update(|m| m.score = 42);
        assert_eq!(lm.get().score, 42);
        lm.with_filename_bytes(|b| assert_eq!(b, b"src/lib.rs"));
        lm.with_display_bytes(0, |b| assert_eq!(b, b"foo()"));
        lm.with_display_bytes(1, |b| assert!(b.is_empty()));
        match_arena_clear();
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
        assert!(state.scan_window.get().is_none());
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

    #[test]
    fn bottom_up_merge_sort_is_stable_and_handles_intransitive_sentinel() {
        let mut scratch = Vec::new();
        let mut empty: Vec<(i32, u8)> = Vec::new();
        bottom_up_merge_sort(&mut empty, &mut scratch, |a, b| a.0.cmp(&b.0) as i32);
        assert!(empty.is_empty());

        let mut single = [(5, b'a')];
        bottom_up_merge_sort(&mut single, &mut scratch, |a, b| a.0.cmp(&b.0) as i32);
        assert_eq!(single, [(5, b'a')]);

        let mut items = [(3, b'a'), (1, b'b'), (3, b'c'), (2, b'd'), (1, b'e')];
        bottom_up_merge_sort(&mut items, &mut scratch, |a, b| a.0.cmp(&b.0) as i32);
        assert_eq!(
            items,
            [(1, b'b'), (1, b'e'), (2, b'd'), (3, b'a'), (3, b'c')]
        );

        let mut with_wildcard = [(10, 0), (i32::MIN, 1), (2, 2), (i32::MIN, 3), (5, 4)];
        bottom_up_merge_sort(&mut with_wildcard, &mut scratch, |a, b| {
            if a.0 == i32::MIN || b.0 == i32::MIN {
                0
            } else {
                a.0.cmp(&b.0) as i32
            }
        });
        assert_eq!(with_wildcard.len(), 5);
    }

    #[test]
    fn escape_backslashes_and_identifier_and_filename_truncation_are_safe() {
        assert_eq!(escape_backslashes(b"plain"), b"plain");
        assert_eq!(escape_backslashes(br"a\b\\c\"), br"a\\b\\\\c\\");

        let ident = |c: i32| (c as u8).is_ascii_alphanumeric() || c as u8 == b'_';
        assert_eq!(normal_compl_identifier_start(b"foo_1bar", 8, ident), 0);
        assert_eq!(normal_compl_identifier_start(b"let foo_1", 9, ident), 4);
        assert_eq!(normal_compl_identifier_start(b"(", 1, ident), 1);

        assert_eq!(truncate_filename_start(b"src/mod.rs", 20, |_| 1, |_| 1), 0);
        assert_eq!(truncate_filename_start(b"abcdef", 4, |_| 1, |_| 1), 2);
        assert_eq!(
            truncate_filename_start(b"wide!!end", 5, |s| if s[0] == b'!' { 2 } else { 1 }, |_| 1),
            5
        );
    }

    #[test]
    fn word_boundary_and_continued_word_builders_match_c_rules() {
        let cls = |s: &[u8]| {
            if s.is_empty() || s[0].is_ascii_whitespace() {
                0
            } else if s[0].is_ascii_alphanumeric() || s[0] == b'_' {
                2
            } else {
                1
            }
        };
        assert_eq!(find_word_end_offset(b"hello world", cls, |_| 1), 5);
        assert_eq!(find_word_end_offset(b"  world", cls, |_| 1), 0);
        assert_eq!(find_word_start_offset(b"   --hello", cls, |_| 1), 5);
        assert_eq!(find_word_start_offset(b"  \nhello", cls, |_| 1), 2);
        assert_eq!(trim_trailing_crlf_len(b"line\r\n\n"), 4);

        let mut out = Vec::new();
        assert!(build_continued_word_into(
            &mut out,
            b"foo.",
            b"    bar baz",
            true,
            64,
            |s| find_word_start_offset(s, cls, |_| 1),
            |s| find_word_end_offset(s, cls, |_| 1),
        ));
        assert_eq!(out, b"foo.  bar");

        assert!(build_continued_word_into(
            &mut out,
            b"fn(",
            b"  )rest",
            false,
            64,
            |s| find_word_start_offset(s, cls, |_| 1),
            |s| find_word_end_offset(s, cls, |_| 1),
        ));
        assert_eq!(out, b"fn()rest");

        assert!(!build_continued_word_into(
            &mut out,
            b"word",
            b"   ",
            false,
            64,
            |s| find_word_start_offset(s, cls, |_| 1),
            |s| find_word_end_offset(s, cls, |_| 1),
        ));
    }

    #[test]
    fn dictionary_reader_fold_case_and_fuzzy_line_scanner_are_safe() {
        let data = b"alpha\nvery_long_line_exceeding_buf\n\nlast";
        let mut cursor = std::io::Cursor::new(&data[..]);
        let mut buf = [0xAAu8; 10];
        assert!(read_dictionary_line_from(&mut cursor, &mut buf));
        assert_eq!(nul_trimmed(&buf), b"alpha\n");
        assert!(read_dictionary_line_from(&mut cursor, &mut buf));
        assert_eq!(nul_trimmed(&buf), b"very_long");
        assert!(read_dictionary_line_from(&mut cursor, &mut buf));
        assert_eq!(nul_trimmed(&buf), b"\n");
        assert!(read_dictionary_line_from(&mut cursor, &mut buf));
        assert_eq!(nul_trimmed(&buf), b"last");
        assert!(!read_dictionary_line_from(&mut cursor, &mut buf));

        assert_eq!(fold_case_bytes(b"AbC\0XYZ"), b"abc");
        assert_eq!(fold_case_bytes(b"hello_123"), b"hello_123");

        let cls = |s: &[u8]| {
            if s.is_empty() || s[0].is_ascii_whitespace() {
                0
            } else if s[0].is_ascii_alphanumeric() || s[0] == b'_' {
                2
            } else {
                1
            }
        };
        let mut offset = 0usize;
        let mut score = 0i32;
        let hit = fuzzy_in_line_match_with(
            b"foo target bar\r\n",
            &mut offset,
            b"tgt",
            &mut score,
            FuzzyLineScanner {
                word_start: |s: &[u8]| find_word_start_offset(s, cls, |_| 1),
                word_end: |s: &[u8]| find_word_end_offset(s, cls, |_| 1),
                is_word: |c: i32| (c as u8).is_ascii_alphanumeric() || c as u8 == b'_',
                score_word: |w: &[u8]| if w == b"target" { 42 } else { i32::MIN },
            },
        );
        assert_eq!(hit, Some((4, 6)));
        assert_eq!(offset, 4);
        assert_eq!(score, 42);

        offset = 10;
        let miss = fuzzy_in_line_match_with(
            b"foo target bar\r\n",
            &mut offset,
            b"tgt",
            &mut score,
            FuzzyLineScanner {
                word_start: |s: &[u8]| find_word_start_offset(s, cls, |_| 1),
                word_end: |s: &[u8]| find_word_end_offset(s, cls, |_| 1),
                is_word: |c: i32| (c as u8).is_ascii_alphanumeric() || c as u8 == b'_',
                score_word: |_: &[u8]| i32::MIN,
            },
        );
        assert_eq!(miss, None);
        assert_eq!(offset, 14);
    }

    #[test]
    fn with_nul_terminated_handles_empty_short_interior_nul_and_heap_fallback() {
        host::with_nul_terminated(b"", |cstr| {
            assert_eq!(cstr.to_bytes(), b"");
        });
        host::with_nul_terminated(b"PreInsert", |cstr| {
            assert_eq!(cstr.to_bytes(), b"PreInsert");
        });
        host::with_nul_terminated(b"abc\0def", |cstr| {
            assert_eq!(cstr.to_bytes(), b"abc");
        });
        let long = vec![b'x'; 300];
        host::with_nul_terminated(&long, |cstr| {
            assert_eq!(cstr.to_bytes(), long.as_slice());
        });
    }

    #[test]
    fn complete_runtime_state_active_target_tracks_window_and_buffer() {
        let state = CompleteRuntimeState::new();
        let mut win_a_slot = 0u8;
        let mut win_b_slot = 0u8;
        let mut buf_a_slot = 0u8;
        let mut buf_b_slot = 0u8;
        let win_a = WindowRef::from_raw((&raw mut win_a_slot).cast()).unwrap();
        let win_b = WindowRef::from_raw((&raw mut win_b_slot).cast()).unwrap();
        let buf_a = BufferRef::from_raw((&raw mut buf_a_slot).cast()).unwrap();
        let buf_b = BufferRef::from_raw((&raw mut buf_b_slot).cast()).unwrap();

        assert!(!state.is_active_in(win_a, Some(buf_a)));
        state.set_active_target(win_a, Some(buf_a));
        assert!(!state.is_active_in(win_a, Some(buf_a)));

        state.started.set(true);
        assert!(state.is_active_in(win_a, Some(buf_a)));
        assert!(!state.is_active_in(win_b, Some(buf_a)));
        assert!(!state.is_active_in(win_a, Some(buf_b)));
        assert!(!state.is_active_in(win_a, None));

        state.clear_active_target();
        assert!(!state.is_active_in(win_a, Some(buf_a)));
    }
}
