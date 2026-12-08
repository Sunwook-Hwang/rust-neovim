//! Input and editing state borrows native storage and allocation ownership.
// Native callbacks can change the interrupt flag through raw host pointers.
#![allow(clippy::while_immutable_condition)]
pub mod buffer;
pub mod upcall_exports;
pub mod hosts {}
pub mod digraph;
pub mod mapping;
pub mod os;
pub mod reader;
pub mod state;
pub mod tui;
use crate::regex::{Match, Prog};
use core::ffi::{CStr, c_void};
use core::ptr;
use std::cell::RefCell;
use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};

pub use crate::value::abi_types::HistoryEntry;

/// Safe Rust constructor for a zero-initialized `SavedEvent` (`save_v_event_T`) without `mem::zeroed()`.
pub(crate) fn empty_saved_event() -> crate::value::expression::evaluator::parser::SavedEvent {
    let empty_item = crate::hashtab::HashItem {
        hash: 0,
        key: ptr::null(),
    };
    crate::value::expression::evaluator::parser::SavedEvent {
        saved: false,
        table: crate::hashtab::HashTable {
            mask: 0,
            used: 0,
            filled: 0,
            changed: 0,
            locked: 0,
            array: ptr::null_mut(),
            smallarray: [empty_item; 16],
        },
    }
}

/// Safe Rust constructor for a regex `Match` (`regmatch_T`) bound to `prog`, without `mem::zeroed()`.
pub(crate) fn empty_regex_match(prog: *mut Prog) -> Match {
    Match {
        prog,
        start: [ptr::null_mut(); 10],
        end: [ptr::null_mut(); 10],
        col: 0,
        ic: false,
    }
}

/// Safe Rust constructor for an empty `Callback` (`Callback`) without `mem::zeroed()`.
pub(crate) const fn empty_callback() -> crate::value::Callback {
    crate::value::Callback {
        data: crate::value::CallbackPayload {
            pointer: ptr::null_mut(),
        },
        kind: 0,
    }
}

/// Safe Rust constructor for a zero-initialized `CharacterSizeContext` (`CharsizeArg`) without `mem::zeroed()`.
pub(crate) fn empty_character_size_context() -> crate::decoration::CharacterSizeContext {
    let zero_pos = crate::decoration::MarkPos { row: 0, col: 0 };
    crate::decoration::CharacterSizeContext {
        window: ptr::null_mut(),
        line: ptr::null_mut(),
        tabstop: false,
        indent_width: 0,
        virtual_row: 0,
        left_width: 0,
        right_width: 0,
        maximum_head: 0,
        iterator: [crate::decoration::MarkIter {
            position: zero_pos,
            level: 0,
            node: ptr::null_mut(),
            index: 0,
            stack: core::array::from_fn(|_| crate::decoration::MarkStack {
                oldcol: 0,
                index: 0,
            }),
            intersection_index: 0,
            intersection_position: zero_pos,
            intersection_position_x: zero_pos,
        }],
    }
}

pub(crate) const EXPANSION_BUFFER: usize = 120;
pub(crate) const EX_ARGUMENT: usize = 0;
pub(crate) const IO_CAPACITY: usize = 1025;
pub use crate::foundations::cmdhist_retired::input_hf;

pub(crate) use crate::command::ex_cmds_retired::retired_check_secure as check_secure;
pub(crate) use crate::completion::boundary::reovim_get_cmdline_firstc as first_character;
pub(crate) use crate::completion::reovim_get_list_range as list_range;
pub(crate) use crate::value::control::reovim_value_bool_checked as value_number_checked;
pub(crate) use crate::value::control::reovim_value_number as value_number;
pub(crate) use crate::value::control::reovim_value_string_buffer as value_string_buffer;
pub(crate) use crate::value::control::reovim_value_string_checked as value_string_checked;

pub(crate) use crate::message::reovim_msg_ext_set_kind as set_message_kind;
#[inline]
pub(crate) fn msg_ext_set_kind(kind: &CStr) {
    // SAFETY: `kind` is a valid NUL-terminated string on the main editor thread.
    unsafe {
        crate::message::reovim_msg_ext_set_kind(kind.as_ptr().cast());
    }
}
#[inline]
pub(crate) fn msg_puts_title(text: &CStr) {
    // SAFETY: `text` is a valid NUL-terminated string on the main editor thread.
    unsafe {
        crate::message::reovim_msg_puts_title(text.as_ptr().cast());
    }
}
#[inline]
pub(crate) fn msg_puts(text: &CStr) {
    // SAFETY: `text` is a valid NUL-terminated string on the main editor thread.
    unsafe {
        crate::message::reovim_msg_puts(text.as_ptr().cast());
    }
}
#[inline]
pub(crate) fn msg_putchar(c: i32) {
    // SAFETY: Single-threaded editor runtime; message subsystem is initialized.
    unsafe {
        crate::message::reovim_msg_putchar(c);
    }
}
#[inline]
fn os_time_now() -> u64 {
    // SAFETY: `entry_os_time` has no pointer preconditions and returns the current wall-clock timestamp.
    unsafe { crate::os_time::entry_os_time() }
}
#[inline]
pub(crate) fn msg_outtrans(text: &CStr, attr: i32, file: bool) {
    // SAFETY: `text` is a valid NUL-terminated string on the main editor thread.
    unsafe {
        crate::message::reovim_msg_outtrans(text.as_ptr().cast(), attr, file);
    }
}
#[inline]
pub(crate) fn msg_filtered(text: Option<&CStr>) -> bool {
    // SAFETY: Passes null or a valid NUL-terminated string pointer on the main editor thread.
    unsafe {
        crate::message::reovim_message_filtered(
            text.map_or(core::ptr::null(), |c| c.as_ptr().cast()),
        )
    }
}
#[inline]
pub(crate) fn message(text: &CStr, highlight: i32) -> bool {
    // SAFETY: `text` is NUL-terminated and message translation/output globals are live.
    unsafe {
        crate::message::reovim_msg(
            (crate::input::prompt::prompt_hf::translate)(text.as_ptr().cast()),
            highlight,
        )
    }
}
#[inline]
pub(crate) fn argument_error(format: &CStr, text: &CStr) {
    // SAFETY: `format` and `text` are NUL-terminated strings on the main editor thread.
    unsafe { crate::message::typed_error(format.as_ptr().cast(), text.as_ptr().cast(), false) }
}
pub(crate) use crate::message::reovim_message_filtered as filtered;
pub(crate) use crate::message::reovim_msg_outtrans as output_translated;
pub(crate) use crate::message::reovim_msg_putchar as put_character;
fn format_history_title_into<'a>(out: &'a mut [u8], name: &[u8]) -> Option<&'a CStr> {
    if out.is_empty() {
        return None;
    }
    let limit = out.len() - 1;
    let mut pos = 0;
    for chunk in [b"\n      #  ".as_slice(), name, b" history".as_slice()] {
        let take = chunk.len().min(limit.saturating_sub(pos));
        out[pos..pos + take].copy_from_slice(&chunk[..take]);
        pos += take;
    }
    out[pos] = 0;
    CStr::from_bytes_until_nul(&out[..=pos]).ok()
}

fn history_title(name: &CStr) {
    let mut buffer = [0u8; IO_CAPACITY];
    if let Some(title) = format_history_title_into(&mut buffer, name.to_bytes()) {
        msg_puts_title(title);
    }
}

