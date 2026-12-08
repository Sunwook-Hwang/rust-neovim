#![allow(unused_variables)]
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
pub(crate) unsafe fn message(text: *const u8, highlight: i32) -> bool {
    unsafe {
        crate::message::reovim_msg(
            (crate::input::prompt::prompt_hf::translate)(text),
            highlight,
        )
    }
}
#[inline]
pub(crate) unsafe fn argument_error(format: *const u8, text: *const u8) {
    unsafe { crate::message::typed_error(format, text, false) }
}
pub(crate) use crate::message::reovim_message_filtered as filtered;
pub(crate) use crate::message::reovim_msg_outtrans as output_translated;
pub(crate) use crate::message::reovim_msg_putchar as put_character;
pub(crate) unsafe fn history_title(name: *const u8) {
    unsafe {
        let mut args = [
            crate::value::Value {
                kind: 2,
                lock: 0,
                data: crate::value::Payload {
                    string: name.cast_mut(),
                },
            },
            crate::value::Value {
                kind: 0,
                lock: 0,
                data: crate::value::Payload { number: 0 },
            },
        ];
        crate::format::output::reovim_vsnprintf_typval(
            input_hf::io_buffer(),
            IO_CAPACITY,
            c"\n      #  %s history".as_ptr().cast(),
            core::ptr::null_mut(),
            args.as_mut_ptr(),
        );
        crate::message::reovim_msg_puts_title(input_hf::io_buffer());
    }
}

pub(crate) use crate::regex::reovim_vim_regcomp as compile;
#[inline]
pub(crate) unsafe fn execute(matched: *mut Match, text: *const u8, column: i32) -> bool {
    unsafe { crate::regex::reovim_vim_regexec_string(matched, text, column, false) }
}

pub(crate) use crate::text::entry_xstrlcpy as string_copy;
pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_stl_string_width as string_width;

pub(crate) use crate::allocation::reovim_xfree as free;
pub(crate) use crate::allocation::reovim_xmalloc as allocate;
pub(crate) use crate::allocation::reovim_xstrnsave as save_string;

macro_rules! export {
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Native arguments and storage must satisfy the original input contract.
        #[allow(unused_unsafe)]
        pub unsafe fn $name($($arg:$typ),*) -> $ret {
            unsafe { $body }
        }
    };
}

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

export!(reovim_hist_char2type, (character:i32) -> i32, {
    history_type(character)
});

export!(reovim_get_history_arg, (expansion:*mut c_void, index:i32) -> *mut u8, {
    let short = b":=@>?/";
    if index < 6 {
        let buffer = expansion.cast::<u8>().add(EXPANSION_BUFFER);
        *buffer = *short.as_ptr().offset(index as isize);
        *buffer.add(1) = 0;
        buffer
    } else if index < 11 {
        input_hf::history_name((index - 6) as usize)
            .map_or(ptr::null_mut(), |name| name.as_ptr().cast_mut().cast())
    } else if index == 11 {
        c"all".as_ptr().cast_mut().cast()
    } else {
        ptr::null_mut()
    }
});

unsafe fn clear_entry(entry: *mut HistoryEntry) {
    unsafe {
        ptr::write_bytes(entry, 0, 1);
    }
}
unsafe fn free_entry(entry: *mut HistoryEntry) {
    unsafe {
        crate::allocation::reovim_xfree((*entry).string.cast());
        crate::allocation::reovim_xfree((*entry).additional);
        clear_entry(entry);
    }
}
export!(reovim_hist_free_entry, (entry:*mut HistoryEntry) -> (), {
    free_entry(entry);
});
export!(reovim_clear_hist_entry, (entry:*mut HistoryEntry) -> (), {
    clear_entry(entry);
});

