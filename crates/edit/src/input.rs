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
    // SAFETY: Single-threaded editor runtime; message output state is initialized.
    unsafe {
        crate::message::reovim_msg_putchar(c);
    }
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

fn history_type(character: i32) -> i32 {
    match character {
        58 => 0,
        0 | 47 | 63 => 1,
        61 => 2,
        64 => 3,
        62 => 4,
        _ => -1,
    }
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
        input_hf::history_name((index - 6) as usize)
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
fn free_entry(entry: &mut HistoryEntry) {
    // SAFETY: `entry.string` and `entry.additional` are either null or xmalloc-owned pointers.
    unsafe {
        crate::allocation::reovim_xfree(entry.string.cast());
        crate::allocation::reovim_xfree(entry.additional);
    }
    clear_entry(entry);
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
        for kind in 0..5 {
            let table = *input_hf::history().add(kind);
            let output = if new_len > 0 {
                // Zeroed pages from the allocator stay untouched until an entry is written,
                // so a 10k-entry table costs no resident memory before it is used.
                crate::allocation::reovim_xcalloc(new_len, size_of::<HistoryEntry>())
                    .cast::<HistoryEntry>()
            } else {
                ptr::null_mut()
            };
            let newest = *input_hf::indices().add(kind);
            let plan = compute_history_resize_plan(old_len, new_len, newest);
            if newest >= 0 && !table.is_null() && old_len > 0 {
                let old_slice = core::slice::from_raw_parts_mut(table, old_len);
                if new_len > 0 && !output.is_null() {
                    let new_slice = core::slice::from_raw_parts_mut(output, new_len);
                    new_slice[..plan.older].copy_from_slice(
                        &old_slice[plan.start_older..plan.start_older + plan.older],
                    );
                    new_slice[plan.older..plan.older + plan.recent].copy_from_slice(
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
            *input_hf::indices().add(kind) = plan.new_newest;
            crate::allocation::reovim_xfree(table.cast());
            *input_hf::history().add(kind) = output;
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

fn filter_key(kind: i32, text: &[u8], separator: i32) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    if kind == 1 {
        (separator as u8).hash(&mut hasher);
    }
    hasher.finish()
}

fn filter_reset(kind: i32, value: Option<HashSet<u64>>) {
    if let Ok(kind) = usize::try_from(kind)
        && kind < 5
    {
        FILTER.with_borrow_mut(|filter| filter.kinds[kind] = value);
    }
}

fn filter_insert(kind: i32, key: u64) {
    FILTER.with_borrow_mut(|filter| {
        if let Some(set) = &mut filter.kinds[kind as usize] {
            set.insert(key);
        }
    });
}

fn filter_may_contain(kind: i32, key: u64, table: &[HistoryEntry]) -> bool {
    FILTER.with_borrow_mut(|filter| {
        let length = table.len();
        let slot = &mut filter.kinds[kind as usize];
        // Stale hashes pile up as old entries rotate out; past twice the ring size
        // the set is rebuilt so it stays bounded by 'history'.
        if slot.as_ref().is_some_and(|set| set.len() > 2 * length) {
            *slot = None;
        }
        let set = slot.get_or_insert_with(|| {
            let mut set = HashSet::with_capacity(length);
            for entry in table {
                if !entry.string.is_null() {
                    // SAFETY: Non-null history entry string is NUL-terminated with its separator byte at `entry.length + 1`.
                    unsafe {
                        let text = CStr::from_ptr(entry.string.cast()).to_bytes();
                        let separator = if kind == 1 {
                            *entry.string.add(entry.length + 1) as i32
                        } else {
                            0
                        };
                        set.insert(filter_key(kind, text, separator));
                    }
                }
            }
            set
        });
        set.contains(&key)
    })
}

fn contains(kind: i32, string: &CStr, move_to_front: i32, separator: i32) -> i32 {
    let target = string.to_bytes();
    // SAFETY: Main-thread editor runtime; `kind` is in `0..5` and history tables are live.
    unsafe {
        let newest = *input_hf::indices().add(kind as usize);
        let hist_len = input_hf::length();
        let table = *input_hf::history().add(kind as usize);
        if newest < 0 || hist_len <= 0 || table.is_null() {
            return 0;
        }
        let table_slice = core::slice::from_raw_parts_mut(table, hist_len as usize);
        let key = filter_key(kind, target, separator);
        if !filter_may_contain(kind, key, table_slice) {
            return 0;
        }
        let newest_idx = newest as usize;
        let mut index = newest_idx;
        loop {
            let entry = &table_slice[index];
            if entry.string.is_null() {
                return 0;
            }
            if CStr::from_ptr(entry.string.cast()).to_bytes() == target
                && (kind != 1 || separator == *entry.string.add(entry.length + 1) as i8 as i32)
            {
                if move_to_front == 0 {
                    return 1;
                }
                let saved = *entry;
                shift_ring_to_newest(table_slice, index, newest_idx);
                crate::allocation::reovim_xfree(saved.additional);
                let number = input_hf::numbers().add(kind as usize);
                *number += 1;
                table_slice[newest_idx] = HistoryEntry {
                    number: *number,
                    string: saved.string,
                    length: saved.length,
                    timestamp: crate::os_time::entry_os_time(),
                    additional: ptr::null_mut(),
                };
                return 1;
            }
            index = ring_prev(index, hist_len as usize);
            if index == newest_idx {
                return 0;
            }
        }
    }
}

const HISTORY_KIND_NAMES: [&[u8]; 5] = [b"cmd", b"search", b"expr", b"input", b"debug"];

/// Pure Safe Rust parser for Vim history type names (`cmd`, `search`, `expr`, `input`,
/// `debug`, or unique prefixes) and single-character shorthands (`:`, `=`, `@`, `>`, `?`, `/`).
pub(crate) fn parse_history_kind_bytes(name: &[u8]) -> i32 {
    if name.is_empty() {
        return -1;
    }
    for (kind, full) in HISTORY_KIND_NAMES.iter().enumerate() {
        if name.len() <= full.len() && full[..name.len()].eq_ignore_ascii_case(name) {
            return kind as i32;
        }
    }
    if name.len() == 1 && b":=@>?/".contains(&name[0]) {
        history_type(i32::from(name[0] as i8))
    } else {
        -1
    }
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

/// # Safety
/// `string` must point to a valid NUL-terminated buffer of at least `length` bytes.
pub unsafe fn reovim_add_to_history(
    kind: i32,
    string: *const u8,
    length: usize,
    in_mapping: bool,
    separator: i32,
) {
    let hist_len = input_hf::length();
    debug_assert_ne!(kind, -2);
    if hist_len <= 0 || !(0..5).contains(&kind) {
        return;
    }
    let len_usize = hist_len as usize;
    // SAFETY: Caller supplies a valid NUL-terminated `string` of `length` bytes and `kind` in `0..5`.
    unsafe {
        if *input_hf::command_flags() & 0x1000 != 0 && kind == 1 {
            return;
        }
        let index = input_hf::indices().add(kind as usize);
        let number = input_hf::numbers().add(kind as usize);
        let table = *input_hf::history().add(kind as usize);
        if table.is_null() {
            return;
        }
        let table_slice = core::slice::from_raw_parts_mut(table, len_usize);
        if kind == 1 && in_mapping {
            if reovim_base::editor_globals::maptick() == input_hf::last_mapping_tick()
                && *index >= 0
            {
                free_entry(&mut table_slice[*index as usize]);
                *number -= 1;
                *index = ring_prev(*index as usize, len_usize) as i32;
            }
            input_hf::set_last_mapping_tick(-1);
        }
        if contains(kind, CStr::from_ptr(string.cast()), 1, separator) != 0 {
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
        entry.string = crate::allocation::reovim_xstrnsave(string, length + 2);
        entry.timestamp = crate::os_time::entry_os_time();
        *entry.string.add(length + 1) = separator as u8;
        entry.length = length;
        *number += 1;
        entry.number = *number;
        filter_insert(
            kind,
            filter_key(
                kind,
                CStr::from_ptr(entry.string.cast()).to_bytes(),
                separator,
            ),
        );
        if kind == 1 && in_mapping {
            input_hf::set_last_mapping_tick(reovim_base::editor_globals::maptick());
        }
    }
}

fn newest_number(kind: i32) -> i32 {
    if input_hf::length() == 0 || !(0..5).contains(&kind) {
        return -1;
    }
    // SAFETY: `kind` is in `0..5` and history tables/indices are initialized globals.
    unsafe {
        let index = *input_hf::indices().add(kind as usize);
        if index < 0 {
            return -1;
        }
        (*(*input_hf::history().add(kind as usize)).add(index as usize)).number
    }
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

fn calculate_index(kind: i32, number: i32) -> i32 {
    let hist_len = input_hf::length();
    if hist_len <= 0 || !(0..5).contains(&kind) || number == 0 {
        return -1;
    }
    // SAFETY: `kind` is in `0..5` and history ring has `hist_len` initialized entries.
    unsafe {
        let newest = *input_hf::indices().add(kind as usize);
        let table = *input_hf::history().add(kind as usize);
        if newest < 0 || table.is_null() {
            return -1;
        }
        let table_slice = core::slice::from_raw_parts(table, hist_len as usize);
        find_history_entry_index(table_slice, newest, number)
    }
}

pub fn reovim_clr_history(kind: i32) -> i32 {
    let hist_len = input_hf::length();
    if hist_len <= 0 || !(0..5).contains(&kind) {
        return 0;
    }
    // SAFETY: `kind` is in `0..5` and history ring has `hist_len` initialized entries.
    unsafe {
        let table = *input_hf::history().add(kind as usize);
        if !table.is_null() {
            let table_slice = core::slice::from_raw_parts_mut(table, hist_len as usize);
            for entry in table_slice {
                free_entry(entry);
            }
        }
        *input_hf::indices().add(kind as usize) = -1;
        *input_hf::numbers().add(kind as usize) = 0;
    }
    filter_reset(kind, Some(HashSet::new()));
    1
}

fn del_history_entry(kind: i32, pattern: &CStr) -> i32 {
    let hist_len = input_hf::length();
    if hist_len <= 0 || !(0..5).contains(&kind) || pattern.to_bytes().is_empty() {
        return 0;
    }
    let len_usize = hist_len as usize;
    // SAFETY: `pattern` is NUL-terminated and `kind` is checked in `0..5` on the main thread.
    unsafe {
        let original = *input_hf::indices().add(kind as usize);
        let table = *input_hf::history().add(kind as usize);
        if original < 0 || table.is_null() {
            return 0;
        }
        let mut matched = empty_regex_match(crate::regex::reovim_vim_regcomp(
            pattern.as_ptr().cast_mut().cast(),
            3,
        ));
        if matched.prog.is_null() {
            return 0;
        }
        let table_slice = core::slice::from_raw_parts_mut(table, len_usize);
        let original_idx = original as usize;
        let mut found = false;
        let mut index = original_idx;
        let mut last = original_idx;
        loop {
            let entry = &mut table_slice[index];
            if entry.string.is_null() {
                break;
            }
            if crate::regex::reovim_vim_regexec_string(&mut matched, entry.string, 0, false) {
                found = true;
                free_entry(entry);
            } else {
                if index != last {
                    let moved = *entry;
                    clear_entry(entry);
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
            *input_hf::indices().add(kind as usize) = -1;
        }
        crate::regex::entry_vim_regfree(matched.prog);
        i32::from(found)
    }
}

fn del_history_idx(kind: i32, number: i32) -> i32 {
    let index = calculate_index(kind, number);
    let hist_len = input_hf::length();
    if index < 0 || hist_len <= 0 {
        return 0;
    }
    let len_usize = hist_len as usize;
    // SAFETY: `calculate_index` verified `kind` in `0..5` and `index` in `0..hist_len`.
    unsafe {
        let newest = *input_hf::indices().add(kind as usize);
        let table = *input_hf::history().add(kind as usize);
        if newest < 0 || table.is_null() {
            return 0;
        }
        let newest_idx = newest as usize;
        let table_slice = core::slice::from_raw_parts_mut(table, len_usize);
        free_entry(&mut table_slice[index as usize]);
        if kind == 1
            && reovim_base::editor_globals::maptick() == input_hf::last_mapping_tick()
            && index == newest
        {
            input_hf::set_last_mapping_tick(-1);
        }
        shift_ring_to_newest(table_slice, index as usize, newest_idx);
        clear_entry(&mut table_slice[newest_idx]);
        *input_hf::indices().add(kind as usize) = ring_prev(newest_idx, len_usize) as i32;
    }
    1
}

/// # Safety
/// `output` must be a valid mutable `HistoryEntry` pointer; `iterator` is null or a prior return value.
pub unsafe fn reovim_hist_iter(
    iterator: *const c_void,
    kind: u8,
    zero: bool,
    output: *mut HistoryEntry,
) -> *const c_void {
    // SAFETY: Caller supplies a valid `output` pointer and `kind < 5`.
    unsafe {
        clear_entry(&mut *output);
        let newest = *input_hf::indices().add(kind as usize);
        if newest == -1 {
            return ptr::null();
        }
        let table = *input_hf::history().add(kind as usize);
        let last = table.add(newest as usize);
        let end = table.add((input_hf::length() - 1) as usize);
        let mut cursor = if iterator.is_null() {
            let mut first = last;
            loop {
                first = first.add(1);
                if first > end {
                    first = table;
                }
                if !(*first).string.is_null() || first == last {
                    break;
                }
            }
            first
        } else {
            iterator.cast_mut().cast::<HistoryEntry>()
        };
        if cursor.is_null() {
            return ptr::null();
        }
        *output = *cursor;
        if zero {
            clear_entry(&mut *cursor);
        }
        if cursor == last {
            return ptr::null();
        }
        cursor = cursor.add(1);
        if cursor > end {
            cursor = table;
        }
        cursor.cast()
    }
}

/// # Safety
/// `index` and `number` must be valid writable out-pointers and `kind < 5`.
pub unsafe fn reovim_hist_get_array(
    kind: u8,
    index: *mut *mut i32,
    number: *mut *mut i32,
) -> *mut HistoryEntry {
    reovim_init_history();
    filter_reset(kind as i32, None);
    // SAFETY: Caller supplies valid writable `index`/`number` pointers and `kind < 5`.
    unsafe {
        *index = input_hf::indices().add(kind as usize);
        *number = input_hf::numbers().add(kind as usize);
        *input_hf::history().add(kind as usize)
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union HistoryFunctionData {
    pub float_function: unsafe extern "C" fn(f64) -> f64,
    pub api_handler: *const c_void,
    pub null: *mut c_void,
}

/// # Safety
/// `arguments` and `result` must satisfy the Vimscript builtin function ABI contract.
pub unsafe fn reovim_f_histadd(
    arguments: *mut crate::value::Value,
    result: *mut crate::value::Value,
    _data: HistoryFunctionData,
) {
    // SAFETY: Caller supplies valid Vimscript `arguments` (2 values) and `result` pointers.
    unsafe {
        (*result).data.number = 0;
        if check_secure() {
            return;
        }
        let name = value_string_checked(arguments);
        let kind = if name.is_null() {
            -1
        } else {
            history_kind(CStr::from_ptr(name.cast()).to_bytes(), false)
        };
        if kind == -1 {
            return;
        }
        let mut buffer = [0u8; 65];
        let string = value_string_buffer(arguments.add(1), buffer.as_mut_ptr());
        if *string == 0 {
            return;
        }
        reovim_init_history();
        reovim_add_to_history(
            kind,
            string,
            CStr::from_ptr(string.cast()).to_bytes().len(),
            false,
            0,
        );
        (*result).data.number = 1;
    }
}

/// # Safety
/// `arguments` and `result` must satisfy the Vimscript builtin function ABI contract.
pub unsafe fn reovim_f_histdel(
    arguments: *mut crate::value::Value,
    result: *mut crate::value::Value,
    _data: HistoryFunctionData,
) {
    // SAFETY: Caller supplies valid Vimscript `arguments` and `result` pointers.
    unsafe {
        let name = value_string_checked(arguments);
        let number = if name.is_null() {
            0
        } else {
            let kind = history_kind(CStr::from_ptr(name.cast()).to_bytes(), false);
            match (*arguments.add(1)).kind {
                0 => reovim_clr_history(kind),
                1 => del_history_idx(kind, value_number(arguments.add(1)) as i32),
                _ => {
                    let mut buffer = [0u8; 65];
                    let string = value_string_buffer(arguments.add(1), buffer.as_mut_ptr());
                    del_history_entry(kind, CStr::from_ptr(string.cast()))
                }
            }
        };
        (*result).data.number = number as i64;
    }
}

/// # Safety
/// `arguments` and `result` must satisfy the Vimscript builtin function ABI contract.
pub unsafe fn reovim_f_histget(
    arguments: *mut crate::value::Value,
    result: *mut crate::value::Value,
    _data: HistoryFunctionData,
) {
    // SAFETY: Caller supplies valid Vimscript `arguments` and `result` pointers.
    unsafe {
        let name = value_string_checked(arguments);
        (*result).data.string = if name.is_null() {
            ptr::null_mut()
        } else {
            let kind = history_kind(CStr::from_ptr(name.cast()).to_bytes(), false);
            let number = if (*arguments.add(1)).kind == 0 {
                newest_number(kind)
            } else {
                value_number_checked(arguments.add(1), ptr::null_mut()) as i32
            };
            let index = calculate_index(kind, number);
            if index < 0 {
                crate::allocation::reovim_xstrnsave(c"".as_ptr().cast(), 0)
            } else {
                let entry = (*input_hf::history().add(kind as usize)).add(index as usize);
                crate::allocation::reovim_xstrnsave((*entry).string, (*entry).length)
            }
        };
        (*result).kind = 2;
    }
}

/// # Safety
/// `arguments` and `result` must satisfy the Vimscript builtin function ABI contract.
pub unsafe fn reovim_f_histnr(
    arguments: *mut crate::value::Value,
    result: *mut crate::value::Value,
    _data: HistoryFunctionData,
) {
    // SAFETY: Caller supplies valid Vimscript `arguments` and `result` pointers.
    unsafe {
        let name = value_string_checked(arguments);
        let kind = if name.is_null() {
            -1
        } else {
            history_kind(CStr::from_ptr(name.cast()).to_bytes(), false)
        };
        (*result).data.number = if kind == -1 {
            -1
        } else {
            newest_number(kind) as i64
        };
    }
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

/// # Safety
/// `argument` must point to a valid `Exarg` struct for `:history`.
pub unsafe fn reovim_ex_history(argument: *mut c_void) {
    // SAFETY: Caller supplies a valid `Exarg` pointer; history and message globals are live.
    unsafe {
        let text = *argument.cast::<u8>().add(EX_ARGUMENT).cast::<*mut u8>();
        msg_ext_set_kind(c"list_cmd");
        let hist_len = input_hf::length();
        if hist_len <= 0 {
            message(CStr::from_ptr(input_hf::zero_history_message().cast()), 0);
            return;
        }
        let text_cstr = CStr::from_ptr(text.cast());
        let (mut kind_first, kind_last, consumed) =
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
        while !*input_hf::interrupted() && kind_first <= kind_last {
            if let Some(name) = input_hf::history_name(kind_first as usize) {
                history_title(name);
            }
            let newest = *input_hf::indices().add(kind_first as usize);
            let table = *input_hf::history().add(kind_first as usize);
            let table_slice = if table.is_null() {
                &[]
            } else {
                core::slice::from_raw_parts(table, hist_len as usize)
            };
            let first = resolve_history_range_bound(table_slice, newest, number_first);
            let last = resolve_history_range_bound(table_slice, newest, number_last);
            if newest >= 0 && first <= last && !table_slice.is_empty() {
                let mut index = ring_next(newest as usize, table_slice.len());
                while !*input_hf::interrupted() {
                    let entry = &table_slice[index];
                    if !entry.string.is_null()
                        && entry.number >= first
                        && entry.number <= last
                        && !filtered(entry.string)
                    {
                        put_character(10);
                        let prefix =
                            crate::foundations::cmdhist_retired::reovim_input_native_history_row(
                                if index == newest as usize { 62 } else { 32 },
                                entry.number,
                            );
                        let output = input_hf::io_buffer().add(prefix as usize);
                        let max_cols = *input_hf::columns() - 10;
                        if crate::upcalls_l6_grid::reovim_upcall_l6g_stl_string_width(entry.string)
                            > max_cols
                        {
                            crate::message::reovim_trunc_string(
                                entry.string,
                                output,
                                max_cols,
                                IO_CAPACITY as i32 - prefix,
                            );
                        } else {
                            crate::text::entry_xstrlcpy(
                                output,
                                entry.string,
                                IO_CAPACITY - prefix as usize,
                            );
                        }
                        output_translated(input_hf::io_buffer(), 0, false);
                    }
                    if index == newest as usize {
                        break;
                    }
                    index = ring_next(index, table_slice.len());
                }
            }
            kind_first += 1;
        }
    }
}

pub mod register;

pub mod complete;
pub mod word_index;

pub mod clipboard;

pub fn reovim_history_length() -> i32 {
    input_hf::length()
}
pub fn reovim_history_table(kind: i32) -> *mut HistoryEntry {
    // SAFETY: Caller passes a valid history kind index `0..5`.
    unsafe { *input_hf::history().offset(kind as isize) }
}
/// # Safety
/// `kind` must be in `0..5` and `entry` must be null or a valid history table allocation.
pub unsafe fn reovim_history_set_table(kind: i32, entry: *mut HistoryEntry) {
    filter_reset(kind, None);
    // SAFETY: Caller guarantees `kind` is in `0..5` and `entry` satisfies history table ownership.
    unsafe {
        *input_hf::history().offset(kind as isize) = entry;
    }
}
pub fn reovim_history_index_pointer(kind: i32) -> *mut i32 {
    // SAFETY: Caller passes a valid history kind index `0..5`.
    unsafe { input_hf::indices().offset(kind as isize) }
}
pub fn reovim_history_number_pointer(kind: i32) -> *mut i32 {
    // SAFETY: Caller passes a valid history kind index `0..5`.
    unsafe { input_hf::numbers().offset(kind as isize) }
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