pub(crate) use crate::regex::reovim_vim_regcomp as compile;
#[inline]
pub(crate) fn execute(matched: &mut Match, text: &CStr, column: i32) -> bool {
    // SAFETY: `matched` is a compiled `Match` and `text` is NUL-terminated on the main thread.
    unsafe { crate::regex::reovim_vim_regexec_string(matched, text.as_ptr().cast(), column, false) }
}

pub(crate) use crate::text::entry_xstrlcpy as string_copy;
pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_stl_string_width as string_width;

pub(crate) use crate::allocation::reovim_xfree as free;
pub(crate) use crate::allocation::reovim_xmalloc as allocate;
pub(crate) use crate::allocation::reovim_xstrnsave as save_string;

/// Command-line history kind corresponding to Vim's five history rings.
#[repr(usize)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HistoryKind {
    Cmd = 0,
    Search = 1,
    Expr = 2,
    Input = 3,
    Debug = 4,
}

impl HistoryKind {
    const ALL: [Self; 5] = [
        Self::Cmd,
        Self::Search,
        Self::Expr,
        Self::Input,
        Self::Debug,
    ];

    const NAMES: [&'static [u8]; 5] = [b"cmd", b"search", b"expr", b"input", b"debug"];

    #[inline]
    const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    const fn as_i32(self) -> i32 {
        self as i32
    }

    #[inline]
    const fn is_search(self) -> bool {
        matches!(self, Self::Search)
    }

    #[inline]
    const fn from_i32(kind: i32) -> Option<Self> {
        match kind {
            0 => Some(Self::Cmd),
            1 => Some(Self::Search),
            2 => Some(Self::Expr),
            3 => Some(Self::Input),
            4 => Some(Self::Debug),
            _ => None,
        }
    }

    #[inline]
    const fn from_u8(kind: u8) -> Option<Self> {
        Self::from_i32(kind as i32)
    }

    #[inline]
    const fn from_char(character: i32) -> Option<Self> {
        match character {
            58 => Some(Self::Cmd),
            0 | 47 | 63 => Some(Self::Search),
            61 => Some(Self::Expr),
            64 => Some(Self::Input),
            62 => Some(Self::Debug),
            _ => None,
        }
    }

    fn parse_bytes(name: &[u8]) -> Option<Self> {
        if name.is_empty() {
            return None;
        }
        for (&kind, full) in Self::ALL.iter().zip(Self::NAMES.iter()) {
            if name.len() <= full.len() && full[..name.len()].eq_ignore_ascii_case(name) {
                return Some(kind);
            }
        }
        if name.len() == 1 && b":=@>?/".contains(&name[0]) {
            Self::from_char(i32::from(name[0] as i8))
        } else {
            None
        }
    }

    #[inline]
    fn name(self) -> Option<&'static CStr> {
        input_hf::history_name(self.index())
    }
}

fn history_type(character: i32) -> i32 {
    HistoryKind::from_char(character).map_or(-1, HistoryKind::as_i32)
}

pub fn reovim_hist_char2type(character: i32) -> i32 {
    history_type(character)
}

/// # Safety
/// `expansion` must point to a valid `expand_T` when `index < 6`.
pub unsafe fn reovim_get_history_arg(expansion: *mut c_void, index: i32) -> *mut u8 {
    let short = b":=@>?/";
    if (0..6).contains(&index) {
        // SAFETY: Caller guarantees `expansion` is a valid `expand_T` with `EXPANSION_BUFFER`.
        unsafe {
            let buffer = expansion.cast::<u8>().add(EXPANSION_BUFFER);
            *buffer = short[index as usize];
            *buffer.add(1) = 0;
            buffer
        }
    } else if (6..11).contains(&index) {
        HistoryKind::from_i32(index - 6)
            .and_then(HistoryKind::name)
            .map_or(ptr::null_mut(), |name| name.as_ptr().cast_mut().cast())
    } else if index == 11 {
        c"all".as_ptr().cast_mut().cast()
    } else {
        ptr::null_mut()
    }
}

fn clear_entry(entry: &mut HistoryEntry) {
    *entry = HistoryEntry {
        number: 0,
        string: ptr::null_mut(),
        length: 0,
        timestamp: 0,
        additional: ptr::null_mut(),
    };
}

fn release_entry_fields(entry: &mut HistoryEntry, free_string: bool) {
    // SAFETY: `entry.string` and `entry.additional` are either null or xmalloc-owned pointers.
    unsafe {
        if free_string {
            crate::allocation::reovim_xfree(entry.string.cast());
            entry.string = ptr::null_mut();
        }
        crate::allocation::reovim_xfree(entry.additional);
        entry.additional = ptr::null_mut();
    }
}

fn free_entry(entry: &mut HistoryEntry) {
    release_entry_fields(entry, true);
    clear_entry(entry);
}

fn xsave_cstr_bytes(text: &CStr, length: usize, trailing_sep: Option<u8>) -> *mut u8 {
    let alloc_len = if trailing_sep.is_some() {
        length + 2
    } else {
        length
    };
    // SAFETY: `text` is NUL-terminated; `reovim_xstrnsave` allocates `alloc_len + 1` bytes.
    unsafe {
        let saved = crate::allocation::reovim_xstrnsave(text.as_ptr().cast(), alloc_len);
        if let Some(sep) = trailing_sep {
            *saved.add(length + 1) = sep;
        }
        saved
    }
}

struct HistorySlot {
    table: *mut HistoryEntry,
    index_ptr: *mut i32,
    number_ptr: *mut i32,
}

fn history_slot(kind: HistoryKind) -> HistorySlot {
    let idx = kind.index();
    // SAFETY: `CMDHIST_STATE` stores 5-element arrays for `tables`, `indices`, and `numbers`
    // on the main editor thread, and `HistoryKind` guarantees `idx < 5`.
    unsafe {
        HistorySlot {
            table: *input_hf::history().add(idx),
            index_ptr: input_hf::indices().add(idx),
            number_ptr: input_hf::numbers().add(idx),
        }
    }
}

fn with_history_slot<R>(
    kind: HistoryKind,
    f: impl FnOnce(Option<&mut [HistoryEntry]>, &mut i32, &mut i32) -> R,
) -> R {
    let slot = history_slot(kind);
    let hist_len = usize::try_from(input_hf::length()).unwrap_or(0);
    // SAFETY: Main-thread editor runtime; `slot` points into live `CMDHIST_STATE` arrays,
    // and any non-null `slot.table` owns `hist_len` initialized `HistoryEntry` elements.
    unsafe {
        let table = if slot.table.is_null() || hist_len == 0 {
            None
        } else {
            Some(core::slice::from_raw_parts_mut(slot.table, hist_len))
        };
        f(table, &mut *slot.index_ptr, &mut *slot.number_ptr)
    }
}

fn entry_cstr_and_sep(entry: &HistoryEntry, include_sep: bool) -> Option<(&CStr, u8)> {
    if entry.string.is_null() {
        return None;
    }
    // SAFETY: Non-null `entry.string` is NUL-terminated and, for search history entries,
    // stores the trailing separator byte at `entry.length + 1`.
    unsafe {
        let text = CStr::from_ptr(entry.string.cast());
        let sep = if include_sep {
            *entry.string.add(entry.length + 1)
        } else {
            0
        };
        Some((text, sep))
    }
}