unsafe fn initialize() {
    unsafe {
        debug_assert!((0..=i32::MAX as i64).contains(&*input_hf::option_length()));
        let new_length = *input_hf::option_length() as i32;
        let old_length = input_hf::length();
        if new_length == old_length {
            return;
        }
        for kind in 0..5 {
            let table = *input_hf::history().add(kind);
            let output = if new_length > 0 {
                // Zeroed pages from the allocator stay untouched until an entry is written,
                // so a 10k-entry table costs no resident memory before it is used.
                crate::allocation::reovim_xcalloc(new_length as usize, size_of::<HistoryEntry>())
                    .cast::<HistoryEntry>()
            } else {
                ptr::null_mut()
            };
            let newest = *input_hf::indices().add(kind);
            if newest >= 0 {
                let recent = (newest + 1).min(new_length);
                let older = new_length.min(old_length) - recent;
                let start_recent = newest + 1 - recent;
                let start_older = recent.max(old_length - new_length + recent);
                if new_length > 0 {
                    ptr::copy_nonoverlapping(
                        table.add(start_older as usize),
                        output,
                        older as usize,
                    );
                    ptr::copy_nonoverlapping(
                        table.add(start_recent as usize),
                        output.add(older as usize),
                        recent as usize,
                    );
                }
                for i in 0..start_recent {
                    free_entry(table.add(i as usize));
                }
                for i in start_recent + recent..start_older {
                    free_entry(table.add(i as usize));
                }
            }
            let copied = if newest < 0 {
                0
            } else {
                new_length.min(old_length)
            };
            *input_hf::indices().add(kind) = copied - 1;
            crate::allocation::reovim_xfree(table.cast());
            *input_hf::history().add(kind) = output;
        }
        input_hf::set_length(new_length);
    }
}
export!(reovim_init_history, () -> (), { initialize(); });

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

