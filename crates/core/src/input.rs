#![allow(unused_variables)]
//! Input and editing state borrows native storage and allocation ownership.
// Native callbacks can change the interrupt flag through raw host pointers.
#![allow(clippy::while_immutable_condition)]
pub mod buffer;
pub(crate) mod upcall_exports;
pub mod hosts {
    #[inline(always)]
    pub fn input() -> *const super::InputHost {
        (&raw const crate::foundations::cmdhist_retired::reovim_input_host).cast()
    }
    #[inline(always)]
    pub fn input_buffer() -> *const super::buffer::BufferHost {
        (&raw const super::buffer::retired::reovim_input_buffer_host).cast()
    }
    #[inline(always)]
    pub fn os_input() -> *const super::os::OsHost {
        (&raw const super::os::retired::reovim_os_input_host).cast()
    }
    #[inline(always)]
    pub unsafe fn state() -> *const super::state::StateHost {
        super::buffer::buffer_hf::state()
    }
    #[inline(always)]
    pub fn normal_mode() -> *const crate::value::normal_mode::NormalHost {
        (&raw const crate::value::normal_mode::retired::reovim_normal_mode_host).cast()
    }
    #[inline(always)]
    pub(crate) unsafe fn register() -> *const super::register::RegisterHost {
        &raw const crate::input::register::retired::reovim_register_host
    }
}
pub mod digraph;
pub mod mapping;
pub mod os;
pub mod reader;
pub mod state;
pub(crate) mod tui;
use crate::regex::{Match, Prog};
use core::ffi::{CStr, c_void};
use core::ptr;
use std::cell::RefCell;
use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};

use crate::ffi::libc_ext::strcmp;

pub use crate::value::abi_types::HistoryEntry;

pub(crate) const EXPANSION_BUFFER: usize = 120;
pub(crate) const EX_ARGUMENT: usize = 0;
pub(crate) const IO_CAPACITY: usize = 1025;
#[repr(C)]
pub struct InputHost(pub u8);
pub(crate) use crate::foundations::cmdhist_retired::input_hf;