#[inline]
const fn ring_next(index: usize, len: usize) -> usize {
    let next = index + 1;
    if next >= len { 0 } else { next }
}

#[inline]
const fn ring_prev(index: usize, len: usize) -> usize {
    if index == 0 { len - 1 } else { index - 1 }
}

fn shift_ring_to_newest(table: &mut [HistoryEntry], mut index: usize, newest: usize) {
    let len = table.len();
    while index != newest {
        let next = ring_next(index, len);
        table[index] = table[next];
        index = next;
    }
}

#[derive(Debug, PartialEq, Eq)]
struct HistoryResizePlan {
    older: usize,
    recent: usize,
    start_older: usize,
    start_recent: usize,
    new_newest: i32,
}

fn compute_history_resize_plan(old_len: usize, new_len: usize, newest: i32) -> HistoryResizePlan {
    if newest < 0 {
        return HistoryResizePlan {
            older: 0,
            recent: 0,
            start_older: 0,
            start_recent: 0,
            new_newest: -1,
        };
    }
    let newest_count = (newest as usize) + 1;
    let recent = newest_count.min(new_len);
    let copied = new_len.min(old_len);
    let older = copied - recent;
    let start_recent = newest_count - recent;
    let start_older = old_len - older;
    HistoryResizePlan {
        older,
        recent,
        start_older,
        start_recent,
        new_newest: (copied as i32) - 1,
    }
}

fn migrate_history_entries(
    old_slice: &mut [HistoryEntry],
    new_slice: Option<&mut [HistoryEntry]>,
    newest: i32,
) -> i32 {
    let new_len = new_slice.as_ref().map_or(0, |s| s.len());
    let plan = compute_history_resize_plan(old_slice.len(), new_len, newest);
    if newest >= 0 {
        if let Some(dst) = new_slice {
            dst[..plan.older].copy_from_slice(
                &old_slice[plan.start_older..plan.start_older + plan.older],
            );
            dst[plan.older..plan.older + plan.recent].copy_from_slice(
                &old_slice[plan.start_recent..plan.start_recent + plan.recent],
            );
        }
        for entry in &mut old_slice[..plan.start_recent] {
            free_entry(entry);
        }
        for entry in &mut old_slice[plan.start_recent + plan.recent..plan.start_older] {
            free_entry(entry);
        }
    }
    plan.new_newest
}

pub fn reovim_init_history() {
    // SAFETY: Single-threaded editor runtime; history tables/indices/option globals are live.
    unsafe {
        debug_assert!((0..=i32::MAX as i64).contains(&*input_hf::option_length()));
        let new_length = *input_hf::option_length() as i32;
        let old_length = input_hf::length();
        if new_length == old_length {
            return;
        }
        let old_len = old_length.max(0) as usize;
        let new_len = new_length.max(0) as usize;
        for kind in HistoryKind::ALL {
            let idx = kind.index();
            let table = *input_hf::history().add(idx);
            let output = if new_len > 0 {
                // Zeroed pages from the allocator stay untouched until an entry is written,
                // so a 10k-entry table costs no resident memory before it is used.
                crate::allocation::reovim_xcalloc(new_len, size_of::<HistoryEntry>())
                    .cast::<HistoryEntry>()
            } else {
                ptr::null_mut()
            };
            let newest = *input_hf::indices().add(idx);
            let new_newest = if !table.is_null() && old_len > 0 {
                let old_slice = core::slice::from_raw_parts_mut(table, old_len);
                let new_slice = if new_len > 0 && !output.is_null() {
                    Some(core::slice::from_raw_parts_mut(output, new_len))
                } else {
                    None
                };
                migrate_history_entries(old_slice, new_slice, newest)
            } else {
                compute_history_resize_plan(old_len, new_len, newest).new_newest
            };
            *input_hf::indices().add(idx) = new_newest;
            crate::allocation::reovim_xfree(table.cast());
            *input_hf::history().add(idx) = output;
        }
        input_hf::set_length(new_length);
    }
}

/// Negative filter for history dedupe: hashes of every string in a kind's table.
/// A miss proves the string is absent, so a new entry skips the ring scan; a hit
/// falls back to the exact scan. Removals never update the set, since a stale hash
/// only costs a scan. `None` means unknown: the table was handed out for direct
/// writes (shada merge), and the next lookup rebuilds the set from the ring.
struct HistoryFilter {
    kinds: [Option<HashSet<u64>>; 5],
}
thread_local! {
    static FILTER: RefCell<HistoryFilter> = const { RefCell::new(HistoryFilter { kinds: [None, None, None, None, None] }) };
}

fn filter_key(kind: HistoryKind, text: &[u8], separator: i32) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    if kind.is_search() {
        (separator as u8).hash(&mut hasher);
    }
    hasher.finish()
}

fn filter_reset(kind: HistoryKind, value: Option<HashSet<u64>>) {
    FILTER.with_borrow_mut(|filter| filter.kinds[kind.index()] = value);
}

fn filter_insert(kind: HistoryKind, key: u64) {
    FILTER.with_borrow_mut(|filter| {
        if let Some(set) = &mut filter.kinds[kind.index()] {
            set.insert(key);
        }
    });
}

fn filter_may_contain(kind: HistoryKind, key: u64, table: &[HistoryEntry]) -> bool {
    FILTER.with_borrow_mut(|filter| {
        let length = table.len();
        let slot = &mut filter.kinds[kind.index()];
        // Stale hashes pile up as old entries rotate out; past twice the ring size
        // the set is rebuilt so it stays bounded by 'history'.
        if slot.as_ref().is_some_and(|set| set.len() > 2 * length) {
            *slot = None;
        }
        let set = slot.get_or_insert_with(|| {
            let mut set = HashSet::with_capacity(length);
            for entry in table {
                if let Some((text, sep)) = entry_cstr_and_sep(entry, kind.is_search()) {
                    set.insert(filter_key(kind, text.to_bytes(), i32::from(sep)));
                }
            }
            set
        });
        set.contains(&key)
    })
}

fn contains_in_ring(
    kind: HistoryKind,
    table_slice: &mut [HistoryEntry],
    newest: i32,
    number: &mut i32,
    target: &[u8],
    move_to_front: bool,
    separator: i32,
) -> bool {
    let Ok(newest_idx) = usize::try_from(newest) else {
        return false;
    };
    if table_slice.is_empty() || newest_idx >= table_slice.len() {
        return false;
    }
    let key = filter_key(kind, target, separator);
    if !filter_may_contain(kind, key, table_slice) {
        return false;
    }
    let mut index = newest_idx;
    loop {
        let Some((text, sep)) = entry_cstr_and_sep(&table_slice[index], kind.is_search()) else {
            return false;
        };
        if text.to_bytes() == target
            && (!kind.is_search() || separator == i32::from(sep as i8))
        {
            if !move_to_front {
                return true;
            }
            let mut saved = table_slice[index];
            shift_ring_to_newest(table_slice, index, newest_idx);
            release_entry_fields(&mut saved, false);
            *number += 1;
            table_slice[newest_idx] = HistoryEntry {
                number: *number,
                string: saved.string,
                length: saved.length,
                timestamp: os_time_now(),
                additional: ptr::null_mut(),
            };
            return true;
        }
        index = ring_prev(index, table_slice.len());
        if index == newest_idx {
            return false;
        }
    }
}

