//! Global mark/execute passes, oldfile listing and substitution entry policy.
use super::{
    ex_cmds_retired::reovim_printing_host,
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

use super::ex_cmds_retired::{
    re_multiline, reovim_ex_range_host, search_regcomp, tv_get_string, vim_regfree,
};

enum FastGlobalPat<'a> {
    Exact(&'a [u8]),
    Prefix(&'a [u8]),
    Suffix(&'a [u8]),
    Contains(&'a [u8]),
}

fn parse_fast_global_pat(raw: &[u8]) -> Option<FastGlobalPat<'_>> {
    if raw.is_empty() {
        return None;
    }
    let anchor_start = raw[0] == b'^';
    let mut core = if anchor_start { &raw[1..] } else { raw };
    let anchor_end = core.last() == Some(&b'$');
    if anchor_end {
        core = &core[..core.len() - 1];
    }
    if core.is_empty() {
        return None;
    }
    let is_plain_ascii = core.iter().all(|&b| {
        (0x20..=0x7E).contains(&b)
            && !matches!(
                b,
                b'\\'
                    | b'.'
                    | b'*'
                    | b'^'
                    | b'$'
                    | b'['
                    | b']'
                    | b'~'
                    | b'&'
                    | b'?'
                    | b'+'
                    | b'='
                    | b'('
                    | b')'
                    | b'{'
                    | b'}'
                    | b'|'
                    | b'<'
                    | b'>'
                    | b'@'
                    | b'%'
                    | b'#'
            )
    });
    if !is_plain_ascii {
        return None;
    }
    Some(match (anchor_start, anchor_end) {
        (true, true) => FastGlobalPat::Exact(core),
        (true, false) => FastGlobalPat::Prefix(core),
        (false, true) => FastGlobalPat::Suffix(core),
        (false, false) => FastGlobalPat::Contains(core),
    })
}
unsafe fn global_error(kind: i32) {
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

unsafe fn global_message(kind: i32, pattern: *const u8) {
    unsafe {
        let msg_host = (&raw const crate::message::retired::reovim_message_core_host).cast();
        match kind {
            0 => {
                crate::message::reovim_msg(
                    (&raw const crate::startup::globals_retired::e_interr).cast(),
                    0,
                    msg_host,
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
                crate::message::reovim_msg(c"No old files".as_ptr().cast(), 0, msg_host);
            }
        }
    }
}

/// # Safety
/// Regex storage initializes only active slots; marked-line execution may replace current buffer/window.
pub(crate) unsafe extern "C-unwind" fn reovim_ex_global(e: *mut Exarg) {
    unsafe {
        let range = &reovim_ex_range_host;
        let print = &reovim_printing_host;
        if *print.busy() != 0 && ((*e).line1 != 1 || (*e).line2 != lines(range)) {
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
                &raw const crate::regex::reovim_regex_host,
            );
            if *cmd == delimiter {
                *cmd = 0;
                cmd = cmd.add(1);
            }
            len = string_len(pat);
        }
        let mut used = ptr::null_mut();
        let mut regex = mem::MaybeUninit::<MultiMatch>::uninit();
        if search_regcomp(
            pat,
            len,
            &mut used,
            IDS[3],
            which,
            IDS[4],
            regex.as_mut_ptr(),
        ) == 0
        {
            global_error(3);
            return;
        }
        let rx = &raw const crate::regex::reovim_regex_host;
        if *print.busy() != 0 {
            let line = (*cursor(&*print.operations())).line;
            let matched = crate::regex::reovim_vim_regexec_multi(
                regex.as_mut_ptr(),
                *range.window(),
                *range.buffer(),
                line,
                0,
                ptr::null_mut(),
                ptr::null_mut(),
                rx,
            );
            if (kind == b'g' && matched != 0) || (kind == b'v' && matched == 0) {
                reovim_global_execute_one(cmd, line, &raw const reovim_printing_host);
            }
        } else {
            let ml = crate::host_tables::memline();
            let mut count = 0;
            let mut line = (*e).line1;
            let regex_ref = &*regex.as_ptr();
            let fast_pat = if regex_ref.ic == 0
                && !used.is_null()
                && !regex_ref.prog.is_null()
                && re_multiline(regex_ref.prog) == 0
            {
                let used_bytes = core::ffi::CStr::from_ptr(used.cast()).to_bytes();
                parse_fast_global_pat(used_bytes)
            } else {
                None
            };
            if let Some(fp) = fast_pat {
                let buf = *range.buffer();
                let finder = match fp {
                    FastGlobalPat::Contains(lit) => {
                        Some(reovim_state::memchr::memmem::Finder::new(lit))
                    }
                    _ => None,
                };
                while line <= (*e).line2 && !*print.interrupted() {
                    let (raw, raw_len_i32) =
                        crate::storage::memline::ml_get_with_length(buf, line, ml);
                    let raw_len = raw_len_i32.max(0) as usize;
                    let line_bytes = core::slice::from_raw_parts(raw, raw_len);
                    let matched = match fp {
                        FastGlobalPat::Suffix(lit) => line_bytes.ends_with(lit),
                        FastGlobalPat::Exact(lit) => line_bytes == lit,
                        FastGlobalPat::Prefix(lit) => {
                            line_bytes.starts_with(lit)
                                && !(line_bytes.len() > lit.len()
                                    && line_bytes[lit.len()] >= 0x80
                                    && crate::os_shell::utfc_ptr2len(raw.add(lit.len() - 1)) > 1)
                        }
                        FastGlobalPat::Contains(lit) => {
                            let f = finder.as_ref().unwrap();
                            let mut from = 0;
                            let mut hit = false;
                            while let Some(rel) = f.find(&line_bytes[from..]) {
                                let mpos = from + rel;
                                let end = mpos + lit.len();
                                if end < line_bytes.len()
                                    && line_bytes[end] >= 0x80
                                    && crate::os_shell::utfc_ptr2len(raw.add(end - 1)) > 1
                                {
                                    from = mpos + 1;
                                    continue;
                                }
                                hit = true;
                                break;
                            }
                            hit
                        }
                    };
                    if (kind == b'g' && matched) || (kind == b'v' && !matched) {
                        crate::storage::memline::reovim_ml_mark(line, ml);
                        count += 1;
                    }
                    crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
                    line += 1;
                }
            } else {
                while line <= (*e).line2 && !*print.interrupted() {
                    let matched = crate::regex::reovim_vim_regexec_multi(
                        regex.as_mut_ptr(),
                        *range.window(),
                        *range.buffer(),
                        line,
                        0,
                        ptr::null_mut(),
                        ptr::null_mut(),
                        rx,
                    );
                    if ptr::addr_of!((*regex.as_ptr()).prog).read().is_null() {
                        break;
                    }
                    if (kind == b'g' && matched != 0) || (kind == b'v' && matched == 0) {
                        crate::storage::memline::reovim_ml_mark(line, ml);
                        count += 1;
                    }
                    crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
                    line += 1;
                }
            }
            if *print.interrupted() {
                global_message(0, ptr::null());
            } else if count == 0 {
                global_message(if kind == b'v' { 1 } else { 2 }, used);
            } else {
                reovim_global_execute(cmd, &raw const reovim_printing_host);
            }
            crate::storage::memline::reovim_ml_clear_marked(ml);
        }
        vim_regfree(ptr::addr_of!((*regex.as_ptr()).prog).read());
    }
}

/// # Safety
/// Oldfile list remains Native-owned across messages; expansion string is freed after the editor callback.
pub(crate) unsafe extern "C-unwind" fn reovim_ex_oldfiles(e: *mut Exarg) {
    unsafe {
        let range = &reovim_ex_range_host;
        let print = &reovim_printing_host;
        let msg_host = (&raw const crate::message::retired::reovim_message_core_host).cast();
        let list = super::ex_docmd_retired::reovim_filename_oldfiles();
        let mut number = 0;
        if list.is_null() {
            global_message(3, ptr::null());
            return;
        }
        crate::message::reovim_msg_start(msg_host);
        *(&raw mut crate::startup::globals_retired::msg_scroll).cast::<i32>() = 1;
        let mut item = (*list).first;
        while !item.is_null() {
            if *print.interrupted() {
                break;
            }
            number += 1;
            let name = tv_get_string(ptr::addr_of!((*item).value));
            if !crate::message::reovim_message_filtered(name, msg_host) {
                crate::message::reovim_msg_outnum(number, msg_host);
                crate::message::reovim_msg_puts(c": ".as_ptr().cast(), msg_host);
                crate::message::reovim_msg_outtrans(
                    tv_get_string(ptr::addr_of!((*item).value)),
                    0,
                    false,
                    msg_host,
                );
                crate::message::reovim_msg_clr_eos(msg_host);
                crate::message::msg_putchar(10);
                crate::command::ex_docmd_retired::os_breakcheck();
            }
            item = (*item).next;
        }
        *print.interrupted().cast_mut() = false;
        if (*dispatch_native::modifiers()).flags & IDS[5] != 0 {
            *(&raw mut crate::startup::globals_retired::quit_more).cast::<bool>() = false;
            number = crate::upcalls_l5_input::reovim_upcall_l5i_prompt_for_input(
                ptr::null_mut(),
                0,
                false,
                ptr::null_mut(),
            );
            crate::message::reovim_msg_starthere(msg_host);
            if number > 0 && number <= (*list).len {
                let p = reovim_tv_list_find_str(
                    crate::command::ex_docmd_retired::filename_native::values(),
                    list,
                    number - 1,
                );
                if p.is_null() {
                    return;
                }
                let s = super::ex_docmd_retired::expand_env_save(p.cast_mut());
                (*e).arg = s;
                (*e).cmdidx = IDS[6];
                (*dispatch_native::modifiers()).flags &= !IDS[5];
                super::editing::reovim_do_exedit(e, ptr::null_mut());
                reovim_xfree(s.cast(), (*(*range.lookup()).arguments()).allocation());
            }
        }
    }
}

/// # Safety
/// Exarg is borrowed through synchronous substitution execution; profile callback supplies Native zero time.
pub(crate) unsafe extern "C-unwind" fn reovim_ex_substitute_entry(e: *mut Exarg) {
    unsafe {
        reovim_do_sub(e, crate::profile::reovim_profile_zero(), 0, 0);
    }
}

/// # Safety
/// Argument pointer is restored after preview substitution; bytes are interpreted with Native ASCII classification.
pub(crate) unsafe extern "C-unwind" fn reovim_ex_substitute_preview_entry(
    e: *mut Exarg,
    namespace: i32,
    buffer: i32,
) -> i32 {
    unsafe {
        if *(*e).arg != 0 && !(*(*e).arg).is_ascii_alphanumeric() {
            let saved = (*e).arg;
            let result = reovim_do_sub(
                e,
                crate::profile::reovim_profile_setlimit(
                    *(&raw const crate::startup::globals_retired::p_rdt).cast::<i64>(),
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
