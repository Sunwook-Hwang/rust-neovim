//! Input and editing state borrows native storage and allocation ownership.
// Native callbacks can change the interrupt flag through raw host pointers.
#![allow(clippy::while_immutable_condition)]
pub mod buffer;
pub mod digraph;
pub mod mapping;
pub mod os;
pub mod reader;
pub mod state;
pub(crate) mod tui;
use crate::regex::{Match, Prog};
use core::ffi::{CStr, c_void};
use core::ptr;

unsafe extern "C" {
    fn strcmp(left: *const u8, right: *const u8) -> i32;
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct HistoryEntry {
    pub number: i32,
    pub string: *mut u8,
    pub length: usize,
    pub timestamp: u64,
    pub additional: *mut c_void,
}

#[repr(C)]
pub struct InputHost {
    pub history: *mut *mut HistoryEntry,
    pub indices: *mut i32,
    pub numbers: *mut i32,
    pub length: *mut i32,
    pub option_length: *const i64,
    pub last_mapping_tick: *mut i32,
    pub mapping_tick: *const i32,
    pub command_flags: *const i32,
    pub history_names: *const *mut u8,
    pub expansion_buffer: usize,
    pub time: unsafe extern "C" fn() -> u64,
    pub compare_folded: unsafe extern "C" fn(*const u8, *const u8, usize) -> i32,
    pub free_regex: unsafe extern "C" fn(*mut Prog),
    pub ex_argument: usize,
    pub interrupted: *const bool,
    pub columns: *const i32,
    pub io_buffer: *mut u8,
    pub io_capacity: usize,
    pub zero_history_message: *const u8,
    pub trailing_error: *const u8,
    pub large_value_error: *const u8,
    pub history_row: unsafe extern "C" fn(i32, i32) -> i32,
    pub messages: *const crate::message::Host,
    pub security: *const crate::command::write_commands::WriteHost,
}

impl InputHost {
    #[inline]
    pub(crate) unsafe fn first_character(&self) -> i32 {
        unsafe {
            crate::completion::boundary::reovim_get_cmdline_firstc(
                (*(*(*self.messages).screen).popup).command,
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
            crate::completion::reovim_get_list_range(text, first, last, (*self.messages).options)
        }
    }
    #[inline]
    pub(crate) unsafe fn check_secure(&self) -> bool {
        unsafe { crate::command::write_commands::reovim_write_secure(self.security) }
    }
    #[inline]
    pub(crate) unsafe fn value_string_checked(
        &self,
        value: *const crate::value::Value,
    ) -> *const u8 {
        unsafe {
            crate::value::control::reovim_value_string_checked(
                (*self.messages).value_control,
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
                (*self.messages).value_control,
                value,
                buffer,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn value_number(&self, value: *const crate::value::Value) -> i64 {
        unsafe { crate::value::control::reovim_value_number((*self.messages).value_control, value) }
    }
    #[inline]
    pub(crate) unsafe fn value_number_checked(
        &self,
        value: *const crate::value::Value,
        error: *mut bool,
    ) -> i64 {
        unsafe {
            crate::value::control::reovim_value_bool_checked(
                (*self.messages).value_control,
                value,
                error,
            )
        }
    }

    #[inline]
    pub(crate) unsafe fn set_message_kind(&self, text: *const u8) {
        unsafe { crate::message::reovim_msg_ext_set_kind(text, self.messages) }
    }
    #[inline]
    pub(crate) unsafe fn message(&self, text: *const u8, highlight: i32) -> bool {
        unsafe {
            crate::message::reovim_msg(
                ((*(*self.messages).prompt_input).translate)(text),
                highlight,
                self.messages,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn argument_error(&self, format: *const u8, text: *const u8) {
        unsafe { crate::message::typed_error(format, text, false, &*self.messages) }
    }
    #[inline]
    pub(crate) unsafe fn filtered(&self, text: *const u8) -> bool {
        unsafe { crate::message::reovim_message_filtered(text, self.messages) }
    }
    #[inline]
    pub(crate) unsafe fn put_character(&self, code: i32) {
        unsafe { crate::message::reovim_msg_putchar(code, self.messages) }
    }
    #[inline]
    pub(crate) unsafe fn output_translated(
        &self,
        text: *const u8,
        highlight: i32,
        history: bool,
    ) -> i32 {
        unsafe { crate::message::reovim_msg_outtrans(text, highlight, history, self.messages) }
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
                self.io_buffer,
                self.io_capacity,
                c"\n      #  %s history".as_ptr().cast(),
                core::ptr::null_mut(),
                args.as_mut_ptr(),
                (*self.messages).formatter,
            );
            crate::message::reovim_msg_puts_title(self.io_buffer, self.messages);
        }
    }

    #[inline]
    pub(crate) unsafe fn compile(&self, text: *const u8, flags: i32) -> *mut Prog {
        unsafe { crate::regex::reovim_vim_regcomp(text, flags, (*(*self.messages).options).regex) }
    }
    #[inline]
    pub(crate) unsafe fn execute(&self, matched: *mut Match, text: *const u8, column: i32) -> bool {
        unsafe {
            crate::regex::reovim_vim_regexec_string(
                matched,
                text,
                column,
                false,
                (*(*self.messages).options).regex,
            )
        }
    }

    #[inline]
    pub(crate) unsafe fn string_width(&self, text: *const u8) -> i32 {
        unsafe {
            crate::statusline::string_width(text, &*(*(*self.messages).options).completion_status)
        }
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
        unsafe { crate::allocation::reovim_xmalloc(size, (*self.messages).allocation) }
    }
    #[inline]
    pub(crate) unsafe fn free(&self, allocation: *mut c_void) {
        unsafe { crate::allocation::reovim_xfree(allocation, (*self.messages).allocation) }
    }
    #[inline]
    pub(crate) unsafe fn save_string(&self, text: *const u8, length: usize) -> *mut u8 {
        unsafe { crate::allocation::reovim_xstrnsave(text, length, (*self.messages).allocation) }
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
        let buffer = expansion.cast::<u8>().add(h.expansion_buffer);
        *buffer = *short.as_ptr().offset(index as isize);
        *buffer.add(1) = 0;
        buffer
    } else if index < 11 {
        *h.history_names.add((index - 6) as usize)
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
        crate::allocation::reovim_xfree((*entry).string.cast(), (*h.messages).allocation);
        crate::allocation::reovim_xfree((*entry).additional, (*h.messages).allocation);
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
        debug_assert!((0..=i32::MAX as i64).contains(&*h.option_length));
        let new_length = *h.option_length as i32;
        let old_length = *h.length;
        if new_length == old_length {
            return;
        }
        for kind in 0..5 {
            let table = *h.history.add(kind);
            let output = if new_length > 0 {
                crate::allocation::reovim_xmalloc(
                    new_length as usize * size_of::<HistoryEntry>(),
                    (*h.messages).allocation,
                )
                .cast::<HistoryEntry>()
            } else {
                ptr::null_mut()
            };
            let newest = *h.indices.add(kind);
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
            if new_length > 0 {
                ptr::write_bytes(
                    output.add(copied as usize),
                    0,
                    (new_length - copied) as usize,
                );
            }
            *h.indices.add(kind) = copied - 1;
            crate::allocation::reovim_xfree(table.cast(), (*h.messages).allocation);
            *h.history.add(kind) = output;
        }
        *h.length = new_length;
    }
}
export!(reovim_init_history, () -> (), h, { initialize(h); });

unsafe fn contains(
    kind: i32,
    string: *const u8,
    move_to_front: i32,
    separator: i32,
    h: &InputHost,
) -> i32 {
    unsafe {
        let newest = *h.indices.add(kind as usize);
        if newest < 0 {
            return 0;
        }
        let table = *h.history.add(kind as usize);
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
                    if index >= *h.length {
                        index = 0;
                    }
                    *table.add(previous as usize) = *table.add(index as usize);
                    previous = index;
                }
                crate::allocation::reovim_xfree(saved.additional, (*h.messages).allocation);
                let number = h.numbers.add(kind as usize);
                *number += 1;
                *table.add(index as usize) = HistoryEntry {
                    number: *number,
                    string: saved.string,
                    length: saved.length,
                    timestamp: (h.time)(),
                    additional: ptr::null_mut(),
                };
                return 1;
            }
            index -= 1;
            if index < 0 {
                index = *h.length - 1;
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
            if (h.compare_folded)(name, *h.history_names.add(kind), length) == 0 {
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
    if *h.length == 0 || kind == -1 { return; }
    debug_assert_ne!(kind, -2);
    if *h.command_flags & 0x1000 != 0 && kind == 1 { return; }
    let index = h.indices.add(kind as usize);
    let number = h.numbers.add(kind as usize);
    let table = *h.history.add(kind as usize);
    if kind == 1 && in_mapping {
        if *h.mapping_tick == *h.last_mapping_tick && *index >= 0 {
            free_entry(table.add(*index as usize),h);
            *number -= 1;
            *index -= 1;
            if *index < 0 { *index = *h.length - 1; }
        }
        *h.last_mapping_tick = -1;
    }
    if contains(kind,string,1,separator,h) != 0 { return; }
    *index += 1;
    if *index == *h.length { *index = 0; }
    let entry = table.add(*index as usize);
    free_entry(entry,h);
    (*entry).string = crate::allocation::reovim_xstrnsave(string,length+2, (*h.messages).allocation);
    (*entry).timestamp = (h.time)();
    *(*entry).string.add(length+1) = separator as u8;
    (*entry).length = length;
    *number += 1;
    (*entry).number = *number;
    if kind == 1 && in_mapping { *h.last_mapping_tick = *h.mapping_tick; }
});

unsafe fn newest_number(kind: i32, h: &InputHost) -> i32 {
    unsafe {
        if *h.length == 0 || !(0..5).contains(&kind) {
            return -1;
        }
        let index = *h.indices.add(kind as usize);
        if index < 0 {
            return -1;
        }
        (*(*h.history.add(kind as usize)).add(index as usize)).number
    }
}
export!(reovim_get_history_idx, (kind:i32) -> i32, h, { newest_number(kind,h) });

unsafe fn calculate_index(kind: i32, number: i32, h: &InputHost) -> i32 {
    unsafe {
        if *h.length == 0 || !(0..5).contains(&kind) || number == 0 {
            return -1;
        }
        let mut index = *h.indices.add(kind as usize);
        if index < 0 {
            return -1;
        }
        let table = *h.history.add(kind as usize);
        if number > 0 {
            let mut wrapped = false;
            while (*table.add(index as usize)).number > number {
                index -= 1;
                if index < 0 {
                    if wrapped {
                        break;
                    }
                    index += *h.length;
                    wrapped = true;
                }
            }
            if index >= 0
                && (*table.add(index as usize)).number == number
                && !(*table.add(index as usize)).string.is_null()
            {
                return index;
            }
        } else if -(number as i64) <= *h.length as i64 {
            index += number + 1;
            if index < 0 {
                index += *h.length;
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
    if *h.length == 0 || !(0..5).contains(&kind) { return 0; }
    let table = *h.history.add(kind as usize);
    for index in 0..*h.length { free_entry(table.add(index as usize),h); }
    *h.indices.add(kind as usize) = -1;
    *h.numbers.add(kind as usize) = 0;
    1
});

export!(reovim_del_history_entry, (kind:i32,pattern:*mut u8) -> i32, h, {
    if *h.length == 0 || !(0..5).contains(&kind) || *pattern == 0 || *h.indices.add(kind as usize) < 0 { return 0; }
    let original = *h.indices.add(kind as usize);
    let mut matched:Match = core::mem::zeroed();
    matched.prog = crate::regex::reovim_vim_regcomp(pattern,3, (*(*h.messages).options).regex);
    if matched.prog.is_null() { return 0; }
    let table = *h.history.add(kind as usize);
    let mut found = false;
    let mut index = original;
    let mut last = original;
    loop {
        let entry = table.add(index as usize);
        if (*entry).string.is_null() { break; }
        if crate::regex::reovim_vim_regexec_string(&mut matched,(*entry).string,0, false, (*(*h.messages).options).regex) {
            found = true;
            free_entry(entry,h);
        } else {
            if index != last {
                *table.add(last as usize) = *entry;
                clear_entry(entry);
            }
            last -= 1;
            if last < 0 { last += *h.length; }
        }
        index -= 1;
        if index < 0 { index += *h.length; }
        if index == original { break; }
    }
    if (*table.add(original as usize)).string.is_null() { *h.indices.add(kind as usize) = -1; }
    (h.free_regex)(matched.prog);
    i32::from(found)
});

export!(reovim_del_history_idx, (kind:i32,number:i32) -> i32, h, {
    let mut index = calculate_index(kind,number,h);
    if index < 0 { return 0; }
    let newest = *h.indices.add(kind as usize);
    let table = *h.history.add(kind as usize);
    free_entry(table.add(index as usize),h);
    if kind == 1 && *h.mapping_tick == *h.last_mapping_tick && index == newest { *h.last_mapping_tick = -1; }
    while index != newest {
        let next = (index+1) % *h.length;
        *table.add(index as usize) = *table.add(next as usize);
        index = next;
    }
    clear_entry(table.add(newest as usize));
    index -= 1;
    if index < 0 { index += *h.length; }
    *h.indices.add(kind as usize) = index;
    1
});

export!(reovim_hist_iter, (iterator:*const c_void,kind:u8,zero:bool,output:*mut HistoryEntry) -> *const c_void, h, {
    clear_entry(output);
    let newest = *h.indices.add(kind as usize);
    if newest == -1 { return ptr::null(); }
    let table = *h.history.add(kind as usize);
    let last = table.add(newest as usize);
    let end = table.add((*h.length-1) as usize);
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
    *index = h.indices.add(kind as usize);
    *number = h.numbers.add(kind as usize);
    *h.history.add(kind as usize)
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
        if index < 0 { crate::allocation::reovim_xstrnsave(c"".as_ptr().cast(),0, (*h.messages).allocation) } else {
            let entry = (*h.history.add(kind as usize)).add(index as usize);
            crate::allocation::reovim_xstrnsave((*entry).string,(*entry).length, (*h.messages).allocation)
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
    let text = *argument.cast::<u8>().add(h.ex_argument).cast::<*mut u8>();
    let mut end = text;
    h.set_message_kind(c"list_cmd".as_ptr().cast());
    if *h.length == 0 {
        h.message(h.zero_history_message,0);
        return;
    }
    if !(*text).is_ascii_digit() && *text != b'-' && *text != b',' {
        while (*end).is_ascii_alphabetic() || b":=@>/?".contains(&*end) {
            end = end.add(1);
        }
        let length = end.offset_from(text) as usize;
        kind_first = history_kind(text,length,false,h);
        if kind_first == -1 {
            if (h.compare_folded)(text,c"all".as_ptr().cast(),length) == 0 {
                kind_first = 0;
                kind_last = 4;
            } else {
                h.argument_error(h.trailing_error,text);
                return;
            }
        } else { kind_last = kind_first; }
    }
    if h.list_range(&mut end,&mut number_first,&mut number_last) == 0 || *end != 0 {
        if *end != 0 { h.argument_error(h.trailing_error,end); }
        else { h.argument_error(h.large_value_error,text); }
        return;
    }
    while !*h.interrupted && kind_first <= kind_last {
        h.history_title(*h.history_names.add(kind_first as usize));
        let newest = *h.indices.add(kind_first as usize);
        let table = *h.history.add(kind_first as usize);
        let mut first = number_first;
        let mut last = number_last;
        if first < 0 {
            first = if -(first as i64) > *h.length as i64 { 0 } else {
                (*table.add(((*h.length+first+newest+1)%*h.length) as usize)).number
            };
        }
        if last < 0 {
            last = if -(last as i64) > *h.length as i64 { 0 } else {
                (*table.add(((*h.length+last+newest+1)%*h.length) as usize)).number
            };
        }
        if newest >= 0 && first <= last {
            let mut index = newest+1;
            while !*h.interrupted {
                if index == *h.length { index = 0; }
                let entry = table.add(index as usize);
                if !(*entry).string.is_null() && (*entry).number >= first && (*entry).number <= last
                    && !h.filtered((*entry).string) {
                    h.put_character(10);
                    let prefix = (h.history_row)(if index == newest { 62 } else { 32 },(*entry).number);
                    let output = h.io_buffer.add(prefix as usize);
                    if crate::statusline::string_width((*entry).string, &*(*(*h.messages).options).completion_status) > *h.columns - 10 {
                        crate::message::reovim_trunc_string((*entry).string,output,*h.columns-10,h.io_capacity as i32-prefix, h.messages);
                    } else {
                        crate::text::entry_xstrlcpy(output,(*entry).string,h.io_capacity-prefix as usize);
                    }
                    h.output_translated(h.io_buffer,0,false);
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

export!(reovim_history_length, () -> i32, h, { *h.length });
export!(reovim_history_table, (kind:i32) -> *mut HistoryEntry, h, { *h.history.offset(kind as isize) });
export!(reovim_history_set_table, (kind:i32,entry:*mut HistoryEntry) -> (), h, { *h.history.offset(kind as isize)=entry; });
export!(reovim_history_index_pointer, (kind:i32) -> *mut i32, h, { h.indices.offset(kind as isize) });
export!(reovim_history_number_pointer, (kind:i32) -> *mut i32, h, { h.numbers.offset(kind as isize) });

pub mod edit;

pub mod prompt;

pub(crate) unsafe fn clr_history(kind: i32) -> i32 {
    unsafe { reovim_clr_history(kind, crate::host_tables::input()) }
}

pub(crate) unsafe fn hist_get_array(
    kind: u8,
    index: *mut *mut i32,
    number: *mut *mut i32,
) -> *mut HistoryEntry {
    unsafe { reovim_hist_get_array(kind, index, number, crate::host_tables::input()) }
}

pub(crate) unsafe fn init_history() {
    unsafe { reovim_init_history(crate::host_tables::input()) }
}