/// Pure Safe Rust parser for Vim history type names (`cmd`, `search`, `expr`, `input`,
/// `debug`, or unique prefixes) and single-character shorthands (`:`, `=`, `@`, `>`, `?`, `/`).
pub(crate) fn parse_history_kind_bytes(name: &[u8]) -> i32 {
    HistoryKind::parse_bytes(name).map_or(-1, HistoryKind::as_i32)
}

fn history_kind(name: &[u8], return_default: bool) -> i32 {
    if name.is_empty() {
        return if return_default {
            -2
        } else {
            // SAFETY: Single-threaded editor runtime; cmdline state is initialized.
            history_type(unsafe { first_character() })
        };
    }
    parse_history_kind_bytes(name)
}

fn add_to_history_cstr(
    kind: HistoryKind,
    text: &CStr,
    length: usize,
    in_mapping: bool,
    separator: i32,
) {
    if input_hf::length() <= 0 {
        return;
    }
    // SAFETY: Single-threaded editor runtime; `command_flags()` points to live `cmdmod`.
    let cmd_flags = unsafe { *input_hf::command_flags() };
    if cmd_flags & 0x1000 != 0 && kind.is_search() {
        return;
    }
    with_history_slot(kind, |table, index, number| {
        let Some(table_slice) = table else {
            return;
        };
        let len_usize = table_slice.len();
        if kind.is_search() && in_mapping {
            if reovim_base::editor_globals::maptick() == input_hf::last_mapping_tick()
                && let Ok(cur_idx) = usize::try_from(*index)
                && cur_idx < len_usize
            {
                free_entry(&mut table_slice[cur_idx]);
                *number -= 1;
                *index = ring_prev(cur_idx, len_usize) as i32;
            }
            input_hf::set_last_mapping_tick(-1);
        }
        if contains_in_ring(
            kind,
            table_slice,
            *index,
            number,
            text.to_bytes(),
            true,
            separator,
        ) {
            return;
        }
        let next_idx = if *index < 0 {
            0
        } else {
            ring_next(*index as usize, len_usize)
        };
        *index = next_idx as i32;
        let entry = &mut table_slice[next_idx];
        free_entry(entry);
        entry.string = xsave_cstr_bytes(text, length, Some(separator as u8));
        entry.timestamp = os_time_now();
        entry.length = length;
        *number += 1;
        entry.number = *number;
        if let Some((saved_cstr, _)) = entry_cstr_and_sep(entry, false) {
            filter_insert(kind, filter_key(kind, saved_cstr.to_bytes(), separator));
        }
        if kind.is_search() && in_mapping {
            input_hf::set_last_mapping_tick(reovim_base::editor_globals::maptick());
        }
    });
}

/// # Safety
/// `string` must point to a valid NUL-terminated buffer of at least `length` bytes.
pub unsafe fn reovim_add_to_history(
    kind: i32,
    string: *const u8,
    length: usize,
    in_mapping: bool,
    separator: i32,
) {
    debug_assert_ne!(kind, -2);
    let Some(kind) = HistoryKind::from_i32(kind) else {
        return;
    };
    if input_hf::length() <= 0 || string.is_null() {
        return;
    }
    // SAFETY: Caller supplies a valid NUL-terminated `string` of at least `length` bytes.
    let text = unsafe { CStr::from_ptr(string.cast()) };
    add_to_history_cstr(kind, text, length, in_mapping, separator);
}

fn newest_number(kind: HistoryKind) -> i32 {
    with_history_slot(kind, |table, newest, _| {
        let Some(table_slice) = table else {
            return -1;
        };
        let Ok(idx) = usize::try_from(*newest) else {
            return -1;
        };
        table_slice.get(idx).map_or(-1, |entry| entry.number)
    })
}

fn find_history_entry_index(table: &[HistoryEntry], newest: i32, number: i32) -> i32 {
    let hist_len = table.len() as i32;
    if hist_len == 0 || newest < 0 || number == 0 {
        return -1;
    }
    let mut index = newest;
    if number > 0 {
        let mut wrapped = false;
        while table[index as usize].number > number {
            index -= 1;
            if index < 0 {
                if wrapped {
                    break;
                }
                index += hist_len;
                wrapped = true;
            }
        }
        if index >= 0
            && table[index as usize].number == number
            && !table[index as usize].string.is_null()
        {
            return index;
        }
    } else if -(number as i64) <= hist_len as i64 {
        index += number + 1;
        if index < 0 {
            index += hist_len;
        }
        if !table[index as usize].string.is_null() {
            return index;
        }
    }
    -1
}

fn calculate_index(kind: HistoryKind, number: i32) -> i32 {
    if number == 0 {
        return -1;
    }
    with_history_slot(kind, |table, newest, _| {
        let Some(table_slice) = table else {
            return -1;
        };
        find_history_entry_index(table_slice, *newest, number)
    })
}

pub fn reovim_clr_history(kind: i32) -> i32 {
    if input_hf::length() <= 0 {
        return 0;
    }
    let Some(kind) = HistoryKind::from_i32(kind) else {
        return 0;
    };
    with_history_slot(kind, |table, newest, number| {
        if let Some(table_slice) = table {
            for entry in table_slice {
                free_entry(entry);
            }
        }
        *newest = -1;
        *number = 0;
    });
    filter_reset(kind, Some(HashSet::new()));
    1
}

fn with_compiled_regex<R>(
    pattern: &CStr,
    flags: i32,
    f: impl FnOnce(&mut Match) -> R,
) -> Option<R> {
    // SAFETY: `pattern` is NUL-terminated; `prog` is uniquely owned and freed before returning.
    unsafe {
        let prog = crate::regex::reovim_vim_regcomp(pattern.as_ptr().cast_mut().cast(), flags);
        if prog.is_null() {
            return None;
        }
        let mut matched = empty_regex_match(prog);
        let result = f(&mut matched);
        crate::regex::entry_vim_regfree(prog);
        Some(result)
    }
}

fn compact_matching_history_entries(
    table_slice: &mut [HistoryEntry],
    newest: &mut i32,
    mut should_delete: impl FnMut(&HistoryEntry) -> bool,
) -> bool {
    let Ok(original_idx) = usize::try_from(*newest) else {
        return false;
    };
    let len_usize = table_slice.len();
    if len_usize == 0 || original_idx >= len_usize {
        return false;
    }
    let mut found = false;
    let mut index = original_idx;
    let mut last = original_idx;
    loop {
        if table_slice[index].string.is_null() {
            break;
        }
        if should_delete(&table_slice[index]) {
            found = true;
            free_entry(&mut table_slice[index]);
        } else {
            if index != last {
                let moved = table_slice[index];
                clear_entry(&mut table_slice[index]);
                table_slice[last] = moved;
            }
            last = ring_prev(last, len_usize);
        }
        index = ring_prev(index, len_usize);
        if index == original_idx {
            break;
        }
    }
    if table_slice[original_idx].string.is_null() {
        *newest = -1;
    }
    found
}

