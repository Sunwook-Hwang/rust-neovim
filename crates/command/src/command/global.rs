//! Global mark/execute passes, oldfile listing and substitution entry policy.
use super::{
    operations::cursor,
    printing::{reovim_global_execute, reovim_global_execute_one},
    ranges::{Exarg, lines},
    substitute_controller::reovim_do_sub,
    substitution::reovim_sub_delimiter,
};
use crate::command::ex_docmd_retired::dispatch_native;
use crate::{
    allocation::reovim_xfree, garray::string_len, regex::MultiMatch, value::reovim_tv_list_find_str,
};
use core::{mem, ptr};

const IDS: [i32; 7] = [2, 1, 0, 2, 32, 64, 133];

use super::ex_cmds_retired::{re_multiline, search_regcomp, tv_get_string, vim_regfree};
use crate::storage::parallel_search::{self, ScanOutcome, parse_simple_pattern};
fn global_error(kind: i32) {
    // SAFETY: Static NUL-terminated error string on the editor main thread.
    unsafe {
        let msg = match kind {
            0 => c"E147: Cannot do :global recursive with a range",
            1 => c"E10: \\ should be followed by /, ? or &",
            2 => c"E148: Regular expression missing from global",
            _ => c"E476: Invalid command",
        };
        crate::message::emsg(msg.as_ptr().cast());
    }
}

fn global_message(kind: i32, pattern: *const u8) {
    // SAFETY: Static format strings are NUL-terminated; `pattern` is valid when required by `kind`.
    unsafe {
        match kind {
            0 => {
                crate::message::reovim_msg(
                    (&raw const crate::startup::globals_retired::e_interr).cast(),
                    0,
                );
            }
            1 => {
                crate::message::smsg_fmt(
                    0,
                    c"Pattern found in every line: %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(pattern)],
                );
            }
            2 => {
                crate::message::smsg_fmt(
                    0,
                    c"Pattern not found: %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(pattern)],
                );
            }
            _ => {
                crate::message::reovim_msg(c"No old files".as_ptr().cast(), 0);
            }
        }
    }
}

