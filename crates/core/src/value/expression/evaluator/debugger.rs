//! Script debugger state and backtrace control retain Native message ordering.
use super::*;
use crate::garray::GArray;
use userfunc::ExCommand;
mod retired;
#[repr(C)]
pub struct Entry {
    number: i32,
    kind: i32,
    name: *mut u8,
    program: *mut u8,
    line: i32,
    force: i32,
    value: *mut Value,
    level: i32,
}
#[repr(C)]
pub struct Host {
    evaluator: *const EvaluatorHost,
    backtrace: *mut i32,
    break_level: *mut i32,
    nesting: *const i32,
    interrupted: *mut bool,
    greedy: *mut bool,
    skipped: *mut bool,
    skipped_name: *mut *mut u8,
    breakpoint_name: *mut *mut u8,
    breakpoint_line: *mut i32,
    breakpoints: *const GArray,
    has_expression: *mut bool,
    messages_off: *mut i32,
    stack_name: unsafe extern "C" fn() -> *mut u8,
    source_line: unsafe extern "C" fn() -> i32,
    message: unsafe extern "C" fn(i32, i32, *const u8, *const u8),
    execute: unsafe extern "C" fn(*const u8) -> i32,
    loop_host: *const LoopHost,
    snr: [u8; 3],
    profiles: *mut GArray,
    old_value: *mut *mut u8,
    new_value: *mut *mut u8,
    matches: unsafe extern "C" fn(*mut *mut u8, bool, *const u8, i32) -> bool,
    text: *const super::super::text::TextHost,
    commands: [i32; 3],
    last_number: *mut i32,
    tick: *mut i32,
    file_name: unsafe extern "C" fn() -> *mut u8,
    cursor_line: unsafe extern "C" fn() -> i32,
    expand: unsafe extern "C" fn(*mut u8) -> *mut u8,
    fix_name: unsafe extern "C" fn(*const u8) -> *mut u8,
    pattern: unsafe extern "C" fn(*const u8) -> *mut u8,
    compile: unsafe extern "C" fn(*const u8, i32) -> *mut u8,
    free_program: unsafe extern "C" fn(*mut u8),
    regex_flags: i32,
    home: unsafe extern "C" fn(*const u8),
    name_buffer: *const u8,
    list_message: unsafe extern "C" fn(bool, i32, *const u8, *const u8, i32),
}
unsafe fn values(h: &Host) -> &ValueHost {
    unsafe { &*(*(*h.evaluator).expression).value }
}
unsafe extern "C" {
    fn atoi(text: *const u8) -> i32;
}
unsafe fn separator(mut text: *mut u8) -> *mut u8 {
    unsafe {
        while *text != 0 {
            if *text == b'.' && *text.add(1) == b'.' {
                return text;
            }
            text = text.add(1);
        }
        ptr::null_mut()
    }
}
/// # Safety
/// Text is NULL or NUL-terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debug_max_backtrace(text: *mut u8) -> i32 {
    unsafe {
        if text.is_null() {
            return 0;
        }
        let mut count: i32 = 0;
        let mut tail = text;
        loop {
            let next = separator(tail);
            if next.is_null() {
                return count;
            }
            count = count.wrapping_add(1);
            tail = next.add(2);
        }
    }
}
/// # Safety
/// Backtrace pointers and stack-name ownership follow the Native debugger contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debug_check_backtrace(host: *const Host) {
    unsafe {
        let h = &*host;
        if *h.backtrace < 0 {
            *h.backtrace = 0;
            (h.message)(0, 0, ptr::null(), ptr::null());
        } else {
            let name = (h.stack_name)();
            let maximum = reovim_debug_max_backtrace(name);
            if *h.backtrace > maximum {
                *h.backtrace = maximum;
                (h.message)(1, maximum, ptr::null(), ptr::null());
            }
            (values(h).free)(name.cast());
        }
    }
}
/// # Safety
/// Argument and debugger state are live Native storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debug_set_backtrace(host: *const Host, arg: *const u8) {
    unsafe {
        let h = &*host;
        let level = atoi(arg);
        *h.backtrace = if *arg == b'+' || level < 0 {
            (*h.backtrace).wrapping_add(level)
        } else {
            level
        };
        reovim_debug_check_backtrace(host);
    }
}
/// # Safety
/// Stack-name allocation is mutable and freed after frame formatting.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debug_show_backtrace(host: *const Host, command: *const u8) {
    unsafe {
        let h = &*host;
        let name = (h.stack_name)();
        let maximum = reovim_debug_max_backtrace(name);
        if !name.is_null() {
            let mut index: i32 = 0;
            let mut current = name;
            loop {
                if *h.interrupted {
                    break;
                }
                let next = separator(current);
                if !next.is_null() {
                    *next = 0;
                }
                (h.message)(
                    if index == maximum.wrapping_sub(*h.backtrace) {
                        2
                    } else {
                        3
                    },
                    maximum.wrapping_sub(index),
                    current,
                    ptr::null(),
                );
                index = index.wrapping_add(1);
                if next.is_null() {
                    break;
                }
                *next = b'.';
                current = next.add(2);
            }
            (values(h).free)(name.cast());
        }
        let line = (h.source_line)();
        (h.message)(if line != 0 { 4 } else { 5 }, line, command, ptr::null());
    }
}
/// # Safety
/// Ex command storage and execution retain the Native nesting state.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debug_command(host: *const Host, command: *mut ExCommand) {
    unsafe {
        let h = &*host;
        let saved = *h.break_level;
        *h.break_level = 9999;
        (h.execute)((*command).arg);
        *h.break_level = saved;
    }
}
/// # Safety
/// Ex address fields match Native exarg_T.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debug_greedy(host: *const Host, command: *const ExCommand) {
    unsafe {
        *(*host).greedy = (*command).address_count == 0 || (*command).lastline != 0;
    }
}
/// # Safety
/// The breakpoint array contains live Native entries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debug_update_expression(host: *const Host) {
    unsafe {
        let h = &*host;
        *h.has_expression = false;
        for index in 0..(*h.breakpoints).len {
            if (*(*h.breakpoints).data.cast::<Entry>().add(index as usize)).kind == 3 {
                *h.has_expression = true;
                break;
            }
        }
    }
}
/// # Safety
/// Expression evaluation can reenter, and Native message suppression is restored after return.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debug_eval(host: *const Host, entry: *const Entry) -> *mut Value {
    unsafe {
        let h = &*host;
        *h.messages_off = (*h.messages_off).wrapping_add(1);
        let result =
            parser::reovim_eval_expr_ext(h.evaluator, (*entry).name, ptr::null_mut(), false);
        *h.messages_off = (*h.messages_off).wrapping_sub(1);
        result
    }
}
/// # Safety
/// Breakpoint name remains borrowed until the Native command consumes it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debug_breakpoint(host: *const Host, name: *mut u8, line: i32) {
    unsafe {
        *(*host).breakpoint_name = name;
        *(*host).breakpoint_line = line;
    }
}
/// # Safety
/// Ex command fields and breakpoint state match Native storage, including reentrant debug entry.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debug_check_breakpoint(host: *const Host, command: *mut ExCommand) {
    unsafe {
        let h = &*host;
        *h.skipped = false;
        let name = *h.breakpoint_name;
        if !name.is_null() {
            if (*command).skip == 0 {
                let snr = *name == h.snr[0] && *name.add(1) == h.snr[1] && *name.add(2) == h.snr[2];
                (h.message)(
                    6,
                    *h.breakpoint_line,
                    if snr {
                        c"<SNR>".as_ptr().cast()
                    } else {
                        c"".as_ptr().cast()
                    },
                    name.add(if snr { 3 } else { 0 }),
                );
                *h.breakpoint_name = ptr::null_mut();
                reovim_debug_loop(h.loop_host, (*command).command);
            } else {
                *h.skipped = true;
                *h.skipped_name = name;
                *h.breakpoint_name = ptr::null_mut();
            }
        } else if *h.nesting <= *h.break_level {
            if (*command).skip == 0 {
                reovim_debug_loop(h.loop_host, (*command).command);
            } else {
                *h.skipped = true;
                *h.skipped_name = ptr::null_mut();
            }
        }
    }
}
/// # Safety
/// The caller supplies a skipped Native command; interrupt state is restored in original order.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debug_check_skipped(
    host: *const Host,
    command: *mut ExCommand,
) -> bool {
    unsafe {
        let h = &*host;
        if !*h.skipped {
            return false;
        }
        let interrupted = *h.interrupted;
        *h.interrupted = false;
        *h.breakpoint_name = *h.skipped_name;
        (*command).skip = 0;
        reovim_debug_check_breakpoint(host, command);
        (*command).skip = 1;
        *h.interrupted |= interrupted;
        true
    }
}
unsafe fn replace_value_text(h: &Host, slot: *mut *mut u8, value: *mut Value) {
    unsafe {
        (values(h).free)((*slot).cast());
        *slot = parser::reovim_typval_tostring(h.evaluator, value, true);
    }
}
/// # Safety
/// Native breakpoint records, pattern engines and expression values retain original ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debug_find(
    host: *const Host,
    file: bool,
    filename: *mut u8,
    after: i32,
    array: *mut GArray,
    force: *mut bool,
) -> i32 {
    unsafe {
        let h = &*host;
        if (*array).len == 0 {
            return 0;
        }
        let mut line = 0;
        let mut name = filename;
        if !file && *filename == h.snr[0] {
            let len = crate::garray::string_len(filename);
            name = (values(h).malloc)(len + 3).cast();
            ptr::copy_nonoverlapping(c"<SNR>".as_ptr().cast::<u8>(), name, 5);
            ptr::copy_nonoverlapping(filename.add(3), name.add(5), len - 2);
        }
        let mut index: i32 = 0;
        while index < (*array).len {
            let entry = (*array).data.cast::<Entry>().add(index as usize);
            if ((*entry).kind == 2) == file
                && (*entry).kind != 3
                && (array == h.profiles
                    || ((*entry).line > after && (line == 0 || (*entry).line < line)))
            {
                let interrupted = *h.interrupted;
                *h.interrupted = false;
                if (h.matches)(ptr::addr_of_mut!((*entry).program), false, name, 0) {
                    line = (*entry).line;
                    if !force.is_null() {
                        *force = (*entry).force != 0;
                    }
                }
                *h.interrupted |= interrupted;
            } else if (*entry).kind == 3 {
                let mut changed = false;
                let current = reovim_debug_eval(host, entry);
                if !current.is_null() {
                    if (*entry).value.is_null() {
                        replace_value_text(h, h.old_value, ptr::null_mut());
                        (*entry).value = current;
                        replace_value_text(h, h.new_value, (*entry).value);
                        changed = true;
                    } else {
                        if reovim_typval_compare(h.evaluator, current, (*entry).value, 9, false)
                            == 1
                            && (*current).data.number == 0
                        {
                            changed = true;
                            replace_value_text(h, h.old_value, (*entry).value);
                            // Comparison consumes current's payload; evaluate again for the saved value.
                            let replacement = reovim_debug_eval(host, entry);
                            replace_value_text(h, h.new_value, replacement);
                            crate::value::reovim_tv_free(values(h), (*entry).value);
                            (*entry).value = replacement;
                        }
                        crate::value::reovim_tv_free(values(h), current);
                    }
                } else if !(*entry).value.is_null() {
                    replace_value_text(h, h.old_value, (*entry).value);
                    replace_value_text(h, h.new_value, ptr::null_mut());
                    crate::value::reovim_tv_free(values(h), (*entry).value);
                    (*entry).value = ptr::null_mut();
                    changed = true;
                }
                if changed {
                    line = if after > 0 { after } else { 1 };
                    break;
                }
            }
            index = index.wrapping_add(1);
        }
        if name != filename {
            (values(h).free)(name.cast());
        }
        line
    }
}
/// # Safety
/// Function/file name and Native breakpoint array are live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debug_find_breakpoint(
    host: *const Host,
    file: bool,
    filename: *mut u8,
    after: i32,
) -> i32 {
    unsafe {
        reovim_debug_find(
            host,
            file,
            filename,
            after,
            (*host).breakpoints.cast_mut(),
            ptr::null_mut(),
        )
    }
}
/// # Safety
/// Function/file name and Native profiling array are live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debug_has_profiling(
    host: *const Host,
    file: bool,
    filename: *mut u8,
    force: *mut bool,
) -> bool {
    unsafe { reovim_debug_find(host, file, filename, 0, (*host).profiles, force) != 0 }
}
unsafe fn duplicate(h: &Host, text: *const u8) -> *mut u8 {
    unsafe {
        let len = crate::garray::string_len(text) + 1;
        let copy = (values(h).malloc)(len).cast();
        ptr::copy_nonoverlapping(text, copy, len);
        copy
    }
}
unsafe fn contains_call(mut text: *const u8) -> bool {
    unsafe {
        while *text != 0 {
            if *text == b'(' && *text.add(1) == b')' {
                return true;
            }
            text = text.add(1);
        }
        false
    }
}
unsafe fn begins(text: *const u8, prefix: &[u8]) -> bool {
    unsafe {
        for (index, byte) in prefix.iter().enumerate() {
            if *text.add(index) != *byte {
                return false;
            }
        }
        true
    }
}
/// # Safety
/// Grow-array storage and filename services preserve Native scratch and allocation ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debug_parse(
    host: *const Host,
    arg: *mut u8,
    array: *mut GArray,
) -> i32 {
    unsafe {
        let h = &*host;
        let mut text = arg;
        let mut here = false;
        crate::garray::reovim_ga_grow(values(h).array, array, 1);
        let entry = (*array).data.cast::<Entry>().add((*array).len as usize);
        if begins(text, b"func") {
            (*entry).kind = 1;
        } else if begins(text, b"file") {
            (*entry).kind = 2;
        } else if array != h.profiles && begins(text, b"here") {
            if (h.file_name)().is_null() {
                (h.message)(8, 0, ptr::null(), ptr::null());
                return 0;
            }
            (*entry).kind = 2;
            here = true;
        } else if array != h.profiles && begins(text, b"expr") {
            (*entry).kind = 3;
        } else {
            (h.message)(7, 0, text, ptr::null());
            return 0;
        }
        text = crate::text::reovim_text_skipwhite(text.add(4));
        if here {
            (*entry).line = (h.cursor_line)();
        } else if array != h.profiles && (*text).is_ascii_digit() {
            (*entry).line = super::super::text::reovim_getdigits_int32(h.text, &mut text, true, 0);
            text = crate::text::reovim_text_skipwhite(text);
        } else {
            (*entry).line = 0;
        }
        if (!here && *text == 0)
            || (here && *text != 0)
            || ((*entry).kind == 1 && contains_call(text))
        {
            (h.message)(7, 0, arg, ptr::null());
            return 0;
        }
        if (*entry).kind == 1 {
            (*entry).name = duplicate(
                h,
                if begins(text, b"g:") {
                    text.add(2)
                } else {
                    text
                },
            );
        } else if here {
            (*entry).name = duplicate(h, (h.file_name)());
        } else if (*entry).kind == 3 {
            (*entry).name = duplicate(h, text);
            (*entry).value = reovim_debug_eval(host, entry);
        } else {
            let first = (h.expand)(text);
            if first.is_null() {
                return 0;
            }
            text = (h.expand)(first);
            (values(h).free)(first.cast());
            if text.is_null() {
                return 0;
            }
            if *text != b'*' {
                (*entry).name = (h.fix_name)(text);
                (values(h).free)(text.cast());
            } else {
                (*entry).name = text;
            }
        }
        i32::from(!(*entry).name.is_null())
    }
}
/// # Safety
/// Ex command and Native debug arrays retain ownership through registration callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debug_add(host: *const Host, command: *mut ExCommand) {
    unsafe {
        let h = &*host;
        let array = if (*command).index == h.commands[0] {
            h.profiles
        } else {
            h.breakpoints.cast_mut()
        };
        if reovim_debug_parse(host, (*command).arg, array) != 1 {
            return;
        }
        let entry = (*array).data.cast::<Entry>().add((*array).len as usize);
        (*entry).force = (*command).force;
        if (*entry).kind != 3 {
            let pattern = (h.pattern)((*entry).name);
            if !pattern.is_null() {
                (*entry).program = (h.compile)(pattern, h.regex_flags);
                (values(h).free)(pattern.cast());
            }
            if pattern.is_null() || (*entry).program.is_null() {
                (values(h).free)((*entry).name.cast());
            } else {
                if (*entry).line == 0 {
                    (*entry).line = 1;
                }
                if (*command).index != h.commands[0] {
                    *h.last_number = (*h.last_number).wrapping_add(1);
                    (*entry).number = *h.last_number;
                    *h.tick = (*h.tick).wrapping_add(1);
                }
                (*array).len = (*array).len.wrapping_add(1);
            }
        } else {
            (*array).len = (*array).len.wrapping_add(1);
            *h.last_number = (*h.last_number).wrapping_add(1);
            (*entry).number = *h.last_number;
            *h.tick = (*h.tick).wrapping_add(1);
            if array == h.breakpoints.cast_mut() {
                *h.has_expression = true;
            }
        }
    }
}
/// # Safety
/// Native breakpoint allocations and regex programs are released once per removed entry.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debug_delete(host: *const Host, command: *mut ExCommand) {
    unsafe {
        let h = &*host;
        let array = if (*command).index == h.commands[1] {
            h.profiles
        } else {
            h.breakpoints.cast_mut()
        };
        let mut remove: i32 = -1;
        let mut all = false;
        let mut best = 0;
        let arg = (*command).arg;
        if (*arg).is_ascii_digit() {
            let number = atoi(arg);
            for index in 0..(*array).len {
                if (*(*array).data.cast::<Entry>().add(index as usize)).number == number {
                    remove = index;
                    break;
                }
            }
        } else if *arg == b'*' {
            remove = 0;
            all = true;
        } else {
            if reovim_debug_parse(host, arg, array) == 0 {
                return;
            }
            let wanted = (*array).data.cast::<Entry>().add((*array).len as usize);
            for index in 0..(*array).len {
                let item = (*array).data.cast::<Entry>().add(index as usize);
                if (*wanted).kind == (*item).kind
                    && std::ffi::CStr::from_ptr((*wanted).name.cast())
                        == std::ffi::CStr::from_ptr((*item).name.cast())
                    && ((*wanted).line == (*item).line
                        || ((*wanted).line == 0 && (best == 0 || (*item).line < best)))
                {
                    remove = index;
                    best = (*item).line;
                }
            }
            (values(h).free)((*wanted).name.cast());
        }
        if remove < 0 {
            (h.message)(9, 0, arg, ptr::null());
            return;
        }
        while (*array).len != 0 {
            let entry = (*array).data.cast::<Entry>().add(remove as usize);
            (values(h).free)((*entry).name.cast());
            if (*entry).kind == 3 && !(*entry).value.is_null() {
                crate::value::reovim_tv_free(values(h), (*entry).value);
            }
            (h.free_program)((*entry).program);
            (*array).len -= 1;
            if remove < (*array).len {
                ptr::copy(entry.add(1), entry, ((*array).len - remove) as usize);
            }
            if (*command).index == h.commands[2] {
                *h.tick = (*h.tick).wrapping_add(1);
            }
            if !all {
                break;
            }
        }
        if (*array).len == 0 {
            crate::garray::reovim_ga_clear(values(h).array, array);
        }
        if array == h.breakpoints.cast_mut() {
            reovim_debug_update_expression(host);
        }
    }
}
/// # Safety
/// Breakpoint names and shared filename buffer remain valid through message callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debug_list(host: *const Host) {
    unsafe {
        let h = &*host;
        let array = h.breakpoints;
        if (*array).len == 0 {
            (h.message)(10, 0, ptr::null(), ptr::null());
            return;
        }
        let mut index = 0;
        while index < (*array).len {
            let entry = (*array).data.cast::<Entry>().add(index as usize);
            if (*entry).kind == 2 {
                (h.home)((*entry).name);
            }
            let expression = (*entry).kind == 3;
            (h.list_message)(
                expression,
                (*entry).number,
                if (*entry).kind == 1 {
                    c"func".as_ptr().cast()
                } else {
                    c"file".as_ptr().cast()
                },
                if expression || (*entry).kind == 1 {
                    (*entry).name
                } else {
                    h.name_buffer
                },
                (*entry).line,
            );
            index += 1;
        }
    }
}
#[repr(C)]
pub struct LoopHost {
    debugger: *const Host,
    input: *const crate::input::buffer::BufferHost,
    integers: [*mut i32; 12],
    booleans: [*mut bool; 6],
    last_command: *mut i32,
    prompt: unsafe extern "C" fn() -> *mut u8,
    start_message: unsafe extern "C" fn(),
    execute_line: unsafe extern "C" fn(*const u8, i32) -> i32,
    redraw: unsafe extern "C" fn(i32),
    constants: [i32; 3],
}
unsafe fn source_message(h: &Host, command: *const u8) {
    unsafe {
        let line = (h.source_line)();
        (h.message)(if line != 0 { 4 } else { 5 }, line, command, ptr::null());
    }
}
/// # Safety
/// State pointers, prompt ownership and typeahead storage obey the Native debugger loop.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debug_loop(host: *const LoopHost, command: *mut u8) {
    unsafe {
        let l = &*host;
        let h = &*l.debugger;
        let n = l.integers;
        let b = l.booleans;
        let saved_scroll = *n[0];
        let saved_state = *n[1];
        let saved_error = *n[2];
        let saved_silent_command = *b[0];
        let saved_silent_message = *n[3];
        let saved_silent_error = *n[4];
        let saved_redirection = *b[1];
        let mut typeahead =
            core::mem::MaybeUninit::<crate::input::buffer::SavedTypeahead>::uninit();
        let mut typeahead_saved = false;
        let mut saved_ignore = false;
        let mut line: *mut u8 = ptr::null_mut();
        *n[5] = (*n[5]).wrapping_add(1);
        *n[6] = (*n[6]).wrapping_add(1);
        *n[2] = 0;
        *b[0] = false;
        *n[3] = 0;
        *n[4] = 0;
        *b[1] = true;
        *n[1] = l.constants[0];
        *b[2] = true;
        if !*b[3] {
            (h.message)(13, 0, ptr::null(), ptr::null());
        }
        if !(*h.old_value).is_null() {
            (h.message)(14, 0, *h.old_value, ptr::null());
            (values(h).free)((*h.old_value).cast());
            *h.old_value = ptr::null_mut();
        }
        if !(*h.new_value).is_null() {
            (h.message)(15, 0, *h.new_value, ptr::null());
            (values(h).free)((*h.new_value).cast());
            *h.new_value = ptr::null_mut();
        }
        let name = (h.stack_name)();
        if !name.is_null() {
            (h.message)(16, 0, name, ptr::null());
        }
        (values(h).free)(name.cast());
        source_message(h, command);
        loop {
            *n[0] = 1;
            *b[4] = false;
            let busy = *n[7];
            *n[7] = 0;
            if !*h.greedy {
                crate::input::buffer::reovim_save_typeahead(typeahead.as_mut_ptr(), l.input);
                typeahead_saved = true;
                saved_ignore = *b[5];
                *b[5] = true;
            }
            let level = *h.break_level;
            *h.break_level = -1;
            (values(h).free)(line.cast());
            line = (l.prompt)();
            *h.break_level = level;
            if typeahead_saved {
                crate::input::buffer::reovim_restore_typeahead(typeahead.as_mut_ptr(), l.input);
                *b[5] = saved_ignore;
            }
            *n[7] = busy;
            *n[8] = *n[9];
            (l.start_message)();
            if !line.is_null() {
                let mut p = crate::text::reovim_text_skipwhite(line);
                if *p != 0 {
                    let (cmd, tail): (i32, &[u8]) = match *p {
                        b'c' => (1, b"ont"),
                        b'n' => (2, b"ext"),
                        b's' => (3, b"tep"),
                        b'f' if *p.add(1) == b'r' => (8, b"rame"),
                        b'f' => (4, b"inish"),
                        b'q' => (5, b"uit"),
                        b'i' => (6, b"nterrupt"),
                        b'b' if *p.add(1) == b't' => (7, b"t"),
                        b'b' => (7, b"acktrace"),
                        b'w' => (7, b"here"),
                        b'u' => (9, b"p"),
                        b'd' => (10, b"own"),
                        _ => (0, b""),
                    };
                    *l.last_command = cmd;
                    if cmd != 0 {
                        p = p.add(1);
                        let mut index = 0;
                        while *p != 0 && index < tail.len() && *p == tail[index] {
                            p = p.add(1);
                            index += 1;
                        }
                        if (*p).is_ascii_alphabetic() && cmd != 8 {
                            *l.last_command = 0;
                        }
                    }
                }
                if *l.last_command != 0 {
                    match *l.last_command {
                        1 => *h.break_level = -1,
                        2 => *h.break_level = *h.nesting,
                        3 => *h.break_level = 9999,
                        4 => *h.break_level = (*h.nesting).wrapping_sub(1),
                        5 => {
                            *h.interrupted = true;
                            *h.break_level = -1;
                        }
                        6 => {
                            *h.interrupted = true;
                            *h.break_level = 9999;
                            *l.last_command = 3;
                        }
                        7 => {
                            reovim_debug_show_backtrace(l.debugger, command);
                            continue;
                        }
                        8 => {
                            if *p == 0 {
                                reovim_debug_show_backtrace(l.debugger, command);
                            } else {
                                p = crate::text::reovim_text_skipwhite(p);
                                reovim_debug_set_backtrace(l.debugger, p);
                            }
                            continue;
                        }
                        9 => {
                            *h.backtrace = (*h.backtrace).wrapping_add(1);
                            reovim_debug_check_backtrace(l.debugger);
                            continue;
                        }
                        10 => {
                            *h.backtrace = (*h.backtrace).wrapping_sub(1);
                            reovim_debug_check_backtrace(l.debugger);
                            continue;
                        }
                        _ => {}
                    }
                    *h.backtrace = 0;
                    break;
                }
                let level = *h.break_level;
                *h.break_level = -1;
                (l.execute_line)(line, l.constants[2]);
                *h.break_level = level;
            }
            *n[10] = (*n[11]).wrapping_sub(1);
        }
        (values(h).free)(line.cast());
        *n[5] = (*n[5]).wrapping_sub(1);
        *n[6] = (*n[6]).wrapping_sub(1);
        (l.redraw)(l.constants[1]);
        *b[4] = false;
        *n[0] = saved_scroll;
        *n[10] = (*n[11]).wrapping_sub(1);
        *n[1] = saved_state;
        *b[2] = false;
        *n[2] = saved_error;
        *b[0] = saved_silent_command;
        *n[3] = saved_silent_message;
        *n[4] = saved_silent_error;
        *b[1] = saved_redirection;
        *b[3] = true;
    }
}

crate::foundations::layout!(
    reovim_final_layout_23,
    Host {
        evaluator,
        backtrace,
        break_level,
        nesting,
        interrupted,
        greedy,
        skipped,
        skipped_name,
        breakpoint_name,
        breakpoint_line,
        breakpoints,
        has_expression,
        messages_off,
        stack_name,
        source_line,
        message,
        execute,
        loop_host,
        snr,
        profiles,
        old_value,
        new_value,
        matches,
        text,
        commands,
        last_number,
        tick,
        file_name,
        cursor_line,
        expand,
        fix_name,
        pattern,
        compile,
        free_program,
        regex_flags,
        home,
        name_buffer,
        list_message
    }
);

crate::foundations::layout!(
    reovim_final_layout_26,
    LoopHost {
        debugger,
        input,
        integers,
        booleans,
        last_command,
        prompt,
        start_message,
        execute_line,
        redraw,
        constants
    }
);

crate::foundations::layout!(
    reovim_final_layout_56,
    Entry {
        number,
        kind,
        name,
        program,
        line,
        force,
        value,
        level
    }
);