fn del_history_entry(kind: HistoryKind, pattern: &CStr) -> i32 {
    if input_hf::length() <= 0 || pattern.to_bytes().is_empty() {
        return 0;
    }
    let found = with_compiled_regex(pattern, 3, |matched| {
        with_history_slot(kind, |table, newest, _| {
            let Some(table_slice) = table else {
                return false;
            };
            compact_matching_history_entries(table_slice, newest, |entry| {
                entry_cstr_and_sep(entry, false)
                    .is_some_and(|(text, _)| execute(matched, text, 0))
            })
        })
    })
    .unwrap_or(false);
    i32::from(found)
}

fn del_history_idx(kind: HistoryKind, number: i32) -> i32 {
    let index = calculate_index(kind, number);
    let Ok(idx) = usize::try_from(index) else {
        return 0;
    };
    let deleted = with_history_slot(kind, |table, newest, _| {
        let Some(table_slice) = table else {
            return false;
        };
        let Ok(newest_idx) = usize::try_from(*newest) else {
            return false;
        };
        if idx >= table_slice.len() || newest_idx >= table_slice.len() {
            return false;
        }
        free_entry(&mut table_slice[idx]);
        if kind.is_search()
            && reovim_base::editor_globals::maptick() == input_hf::last_mapping_tick()
            && index == *newest
        {
            input_hf::set_last_mapping_tick(-1);
        }
        shift_ring_to_newest(table_slice, idx, newest_idx);
        clear_entry(&mut table_slice[newest_idx]);
        *newest = ring_prev(newest_idx, table_slice.len()) as i32;
        true
    });
    i32::from(deleted)
}

fn hist_iter_step(
    table: &mut [HistoryEntry],
    newest: i32,
    cursor_index: Option<usize>,
    zero: bool,
) -> (Option<HistoryEntry>, Option<usize>) {
    let Ok(last_idx) = usize::try_from(newest) else {
        return (None, None);
    };
    if table.is_empty() || last_idx >= table.len() {
        return (None, None);
    }
    let idx = match cursor_index {
        Some(idx) if idx < table.len() => idx,
        Some(_) => return (None, None),
        None => {
            let mut first = ring_next(last_idx, table.len());
            while table[first].string.is_null() && first != last_idx {
                first = ring_next(first, table.len());
            }
            first
        }
    };
    let entry = table[idx];
    if zero {
        clear_entry(&mut table[idx]);
    }
    let next = if idx == last_idx {
        None
    } else {
        Some(ring_next(idx, table.len()))
    };
    (Some(entry), next)
}

/// # Safety
/// `output` must be a valid mutable `HistoryEntry` pointer; `iterator` is null or a prior return value.
pub unsafe fn reovim_hist_iter(
    iterator: *const c_void,
    kind: u8,
    zero: bool,
    output: *mut HistoryEntry,
) -> *const c_void {
    // SAFETY: Caller supplies a valid writable `output` pointer.
    let out = unsafe { &mut *output };
    clear_entry(out);
    let Some(kind) = HistoryKind::from_u8(kind) else {
        return ptr::null();
    };
    with_history_slot(kind, |table, newest, _| {
        let Some(table_slice) = table else {
            return ptr::null();
        };
        let cursor_index = if iterator.is_null() {
            None
        } else {
            let elem_size = size_of::<HistoryEntry>();
            let Some(offset) = iterator.addr().checked_sub(table_slice.as_ptr().addr()) else {
                return ptr::null();
            };
            if offset % elem_size != 0 {
                return ptr::null();
            }
            Some(offset / elem_size)
        };
        let (entry_opt, next_idx) = hist_iter_step(table_slice, *newest, cursor_index, zero);
        if let Some(entry) = entry_opt {
            *out = entry;
        }
        next_idx.map_or(ptr::null(), |idx| {
            table_slice.as_ptr().wrapping_add(idx).cast()
        })
    })
}