/// # Safety
/// Regex storage initializes only active slots; marked-line execution may replace current buffer/window.
pub(crate) fn reovim_ex_global(e: *mut Exarg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:global`/`:vglobal`.
    unsafe {
        if reovim_base::editor_globals::global_busy() != 0
            && ((*e).line1 != 1 || (*e).line2 != lines())
        {
            global_error(0);
            return;
        }
        let kind = if (*e).forceit != 0 { b'v' } else { *(*e).cmd };
        let mut cmd = (*e).arg;
        let mut which = IDS[0];
        let pat;
        let len;
        if *cmd == b'\\' {
            cmd = cmd.add(1);
            if !matches!(*cmd, b'/' | b'?' | b'&') {
                global_error(1);
                return;
            }
            which = if *cmd == b'&' { IDS[1] } else { IDS[2] };
            cmd = cmd.add(1);
            pat = c"".as_ptr().cast_mut().cast();
            len = 0;
        } else if *cmd == 0 {
            global_error(2);
            return;
        } else if reovim_sub_delimiter(i32::from(*cmd as i8)) == 0 {
            return;
        } else {
            let delimiter = *cmd;
            cmd = cmd.add(1);
            pat = cmd;
            cmd = crate::regex::reovim_skip_regexp_ex(
                cmd,
                i32::from(delimiter as i8),
                i32::from(crate::options::magic_isset()),
                ptr::addr_of_mut!((*e).arg),
                ptr::null_mut(),
                ptr::null_mut(),
            );
            if *cmd == delimiter {
                *cmd = 0;
                cmd = cmd.add(1);
            }
            len = string_len(pat);
        }
        let mut used = ptr::null_mut();
        let mut regex = super::ex_docmd_retired::empty_multi_match();
        if search_regcomp(pat, len, &mut used, IDS[3], which, IDS[4], &raw mut regex) == 0 {
            global_error(3);
            return;
        }
        if reovim_base::editor_globals::global_busy() != 0 {
            let line = (*cursor()).line;
            let matched = crate::regex::reovim_vim_regexec_multi(
                &raw mut regex,
                *super::ranges::window(),
                *super::ranges::buffer(),
                line,
                0,
                ptr::null_mut(),
                ptr::null_mut(),
            );
            if (kind == b'g' && matched != 0) || (kind == b'v' && matched == 0) {
                reovim_global_execute_one(cmd, line);
            }
        } else {
            let mut count = 0;
            let mut line = (*e).line1;
            let simple_pat =
                if !used.is_null() && !regex.prog.is_null() && re_multiline(regex.prog.cast()) == 0
                {
                    let used_bytes = core::ffi::CStr::from_ptr(used.cast()).to_bytes();
                    parse_simple_pattern(used_bytes, regex.ic != 0)
                } else {
                    None
                };
            let mut ran_fast = false;
            if let Some(sp) = simple_pat {
                let buf = *super::ranges::buffer();
                match parallel_search::scan_matching_lines(
                    buf,
                    (*e).line1,
                    (*e).line2,
                    sp,
                    super::ex_cmds_retired::printing_native::interrupted(),
                    Some(crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck),
                ) {
                    ScanOutcome::Done(hits) => {
                        ran_fast = true;
                        let mut confirmed: Vec<i32> = Vec::with_capacity(hits.len());
                        for hit in hits {
                            if hit.needs_combining_verify {
                                let matched = crate::regex::reovim_vim_regexec_multi(
                                    &raw mut regex,
                                    *super::ranges::window(),
                                    buf,
                                    hit.lnum,
                                    0,
                                    ptr::null_mut(),
                                    ptr::null_mut(),
                                );
                                if matched == 0 {
                                    continue;
                                }
                            }
                            confirmed.push(hit.lnum);
                        }
                        if kind == b'g' {
                            for lnum in confirmed {
                                crate::storage::memline::reovim_ml_mark(lnum);
                                count += 1;
                            }
                        } else {
                            let mut ci = 0usize;
                            for lnum in (*e).line1..=(*e).line2 {
                                if ci < confirmed.len() && confirmed[ci] == lnum {
                                    ci += 1;
                                } else {
                                    crate::storage::memline::reovim_ml_mark(lnum);
                                    count += 1;
                                }
                            }
                        }
                    }
                    ScanOutcome::Interrupted => {
                        ran_fast = true;
                    }
                    ScanOutcome::Fallback => {}
                }
            }
            if !ran_fast {
                while line <= (*e).line2 && !*super::ex_cmds_retired::printing_native::interrupted()
                {
                    let matched = crate::regex::reovim_vim_regexec_multi(
                        &raw mut regex,
                        *super::ranges::window(),
                        *super::ranges::buffer(),
                        line,
                        0,
                        ptr::null_mut(),
                        ptr::null_mut(),
                    );
                    if regex.prog.is_null() {
                        break;
                    }
                    if (kind == b'g' && matched != 0) || (kind == b'v' && matched == 0) {
                        crate::storage::memline::reovim_ml_mark(line);
                        count += 1;
                    }
                    crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
                    line += 1;
                }
            }
            if *super::ex_cmds_retired::printing_native::interrupted() {
                global_message(0, ptr::null());
            } else if count == 0 {
                global_message(if kind == b'v' { 1 } else { 2 }, used);
            } else {
                reovim_global_execute(cmd);
            }
            crate::storage::memline::reovim_ml_clear_marked();
        }
        vim_regfree(regex.prog.cast());
    }
}

/// # Safety
/// Oldfile list remains Native-owned across messages; expansion string is freed after the editor callback.
pub(crate) fn reovim_ex_oldfiles(e: *mut Exarg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:oldfiles`.
    unsafe {
        let list = super::ex_docmd_retired::reovim_filename_oldfiles();
        let mut number = 0;
        if list.is_null() {
            global_message(3, ptr::null());
            return;
        }
        crate::message::reovim_msg_start();
        reovim_base::editor_globals::set_msg_scroll(1);
        let mut item = (*list).first;
        while !item.is_null() {
            if *super::ex_cmds_retired::printing_native::interrupted() {
                break;
            }
            number += 1;
            let name = tv_get_string(ptr::addr_of!((*item).value));
            if !crate::message::reovim_message_filtered(name) {
                crate::message::reovim_msg_outnum(number);
                crate::message::reovim_msg_puts(c": ".as_ptr().cast());
                crate::message::reovim_msg_outtrans(
                    tv_get_string(ptr::addr_of!((*item).value)),
                    0,
                    false,
                );
                crate::message::reovim_msg_clr_eos();
                crate::message::msg_putchar(10);
                crate::command::ex_docmd_retired::os_breakcheck();
            }
            item = (*item).next;
        }
        *super::ex_cmds_retired::printing_native::interrupted().cast_mut() = false;
        if (*dispatch_native::modifiers()).flags & IDS[5] != 0 {
            *crate::startup::globals_retired::quit_more
                .get()
                .cast::<bool>() = false;
            number = crate::upcalls_l5_input::reovim_upcall_l5i_prompt_for_input(
                ptr::null_mut(),
                0,
                false,
                ptr::null_mut(),
            );
            crate::message::reovim_msg_starthere();
            if number > 0 && number <= (*list).len {
                let p = reovim_tv_list_find_str(list, number - 1);
                if p.is_null() {
                    return;
                }
                let s = super::ex_docmd_retired::expand_env_save(p.cast_mut());
                (*e).arg = s;
                (*e).cmdidx = IDS[6];
                (*dispatch_native::modifiers()).flags &= !IDS[5];
                super::editing::reovim_do_exedit(e, ptr::null_mut());
                reovim_xfree(s.cast());
            }
        }
    }
}

/// # Safety
/// Exarg is borrowed through synchronous substitution execution; profile callback supplies Native zero time.
pub(crate) fn reovim_ex_substitute_entry(e: *mut Exarg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:substitute`.
    unsafe {
        reovim_do_sub(e, crate::profile::reovim_profile_zero(), 0, 0);
    }
}

/// # Safety
/// Argument pointer is restored after preview substitution; bytes are interpreted with Native ASCII classification.
pub(crate) fn reovim_ex_substitute_preview_entry(
    e: *mut Exarg,
    namespace: i32,
    buffer: i32,
) -> i32 {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:substitute` preview.
    unsafe {
        if *(*e).arg != 0 && !(*(*e).arg).is_ascii_alphanumeric() {
            let saved = (*e).arg;
            let result = reovim_do_sub(
                e,
                crate::profile::reovim_profile_setlimit(
                    *crate::startup::globals_retired::p_rdt
                        .get()
                        .cast_const()
                        .cast::<i64>(),
                    crate::os_time::reovim_os_hrtime,
                ),
                namespace,
                buffer,
            );
            (*e).arg = saved;
            result
        } else {
            0
        }
    }
}
