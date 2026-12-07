//! Script debugger state and backtrace control retain Native message ordering.
#![allow(dead_code)]
use super::*;
use crate::garray::GArray;
use userfunc::ExCommand;
pub mod retired;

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

// {K_SPECIAL, KS_EXTRA, KE_SNR}
const SNR: [u8; 3] = [128, 253, 82];
// {CMD_profile, CMD_profdel, CMD_breakdel}
const CMD_PROFILE: i32 = 332;
const CMD_PROFDEL: i32 = 333;
const CMD_BREAKDEL: i32 = 36;
// RE_MAGIC + RE_STRING
const REGEX_FLAGS: i32 = 3;
// MODE_NORMAL, UPD_NOT_VALID, DOCMD_VERBOSE | DOCMD_EXCRESET
const MODE_NORMAL: i32 = 1;
const UPD_NOT_VALID: i32 = 40;
const DOCMD_FLAGS: i32 = 17;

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
pub(crate) unsafe fn reovim_debug_check_backtrace() {
    unsafe {
        if reovim_base::editor_globals::debug_backtrace_level() < 0 {
            reovim_base::editor_globals::set_debug_backtrace_level(0);
            retired::reovim_debugger_native_message(0, 0, ptr::null(), ptr::null());
        } else {
            let name = retired::reovim_debugger_native_stack_name();
            let maximum = reovim_debug_max_backtrace(name);
            if reovim_base::editor_globals::debug_backtrace_level() > maximum {
                reovim_base::editor_globals::set_debug_backtrace_level(maximum);
                retired::reovim_debugger_native_message(1, maximum, ptr::null(), ptr::null());
            }
            crate::allocation::xfree(name.cast());
        }
    }
}

/// Pure Safe Rust debugger backtrace level update (`+N` or negative adjusts relative to `current`).
#[inline]
pub fn next_backtrace_level(current: i32, arg: &[u8]) -> i32 {
    let level = super::features::parse_c_atoi_bytes(arg);
    if arg.first() == Some(&b'+') || level < 0 {
        current.wrapping_add(level)
    } else {
        level
    }
}

/// # Safety
/// Argument and debugger state are live Native storage.
pub(crate) unsafe fn reovim_debug_set_backtrace(arg: *const u8) {
    // SAFETY: `arg` is a valid NUL-terminated debugger argument and backtrace state is live.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
        reovim_base::editor_globals::set_debug_backtrace_level(next_backtrace_level(
            reovim_base::editor_globals::debug_backtrace_level(),
            bytes,
        ));
        reovim_debug_check_backtrace();
    }
}