/// # Safety
/// `index` and `number` must be valid writable out-pointers and `kind < 5`.
pub unsafe fn reovim_hist_get_array(
    kind: u8,
    index: *mut *mut i32,
    number: *mut *mut i32,
) -> *mut HistoryEntry {
    reovim_init_history();
    let Some(kind) = HistoryKind::from_u8(kind) else {
        return ptr::null_mut();
    };
    filter_reset(kind, None);
    let slot = history_slot(kind);
    // SAFETY: Caller supplies valid writable `index`/`number` out-pointers.
    unsafe {
        *index = slot.index_ptr;
        *number = slot.number_ptr;
    }
    slot.table
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union HistoryFunctionData {
    pub float_function: unsafe extern "C" fn(f64) -> f64,
    pub api_handler: *const c_void,
    pub null: *mut c_void,
}

fn histadd_cstr(kind: HistoryKind, text: &CStr) -> bool {
    reovim_init_history();
    add_to_history_cstr(kind, text, text.to_bytes().len(), false, 0);
    true
}

/// # Safety
/// `arguments` and `result` must satisfy the Vimscript builtin function ABI contract.
pub unsafe fn reovim_f_histadd(
    arguments: *mut crate::value::Value,
    result: *mut crate::value::Value,
    _data: HistoryFunctionData,
) {
    let mut buffer = [0u8; 65];
    // SAFETY: Caller supplies valid Vimscript `arguments` (2 values) and `result` pointers.
    let (parsed, result_ref) = unsafe {
        (*result).data.number = 0;
        let parsed = if check_secure() {
            None
        } else {
            let name = value_string_checked(arguments);
            let kind_num = if name.is_null() {
                -1
            } else {
                history_kind(CStr::from_ptr(name.cast()).to_bytes(), false)
            };
            if let Some(kind) = HistoryKind::from_i32(kind_num) {
                let string = value_string_buffer(arguments.add(1), buffer.as_mut_ptr());
                if *string == 0 {
                    None
                } else {
                    Some((kind, CStr::from_ptr(string.cast())))
                }
            } else {
                None
            }
        };
        (parsed, &mut *result)
    };
    if let Some((kind, text)) = parsed
        && histadd_cstr(kind, text)
    {
        result_ref.data.number = 1;
    }
}

enum HistDelTarget<'a> {
    All,
    Index(i32),
    Pattern(&'a CStr),
}

fn histdel_for_name(name: &[u8], target: HistDelTarget<'_>) -> i32 {
    let Some(kind) = HistoryKind::from_i32(history_kind(name, false)) else {
        return 0;
    };
    match target {
        HistDelTarget::All => reovim_clr_history(kind.as_i32()),
        HistDelTarget::Index(number) => del_history_idx(kind, number),
        HistDelTarget::Pattern(pattern) => del_history_entry(kind, pattern),
    }
}

/// # Safety
/// `arguments` and `result` must satisfy the Vimscript builtin function ABI contract.
pub unsafe fn reovim_f_histdel(
    arguments: *mut crate::value::Value,
    result: *mut crate::value::Value,
    _data: HistoryFunctionData,
) {
    let mut buffer = [0u8; 65];
    // SAFETY: Caller supplies valid Vimscript `arguments` (2 values) and `result` pointers.
    let (parsed, result_ref) = unsafe {
        let name = value_string_checked(arguments);
        let parsed = if name.is_null() {
            None
        } else {
            let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
            let arg1 = arguments.add(1);
            let target = match (*arg1).kind {
                0 => HistDelTarget::All,
                1 => HistDelTarget::Index(value_number(arg1) as i32),
                _ => {
                    let string = value_string_buffer(arg1, buffer.as_mut_ptr());
                    HistDelTarget::Pattern(CStr::from_ptr(string.cast()))
                }
            };
            Some((name_bytes, target))
        };
        (parsed, &mut *result)
    };
    result_ref.data.number = match parsed {
        None => 0,
        Some((name_bytes, target)) => i64::from(histdel_for_name(name_bytes, target)),
    };
}

fn histget_alloc(name: &[u8], index_override: Option<i32>) -> *mut u8 {
    let Some(kind) = HistoryKind::from_i32(history_kind(name, false)) else {
        return xsave_cstr_bytes(c"", 0, None);
    };
    let number = index_override.unwrap_or_else(|| newest_number(kind));
    let Ok(idx) = usize::try_from(calculate_index(kind, number)) else {
        return xsave_cstr_bytes(c"", 0, None);
    };
    with_history_slot(kind, |table, _, _| {
        let Some(entry) = table.and_then(|t| t.get(idx)) else {
            return xsave_cstr_bytes(c"", 0, None);
        };
        match entry_cstr_and_sep(entry, false) {
            Some((text, _)) => xsave_cstr_bytes(text, entry.length, None),
            None => xsave_cstr_bytes(c"", 0, None),
        }
    })
}

/// # Safety
/// `arguments` and `result` must satisfy the Vimscript builtin function ABI contract.
pub unsafe fn reovim_f_histget(
    arguments: *mut crate::value::Value,
    result: *mut crate::value::Value,
    _data: HistoryFunctionData,
) {
    // SAFETY: Caller supplies valid Vimscript `arguments` (2 values) and `result` pointers.
    let (query, result_ref) = unsafe {
        let name = value_string_checked(arguments);
        let query = if name.is_null() {
            None
        } else {
            let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
            let arg1 = arguments.add(1);
            let index_override = if (*arg1).kind == 0 {
                None
            } else {
                Some(value_number_checked(arg1, ptr::null_mut()) as i32)
            };
            Some((name_bytes, index_override))
        };
        (query, &mut *result)
    };
    result_ref.data.string = match query {
        None => ptr::null_mut(),
        Some((name_bytes, index_override)) => histget_alloc(name_bytes, index_override),
    };
    result_ref.kind = 2;
}

fn histnr_for_name(name: Option<&[u8]>) -> i64 {
    let Some(bytes) = name else {
        return -1;
    };
    let Some(kind) = HistoryKind::from_i32(history_kind(bytes, false)) else {
        return -1;
    };
    i64::from(newest_number(kind))
}

/// # Safety
/// `arguments` and `result` must satisfy the Vimscript builtin function ABI contract.
pub unsafe fn reovim_f_histnr(
    arguments: *mut crate::value::Value,
    result: *mut crate::value::Value,
    _data: HistoryFunctionData,
) {
    // SAFETY: Caller supplies valid Vimscript `arguments` and `result` pointers.
    let (name_bytes, result_ref) = unsafe {
        let name = value_string_checked(arguments);
        let name_bytes = if name.is_null() {
            None
        } else {
            Some(CStr::from_ptr(name.cast()).to_bytes())
        };
        (name_bytes, &mut *result)
    };
    result_ref.data.number = histnr_for_name(name_bytes);
}

#[derive(Debug, PartialEq, Eq)]
enum ExHistoryTarget {
    Range {
        kind_first: i32,
        kind_last: i32,
        consumed: usize,
    },
    InvalidArg,
}

fn parse_ex_history_target_with(
    bytes: &[u8],
    default_kind: impl FnOnce() -> i32,
) -> ExHistoryTarget {
    if bytes
        .first()
        .is_some_and(|&b| b.is_ascii_digit() || b == b'-' || b == b',')
    {
        return ExHistoryTarget::Range {
            kind_first: 0,
            kind_last: 0,
            consumed: 0,
        };
    }
    let consumed = bytes
        .iter()
        .take_while(|&&b| b.is_ascii_alphabetic() || b":=@>/?".contains(&b))
        .count();
    let name = &bytes[..consumed];
    let kind = if name.is_empty() {
        default_kind()
    } else {
        parse_history_kind_bytes(name)
    };
    if kind != -1 {
        ExHistoryTarget::Range {
            kind_first: kind,
            kind_last: kind,
            consumed,
        }
    } else if name.eq_ignore_ascii_case(b"all") {
        ExHistoryTarget::Range {
            kind_first: 0,
            kind_last: 4,
            consumed,
        }
    } else {
        ExHistoryTarget::InvalidArg
    }
}

fn resolve_history_range_bound(table: &[HistoryEntry], newest: i32, bound: i32) -> i32 {
    if bound >= 0 || table.is_empty() {
        return bound;
    }
    let hist_len = table.len() as i64;
    if -(bound as i64) > hist_len {
        0
    } else {
        let idx = ((hist_len + i64::from(bound) + i64::from(newest) + 1) % hist_len) as usize;
        table[idx].number
    }
}

struct ExHistoryArgs {
    kind_first: i32,
    kind_last: i32,
    number_first: i32,
    number_last: i32,
}

fn format_history_row_prefix(out: &mut [u8], marker: u8, number: i32) -> usize {
    if out.is_empty() {
        return 0;
    }
    let limit = out.len() - 1;
    let mut pos = 0usize;
    if pos < limit {
        out[pos] = marker;
        pos += 1;
    }
    let mut num_buf = [0u8; 32];
    let n = crate::message::format_into_stack_buf(&mut num_buf, format_args!("{number:>6}  "));
    let take = n.min(limit.saturating_sub(pos));
    out[pos..pos + take].copy_from_slice(&num_buf[..take]);
    pos += take;
    out[pos] = 0;
    pos
}

fn print_history_entry_row(is_newest: bool, number: i32, text: &CStr) {
    msg_putchar(10);
    let mut buf = [0u8; IO_CAPACITY];
    let marker = if is_newest { b'>' } else { b' ' };
    let prefix = format_history_row_prefix(&mut buf, marker, number);
    let max_cols = crate::value::window::host::columns_val() - 10;
    // SAFETY: `text` is NUL-terminated and `&mut buf[prefix..]` has `IO_CAPACITY - prefix` bytes.
    let truncated = unsafe {
        let too_wide =
            crate::upcalls_l6_grid::reovim_upcall_l6g_stl_string_width(text.as_ptr().cast())
                > max_cols;
        if too_wide {
            crate::message::reovim_trunc_string(
                text.as_ptr().cast(),
                buf[prefix..].as_mut_ptr(),
                max_cols,
                (IO_CAPACITY - prefix) as i32,
            );
        }
        too_wide
    };
    if !truncated {
        crate::text::strlcpy_bytes(&mut buf[prefix..], text.to_bytes());
    }
    if let Ok(row) = CStr::from_bytes_until_nul(&buf) {
        msg_outtrans(row, 0, false);
    }
}

fn run_ex_history(args: ExHistoryArgs) {
    for kind_num in args.kind_first..=args.kind_last {
        if crate::value::normal_mode::got_int_active() {
            break;
        }
        let Some(kind) = HistoryKind::from_i32(kind_num) else {
            continue;
        };
        if let Some(name) = kind.name() {
            history_title(name);
        }
        with_history_slot(kind, |table, newest, _| {
            let Some(table_slice) = table else {
                return;
            };
            let newest_val = *newest;
            let Ok(newest_idx) = usize::try_from(newest_val) else {
                return;
            };
            if newest_idx >= table_slice.len() {
                return;
            }
            let first = resolve_history_range_bound(table_slice, newest_val, args.number_first);
            let last = resolve_history_range_bound(table_slice, newest_val, args.number_last);
            if first > last {
                return;
            }
            let mut index = ring_next(newest_idx, table_slice.len());
            while !crate::value::normal_mode::got_int_active() {
                let entry = &table_slice[index];
                if let Some((text, _)) = entry_cstr_and_sep(entry, false)
                    && entry.number >= first
                    && entry.number <= last
                    && !msg_filtered(Some(text))
                {
                    print_history_entry_row(index == newest_idx, entry.number, text);
                }
                if index == newest_idx {
                    break;
                }
                index = ring_next(index, table_slice.len());
            }
        });
    }
}

/// # Safety
/// `argument` must point to a valid `Exarg` struct for `:history`.
pub unsafe fn reovim_ex_history(argument: *mut c_void) {
    msg_ext_set_kind(c"list_cmd");
    if input_hf::length() <= 0 {
        message(c"'history' option is zero", 0);
        return;
    }
    // SAFETY: Caller supplies a valid `Exarg` pointer; error globals and cmdline state are live.
    let args = unsafe {
        let text = *argument.cast::<u8>().add(EX_ARGUMENT).cast::<*mut u8>();
        let text_cstr = CStr::from_ptr(text.cast());
        let (kind_first, kind_last, consumed) =
            match parse_ex_history_target_with(text_cstr.to_bytes(), || {
                history_type(first_character())
            }) {
                ExHistoryTarget::Range {
                    kind_first,
                    kind_last,
                    consumed,
                } => (kind_first, kind_last, consumed),
                ExHistoryTarget::InvalidArg => {
                    argument_error(CStr::from_ptr(input_hf::trailing_error().cast()), text_cstr);
                    return;
                }
            };
        let mut end = text.add(consumed);
        let mut number_first = 1;
        let mut number_last = -1;
        if list_range(&mut end, &mut number_first, &mut number_last) == 0 || *end != 0 {
            if *end != 0 {
                argument_error(
                    CStr::from_ptr(input_hf::trailing_error().cast()),
                    CStr::from_ptr(end.cast()),
                );
            } else {
                argument_error(
                    CStr::from_ptr(input_hf::large_value_error().cast()),
                    text_cstr,
                );
            }
            return;
        }
        ExHistoryArgs {
            kind_first,
            kind_last,
            number_first,
            number_last,
        }
    };
    run_ex_history(args);
}

pub mod register;

pub mod complete;
pub mod word_index;

pub mod clipboard;

pub fn reovim_history_length() -> i32 {
    input_hf::length()
}
pub fn reovim_history_table(kind: i32) -> *mut HistoryEntry {
    HistoryKind::from_i32(kind).map_or(ptr::null_mut(), |k| history_slot(k).table)
}
/// # Safety
/// `kind` must be in `0..5` and `entry` must be null or a valid history table allocation.
pub unsafe fn reovim_history_set_table(kind: i32, entry: *mut HistoryEntry) {
    let Some(kind) = HistoryKind::from_i32(kind) else {
        return;
    };
    filter_reset(kind, None);
    // SAFETY: Caller guarantees `kind` is valid and `entry` satisfies history table ownership.
    unsafe {
        *input_hf::history().add(kind.index()) = entry;
    }
}
pub fn reovim_history_index_pointer(kind: i32) -> *mut i32 {
    HistoryKind::from_i32(kind).map_or(ptr::null_mut(), |k| history_slot(k).index_ptr)
}
pub fn reovim_history_number_pointer(kind: i32) -> *mut i32 {
    HistoryKind::from_i32(kind).map_or(ptr::null_mut(), |k| history_slot(k).number_ptr)
}

pub mod edit;

pub mod prompt;

pub(crate) use reovim_clr_history as clr_history;
pub(crate) use reovim_hist_get_array as hist_get_array;
pub(crate) use reovim_init_history as init_history;

#[cfg(test)]
mod input_history_safe_tests {
    use super::parse_history_kind_bytes;

    #[test]
    fn parses_history_names_prefixes_and_shorthands() {
        assert_eq!(parse_history_kind_bytes(b"cmd"), 0);
        assert_eq!(parse_history_kind_bytes(b"C"), 0);
        assert_eq!(parse_history_kind_bytes(b"search"), 1);
        assert_eq!(parse_history_kind_bytes(b"EX"), 2);
        assert_eq!(parse_history_kind_bytes(b"input"), 3);
        assert_eq!(parse_history_kind_bytes(b"debug"), 4);
        assert_eq!(parse_history_kind_bytes(b":"), 0);
        assert_eq!(parse_history_kind_bytes(b"/"), 1);
        assert_eq!(parse_history_kind_bytes(b"?"), 1);
        assert_eq!(parse_history_kind_bytes(b"="), 2);
        assert_eq!(parse_history_kind_bytes(b"@"), 3);
        assert_eq!(parse_history_kind_bytes(b">"), 4);
        assert_eq!(parse_history_kind_bytes(b"cmdx"), -1);
        assert_eq!(parse_history_kind_bytes(b""), -1);
    }

    #[test]
    fn history_kind_roundtrips_and_validates_bounds() {
        use super::HistoryKind;
        for (idx, kind) in HistoryKind::ALL.iter().copied().enumerate() {
            assert_eq!(HistoryKind::from_i32(idx as i32), Some(kind));
            assert_eq!(HistoryKind::from_u8(idx as u8), Some(kind));
            assert_eq!(kind.index(), idx);
            assert_eq!(kind.as_i32(), idx as i32);
        }
        assert_eq!(HistoryKind::from_i32(-1), None);
        assert_eq!(HistoryKind::from_i32(5), None);
        assert_eq!(HistoryKind::from_u8(5), None);
        assert!(HistoryKind::Search.is_search());
        assert!(!HistoryKind::Cmd.is_search());
    }

    #[test]
    fn safe_constructors_for_regex_match_callback_and_charsize_context() {
        let m = super::empty_regex_match(core::ptr::null_mut());
        assert!(m.prog.is_null());
        assert!(!m.ic);
        assert_eq!(m.col, 0);
        assert!(m.start.iter().all(|p| p.is_null()));
        assert!(m.end.iter().all(|p| p.is_null()));

        let cb = super::empty_callback();
        assert_eq!(cb.kind, 0);

        let ctx = super::empty_character_size_context();
        assert!(ctx.window.is_null());
        assert!(ctx.line.is_null());
        assert!(!ctx.tabstop);
        assert_eq!(ctx.indent_width, 0);
        assert_eq!(ctx.iterator[0].level, 0);
        assert!(ctx.iterator[0].node.is_null());
        assert_eq!(ctx.iterator[0].stack.len(), 20);
    }

    #[test]
    fn formats_history_title_without_truncating_standard_names() {
        let mut buf = [0xAAu8; 64];
        let title = super::format_history_title_into(&mut buf, b"cmd").unwrap();
        assert_eq!(title, c"\n      #  cmd history");

        let mut tiny = [0xAAu8; 10];
        let truncated = super::format_history_title_into(&mut tiny, b"search").unwrap();
        assert_eq!(truncated.to_bytes(), b"\n      # ");
        assert!(super::format_history_title_into(&mut [], b"cmd").is_none());
    }

    #[test]
    fn formats_history_row_prefix_with_marker_and_width() {
        let mut buf = [0xAAu8; 32];
        let n = super::format_history_row_prefix(&mut buf, b'>', 42);
        assert_eq!(&buf[..n], b">    42  ");
        assert_eq!(buf[n], 0);

        let n2 = super::format_history_row_prefix(&mut buf, b' ', 123);
        assert_eq!(&buf[..n2], b"    123  ");
        assert_eq!(buf[n2], 0);

        assert_eq!(super::format_history_row_prefix(&mut [], b'>', 1), 0);
    }

    #[test]
    fn computes_history_resize_plans_across_shrink_grow_and_empty() {
        assert_eq!(
            super::compute_history_resize_plan(5, 3, -1),
            super::HistoryResizePlan {
                older: 0,
                recent: 0,
                start_older: 0,
                start_recent: 0,
                new_newest: -1,
            }
        );
        assert_eq!(
            super::compute_history_resize_plan(5, 0, 2),
            super::HistoryResizePlan {
                older: 0,
                recent: 0,
                start_older: 5,
                start_recent: 3,
                new_newest: -1,
            }
        );
        assert_eq!(
            super::compute_history_resize_plan(5, 3, 4),
            super::HistoryResizePlan {
                older: 0,
                recent: 3,
                start_older: 5,
                start_recent: 2,
                new_newest: 2,
            }
        );
        assert_eq!(
            super::compute_history_resize_plan(5, 3, 1),
            super::HistoryResizePlan {
                older: 1,
                recent: 2,
                start_older: 4,
                start_recent: 0,
                new_newest: 2,
            }
        );
        assert_eq!(
            super::compute_history_resize_plan(3, 5, 1),
            super::HistoryResizePlan {
                older: 1,
                recent: 2,
                start_older: 2,
                start_recent: 0,
                new_newest: 2,
            }
        );
    }

    #[test]
    fn migrates_and_compacts_history_entries_safely() {
        static DUMMY: u8 = 0;
        let ptr = (&raw const DUMMY).cast_mut();
        let make = |number: i32, present: bool| super::HistoryEntry {
            number,
            string: if present { ptr } else { core::ptr::null_mut() },
            length: 0,
            timestamp: 0,
            additional: core::ptr::null_mut(),
        };
        let mut old = [
            make(10, true),
            make(11, true),
            make(12, true),
            make(13, true),
        ];
        let mut grown = [make(0, false); 6];
        let new_newest = super::migrate_history_entries(&mut old, Some(&mut grown), 1);
        assert_eq!(new_newest, 3);
        assert_eq!(
            [
                grown[0].number,
                grown[1].number,
                grown[2].number,
                grown[3].number
            ],
            [12, 13, 10, 11]
        );

        let mut ring = [
            make(12, true),
            make(13, true),
            make(10, true),
            make(11, true),
        ];
        let mut newest = 1;
        // Delete only entries with `string.is_null()` (none) -> unchanged.
        assert!(!super::compact_matching_history_entries(
            &mut ring,
            &mut newest,
            |e| e.number == 999
        ));
        assert_eq!(newest, 1);

        // Verify iteration order across wrapped ring without mutation.
        let (e0, next0) = super::hist_iter_step(&mut ring, newest, None, false);
        assert_eq!(e0.unwrap().number, 10);
        assert_eq!(next0, Some(3));
        let (e1, next1) = super::hist_iter_step(&mut ring, newest, next0, false);
        assert_eq!(e1.unwrap().number, 11);
        let (e2, next2) = super::hist_iter_step(&mut ring, newest, next1, false);
        assert_eq!(e2.unwrap().number, 12);
        let (e3, next3) = super::hist_iter_step(&mut ring, newest, next2, false);
        assert_eq!(e3.unwrap().number, 13);
        assert_eq!(next3, None);

        // Iterating with `zero = true` clears yielded entries.
        let (ez, _) = super::hist_iter_step(&mut ring, newest, Some(2), true);
        assert_eq!(ez.unwrap().number, 10);
        assert!(ring[2].string.is_null());
    }

    #[test]
    fn ring_lookup_shift_and_bound_resolution_work_safely() {
        static DUMMY: u8 = 0;
        let ptr = (&raw const DUMMY).cast_mut();
        let make = |number: i32, present: bool| super::HistoryEntry {
            number,
            string: if present { ptr } else { core::ptr::null_mut() },
            length: 0,
            timestamp: 0,
            additional: core::ptr::null_mut(),
        };
        // Ring of length 4 with newest at index 1: oldest -> newest is [2, 3, 0, 1] -> numbers [10, 11, 12, 13]
        let mut table = [
            make(12, true),
            make(13, true),
            make(10, true),
            make(11, true),
        ];
        assert_eq!(super::find_history_entry_index(&table, 1, 13), 1);
        assert_eq!(super::find_history_entry_index(&table, 1, 10), 2);
        assert_eq!(super::find_history_entry_index(&table, 1, -1), 1);
        assert_eq!(super::find_history_entry_index(&table, 1, -4), 2);
        assert_eq!(super::find_history_entry_index(&table, 1, -5), -1);
        assert_eq!(super::find_history_entry_index(&table, 1, 99), -1);

        assert_eq!(super::resolve_history_range_bound(&table, 1, 5), 5);
        assert_eq!(super::resolve_history_range_bound(&table, 1, -1), 13);
        assert_eq!(super::resolve_history_range_bound(&table, 1, -4), 10);
        assert_eq!(super::resolve_history_range_bound(&table, 1, -5), 0);

        super::shift_ring_to_newest(&mut table, 2, 1);
        assert_eq!(table[2].number, 11);
        assert_eq!(table[3].number, 12);
        assert_eq!(table[0].number, 13);
    }

    #[test]
    fn parses_ex_history_targets() {
        use super::{ExHistoryTarget, parse_ex_history_target_with};
        assert_eq!(
            parse_ex_history_target_with(b"1,5", || 0),
            ExHistoryTarget::Range {
                kind_first: 0,
                kind_last: 0,
                consumed: 0,
            }
        );
        assert_eq!(
            parse_ex_history_target_with(b"-3", || 0),
            ExHistoryTarget::Range {
                kind_first: 0,
                kind_last: 0,
                consumed: 0,
            }
        );
        assert_eq!(
            parse_ex_history_target_with(b"all 1,2", || 0),
            ExHistoryTarget::Range {
                kind_first: 0,
                kind_last: 4,
                consumed: 3,
            }
        );
        assert_eq!(
            parse_ex_history_target_with(b"search -2", || 0),
            ExHistoryTarget::Range {
                kind_first: 1,
                kind_last: 1,
                consumed: 6,
            }
        );
        assert_eq!(
            parse_ex_history_target_with(b"", || 1),
            ExHistoryTarget::Range {
                kind_first: 1,
                kind_last: 1,
                consumed: 0,
            }
        );
        assert_eq!(
            parse_ex_history_target_with(b"unknown", || 0),
            ExHistoryTarget::InvalidArg
        );
    }
}