/// # Safety
/// `table` is the live ring of `kind`, `input_hf::length()` entries long.
unsafe fn filter_may_contain(kind: i32, key: u64, table: *const HistoryEntry) -> bool {
    FILTER.with_borrow_mut(|filter| {
        let length = input_hf::length() as usize;
        let slot = &mut filter.kinds[kind as usize];
        // Stale hashes pile up as old entries rotate out; past twice the ring size
        // the set is rebuilt so it stays bounded by 'history'.
        if slot.as_ref().is_some_and(|set| set.len() > 2 * length) {
            *slot = None;
        }
        let set = slot.get_or_insert_with(|| {
            let mut set = HashSet::with_capacity(length);
            for index in 0..length {
                // SAFETY: `index < length`, and the caller guarantees `table` holds
                // `length` initialized entries; a non-null string is NUL-terminated
                // with its separator byte at `length + 1`.
                unsafe {
                    let entry = &*table.add(index);
                    if !entry.string.is_null() {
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

unsafe fn contains(kind: i32, string: *const u8, move_to_front: i32, separator: i32) -> i32 {
    unsafe {
        let newest = *input_hf::indices().add(kind as usize);
        if newest < 0 {
            return 0;
        }
        let table = *input_hf::history().add(kind as usize);
        let key = filter_key(kind, CStr::from_ptr(string.cast()).to_bytes(), separator);
        if !filter_may_contain(kind, key, table) {
            return 0;
        }
        let mut index = newest;
        loop {
            let entry = table.add(index as usize);
            if (*entry).string.is_null() {
                return 0;
            }
            if core::ffi::CStr::from_ptr((*entry).string.cast()).to_bytes()
                == core::ffi::CStr::from_ptr(string.cast()).to_bytes()
                && (kind != 1
                    || separator == *(*entry).string.add((*entry).length + 1) as i8 as i32)
            {
                if move_to_front == 0 {
                    return 1;
                }
                let saved = *entry;
                let mut previous = index;
                while index != newest {
                    index += 1;
                    if index >= input_hf::length() {
                        index = 0;
                    }
                    *table.add(previous as usize) = *table.add(index as usize);
                    previous = index;
                }
                crate::allocation::reovim_xfree(saved.additional);
                let number = input_hf::numbers().add(kind as usize);
                *number += 1;
                *table.add(index as usize) = HistoryEntry {
                    number: *number,
                    string: saved.string,
                    length: saved.length,
                    timestamp: crate::os_time::entry_os_time(),
                    additional: ptr::null_mut(),
                };
                return 1;
            }
            index -= 1;
            if index < 0 {
                index = input_hf::length() - 1;
            }
            if index == newest {
                return 0;
            }
        }
    }
}
export!(reovim_in_history, (kind:i32,string:*const u8,move_to_front:i32,separator:i32) -> i32, {
    contains(kind,string,move_to_front,separator)
});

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

unsafe fn history_kind(name: *const u8, length: usize, return_default: bool) -> i32 {
    unsafe {
        if length == 0 {
            return if return_default {
                -2
            } else {
                history_type(first_character())
            };
        }
        parse_history_kind_bytes(core::slice::from_raw_parts(name, length))
    }
}
export!(reovim_get_histtype, (name:*const u8,length:usize,return_default:bool) -> i32, {
    history_kind(name,length,return_default)
});

export!(reovim_add_to_history, (kind:i32,string:*const u8,length:usize,in_mapping:bool,separator:i32) -> (), {
    let hist_len = input_hf::length();
    if hist_len == 0 || kind == -1 { return; }
    debug_assert_ne!(kind, -2);
    if *input_hf::command_flags() & 0x1000 != 0 && kind == 1 { return; }
    let index = input_hf::indices().add(kind as usize);
    let number = input_hf::numbers().add(kind as usize);
    let table = *input_hf::history().add(kind as usize);
    if kind == 1 && in_mapping {
        if reovim_base::editor_globals::maptick() == input_hf::last_mapping_tick() && *index >= 0 {
            free_entry(table.add(*index as usize));
            *number -= 1;
            *index -= 1;
            if *index < 0 { *index = hist_len - 1; }
        }
        input_hf::set_last_mapping_tick(-1);
    }
    if contains(kind,string,1,separator) != 0 { return; }
    *index += 1;
    if *index == hist_len { *index = 0; }
    let entry = table.add(*index as usize);
    free_entry(entry);
    (*entry).string = crate::allocation::reovim_xstrnsave(string,length+2);
    (*entry).timestamp = crate::os_time::entry_os_time();
    *(*entry).string.add(length+1) = separator as u8;
    (*entry).length = length;
    *number += 1;
    (*entry).number = *number;
    filter_insert(kind, filter_key(kind, CStr::from_ptr((*entry).string.cast()).to_bytes(), separator));
    if kind == 1 && in_mapping { input_hf::set_last_mapping_tick(reovim_base::editor_globals::maptick()); }
});

unsafe fn newest_number(kind: i32) -> i32 {
    unsafe {
        if input_hf::length() == 0 || !(0..5).contains(&kind) {
            return -1;
        }
        let index = *input_hf::indices().add(kind as usize);
        if index < 0 {
            return -1;
        }
        (*(*input_hf::history().add(kind as usize)).add(index as usize)).number
    }
}
export!(reovim_get_history_idx, (kind:i32) -> i32, { newest_number(kind) });

unsafe fn calculate_index(kind: i32, number: i32) -> i32 {
    unsafe {
        let hist_len = input_hf::length();
        if hist_len == 0 || !(0..5).contains(&kind) || number == 0 {
            return -1;
        }
        let mut index = *input_hf::indices().add(kind as usize);
        if index < 0 {
            return -1;
        }
        let table = *input_hf::history().add(kind as usize);
        if number > 0 {
            let mut wrapped = false;
            while (*table.add(index as usize)).number > number {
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
                && (*table.add(index as usize)).number == number
                && !(*table.add(index as usize)).string.is_null()
            {
                return index;
            }
        } else if -(number as i64) <= hist_len as i64 {
            index += number + 1;
            if index < 0 {
                index += hist_len;
            }
            if !(*table.add(index as usize)).string.is_null() {
                return index;
            }
        }
        -1
    }
}
export!(reovim_calc_hist_idx, (kind:i32,number:i32) -> i32, { calculate_index(kind,number) });

export!(reovim_clr_history, (kind:i32) -> i32, {
    let hist_len = input_hf::length();
    if hist_len == 0 || !(0..5).contains(&kind) { return 0; }
    let table = *input_hf::history().add(kind as usize);
    for index in 0..hist_len { free_entry(table.add(index as usize)); }
    *input_hf::indices().add(kind as usize) = -1;
    *input_hf::numbers().add(kind as usize) = 0;
    filter_reset(kind, Some(HashSet::new()));
    1
});

export!(reovim_del_history_entry, (kind:i32,pattern:*mut u8) -> i32, {
    let hist_len = input_hf::length();
    if hist_len == 0 || !(0..5).contains(&kind) || *pattern == 0 || *input_hf::indices().add(kind as usize) < 0 { return 0; }
    let original = *input_hf::indices().add(kind as usize);
    let mut matched = empty_regex_match(crate::regex::reovim_vim_regcomp(pattern, 3));
    if matched.prog.is_null() { return 0; }
    let table = *input_hf::history().add(kind as usize);
    let mut found = false;
    let mut index = original;
    let mut last = original;
    loop {
        let entry = table.add(index as usize);
        if (*entry).string.is_null() { break; }
        if crate::regex::reovim_vim_regexec_string(&mut matched,(*entry).string,0, false) {
            found = true;
            free_entry(entry);
        } else {
            if index != last {
                *table.add(last as usize) = *entry;
                clear_entry(entry);
            }
            last -= 1;
            if last < 0 { last += hist_len; }
        }
        index -= 1;
        if index < 0 { index += hist_len; }
        if index == original { break; }
    }
    if (*table.add(original as usize)).string.is_null() { *input_hf::indices().add(kind as usize) = -1; }
    crate::regex::entry_vim_regfree(matched.prog);
    i32::from(found)
});

export!(reovim_del_history_idx, (kind:i32,number:i32) -> i32, {
    let mut index = calculate_index(kind,number);
    if index < 0 { return 0; }
    let hist_len = input_hf::length();
    let newest = *input_hf::indices().add(kind as usize);
    let table = *input_hf::history().add(kind as usize);
    free_entry(table.add(index as usize));
    if kind == 1 && reovim_base::editor_globals::maptick() == input_hf::last_mapping_tick() && index == newest { input_hf::set_last_mapping_tick(-1); }
    while index != newest {
        let next = (index+1) % hist_len;
        *table.add(index as usize) = *table.add(next as usize);
        index = next;
    }
    clear_entry(table.add(newest as usize));
    index -= 1;
    if index < 0 { index += hist_len; }
    *input_hf::indices().add(kind as usize) = index;
    1
});

export!(reovim_hist_iter, (iterator:*const c_void,kind:u8,zero:bool,output:*mut HistoryEntry) -> *const c_void, {
    clear_entry(output);
    let newest = *input_hf::indices().add(kind as usize);
    if newest == -1 { return ptr::null(); }
    let table = *input_hf::history().add(kind as usize);
    let last = table.add(newest as usize);
    let end = table.add((input_hf::length()-1) as usize);
    let mut cursor = if iterator.is_null() {
        let mut first = last;
        loop {
            first = first.add(1);
            if first > end { first = table; }
            if !(*first).string.is_null() || first == last { break; }
        }
        first
    } else { iterator.cast_mut().cast::<HistoryEntry>() };
    if cursor.is_null() { return ptr::null(); }
    *output = *cursor;
    if zero { clear_entry(cursor); }
    if cursor == last { return ptr::null(); }
    cursor = cursor.add(1);
    if cursor > end { cursor = table; }
    cursor.cast()
});

export!(reovim_hist_get_array, (kind:u8,index:*mut *mut i32,number:*mut *mut i32) -> *mut HistoryEntry, {
    initialize();
    filter_reset(kind as i32, None);
    *index = input_hf::indices().add(kind as usize);
    *number = input_hf::numbers().add(kind as usize);
    *input_hf::history().add(kind as usize)
});

#[repr(C)]
#[derive(Clone, Copy)]
pub union HistoryFunctionData {
    pub float_function: unsafe extern "C" fn(f64) -> f64,
    pub api_handler: *const c_void,
    pub null: *mut c_void,
}

export!(reovim_f_histadd, (arguments:*mut crate::value::Value,result:*mut crate::value::Value,_data:HistoryFunctionData) -> (), {
    (*result).data.number = 0;
    if check_secure() { return; }
    let name = value_string_checked(arguments);
    let kind = if name.is_null() { -1 } else {
        history_kind(name,CStr::from_ptr(name.cast()).to_bytes().len(),false)
    };
    if kind == -1 { return; }
    let mut buffer = [0u8;65];
    let string = value_string_buffer(arguments.add(1),buffer.as_mut_ptr());
    if *string == 0 { return; }
    initialize();
    reovim_add_to_history(kind,string,CStr::from_ptr(string.cast()).to_bytes().len(),false,0);
    (*result).data.number = 1;
});

export!(reovim_f_histdel, (arguments:*mut crate::value::Value,result:*mut crate::value::Value,_data:HistoryFunctionData) -> (), {
    let name = value_string_checked(arguments);
    let number = if name.is_null() { 0 } else {
        let kind = history_kind(name,CStr::from_ptr(name.cast()).to_bytes().len(),false);
        match (*arguments.add(1)).kind {
            0 => reovim_clr_history(kind),
            1 => reovim_del_history_idx(kind,value_number(arguments.add(1)) as i32),
            _ => {
                let mut buffer = [0u8;65];
                let string = value_string_buffer(arguments.add(1),buffer.as_mut_ptr());
                reovim_del_history_entry(kind,string.cast_mut())
            }
        }
    };
    (*result).data.number = number as i64;
});

export!(reovim_f_histget, (arguments:*mut crate::value::Value,result:*mut crate::value::Value,_data:HistoryFunctionData) -> (), {
    let name = value_string_checked(arguments);
    (*result).data.string = if name.is_null() { ptr::null_mut() } else {
        let kind = history_kind(name,CStr::from_ptr(name.cast()).to_bytes().len(),false);
        let number = if (*arguments.add(1)).kind == 0 { newest_number(kind) } else {
            value_number_checked(arguments.add(1),ptr::null_mut()) as i32
        };
        let index = calculate_index(kind,number);
        if index < 0 { crate::allocation::reovim_xstrnsave(c"".as_ptr().cast(),0) } else {
            let entry = (*input_hf::history().add(kind as usize)).add(index as usize);
            crate::allocation::reovim_xstrnsave((*entry).string,(*entry).length)
        }
    };
    (*result).kind = 2;
});

export!(reovim_f_histnr, (arguments:*mut crate::value::Value,result:*mut crate::value::Value,_data:HistoryFunctionData) -> (), {
    let name = value_string_checked(arguments);
    let kind = if name.is_null() { -1 } else {
        history_kind(name,CStr::from_ptr(name.cast()).to_bytes().len(),false)
    };
    (*result).data.number = if kind == -1 { -1 } else { newest_number(kind) as i64 };
});

export!(reovim_ex_history, (argument:*mut c_void) -> (), {
    let mut kind_first = 0;
    let mut kind_last = 0;
    let mut number_first = 1;
    let mut number_last = -1;
    let text = *argument.cast::<u8>().add(EX_ARGUMENT).cast::<*mut u8>();
    let mut end = text;
    set_message_kind(c"list_cmd".as_ptr().cast());
    let hist_len = input_hf::length();
    if hist_len == 0 {
        message(input_hf::zero_history_message(),0);
        return;
    }
    if !(*text).is_ascii_digit() && *text != b'-' && *text != b',' {
        while (*end).is_ascii_alphabetic() || b":=@>/?".contains(&*end) {
            end = end.add(1);
        }
        let length = end.offset_from(text) as usize;
        kind_first = history_kind(text,length,false);
        if kind_first == -1 {
            if crate::text::case_compare::strncasecmp(text,c"all".as_ptr().cast(),length) == 0 {
                kind_first = 0;
                kind_last = 4;
            } else {
                argument_error(input_hf::trailing_error(),text);
                return;
            }
        } else { kind_last = kind_first; }
    }
    if list_range(&mut end,&mut number_first,&mut number_last) == 0 || *end != 0 {
        if *end != 0 { argument_error(input_hf::trailing_error(),end); }
        else { argument_error(input_hf::large_value_error(),text); }
        return;
    }
    while !*input_hf::interrupted() && kind_first <= kind_last {
        if let Some(name) = input_hf::history_name(kind_first as usize) {
            history_title(name.as_ptr().cast_mut().cast());
        }
        let newest = *input_hf::indices().add(kind_first as usize);
        let table = *input_hf::history().add(kind_first as usize);
        let mut first = number_first;
        let mut last = number_last;
        if first < 0 {
            first = if -(first as i64) > hist_len as i64 { 0 } else {
                (*table.add(((hist_len+first+newest+1)%hist_len) as usize)).number
            };
        }
        if last < 0 {
            last = if -(last as i64) > hist_len as i64 { 0 } else {
                (*table.add(((hist_len+last+newest+1)%hist_len) as usize)).number
            };
        }
        if newest >= 0 && first <= last {
            let mut index = newest+1;
            while !*input_hf::interrupted() {
                if index == hist_len { index = 0; }
                let entry = table.add(index as usize);
                if !(*entry).string.is_null() && (*entry).number >= first && (*entry).number <= last
                    && !filtered((*entry).string) {
                    put_character(10);
                    let prefix = crate::foundations::cmdhist_retired::reovim_input_native_history_row(if index == newest { 62 } else { 32 },(*entry).number);
                    let output = input_hf::io_buffer().add(prefix as usize);
                    if crate::upcalls_l6_grid::reovim_upcall_l6g_stl_string_width((*entry).string) > *input_hf::columns() - 10 {
                        crate::message::reovim_trunc_string((*entry).string,output,*input_hf::columns()-10,IO_CAPACITY as i32-prefix);
                    } else {
                        crate::text::entry_xstrlcpy(output,(*entry).string,IO_CAPACITY-prefix as usize);
                    }
                    output_translated(input_hf::io_buffer(),0,false);
                }
                if index == newest { break; }
                index += 1;
            }
        }
        kind_first += 1;
    }
});

pub mod register;

pub mod complete;
pub mod word_index;

pub mod clipboard;

export!(reovim_history_length, () -> i32, { input_hf::length() });
export!(reovim_history_table, (kind:i32) -> *mut HistoryEntry, { *input_hf::history().offset(kind as isize) });
export!(reovim_history_set_table, (kind:i32,entry:*mut HistoryEntry) -> (), { filter_reset(kind, None); *input_hf::history().offset(kind as isize)=entry; });
export!(reovim_history_index_pointer, (kind:i32) -> *mut i32, { input_hf::indices().offset(kind as isize) });
export!(reovim_history_number_pointer, (kind:i32) -> *mut i32, { input_hf::numbers().offset(kind as isize) });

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
}