/// # Safety
/// Stack-name allocation is mutable and freed after frame formatting.
pub(crate) unsafe fn reovim_debug_show_backtrace(command: *const u8) {
    unsafe {
        let name = retired::reovim_debugger_native_stack_name();
        let maximum = reovim_debug_max_backtrace(name);
        if !name.is_null() {
            let mut index: i32 = 0;
            let mut current = name;
            loop {
                if *retired::got_int() {
                    break;
                }
                let next = separator(current);
                if !next.is_null() {
                    *next = 0;
                }
                retired::reovim_debugger_native_message(
                    if index
                        == maximum
                            .wrapping_sub(reovim_base::editor_globals::debug_backtrace_level())
                    {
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
            crate::allocation::xfree(name.cast());
        }
        let line = retired::reovim_debugger_native_source_line();
        retired::reovim_debugger_native_message(
            if line != 0 { 4 } else { 5 },
            line,
            command,
            ptr::null(),
        );
    }
}

/// # Safety
/// Ex command storage and execution retain the Native nesting state.
pub(crate) unsafe fn reovim_debug_command(command: *mut ExCommand) {
    unsafe {
        let saved = reovim_base::editor_globals::debug_break_level();
        reovim_base::editor_globals::set_debug_break_level(9999);
        retired::do_cmdline_cmd((*command).arg.cast());
        reovim_base::editor_globals::set_debug_break_level(saved);
    }
}

/// # Safety
/// Ex address fields match Native exarg_T.
pub(crate) unsafe fn reovim_debug_greedy(command: *const ExCommand) {
    unsafe {
        retired::debug_greedy_set((*command).address_count == 0 || (*command).lastline != 0);
    }
}

/// # Safety
/// The breakpoint array contains live Native entries.
pub(crate) unsafe fn reovim_debug_update_expression() {
    unsafe {
        retired::has_expr_breakpoint_set(false);
        let breakpoints = retired::dbg_breakp.get().cast_const();
        for index in 0..(*breakpoints).len {
            if (*(*breakpoints).data.cast::<Entry>().add(index as usize)).kind == 3 {
                retired::has_expr_breakpoint_set(true);
                break;
            }
        }
    }
}

/// # Safety
/// Expression evaluation can reenter, and Native message suppression is restored after return.
pub(crate) unsafe fn reovim_debug_eval(entry: *const Entry) -> *mut Value {
    unsafe {
        reovim_base::editor_globals::add_emsg_off(1);
        let result = parser::reovim_eval_expr_ext((*entry).name, ptr::null_mut(), false);
        reovim_base::editor_globals::add_emsg_off(-1);
        result
    }
}

/// # Safety
/// Breakpoint name remains borrowed until the Native command consumes it.
pub(crate) unsafe fn reovim_debug_breakpoint(name: *mut u8, line: i32) {
    retired::debug_breakpoint_name_set(name);
    retired::debug_breakpoint_lnum_set(line);
}

/// # Safety
/// Ex command fields and breakpoint state match Native storage, including reentrant debug entry.
pub(crate) unsafe fn reovim_debug_check_breakpoint(command: *mut ExCommand) {
    unsafe {
        retired::debug_skipped_set(false);
        let name = retired::debug_breakpoint_name_get();
        if !name.is_null() {
            if (*command).skip == 0 {
                let snr = *name == SNR[0] && *name.add(1) == SNR[1] && *name.add(2) == SNR[2];
                retired::reovim_debugger_native_message(
                    6,
                    retired::debug_breakpoint_lnum_get(),
                    if snr {
                        c"<SNR>".as_ptr().cast()
                    } else {
                        c"".as_ptr().cast()
                    },
                    name.add(if snr { 3 } else { 0 }),
                );
                retired::debug_breakpoint_name_set(ptr::null_mut());
                reovim_debug_loop((*command).command);
            } else {
                retired::debug_skipped_set(true);
                retired::debug_skipped_name_set(name);
                retired::debug_breakpoint_name_set(ptr::null_mut());
            }
        } else if (reovim_base::editor_globals::ex_nesting_level())
            <= reovim_base::editor_globals::debug_break_level()
        {
            if (*command).skip == 0 {
                reovim_debug_loop((*command).command);
            } else {
                retired::debug_skipped_set(true);
                retired::debug_skipped_name_set(ptr::null_mut());
            }
        }
    }
}

/// # Safety
/// The caller supplies a skipped Native command; interrupt state is restored in original order.
pub(crate) unsafe fn reovim_debug_check_skipped(command: *mut ExCommand) -> bool {
    unsafe {
        if !retired::debug_skipped_get() {
            return false;
        }
        let interrupted = *retired::got_int();
        (*retired::got_int()) = false;
        retired::debug_breakpoint_name_set(retired::debug_skipped_name_get());
        (*command).skip = 0;
        reovim_debug_check_breakpoint(command);
        (*command).skip = 1;
        (*retired::got_int()) |= interrupted;
        true
    }
}

unsafe fn replace_value_text(slot: *mut *mut u8, value: *mut Value) {
    unsafe {
        crate::allocation::xfree((*slot).cast());
        *slot = parser::reovim_typval_tostring(value, true);
    }
}

/// # Safety
/// Native breakpoint records, pattern engines and expression values retain original ownership.
pub(crate) unsafe fn reovim_debug_find(
    file: bool,
    filename: *mut u8,
    after: i32,
    array: *mut GArray,
    force: *mut bool,
) -> i32 {
    unsafe {
        if (*array).len == 0 {
            return 0;
        }
        let mut line = 0;
        let mut name = filename;
        if !file && *filename == SNR[0] {
            let len = crate::garray::string_len(filename);
            name = crate::allocation::xmalloc(len + 3).cast();
            ptr::copy_nonoverlapping(c"<SNR>".as_ptr().cast::<u8>(), name, 5);
            ptr::copy_nonoverlapping(filename.add(3), name.add(5), len - 2);
        }
        let mut index: i32 = 0;
        while index < (*array).len {
            let entry = (*array).data.cast::<Entry>().add(index as usize);
            if ((*entry).kind == 2) == file
                && (*entry).kind != 3
                && (array == retired::prof_ga_ptr()
                    || ((*entry).line > after && (line == 0 || (*entry).line < line)))
            {
                let interrupted = *retired::got_int();
                (*retired::got_int()) = false;
                if retired::vim_regexec_prog(
                    ptr::addr_of_mut!((*entry).program).cast(),
                    false,
                    name,
                    0,
                ) {
                    line = (*entry).line;
                    if !force.is_null() {
                        *force = (*entry).force != 0;
                    }
                }
                (*retired::got_int()) |= interrupted;
            } else if (*entry).kind == 3 {
                let mut changed = false;
                let current = reovim_debug_eval(entry);
                if !current.is_null() {
                    if (*entry).value.is_null() {
                        replace_value_text(retired::debug_oldval_ptr(), ptr::null_mut());
                        (*entry).value = current;
                        replace_value_text(retired::debug_newval_ptr(), (*entry).value);
                        changed = true;
                    } else {
                        if reovim_typval_compare(current, (*entry).value, 9, false) == 1
                            && (*current).data.number == 0
                        {
                            changed = true;
                            replace_value_text(retired::debug_oldval_ptr(), (*entry).value);
                            // Comparison consumes current's payload; evaluate again for the saved value.
                            let replacement = reovim_debug_eval(entry);
                            replace_value_text(retired::debug_newval_ptr(), replacement);
                            crate::value::reovim_tv_free((*entry).value);
                            (*entry).value = replacement;
                        }
                        crate::value::reovim_tv_free(current);
                    }
                } else if !(*entry).value.is_null() {
                    replace_value_text(retired::debug_oldval_ptr(), (*entry).value);
                    replace_value_text(retired::debug_newval_ptr(), ptr::null_mut());
                    crate::value::reovim_tv_free((*entry).value);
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
            crate::allocation::xfree(name.cast());
        }
        line
    }
}

/// # Safety
/// Function/file name and Native breakpoint array are live.
pub(crate) unsafe fn reovim_debug_find_breakpoint(
    file: bool,
    filename: *mut u8,
    after: i32,
) -> i32 {
    unsafe {
        reovim_debug_find(
            file,
            filename,
            after,
            retired::dbg_breakp.get(),
            ptr::null_mut(),
        )
    }
}

/// # Safety
/// Function/file name and Native profiling array are live.
pub(crate) unsafe fn reovim_debug_has_profiling(
    file: bool,
    filename: *mut u8,
    force: *mut bool,
) -> bool {
    unsafe { reovim_debug_find(file, filename, 0, retired::prof_ga_ptr(), force) != 0 }
}

unsafe fn duplicate(text: *const u8) -> *mut u8 {
    unsafe {
        let len = crate::garray::string_len(text) + 1;
        let copy = crate::allocation::xmalloc(len).cast();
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
pub(crate) unsafe fn reovim_debug_parse(arg: *mut u8, array: *mut GArray) -> i32 {
    unsafe {
        let mut text = arg;
        let mut here = false;
        crate::garray::reovim_ga_grow(array, 1);
        let entry = (*array).data.cast::<Entry>().add((*array).len as usize);
        if begins(text, b"func") {
            (*entry).kind = 1;
        } else if begins(text, b"file") {
            (*entry).kind = 2;
        } else if array != retired::prof_ga_ptr() && begins(text, b"here") {
            if retired::reovim_debugger_native_file_name().is_null() {
                retired::reovim_debugger_native_message(8, 0, ptr::null(), ptr::null());
                return 0;
            }
            (*entry).kind = 2;
            here = true;
        } else if array != retired::prof_ga_ptr() && begins(text, b"expr") {
            (*entry).kind = 3;
        } else {
            retired::reovim_debugger_native_message(7, 0, text, ptr::null());
            return 0;
        }
        text = crate::text::reovim_text_skipwhite(text.add(4));
        if here {
            (*entry).line = retired::reovim_debugger_native_cursor_line();
        } else if array != retired::prof_ga_ptr() && (*text).is_ascii_digit() {
            (*entry).line = super::super::text::reovim_getdigits_int32(&mut text, true, 0);
            text = crate::text::reovim_text_skipwhite(text);
        } else {
            (*entry).line = 0;
        }
        if (!here && *text == 0)
            || (here && *text != 0)
            || ((*entry).kind == 1 && contains_call(text))
        {
            retired::reovim_debugger_native_message(7, 0, arg, ptr::null());
            return 0;
        }
        if (*entry).kind == 1 {
            (*entry).name = duplicate(if begins(text, b"g:") {
                text.add(2)
            } else {
                text
            });
        } else if here {
            (*entry).name = duplicate(retired::reovim_debugger_native_file_name());
        } else if (*entry).kind == 3 {
            (*entry).name = duplicate(text);
            (*entry).value = reovim_debug_eval(entry);
        } else {
            let first = retired::expand_env_save(text);
            if first.is_null() {
                return 0;
            }
            text = retired::expand_env_save(first);
            crate::allocation::xfree(first.cast());
            if text.is_null() {
                return 0;
            }
            if *text != b'*' {
                (*entry).name = retired::fix_fname(text);
                crate::allocation::xfree(text.cast());
            } else {
                (*entry).name = text;
            }
        }
        i32::from(!(*entry).name.is_null())
    }
}

/// # Safety
/// Ex command and Native debug arrays retain ownership through registration callbacks.
pub(crate) unsafe fn reovim_debug_add(command: *mut ExCommand) {
    unsafe {
        let array = if (*command).index == CMD_PROFILE {
            retired::prof_ga_ptr()
        } else {
            retired::dbg_breakp.get()
        };
        if reovim_debug_parse((*command).arg, array) != 1 {
            return;
        }
        let entry = (*array).data.cast::<Entry>().add((*array).len as usize);
        (*entry).force = (*command).force;
        if (*entry).kind != 3 {
            let pattern = retired::reovim_debugger_native_pattern((*entry).name);
            if !pattern.is_null() {
                (*entry).program = retired::vim_regcomp(pattern, REGEX_FLAGS);
                crate::allocation::xfree(pattern.cast());
            }
            if pattern.is_null() || (*entry).program.is_null() {
                crate::allocation::xfree((*entry).name.cast());
            } else {
                if (*entry).line == 0 {
                    (*entry).line = 1;
                }
                if (*command).index != CMD_PROFILE {
                    (*entry).number = retired::next_breakp();
                    reovim_base::editor_globals::inc_debug_tick();
                }
                (*array).len = (*array).len.wrapping_add(1);
            }
        } else {
            (*array).len = (*array).len.wrapping_add(1);
            (*entry).number = retired::next_breakp();
            reovim_base::editor_globals::inc_debug_tick();
            if array == retired::dbg_breakp.get() {
                retired::has_expr_breakpoint_set(true);
            }
        }
    }
}

/// # Safety
/// Native breakpoint allocations and regex programs are released once per removed entry.
pub(crate) unsafe fn reovim_debug_delete(command: *mut ExCommand) {
    unsafe {
        let array = if (*command).index == CMD_PROFDEL {
            retired::prof_ga_ptr()
        } else {
            retired::dbg_breakp.get()
        };
        let mut remove: i32 = -1;
        let mut all = false;
        let mut best = 0;
        let arg = (*command).arg;
        if (*arg).is_ascii_digit() {
            let number = super::features::parse_c_atoi_bytes(
                core::ffi::CStr::from_ptr(arg.cast()).to_bytes(),
            );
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
            if reovim_debug_parse(arg, array) == 0 {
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
            crate::allocation::xfree((*wanted).name.cast());
        }
        if remove < 0 {
            retired::reovim_debugger_native_message(9, 0, arg, ptr::null());
            return;
        }
        while (*array).len != 0 {
            let entry = (*array).data.cast::<Entry>().add(remove as usize);
            crate::allocation::xfree((*entry).name.cast());
            if (*entry).kind == 3 && !(*entry).value.is_null() {
                crate::value::reovim_tv_free((*entry).value);
            }
            retired::vim_regfree((*entry).program.cast());
            (*array).len -= 1;
            if remove < (*array).len {
                ptr::copy(entry.add(1), entry, ((*array).len - remove) as usize);
            }
            if (*command).index == CMD_BREAKDEL {
                reovim_base::editor_globals::inc_debug_tick();
            }
            if !all {
                break;
            }
        }
        if (*array).len == 0 {
            crate::garray::reovim_ga_clear(array);
        }
        if array == retired::dbg_breakp.get() {
            reovim_debug_update_expression();
        }
    }
}

/// # Safety
/// Breakpoint names and shared filename buffer remain valid through message callbacks.
pub(crate) unsafe fn reovim_debug_list() {
    unsafe {
        let array = retired::dbg_breakp.get().cast_const();
        if (*array).len == 0 {
            retired::reovim_debugger_native_message(10, 0, ptr::null(), ptr::null());
            return;
        }
        let mut index = 0;
        while index < (*array).len {
            let entry = (*array).data.cast::<Entry>().add(index as usize);
            if (*entry).kind == 2 {
                retired::reovim_debugger_native_home((*entry).name);
            }
            let expression = (*entry).kind == 3;
            retired::reovim_debugger_native_list_message(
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
                    (&raw const (*retired::NameBuff())).cast()
                },
                (*entry).line,
            );
            index += 1;
        }
    }
}

unsafe fn source_message(command: *const u8) {
    unsafe {
        let line = retired::reovim_debugger_native_source_line();
        retired::reovim_debugger_native_message(
            if line != 0 { 4 } else { 5 },
            line,
            command,
            ptr::null(),
        );
    }
}

/// # Safety
/// State pointers, prompt ownership and typeahead storage obey the Native debugger loop.
pub(crate) unsafe fn reovim_debug_loop(command: *mut u8) {
    unsafe {
        let saved_scroll = reovim_base::editor_globals::msg_scroll();
        let saved_state = *retired::State();
        let saved_error = *retired::did_emsg();
        let saved_silent_command = reovim_base::editor_globals::cmd_silent();
        let saved_silent_message = reovim_base::editor_globals::msg_silent();
        let saved_silent_error = *retired::emsg_silent();
        let saved_redirection = *retired::redir_off();
        let mut typeahead =
            core::mem::MaybeUninit::<crate::value::abi_types::SavedTypeahead>::uninit();
        let mut typeahead_saved = false;
        let mut saved_ignore = false;
        let mut line: *mut u8 = ptr::null_mut();
        (*retired::RedrawingDisabled()) = (*retired::RedrawingDisabled()).wrapping_add(1);
        (*retired::no_wait_return()) = (*retired::no_wait_return()).wrapping_add(1);
        (*retired::did_emsg()) = 0;
        reovim_base::editor_globals::set_cmd_silent(false);
        reovim_base::editor_globals::set_msg_silent(0);
        (*retired::emsg_silent()) = 0;
        (*retired::redir_off()) = true;
        (*retired::State()) = MODE_NORMAL;
        reovim_base::editor_globals::set_debug_mode(true);
        if reovim_base::editor_globals::debug_did_msg() == 0 {
            retired::reovim_debugger_native_message(13, 0, ptr::null(), ptr::null());
        }
        let oldval = retired::debug_oldval_ptr();
        if !(*oldval).is_null() {
            retired::reovim_debugger_native_message(14, 0, *oldval, ptr::null());
            crate::allocation::xfree((*oldval).cast());
            *oldval = ptr::null_mut();
        }
        let newval = retired::debug_newval_ptr();
        if !(*newval).is_null() {
            retired::reovim_debugger_native_message(15, 0, *newval, ptr::null());
            crate::allocation::xfree((*newval).cast());
            *newval = ptr::null_mut();
        }
        let name = retired::reovim_debugger_native_stack_name();
        if !name.is_null() {
            retired::reovim_debugger_native_message(16, 0, name, ptr::null());
        }
        crate::allocation::xfree(name.cast());
        source_message(command);
        loop {
            reovim_base::editor_globals::set_msg_scroll(1);
            (*retired::need_wait_return()) = false;
            let busy = reovim_base::editor_globals::ex_normal_busy();
            reovim_base::editor_globals::set_ex_normal_busy(0);
            if !retired::debug_greedy_get() {
                crate::upcalls_l5_input::reovim_upcall_l5i_buf_save_typeahead(
                    typeahead.as_mut_ptr().cast(),
                );
                typeahead_saved = true;
                saved_ignore = reovim_base::editor_globals::ignore_script();
                reovim_base::editor_globals::set_ignore_script(true);
            }
            let level = reovim_base::editor_globals::debug_break_level();
            reovim_base::editor_globals::set_debug_break_level(-1);
            crate::allocation::xfree(line.cast());
            line = retired::reovim_debugger_native_prompt();
            reovim_base::editor_globals::set_debug_break_level(level);
            if typeahead_saved {
                crate::upcalls_l5_input::reovim_upcall_l5i_buf_restore_typeahead(
                    typeahead.as_mut_ptr().cast(),
                );
                reovim_base::editor_globals::set_ignore_script(saved_ignore);
            }
            reovim_base::editor_globals::set_ex_normal_busy(busy);
            (*retired::cmdline_row()) = *retired::msg_row();
            retired::msg_starthere();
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
                    retired::debug_last_command_set(cmd);
                    if cmd != 0 {
                        p = p.add(1);
                        let mut index = 0;
                        while *p != 0 && index < tail.len() && *p == tail[index] {
                            p = p.add(1);
                            index += 1;
                        }
                        if (*p).is_ascii_alphabetic() && cmd != 8 {
                            retired::debug_last_command_set(0);
                        }
                    }
                }
                let last_cmd = retired::debug_last_command_get();
                if last_cmd != 0 {
                    match last_cmd {
                        1 => reovim_base::editor_globals::set_debug_break_level(-1),
                        2 => reovim_base::editor_globals::set_debug_break_level(
                            reovim_base::editor_globals::ex_nesting_level(),
                        ),
                        3 => reovim_base::editor_globals::set_debug_break_level(9999),
                        4 => reovim_base::editor_globals::set_debug_break_level(
                            reovim_base::editor_globals::ex_nesting_level().wrapping_sub(1),
                        ),
                        5 => {
                            (*retired::got_int()) = true;
                            reovim_base::editor_globals::set_debug_break_level(-1);
                        }
                        6 => {
                            (*retired::got_int()) = true;
                            reovim_base::editor_globals::set_debug_break_level(9999);
                            retired::debug_last_command_set(3);
                        }
                        7 => {
                            reovim_debug_show_backtrace(command);
                            continue;
                        }
                        8 => {
                            if *p == 0 {
                                reovim_debug_show_backtrace(command);
                            } else {
                                p = crate::text::reovim_text_skipwhite(p);
                                reovim_debug_set_backtrace(p);
                            }
                            continue;
                        }
                        9 => {
                            reovim_base::editor_globals::set_debug_backtrace_level(
                                reovim_base::editor_globals::debug_backtrace_level()
                                    .wrapping_add(1),
                            );
                            reovim_debug_check_backtrace();
                            continue;
                        }
                        10 => {
                            reovim_base::editor_globals::set_debug_backtrace_level(
                                reovim_base::editor_globals::debug_backtrace_level()
                                    .wrapping_sub(1),
                            );
                            reovim_debug_check_backtrace();
                            continue;
                        }
                        _ => {}
                    }
                    reovim_base::editor_globals::set_debug_backtrace_level(0);
                    break;
                }
                let level = reovim_base::editor_globals::debug_break_level();
                reovim_base::editor_globals::set_debug_break_level(-1);
                retired::reovim_debugger_native_execute_line(line, DOCMD_FLAGS);
                reovim_base::editor_globals::set_debug_break_level(level);
            }
            reovim_base::editor_globals::set_lines_left((*retired::Rows()).wrapping_sub(1));
        }
        crate::allocation::xfree(line.cast());
        (*retired::RedrawingDisabled()) = (*retired::RedrawingDisabled()).wrapping_sub(1);
        (*retired::no_wait_return()) = (*retired::no_wait_return()).wrapping_sub(1);
        retired::reovim_debugger_native_redraw(UPD_NOT_VALID);
        (*retired::need_wait_return()) = false;
        reovim_base::editor_globals::set_msg_scroll(saved_scroll);
        reovim_base::editor_globals::set_lines_left((*retired::Rows()).wrapping_sub(1));
        (*retired::State()) = saved_state;
        reovim_base::editor_globals::set_debug_mode(false);
        (*retired::did_emsg()) = saved_error;
        reovim_base::editor_globals::set_cmd_silent(saved_silent_command);
        reovim_base::editor_globals::set_msg_silent(saved_silent_message);
        (*retired::emsg_silent()) = saved_silent_error;
        (*retired::redir_off()) = saved_redirection;
        reovim_base::editor_globals::set_debug_did_msg(1);
    }
}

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