impl InputHost {
    #[inline]
    pub(crate) unsafe fn first_character(&self) -> i32 {
        unsafe {
            crate::completion::boundary::reovim_get_cmdline_firstc(
                &raw const crate::completion::ex_getln_retired::reovim_command_boundary_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn list_range(
        &self,
        text: *mut *mut u8,
        first: *mut i32,
        last: *mut i32,
    ) -> i32 {
        unsafe {
            crate::completion::reovim_get_list_range(
                text,
                first,
                last,
                (*input_hf::messages()).options(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn check_secure(&self) -> bool {
        unsafe { crate::command::ex_cmds_retired::retired_check_secure() }
    }
    #[inline]
    pub(crate) unsafe fn value_string_checked(
        &self,
        value: *const crate::value::Value,
    ) -> *const u8 {
        unsafe {
            crate::value::control::reovim_value_string_checked(
                (*input_hf::messages()).value_control(),
                value,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn value_string_buffer(
        &self,
        value: *const crate::value::Value,
        buffer: *mut u8,
    ) -> *const u8 {
        unsafe {
            crate::value::control::reovim_value_string_buffer(
                (*input_hf::messages()).value_control(),
                value,
                buffer,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn value_number(&self, value: *const crate::value::Value) -> i64 {
        unsafe {
            crate::value::control::reovim_value_number(
                (*input_hf::messages()).value_control(),
                value,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn value_number_checked(
        &self,
        value: *const crate::value::Value,
        error: *mut bool,
    ) -> i64 {
        unsafe {
            crate::value::control::reovim_value_bool_checked(
                (*input_hf::messages()).value_control(),
                value,
                error,
            )
        }
    }

    #[inline]
    pub(crate) unsafe fn set_message_kind(&self, text: *const u8) {
        unsafe { crate::message::reovim_msg_ext_set_kind(text, input_hf::messages()) }
    }
    #[inline]
    pub(crate) unsafe fn message(&self, text: *const u8, highlight: i32) -> bool {
        unsafe {
            crate::message::reovim_msg(
                (crate::input::prompt::prompt_hf::translate)(text),
                highlight,
                input_hf::messages(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn argument_error(&self, format: *const u8, text: *const u8) {
        unsafe { crate::message::typed_error(format, text, false, &*input_hf::messages()) }
    }
    #[inline]
    pub(crate) unsafe fn filtered(&self, text: *const u8) -> bool {
        unsafe { crate::message::reovim_message_filtered(text, input_hf::messages()) }
    }
    #[inline]
    pub(crate) unsafe fn put_character(&self, code: i32) {
        unsafe { crate::message::reovim_msg_putchar(code, input_hf::messages()) }
    }
    #[inline]
    pub(crate) unsafe fn output_translated(
        &self,
        text: *const u8,
        highlight: i32,
        history: bool,
    ) -> i32 {
        unsafe {
            crate::message::reovim_msg_outtrans(text, highlight, history, input_hf::messages())
        }
    }
    pub(crate) unsafe fn history_title(&self, name: *const u8) {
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
            crate::message::reovim_msg_puts_title(input_hf::io_buffer(), input_hf::messages());
        }
    }

    #[inline]
    pub(crate) unsafe fn compile(&self, text: *const u8, flags: i32) -> *mut Prog {
        unsafe {
            crate::regex::reovim_vim_regcomp(
                text,
                flags,
                &raw const crate::regex::reovim_regex_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn execute(&self, matched: *mut Match, text: *const u8, column: i32) -> bool {
        unsafe {
            crate::regex::reovim_vim_regexec_string(
                matched,
                text,
                column,
                false,
                &raw const crate::regex::reovim_regex_host,
            )
        }
    }

    #[inline]
    pub(crate) unsafe fn string_width(&self, text: *const u8) -> i32 {
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_stl_string_width(text) }
    }
    #[inline]
    pub(crate) unsafe fn string_copy(
        &self,
        output: *mut u8,
        text: *const u8,
        size: usize,
    ) -> usize {
        unsafe { crate::text::entry_xstrlcpy(output, text, size) }
    }

    #[inline]
    pub(crate) unsafe fn allocate(&self, size: usize) -> *mut c_void {
        unsafe { crate::allocation::reovim_xmalloc(size, (*input_hf::messages()).allocation()) }
    }
    #[inline]
    pub(crate) unsafe fn free(&self, allocation: *mut c_void) {
        unsafe { crate::allocation::reovim_xfree(allocation, (*input_hf::messages()).allocation()) }
    }
    #[inline]
    pub(crate) unsafe fn save_string(&self, text: *const u8, length: usize) -> *mut u8 {
        unsafe {
            crate::allocation::reovim_xstrnsave(text, length, (*input_hf::messages()).allocation())
        }
    }
}

macro_rules! export {
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Native arguments and storage must satisfy the original input contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg:$typ,)* host:*const InputHost) -> $ret {
            unsafe { let $h = &*host; $body }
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

export!(reovim_hist_char2type, (character:i32) -> i32, _h, {
    history_type(character)
});

export!(reovim_get_history_arg, (expansion:*mut c_void, index:i32) -> *mut u8, h, {
    let short = b":=@>?/";
    if index < 6 {
        let buffer = expansion.cast::<u8>().add(EXPANSION_BUFFER);
        *buffer = *short.as_ptr().offset(index as isize);
        *buffer.add(1) = 0;
        buffer
    } else if index < 11 {
        *input_hf::history_names().add((index - 6) as usize)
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
unsafe fn free_entry(entry: *mut HistoryEntry, h: &InputHost) {
    unsafe {
        crate::allocation::reovim_xfree(
            (*entry).string.cast(),
            (*input_hf::messages()).allocation(),
        );
        crate::allocation::reovim_xfree((*entry).additional, (*input_hf::messages()).allocation());
        clear_entry(entry);
    }
}
export!(reovim_hist_free_entry, (entry:*mut HistoryEntry) -> (), h, {
    free_entry(entry,h);
});
export!(reovim_clear_hist_entry, (entry:*mut HistoryEntry) -> (), _h, {
    clear_entry(entry);
});

unsafe fn initialize(h: &InputHost) {
    unsafe {
        debug_assert!((0..=i32::MAX as i64).contains(&*input_hf::option_length()));
        let new_length = *input_hf::option_length() as i32;
        let old_length = *input_hf::length();
        if new_length == old_length {
            return;
        }
        for kind in 0..5 {
            let table = *input_hf::history().add(kind);
            let output = if new_length > 0 {
                // Zeroed pages from the allocator stay untouched until an entry is written,
                // so a 10k-entry table costs no resident memory before it is used.
                crate::allocation::reovim_xcalloc(
                    new_length as usize,
                    size_of::<HistoryEntry>(),
                    (*input_hf::messages()).allocation(),
                )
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
                    free_entry(table.add(i as usize), h);
                }
                for i in start_recent + recent..start_older {
                    free_entry(table.add(i as usize), h);
                }
            }
            let copied = if newest < 0 {
                0
            } else {
                new_length.min(old_length)
            };
            *input_hf::indices().add(kind) = copied - 1;
            crate::allocation::reovim_xfree(table.cast(), (*input_hf::messages()).allocation());
            *input_hf::history().add(kind) = output;
        }
        *input_hf::length() = new_length;
    }
}
export!(reovim_init_history, () -> (), h, { initialize(h); });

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
        // SAFETY: `input_hf::length()` points at the live 'history' length global.
        let length = unsafe { *input_hf::length() } as usize;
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

unsafe fn contains(
    kind: i32,
    string: *const u8,
    move_to_front: i32,
    separator: i32,
    h: &InputHost,
) -> i32 {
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
            if strcmp((*entry).string, string) == 0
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
                    if index >= *input_hf::length() {
                        index = 0;
                    }
                    *table.add(previous as usize) = *table.add(index as usize);
                    previous = index;
                }
                crate::allocation::reovim_xfree(
                    saved.additional,
                    (*input_hf::messages()).allocation(),
                );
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
                index = *input_hf::length() - 1;
            }
            if index == newest {
                return 0;
            }
        }
    }
}
export!(reovim_in_history, (kind:i32,string:*const u8,move_to_front:i32,separator:i32) -> i32, h, {
    contains(kind,string,move_to_front,separator,h)
});

unsafe fn history_kind(name: *const u8, length: usize, return_default: bool, h: &InputHost) -> i32 {
    unsafe {
        if length == 0 {
            return if return_default {
                -2
            } else {
                history_type(h.first_character())
            };
        }
        for kind in 0..5 {
            if crate::text::case_compare::strncasecmp(
                name,
                *input_hf::history_names().add(kind),
                length,
            ) == 0
            {
                return kind as i32;
            }
        }
        if length == 1 && b":=@>?/".contains(&*name) {
            history_type(*name as i8 as i32)
        } else {
            -1
        }
    }
}
export!(reovim_get_histtype, (name:*const u8,length:usize,return_default:bool) -> i32, h, {
    history_kind(name,length,return_default,h)
});

export!(reovim_add_to_history, (kind:i32,string:*const u8,length:usize,in_mapping:bool,separator:i32) -> (), h, {
    if *input_hf::length() == 0 || kind == -1 { return; }
    debug_assert_ne!(kind, -2);
    if *input_hf::command_flags() & 0x1000 != 0 && kind == 1 { return; }
    let index = input_hf::indices().add(kind as usize);
    let number = input_hf::numbers().add(kind as usize);
    let table = *input_hf::history().add(kind as usize);
    if kind == 1 && in_mapping {
        if *input_hf::mapping_tick() == *input_hf::last_mapping_tick() && *index >= 0 {
            free_entry(table.add(*index as usize),h);
            *number -= 1;
            *index -= 1;
            if *index < 0 { *index = *input_hf::length() - 1; }
        }
        *input_hf::last_mapping_tick() = -1;
    }
    if contains(kind,string,1,separator,h) != 0 { return; }
    *index += 1;
    if *index == *input_hf::length() { *index = 0; }
    let entry = table.add(*index as usize);
    free_entry(entry,h);
    (*entry).string = crate::allocation::reovim_xstrnsave(string,length+2, (*input_hf::messages()).allocation());
    (*entry).timestamp = crate::os_time::entry_os_time();
    *(*entry).string.add(length+1) = separator as u8;
    (*entry).length = length;
    *number += 1;
    (*entry).number = *number;
    filter_insert(kind, filter_key(kind, CStr::from_ptr((*entry).string.cast()).to_bytes(), separator));
    if kind == 1 && in_mapping { *input_hf::last_mapping_tick() = *input_hf::mapping_tick(); }
});

unsafe fn newest_number(kind: i32, h: &InputHost) -> i32 {
    unsafe {
        if *input_hf::length() == 0 || !(0..5).contains(&kind) {
            return -1;
        }
        let index = *input_hf::indices().add(kind as usize);
        if index < 0 {
            return -1;
        }
        (*(*input_hf::history().add(kind as usize)).add(index as usize)).number
    }
}
export!(reovim_get_history_idx, (kind:i32) -> i32, h, { newest_number(kind,h) });

unsafe fn calculate_index(kind: i32, number: i32, h: &InputHost) -> i32 {
    unsafe {
        if *input_hf::length() == 0 || !(0..5).contains(&kind) || number == 0 {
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
                    index += *input_hf::length();
                    wrapped = true;
                }
            }
            if index >= 0
                && (*table.add(index as usize)).number == number
                && !(*table.add(index as usize)).string.is_null()
            {
                return index;
            }
        } else if -(number as i64) <= *input_hf::length() as i64 {
            index += number + 1;
            if index < 0 {
                index += *input_hf::length();
            }
            if !(*table.add(index as usize)).string.is_null() {
                return index;
            }
        }
        -1
    }
}
export!(reovim_calc_hist_idx, (kind:i32,number:i32) -> i32, h, { calculate_index(kind,number,h) });

export!(reovim_clr_history, (kind:i32) -> i32, h, {
    if *input_hf::length() == 0 || !(0..5).contains(&kind) { return 0; }
    let table = *input_hf::history().add(kind as usize);
    for index in 0..*input_hf::length() { free_entry(table.add(index as usize),h); }
    *input_hf::indices().add(kind as usize) = -1;
    *input_hf::numbers().add(kind as usize) = 0;
    filter_reset(kind, Some(HashSet::new()));
    1
});

export!(reovim_del_history_entry, (kind:i32,pattern:*mut u8) -> i32, h, {
    if *input_hf::length() == 0 || !(0..5).contains(&kind) || *pattern == 0 || *input_hf::indices().add(kind as usize) < 0 { return 0; }
    let original = *input_hf::indices().add(kind as usize);
    let mut matched:Match = core::mem::zeroed();
    matched.prog = crate::regex::reovim_vim_regcomp(pattern,3, &raw const crate::regex::reovim_regex_host);
    if matched.prog.is_null() { return 0; }
    let table = *input_hf::history().add(kind as usize);
    let mut found = false;
    let mut index = original;
    let mut last = original;
    loop {
        let entry = table.add(index as usize);
        if (*entry).string.is_null() { break; }
        if crate::regex::reovim_vim_regexec_string(&mut matched,(*entry).string,0, false, &raw const crate::regex::reovim_regex_host) {
            found = true;
            free_entry(entry,h);
        } else {
            if index != last {
                *table.add(last as usize) = *entry;
                clear_entry(entry);
            }
            last -= 1;
            if last < 0 { last += *input_hf::length(); }
        }
        index -= 1;
        if index < 0 { index += *input_hf::length(); }
        if index == original { break; }
    }
    if (*table.add(original as usize)).string.is_null() { *input_hf::indices().add(kind as usize) = -1; }
    crate::regex::entry_vim_regfree(matched.prog);
    i32::from(found)
});

export!(reovim_del_history_idx, (kind:i32,number:i32) -> i32, h, {
    let mut index = calculate_index(kind,number,h);
    if index < 0 { return 0; }
    let newest = *input_hf::indices().add(kind as usize);
    let table = *input_hf::history().add(kind as usize);
    free_entry(table.add(index as usize),h);
    if kind == 1 && *input_hf::mapping_tick() == *input_hf::last_mapping_tick() && index == newest { *input_hf::last_mapping_tick() = -1; }
    while index != newest {
        let next = (index+1) % *input_hf::length();
        *table.add(index as usize) = *table.add(next as usize);
        index = next;
    }
    clear_entry(table.add(newest as usize));
    index -= 1;
    if index < 0 { index += *input_hf::length(); }
    *input_hf::indices().add(kind as usize) = index;
    1
});

export!(reovim_hist_iter, (iterator:*const c_void,kind:u8,zero:bool,output:*mut HistoryEntry) -> *const c_void, h, {
    clear_entry(output);
    let newest = *input_hf::indices().add(kind as usize);
    if newest == -1 { return ptr::null(); }
    let table = *input_hf::history().add(kind as usize);
    let last = table.add(newest as usize);
    let end = table.add((*input_hf::length()-1) as usize);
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

export!(reovim_hist_get_array, (kind:u8,index:*mut *mut i32,number:*mut *mut i32) -> *mut HistoryEntry, h, {
    initialize(h);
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

export!(reovim_f_histadd, (arguments:*mut crate::value::Value,result:*mut crate::value::Value,_data:HistoryFunctionData) -> (), h, {
    (*result).data.number = 0;
    if h.check_secure() { return; }
    let name = h.value_string_checked(arguments);
    let kind = if name.is_null() { -1 } else {
        history_kind(name,CStr::from_ptr(name.cast()).to_bytes().len(),false,h)
    };
    if kind == -1 { return; }
    let mut buffer = [0u8;65];
    let string = h.value_string_buffer(arguments.add(1),buffer.as_mut_ptr());
    if *string == 0 { return; }
    initialize(h);
    reovim_add_to_history(kind,string,CStr::from_ptr(string.cast()).to_bytes().len(),false,0,h);
    (*result).data.number = 1;
});

export!(reovim_f_histdel, (arguments:*mut crate::value::Value,result:*mut crate::value::Value,_data:HistoryFunctionData) -> (), h, {
    let name = h.value_string_checked(arguments);
    let number = if name.is_null() { 0 } else {
        let kind = history_kind(name,CStr::from_ptr(name.cast()).to_bytes().len(),false,h);
        match (*arguments.add(1)).kind {
            0 => reovim_clr_history(kind,h),
            1 => reovim_del_history_idx(kind,h.value_number(arguments.add(1)) as i32,h),
            _ => {
                let mut buffer = [0u8;65];
                let string = h.value_string_buffer(arguments.add(1),buffer.as_mut_ptr());
                reovim_del_history_entry(kind,string.cast_mut(),h)
            }
        }
    };
    (*result).data.number = number as i64;
});

export!(reovim_f_histget, (arguments:*mut crate::value::Value,result:*mut crate::value::Value,_data:HistoryFunctionData) -> (), h, {
    let name = h.value_string_checked(arguments);
    (*result).data.string = if name.is_null() { ptr::null_mut() } else {
        let kind = history_kind(name,CStr::from_ptr(name.cast()).to_bytes().len(),false,h);
        let number = if (*arguments.add(1)).kind == 0 { newest_number(kind,h) } else {
            h.value_number_checked(arguments.add(1),ptr::null_mut()) as i32
        };
        let index = calculate_index(kind,number,h);
        if index < 0 { crate::allocation::reovim_xstrnsave(c"".as_ptr().cast(),0, (*input_hf::messages()).allocation()) } else {
            let entry = (*input_hf::history().add(kind as usize)).add(index as usize);
            crate::allocation::reovim_xstrnsave((*entry).string,(*entry).length, (*input_hf::messages()).allocation())
        }
    };
    (*result).kind = 2;
});

export!(reovim_f_histnr, (arguments:*mut crate::value::Value,result:*mut crate::value::Value,_data:HistoryFunctionData) -> (), h, {
    let name = h.value_string_checked(arguments);
    let kind = if name.is_null() { -1 } else {
        history_kind(name,CStr::from_ptr(name.cast()).to_bytes().len(),false,h)
    };
    (*result).data.number = if kind == -1 { -1 } else { newest_number(kind,h) as i64 };
});

export!(reovim_ex_history, (argument:*mut c_void) -> (), h, {
    let mut kind_first = 0;
    let mut kind_last = 0;
    let mut number_first = 1;
    let mut number_last = -1;
    let text = *argument.cast::<u8>().add(EX_ARGUMENT).cast::<*mut u8>();
    let mut end = text;
    h.set_message_kind(c"list_cmd".as_ptr().cast());
    if *input_hf::length() == 0 {
        h.message(input_hf::zero_history_message(),0);
        return;
    }
    if !(*text).is_ascii_digit() && *text != b'-' && *text != b',' {
        while (*end).is_ascii_alphabetic() || b":=@>/?".contains(&*end) {
            end = end.add(1);
        }
        let length = end.offset_from(text) as usize;
        kind_first = history_kind(text,length,false,h);
        if kind_first == -1 {
            if crate::text::case_compare::strncasecmp(text,c"all".as_ptr().cast(),length) == 0 {
                kind_first = 0;
                kind_last = 4;
            } else {
                h.argument_error(input_hf::trailing_error(),text);
                return;
            }
        } else { kind_last = kind_first; }
    }
    if h.list_range(&mut end,&mut number_first,&mut number_last) == 0 || *end != 0 {
        if *end != 0 { h.argument_error(input_hf::trailing_error(),end); }
        else { h.argument_error(input_hf::large_value_error(),text); }
        return;
    }
    while !*input_hf::interrupted() && kind_first <= kind_last {
        h.history_title(*input_hf::history_names().add(kind_first as usize));
        let newest = *input_hf::indices().add(kind_first as usize);
        let table = *input_hf::history().add(kind_first as usize);
        let mut first = number_first;
        let mut last = number_last;
        if first < 0 {
            first = if -(first as i64) > *input_hf::length() as i64 { 0 } else {
                (*table.add(((*input_hf::length()+first+newest+1)%*input_hf::length()) as usize)).number
            };
        }
        if last < 0 {
            last = if -(last as i64) > *input_hf::length() as i64 { 0 } else {
                (*table.add(((*input_hf::length()+last+newest+1)%*input_hf::length()) as usize)).number
            };
        }
        if newest >= 0 && first <= last {
            let mut index = newest+1;
            while !*input_hf::interrupted() {
                if index == *input_hf::length() { index = 0; }
                let entry = table.add(index as usize);
                if !(*entry).string.is_null() && (*entry).number >= first && (*entry).number <= last
                    && !h.filtered((*entry).string) {
                    h.put_character(10);
                    let prefix = crate::foundations::cmdhist_retired::reovim_input_native_history_row(if index == newest { 62 } else { 32 },(*entry).number);
                    let output = input_hf::io_buffer().add(prefix as usize);
                    if crate::upcalls_l6_grid::reovim_upcall_l6g_stl_string_width((*entry).string) > *input_hf::columns() - 10 {
                        crate::message::reovim_trunc_string((*entry).string,output,*input_hf::columns()-10,IO_CAPACITY as i32-prefix, input_hf::messages());
                    } else {
                        crate::text::entry_xstrlcpy(output,(*entry).string,IO_CAPACITY-prefix as usize);
                    }
                    h.output_translated(input_hf::io_buffer(),0,false);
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

pub mod clipboard;

export!(reovim_history_length, () -> i32, h, { *input_hf::length() });
export!(reovim_history_table, (kind:i32) -> *mut HistoryEntry, h, { *input_hf::history().offset(kind as isize) });
export!(reovim_history_set_table, (kind:i32,entry:*mut HistoryEntry) -> (), h, { filter_reset(kind, None); *input_hf::history().offset(kind as isize)=entry; });
export!(reovim_history_index_pointer, (kind:i32) -> *mut i32, h, { input_hf::indices().offset(kind as isize) });
export!(reovim_history_number_pointer, (kind:i32) -> *mut i32, h, { input_hf::numbers().offset(kind as isize) });

pub mod edit;

pub mod prompt;

pub(crate) unsafe fn clr_history(kind: i32) -> i32 {
    unsafe { reovim_clr_history(kind, crate::input::hosts::input()) }
}

pub(crate) unsafe fn hist_get_array(
    kind: u8,
    index: *mut *mut i32,
    number: *mut *mut i32,
) -> *mut HistoryEntry {
    unsafe { reovim_hist_get_array(kind, index, number, crate::input::hosts::input()) }
}

pub(crate) unsafe fn init_history() {
    unsafe { reovim_init_history(crate::input::hosts::input()) }
}
