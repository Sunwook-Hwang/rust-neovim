//! Command filename substitutions and findfunc callbacks retain Native reentry/ownership contracts.
use super::{
    arguments::reovim_cmd_check_nextcmd, ex_docmd_retired::filename_native as native,
    ranges::Exarg, substitution::reovim_vimgrep_pattern,
};
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc, reovim_xmemdupz, reovim_xstrdup},
    garray::string_len,
    message::{FormatArg, emsg, semsg_fmt},
    options::strings::free_string_option,
    os_shell::utfc_ptr2len,
    paths::{full_name_save, path_tail},
    value::expression::text::reovim_getdigits_int,
    value::{
        Callback, List, Value, reovim_tv_list_copy, reovim_tv_list_find, reovim_tv_list_find_str,
        reovim_tv_list_free,
    },
};
use core::{ffi::c_void, mem, ptr, slice};
pub type CompleteGetter = unsafe extern "C" fn(*mut c_void, i32) -> *mut u8;
pub(super) fn filename_error_text(kind: i32) -> *const u8 {
    match kind {
        0 => c"E194: No alternate file name to substitute for '#'"
            .as_ptr()
            .cast(),
        1 => c"E495: No autocommand file name to substitute for \"<afile>\""
            .as_ptr()
            .cast(),
        2 => c"E496: No autocommand buffer number to substitute for \"<abuf>\""
            .as_ptr()
            .cast(),
        3 => c"E497: No autocommand match name to substitute for \"<amatch>\""
            .as_ptr()
            .cast(),
        4 => c"E498: No :source file name to substitute for \"<sfile>\""
            .as_ptr()
            .cast(),
        5 => c"E489: No call stack to substitute for \"<stack>\""
            .as_ptr()
            .cast(),
        6 => c"E1274: No script file name to substitute for \"<script>\""
            .as_ptr()
            .cast(),
        7 => c"E842: No line number to use for \"<slnum>\""
            .as_ptr()
            .cast(),
        8 => c"E961: No line number to use for \"<sflnum>\""
            .as_ptr()
            .cast(),
        9 => c"E81: Using <SID> not in a script context".as_ptr().cast(),
        10 => c"E499: Empty file name for '%' or '#', only works with \":p:h\""
            .as_ptr()
            .cast(),
        11 => c"E500: Evaluates to an empty string".as_ptr().cast(),
        12 => c"E1514: 'findfunc' did not return a List type"
            .as_ptr()
            .cast(),
        14 => c"E523: Not allowed here".as_ptr().cast(),
        15 => c"E192: Recursive use of :normal too deep".as_ptr().cast(),
        16 => c"E25: Nvim does not have a built-in GUI".as_ptr().cast(),
        _ => c"E474: Invalid argument".as_ptr().cast(),
    }
}
/// Format `value` (or `<SNR>{value}_` when `script` is true) into `out`, NUL-terminating
/// when `out` is non-empty. Returns the number of bytes written excluding the trailing NUL.
pub(crate) fn format_number_slice(out: &mut [u8], value: i32, script: bool) -> usize {
    if out.is_empty() {
        return 0;
    }
    let mut buf = [0u8; 32];
    let mut len = 0usize;
    if script {
        buf[..5].copy_from_slice(b"<SNR>");
        len = 5;
    }
    let neg = value < 0;
    let mut mag = value.unsigned_abs();
    let mut digits = [0u8; 16];
    let mut dpos = digits.len();
    loop {
        dpos -= 1;
        digits[dpos] = b'0' + (mag % 10) as u8;
        mag /= 10;
        if mag == 0 {
            break;
        }
    }
    if neg {
        buf[len] = b'-';
        len += 1;
    }
    let dslice = &digits[dpos..];
    buf[len..len + dslice.len()].copy_from_slice(dslice);
    len += dslice.len();
    if script {
        buf[len] = b'_';
        len += 1;
    }
    let n = len.min(out.len() - 1);
    out[..n].copy_from_slice(&buf[..n]);
    out[n] = 0;
    n
}

/// Match a leading command-line filename variable (`%`, `#`, `<cword>`, `<SID>`, etc.),
/// returning `Some((spec_index, matched_len))`.
pub(crate) fn match_cmdline_variable(src: &[u8]) -> Option<(usize, usize)> {
    const SUBJECTS: [&[u8]; 15] = [
        b"%",
        b"#",
        b"<cword>",
        b"<cWORD>",
        b"<cexpr>",
        b"<cfile>",
        b"<sfile>",
        b"<slnum>",
        b"<stack>",
        b"<script>",
        b"<afile>",
        b"<abuf>",
        b"<amatch>",
        b"<sflnum>",
        b"<SID>",
    ];
    for (i, s) in SUBJECTS.iter().enumerate() {
        if src.starts_with(s) {
            return Some((i, s.len()));
        }
    }
    None
}

/// Given the bytes before `=` in a `++opt=` completion context, return the completion
/// getter table index (`0` = fileformat, `1` = encoding, `2` = bad), or `None`.
pub(crate) fn argopt_value_getter_index(before_eq: &[u8]) -> Option<usize> {
    const NAMES: [(&[u8], usize); 5] = [
        (b"ff", 0),
        (b"fileformat", 0),
        (b"enc", 1),
        (b"encoding", 1),
        (b"bad", 2),
    ];
    for (name, index) in NAMES {
        if before_eq.ends_with(name) {
            return Some(index);
        }
    }
    None
}

use super::ranges::cur_buffer as buf;
use native::id;
use reovim_xstrdup as duplicate;

/// Pure Safe Rust filename extension stripper (`:r` / `<` modifier): returns the byte length
/// before the last `.` at or after `tail_offset`, or `bytes.len()` if none.
#[inline]
pub(crate) fn strip_extension_len(bytes: &[u8], tail_offset: usize) -> usize {
    if let Some(dot) = bytes.iter().rposition(|&b| b == b'.')
        && dot >= tail_offset
    {
        dot
    } else {
        bytes.len()
    }
}
/// # Safety
/// Source is terminated; used points to writable storage and remains unchanged on no match.
pub unsafe extern "C" fn reovim_cmdline_variable(src: *const u8, used: *mut usize) -> isize {
    // SAFETY: `src` is a valid NUL-terminated C string and `used` is writable on match.
    unsafe {
        let bytes = slice::from_raw_parts(src, string_len(src));
        if let Some((idx, len)) = match_cmdline_variable(bytes) {
            *used = len;
            idx as isize
        } else {
            -1
        }
    }
}
/// # Safety
/// Completion and option buffers follow Native expand_T contracts; returned matches transfer allocator ownership.
pub unsafe extern "C-unwind" fn reovim_expand_argopt(
    pat: *mut u8,
    xp: *mut c_void,
    regex: *mut c_void,
    matches: *mut *mut *mut u8,
    count: *mut i32,
) -> i32 {
    // SAFETY: `xp` is a live `expand_T` with valid `pattern >= line` pointers into the command line.
    unsafe {
        const XP_LINE_OFFSET: usize = 112;
        const XP_PATTERN_LEN_OFFSET: usize = 16;
        let pattern = *xp.cast::<*mut u8>();
        let line = *xp.cast::<u8>().add(XP_LINE_OFFSET).cast::<*mut u8>();
        if pattern > line && *pattern.sub(1) == b'=' {
            let end = pattern.sub(1);
            let len = end.offset_from(line) as usize;
            let before_eq = slice::from_raw_parts(line, len);
            let Some(index) = argopt_value_getter_index(before_eq) else {
                return 0;
            };
            let getter = *native::complete_getters().add(index);
            if getter.is_none() {
                return 0;
            }
            super::ex_docmd_retired::ExpandGeneric(pat, xp, regex, matches, count, getter, false);
            return 1;
        }
        if *xp.cast::<u8>().add(XP_PATTERN_LEN_OFFSET).cast::<usize>() == 2
            && slice::from_raw_parts(pattern, string_len(pattern)).starts_with(b"ff")
        {
            *matches = reovim_xmalloc(mem::size_of::<*mut u8>()).cast();
            *count = 1;
            **matches = duplicate(c"fileformat=".as_ptr().cast());
            return 1;
        }
        super::ex_docmd_retired::ExpandGeneric(
            pat,
            xp,
            regex,
            matches,
            count,
            *native::complete_getters().add(3),
            false,
        );
        1
    }
}
fn utf8_char_len(bytes: &[u8]) -> usize {
    let Some(&first) = bytes.first() else {
        return 0;
    };
    let expected = match first {
        0x00..=0x7F => 1,
        0xC2..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF4 => 4,
        _ => 1,
    };
    if expected > 1
        && bytes.len() >= expected
        && bytes[1..expected].iter().all(|&b| (b & 0xC0) == 0x80)
    {
        expected
    } else {
        1
    }
}

fn append_command_into(io_buf: &mut [u8], cmd: &[u8]) {
    let cap = io_buf.len();
    if cap == 0 {
        return;
    }
    let mut len = io_buf.iter().position(|&b| b == 0).unwrap_or(cap - 1);
    if cap > 100 && len > cap - 100 {
        let mut trunc = cap - 100;
        while trunc > 0 && (io_buf[trunc] & 0xC0) == 0x80 {
            trunc -= 1;
        }
        if trunc + 4 <= cap {
            io_buf[trunc..trunc + 3].copy_from_slice(b"...");
            io_buf[trunc + 3] = 0;
            len = trunc + 3;
        }
    }
    for &b in b": " {
        if len + 1 < cap {
            io_buf[len] = b;
            len += 1;
        }
    }
    let mut src = 0usize;
    while src < cmd.len() && len + 5 < cap {
        if cmd[src] == 0xc2 && src + 1 < cmd.len() && cmd[src + 1] == 0xa0 {
            io_buf[len..len + 4].copy_from_slice(b"<a0>");
            len += 4;
            src += 2;
        } else {
            let char_len = utf8_char_len(&cmd[src..]);
            if len + char_len + 1 >= cap {
                break;
            }
            io_buf[len..len + char_len].copy_from_slice(&cmd[src..src + char_len]);
            len += char_len;
            src += char_len;
        }
    }
    io_buf[len] = 0;
}

/// # Safety
/// Shared message buffer has Native IOSIZE capacity; character helpers preserve grapheme boundaries.
pub unsafe extern "C" fn reovim_append_command(cmd: *const u8) {
    // SAFETY: `native::io()` has `native::IO_SIZE` writable bytes and `cmd` is NUL-terminated.
    unsafe {
        let io_buf = core::slice::from_raw_parts_mut(native::io(), native::IO_SIZE);
        let cmd_bytes = core::ffi::CStr::from_ptr(cmd.cast()).to_bytes();
        append_command_into(io_buf, cmd_bytes);
    }
}
/// # Safety
/// src and all Exarg pointers refer to cmdline's allocation; replacement may be separately owned or borrowed.
pub unsafe extern "C" fn reovim_replace_cmdline(
    e: *mut Exarg,
    src: *mut u8,
    source_len: usize,
    replacement: *mut u8,
    cmdline: *mut *mut u8,
) -> *mut u8 {
    // SAFETY: `e` is valid, `src` points inside `*cmdline`, and `replacement` is NUL-terminated.
    unsafe {
        let len = string_len(replacement);
        let offset = src.offset_from(*cmdline) as usize;
        let tail = string_len(src.add(source_len));
        let next = if (*e).nextcmd.is_null() {
            0
        } else {
            string_len((*e).nextcmd)
        };
        let new = reovim_xmalloc(offset + tail + len + 3 + next).cast::<u8>();
        ptr::copy_nonoverlapping(*cmdline, new, offset);
        ptr::copy_nonoverlapping(replacement, new.add(offset), len);
        ptr::copy_nonoverlapping(src.add(source_len), new.add(offset + len), tail + 1);
        let resume = new.add(offset + len);
        if !(*e).nextcmd.is_null() {
            let i = string_len(new) + 1;
            ptr::copy_nonoverlapping((*e).nextcmd, new.add(i), next + 1);
            (*e).nextcmd = new.add(i);
        }
        (*e).cmd = new.offset((*e).cmd.offset_from(*cmdline));
        (*e).arg = new.offset((*e).arg.offset_from(*cmdline));
        for j in 0..(*e).argc {
            let arg = (*e).args.add(j);
            let old = (*arg).offset_from(*cmdline);
            *arg = new.offset(
                old + if offset >= old as usize {
                    0
                } else {
                    len.wrapping_sub(source_len) as isize
                },
            );
        }
        if !(*e).do_ecmd_cmd.is_null() && (*e).do_ecmd_cmd != native::dollar_command() {
            (*e).do_ecmd_cmd = new.offset((*e).do_ecmd_cmd.offset_from(*cmdline));
        }
        reovim_xfree((*cmdline).cast());
        *cmdline = new;
        resume
    }
}
/// # Safety
/// Program options are read before message callbacks; new cmdline owns its terminated command.
pub unsafe extern "C-unwind" fn reovim_replace_makeprg(
    e: *mut Exarg,
    mut arg: *mut u8,
    cmdline: *mut *mut u8,
) -> *mut u8 {
    // SAFETY: `e`, `arg`, and `*cmdline` are valid NUL-terminated command pointers on the main thread.
    unsafe {
        let grep = (0..4).any(|i| (*e).cmdidx == id(i));
        if (grep || (*e).cmdidx == id(4) || (*e).cmdidx == id(5))
            && native::grep_internal((*e).cmdidx) == 0
        {
            let local = *buf()
                .cast::<u8>()
                .add(if grep {
                    crate::value::window::CLEANUP_B_P_GP
                } else {
                    crate::value::window::CLEANUP_B_P_MP
                })
                .cast::<*mut u8>();
            let program = if *local == 0 {
                if grep {
                    *native::grep_program()
                } else {
                    *native::make_program()
                }
            } else {
                local
            };
            arg = crate::text::reovim_text_skipwhite(arg);
            let mut new = reovim_base::text::strrep_cstr(program, c"$*".as_ptr().cast(), arg);
            if new.is_null() {
                let n = string_len(program);
                let m = string_len(arg);
                new = reovim_xmalloc(n + m + 2).cast();
                ptr::copy_nonoverlapping(program, new, n);
                *new.add(n) = b' ';
                ptr::copy_nonoverlapping(arg, new.add(n + 1), m + 1);
            }
            super::ex_docmd_retired::msg_make(arg);
            reovim_xfree((*cmdline).cast());
            *cmdline = new;
            arg = new;
        }
        arg
    }
}
/// # Safety
/// Current filename/autocommand/script state and returned allocations follow Native modifier contracts.
pub unsafe extern "C-unwind" fn reovim_eval_filename(
    src: *mut u8,
    start: *const u8,
    used: *mut usize,
    line: *mut i32,
    error: *mut *const u8,
    escaped: *mut i32,
    empty_error: bool,
) -> *mut u8 {
    // SAFETY: `src >= start` is a NUL-terminated buffer; `used` and `error` are valid out-pointers.
    unsafe {
        *error = ptr::null();
        if !escaped.is_null() {
            *escaped = 0;
        }
        let spec = reovim_cmdline_variable(src, used);
        if spec < 0 {
            *used = 1;
            return ptr::null_mut();
        }
        if src.cast_const() > start && *src.sub(1) == b'\\' {
            *used = 0;
            let n = string_len(src);
            ptr::copy(src, src.sub(1), n + 1);
            return ptr::null_mut();
        }
        let mut result = c"".as_ptr().cast_mut().cast::<u8>();
        let mut owned = ptr::null_mut();
        let mut valid = id(6);
        let mut tilde = false;
        let mut skip_mod = false;
        let mut number = [0u8; 30];
        let mut length;
        if matches!(spec, 2..=4) {
            length = super::ex_docmd_retired::find_ident_under_cursor(
                (&raw mut result).cast(),
                match spec {
                    2 => id(7),
                    4 => id(8),
                    _ => id(9),
                },
                ptr::null_mut(),
            );
            if length == 0 {
                *error = c"".as_ptr().cast();
                return ptr::null_mut();
            }
        } else {
            match spec {
                0 => {
                    result = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf())
                        .read(reovim_state::typed_refs::buf::FNAME);
                    if result.is_null() {
                        result = c"".as_ptr().cast_mut().cast();
                        valid = 0;
                    } else {
                        tilde = *result == b'~' && *result.add(1) == 0;
                    }
                }
                1 => {
                    if *src.add(1) == b'#' {
                        result = super::ex_docmd_retired::arg_all();
                        owned = result;
                        *used = 2;
                        if !escaped.is_null() {
                            *escaped = 1;
                        }
                        skip_mod = true;
                    } else {
                        let mut p = src.add(1);
                        if *p == b'<' {
                            p = p.add(1);
                        }
                        let n = reovim_getdigits_int(&mut p, false, 0);
                        if p == src.add(2) && *src.add(1) == b'-' {
                            p = p.sub(1);
                        }
                        *used = p.offset_from(src) as usize;
                        if *src.add(1) == b'<' && n != 0 {
                            if *used < 2 {
                                *used = 1;
                                return ptr::null_mut();
                            }
                            result = reovim_tv_list_find_str(
                                super::ex_docmd_retired::reovim_filename_oldfiles(),
                                n - 1,
                            )
                            .cast_mut();
                            if result.is_null() {
                                *error = c"".as_ptr().cast();
                                return ptr::null_mut();
                            }
                        } else {
                            if n == 0 && *src.add(1) == b'<' && *used > 1 {
                                *used = 1;
                            }
                            let b = super::ex_docmd_retired::buflist_findnr(n);
                            if b.is_null() {
                                *error = filename_error_text(0);
                                return ptr::null_mut();
                            }
                            if !line.is_null() {
                                *line = id(10);
                            }
                            result = reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                                .read(reovim_state::typed_refs::buf::FNAME);
                            if result.is_null() {
                                result = c"".as_ptr().cast_mut().cast();
                                valid = 0;
                            } else {
                                tilde = *result == b'~' && *result.add(1) == 0;
                            }
                        }
                    }
                }
                5 => {
                    result = native::cursor_filename(id(11), 1, ptr::null_mut());
                    if result.is_null() {
                        *error = c"".as_ptr().cast();
                        return ptr::null_mut();
                    }
                    owned = result;
                }
                10 => {
                    if !(*native::autocmd_name()).is_null()
                        && reovim_base::editor_globals::autocmd_fname_full() == 0
                    {
                        reovim_base::editor_globals::set_autocmd_fname_full(1);
                        result = full_name_save(*native::autocmd_name(), false);
                        crate::text::reovim_text_strlcpy(
                            *native::autocmd_name(),
                            result,
                            native::PATH_SIZE,
                        );
                        reovim_xfree(result.cast());
                    }
                    result = *native::autocmd_name();
                    if result.is_null() {
                        *error = filename_error_text(1);
                        return ptr::null_mut();
                    }
                    result = super::ex_docmd_retired::path_try_shorten_fname(result);
                }
                11 => {
                    if reovim_base::editor_globals::autocmd_bufnr() <= 0 {
                        *error = filename_error_text(2);
                        return ptr::null_mut();
                    }
                    format_number_slice(
                        &mut number,
                        reovim_base::editor_globals::autocmd_bufnr(),
                        false,
                    );
                    result = number.as_mut_ptr();
                }
                12 => {
                    result = *native::autocmd_match();
                    if result.is_null() {
                        *error = filename_error_text(3);
                        return ptr::null_mut();
                    }
                }
                6 | 8 | 9 => {
                    result = super::ex_docmd_retired::reovim_filename_stack(id(match spec {
                        6 => 12,
                        8 => 13,
                        _ => 14,
                    }));
                    if result.is_null() {
                        *error = filename_error_text(match spec {
                            6 => 4,
                            8 => 5,
                            _ => 6,
                        });
                        return ptr::null_mut();
                    }
                    owned = result;
                }
                7 => {
                    let l = super::ex_docmd_retired::reovim_filename_source_line();
                    if native::sourcing_name().is_null() || l == 0 {
                        *error = filename_error_text(7);
                        return ptr::null_mut();
                    }
                    format_number_slice(
                        &mut number,
                        super::ex_docmd_retired::reovim_filename_source_line(),
                        false,
                    );
                    result = number.as_mut_ptr();
                }
                13 => {
                    let l = (*native::context()).line
                        + super::ex_docmd_retired::reovim_filename_source_line();
                    if l == 0 {
                        *error = filename_error_text(8);
                        return ptr::null_mut();
                    }
                    format_number_slice(
                        &mut number,
                        (*native::context()).line
                            + super::ex_docmd_retired::reovim_filename_source_line(),
                        false,
                    );
                    result = number.as_mut_ptr();
                }
                14 => {
                    if (*native::context()).id <= 0 {
                        *error = filename_error_text(9);
                        return ptr::null_mut();
                    }
                    format_number_slice(&mut number, (*native::context()).id, true);
                    result = number.as_mut_ptr();
                }
                _ => {
                    *error = c"".as_ptr().cast();
                }
            }
            length = string_len(result);
            if *src.add(*used) == b'<' {
                *used += 1;
                let tail_off = path_tail(result).offset_from(result).max(0) as usize;
                length = strip_extension_len(slice::from_raw_parts(result, length), tail_off);
            } else if !skip_mod {
                valid |= native::modify(src, tilde, used, &mut result, &mut owned, &mut length);
                if result.is_null() {
                    *error = c"".as_ptr().cast();
                    return ptr::null_mut();
                }
            }
        }
        if length == 0 || valid != id(6) {
            if empty_error {
                *error = filename_error_text(if valid != id(6) { 10 } else { 11 });
            }
            result = ptr::null_mut();
        } else {
            result = reovim_xmemdupz(result.cast(), length).cast();
        }
        reovim_xfree(owned.cast());
        result
    }
}
/// # Safety
/// Input is terminated; each replacement transfers Native allocation ownership and repositions scan pointers.
pub unsafe extern "C-unwind" fn reovim_expand_sfile(arg: *mut u8) -> *mut u8 {
    // SAFETY: `arg` is a NUL-terminated C string on the editor main thread.
    unsafe {
        let mut result = duplicate(arg);
        let mut p = result;
        while *p != 0 {
            if !slice::from_raw_parts(p, string_len(p)).starts_with(b"<sfile>") {
                p = p.add(1);
                continue;
            }
            let mut used = 0;
            let mut error = ptr::null();
            let replacement = reovim_eval_filename(
                p,
                result,
                &mut used,
                ptr::null_mut(),
                &mut error,
                ptr::null_mut(),
                true,
            );
            if !error.is_null() {
                if *error != 0 {
                    emsg(error);
                }
                reovim_xfree(result.cast());
                return ptr::null_mut();
            }
            if replacement.is_null() {
                p = p.add(used);
                continue;
            }
            let n = string_len(result) - used + string_len(replacement) + 1;
            let new = reovim_xmalloc(n).cast::<u8>();
            let offset = p.offset_from(result) as usize;
            ptr::copy_nonoverlapping(result, new, offset);
            let len = string_len(replacement);
            ptr::copy_nonoverlapping(replacement, new.add(offset), len + 1);
            let resume = string_len(new);
            let tail = p.add(used);
            ptr::copy_nonoverlapping(tail, new.add(resume), string_len(tail) + 1);
            reovim_xfree(replacement.cast());
            reovim_xfree(result.cast());
            result = new;
            p = new.add(resume);
        }
        result
    }
}
/// # Safety
/// Exarg's argument is terminated and regex helper returns a pointer into it or NULL.
pub unsafe extern "C" fn reovim_skip_grep_pattern(e: *mut Exarg) -> *mut u8 {
    // SAFETY: `e` is a valid `Exarg*` with a NUL-terminated `arg` pointer.
    unsafe {
        let mut p = (*e).arg;
        if *p != 0
            && ((15..19).any(|i| (*e).cmdidx == id(i)) || native::grep_internal((*e).cmdidx) != 0)
        {
            p = reovim_vimgrep_pattern(p, ptr::null_mut(), ptr::null_mut());
            if p.is_null() {
                p = (*e).arg;
            }
        }
        p
    }
}
/// # Safety
/// Argument is writable; expression and character callbacks borrow live Native state synchronously.
pub unsafe extern "C-unwind" fn reovim_separate_nextcmd(e: *mut Exarg) {
    // SAFETY: `e` is a valid `Exarg*` with a writable NUL-terminated `arg` buffer.
    unsafe {
        let mut p = reovim_skip_grep_pattern(e);
        while *p != 0 {
            if *p == 22 {
                if (*e).argt & (id(19) | id(20)) as u32 != 0 {
                    p = p.add(1);
                } else {
                    ptr::copy(p.add(1), p, string_len(p.add(1)) + 1);
                }
                if *p == 0 {
                    break;
                }
            } else if *p == b'`' && *p.add(1) == b'=' && (*e).argt & id(20) as u32 != 0 {
                p = p.add(2);
                super::ex_docmd_retired::skip_expr((&raw mut p).cast(), ptr::null_mut());
                if *p == 0 {
                    break;
                }
            } else if (*p == b'"'
                && (*e).argt & id(21) as u32 == 0
                && ((*e).cmdidx != id(22) || p != (*e).arg)
                && ((*e).cmdidx != id(23) || p != (*e).arg.add(1) || *p.sub(1) != b'@'))
                || (*p == b'|' && !(24..27).any(|i| (*e).cmdidx == id(i)))
                || *p == b'\n'
            {
                // The preceding byte belongs to the command prefix even when p equals arg.
                let cpo = *native::cpoptions();
                if (!slice::from_raw_parts(cpo, string_len(cpo)).contains(&(id(27) as u8))
                    || (*e).argt & id(19) as u32 == 0)
                    && *p.sub(1) == b'\\'
                {
                    ptr::copy(p, p.sub(1), string_len(p) + 1);
                    p = p.sub(1);
                } else {
                    (*e).nextcmd = reovim_cmd_check_nextcmd(p);
                    *p = 0;
                    break;
                }
            }
            p = p.add(utfc_ptr2len(p) as usize);
        }
        if (*e).argt & id(21) as u32 == 0 {
            super::ex_docmd_retired::del_trailing_spaces((*e).arg);
        }
    }
}
/// # Safety
/// Wildcard and evaluation callbacks retain original option and command-line mutation order.
pub unsafe extern "C-unwind" fn reovim_expand_filename(
    e: *mut Exarg,
    cmdline: *mut *mut u8,
    error: *mut *const u8,
) -> i32 {
    // SAFETY: `e`, `*cmdline`, and `error` are valid pointers on the editor main thread.
    unsafe {
        let mut p = reovim_skip_grep_pattern(e);
        let mut wild = super::ex_docmd_retired::path_has_wildcard(p);
        while *p != 0 {
            if *p == b'`' && *p.add(1) == b'=' {
                p = p.add(2);
                super::ex_docmd_retired::skip_expr((&raw mut p).cast(), ptr::null_mut());
                if *p == b'`' {
                    p = p.add(1);
                }
                continue;
            }
            if !matches!(*p, b'%' | b'#' | b'<') {
                p = p.add(1);
                continue;
            }
            let mut used = 0;
            let mut escaped = 0;
            let mut repl = reovim_eval_filename(
                p,
                (*e).arg,
                &mut used,
                ptr::addr_of_mut!((*e).do_ecmd_lnum),
                error,
                &mut escaped,
                true,
            );
            if !(*error).is_null() {
                return 0;
            }
            if repl.is_null() {
                p = p.add(used);
                continue;
            }
            let repl_slice = slice::from_raw_parts(repl, string_len(repl));
            if repl_slice.contains(&b'$') || repl_slice.contains(&b'~') {
                let old = repl;
                repl = super::ex_docmd_retired::expand_env_save(repl);
                reovim_xfree(old.cast());
            }
            if (*e).usefilter == 0
                && escaped == 0
                && !((0..6).any(|i| (*e).cmdidx == id(i))
                    || (*e).cmdidx == id(28)
                    || (*e).cmdidx == id(29))
                && (*e).argt & id(30) as u32 == 0
            {
                let esc = *native::escape_chars();
                let esc_slice = slice::from_raw_parts(esc, string_len(esc));
                let repl_slice = slice::from_raw_parts(repl, string_len(repl));
                if repl_slice.iter().any(|b| esc_slice.contains(b)) {
                    let old = repl;
                    repl = super::ex_docmd_retired::vim_strsave_escaped(repl, esc);
                    reovim_xfree(old.cast());
                }
            }
            if ((*e).usefilter != 0 || (*e).cmdidx == id(28) || (*e).cmdidx == id(29))
                && slice::from_raw_parts(repl, string_len(repl)).contains(&b'!')
            {
                let old = repl;
                repl = super::ex_docmd_retired::vim_strsave_escaped(repl, c"!".as_ptr().cast());
                reovim_xfree(old.cast());
            }
            p = reovim_replace_cmdline(e, p, used, repl, cmdline);
            reovim_xfree(repl.cast());
        }
        if (*e).argt & id(30) as u32 != 0 && (*e).usefilter == 0 {
            if wild {
                let arg_slice = slice::from_raw_parts((*e).arg, string_len((*e).arg));
                if arg_slice.contains(&b'$') || arg_slice.contains(&b'~') {
                    super::ex_docmd_retired::expand_env_esc(
                        (*e).arg,
                        native::name(),
                        native::PATH_SIZE as i32,
                        true,
                        true,
                        ptr::null_mut(),
                    );
                    wild = super::ex_docmd_retired::path_has_wildcard(native::name());
                    p = native::name();
                } else {
                    p = ptr::null_mut();
                }
                if !p.is_null() {
                    reovim_replace_cmdline(e, (*e).arg, string_len((*e).arg), p, cmdline);
                }
            }
            if !cfg!(unix) || !wild {
                super::ex_docmd_retired::backslash_halve((*e).arg);
            }
            if wild {
                let flags = id(31)
                    + if *native::wildcard_ignore_case() != 0 {
                        id(32)
                    } else {
                        0
                    };
                p = super::ex_docmd_retired::reovim_filename_expand_one(
                    (*e).arg,
                    id(33),
                    flags,
                    id(34),
                );
                if p.is_null() {
                    return 0;
                }
                reovim_replace_cmdline(e, (*e).arg, string_len((*e).arg), p, cmdline);
                reovim_xfree(p.cast());
            }
        }
        1
    }
}
fn list_len(list: Option<&List>) -> i32 {
    list.map_or(0, |l| l.len)
}
/// # Safety
/// Callback selection borrows current buffer/global option storage.
pub fn reovim_find_callback() -> *mut Callback {
    // SAFETY: Main-thread `curbuf` findfunc option slots are initialized.
    unsafe {
        if *reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf())
            .read(reovim_state::typed_refs::buf::FIND_FUNCTION)
            != 0
        {
            buf()
                .cast::<u8>()
                .add(crate::value::window::CLEANUP_B_FFU_CB)
                .cast::<Callback>()
        } else {
            native::find_callback()
        }
    }
}
/// # Safety
/// Callback invocation may reenter; original script context and textlock are restored before result processing.
pub unsafe extern "C-unwind" fn reovim_call_findfunc(pattern: *mut u8, complete: i32) -> *mut List {
    // SAFETY: `pattern` is NUL-terminated and main-thread findfunc callback state is initialized.
    unsafe {
        let saved = *native::context();
        let mut args = [super::ex_docmd_retired::empty_value(); 3];
        args[0].kind = 2;
        args[0].data.string = pattern;
        args[1].kind = 7;
        args[1].data.small = complete;
        args[2].kind = 0;
        *native::textlock() += 1;
        let context = super::ex_docmd_retired::get_option_sctx(id(35));
        if !context.is_null() {
            *native::context() = *context.cast();
        }
        let cb = reovim_find_callback();
        let mut result = super::ex_docmd_retired::empty_value();
        let status = native::callback_call(cb, 2, args.as_mut_ptr(), &raw mut result);
        *native::context() = saved;
        *native::textlock() -= 1;
        let mut list = ptr::null_mut();
        if status {
            if result.kind == 4 {
                list = reovim_tv_list_copy(
                    ptr::null(),
                    result.data.list,
                    false,
                    super::ex_docmd_retired::get_copyID(),
                );
            } else {
                emsg(filename_error_text(12));
            }
            super::ex_docmd_retired::tv_clear((&raw mut result).cast());
        }
        list
    }
}
/// # Safety
/// Output matches own duplicated strings; callback result list is consumed once.
pub unsafe extern "C-unwind" fn reovim_expand_findfunc(
    pattern: *mut u8,
    files: *mut *mut *mut u8,
    count: *mut i32,
) -> i32 {
    // SAFETY: `pattern` is NUL-terminated and `files`/`count` are valid writable out-pointers.
    unsafe {
        *count = 0;
        *files = ptr::null_mut();
        let list = reovim_call_findfunc(pattern, 1);
        if list.is_null() {
            return 0;
        }
        let len = list_len(list.as_ref());
        if len == 0 {
            reovim_tv_list_free(list);
            return 0;
        }
        *files = reovim_xmalloc(mem::size_of::<*mut u8>() * len as usize).cast();
        let mut index = 0;
        let mut item = (*list).first;
        while !item.is_null() {
            if (*item).value.kind == 2 {
                *(*files).add(index) = duplicate((*item).value.data.string);
                index += 1;
            }
            item = (*item).next;
        }
        *count = index as i32;
        reovim_tv_list_free(list);
        1
    }
}
/// # Safety
/// Pattern storage is writable through the temporary terminator and restored after callback/error processing.
pub unsafe extern "C-unwind" fn reovim_findfunc_file(
    arg: *mut u8,
    len: usize,
    count: i32,
) -> *mut u8 {
    // SAFETY: `arg` is writable at `arg[len]` and NUL-terminated after restoring `old`.
    unsafe {
        let old = *arg.add(len);
        *arg.add(len) = 0;
        let list = reovim_call_findfunc(arg, 0);
        let n = list_len(list.as_ref());
        let mut result = ptr::null_mut();
        if n == 0 {
            semsg_fmt(
                c"E345: Can't find file \"%s\" in path".as_ptr().cast(),
                &[FormatArg::Str(arg)],
            );
        } else if count > n {
            semsg_fmt(
                c"E347: No more file \"%s\" found in path".as_ptr().cast(),
                &[FormatArg::Str(arg)],
            );
        } else {
            let item = reovim_tv_list_find(list, count - 1);
            if !item.is_null() && (*item).value.kind == 2 {
                result = duplicate((*item).value.data.string);
            }
        }
        if !list.is_null() {
            reovim_tv_list_free(list);
        }
        *arg.add(len) = old;
        result
    }
}
pub(crate) extern "C" fn reovim_set_findfunc(args: *mut c_void) -> *const u8 {
    // SAFETY: `args` is a live option-set argument pointer on the editor main thread.
    unsafe {
        const OPTSET_BUF_OFFSET: usize = 80;
        const OPTSET_FLAGS_OFFSET: usize = 12;
        let b = *args
            .cast::<u8>()
            .add(OPTSET_BUF_OFFSET)
            .cast::<*mut c_void>();
        let flags = *args.cast::<u8>().add(OPTSET_FLAGS_OFFSET).cast::<i32>();
        let cb_slot = b
            .cast::<u8>()
            .add(crate::value::window::CLEANUP_B_FFU_CB)
            .cast::<Callback>();
        let status = if flags & id(36) != 0 {
            native::set_callback(
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                    .read(reovim_state::typed_refs::buf::FIND_FUNCTION),
                cb_slot,
            )
        } else {
            let status = native::set_callback(*native::find_option(), native::find_callback());
            if flags & id(37) == 0 {
                native::free_callback(cb_slot);
            }
            status
        };
        if status == 0 {
            return filename_error_text(13);
        }
        let var = (*args.cast::<*mut c_void>()).cast::<*mut u8>();
        let name = super::ex_docmd_retired::get_scriptlocal_funcname(*var);
        if !name.is_null() {
            free_string_option(*var);
            *var = name;
        }
        ptr::null()
    }
}
pub extern "C" fn reovim_free_findfunc() {
    native::free_callback(native::find_callback());
}
pub extern "C" fn reovim_ref_findfunc(copy: i32) -> bool {
    native::reference(
        native::find_callback(),
        copy,
        ptr::null_mut(),
        ptr::null_mut(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_number_slice_handles_plain_negative_and_snr() {
        let mut buf = [0u8; 32];
        let n = format_number_slice(&mut buf, 42, false);
        assert_eq!(&buf[..n], b"42");
        assert_eq!(buf[n], 0);

        let n = format_number_slice(&mut buf, -7, false);
        assert_eq!(&buf[..n], b"-7");

        let n = format_number_slice(&mut buf, i32::MIN, false);
        assert_eq!(&buf[..n], b"-2147483648");

        let n = format_number_slice(&mut buf, 12, true);
        assert_eq!(&buf[..n], b"<SNR>12_");

        let mut small = [0xFFu8; 6];
        let n = format_number_slice(&mut small, 12, true);
        assert_eq!(n, 5);
        assert_eq!(&small, b"<SNR>\0");
    }

    #[test]
    fn match_cmdline_variable_recognizes_all_specifiers() {
        assert_eq!(match_cmdline_variable(b"%:p"), Some((0, 1)));
        assert_eq!(match_cmdline_variable(b"#2"), Some((1, 1)));
        assert_eq!(match_cmdline_variable(b"<cword>"), Some((2, 7)));
        assert_eq!(match_cmdline_variable(b"<cWORD>x"), Some((3, 7)));
        assert_eq!(match_cmdline_variable(b"<sfile>:h"), Some((6, 7)));
        assert_eq!(match_cmdline_variable(b"<SID>foo"), Some((14, 5)));
        assert_eq!(match_cmdline_variable(b"<unknown>"), None);
        assert_eq!(match_cmdline_variable(b""), None);
    }

    #[test]
    fn argopt_value_getter_index_matches_suffixes() {
        assert_eq!(argopt_value_getter_index(b"e ++ff"), Some(0));
        assert_eq!(argopt_value_getter_index(b"e ++fileformat"), Some(0));
        assert_eq!(argopt_value_getter_index(b"e ++enc"), Some(1));
        assert_eq!(argopt_value_getter_index(b"e ++encoding"), Some(1));
        assert_eq!(argopt_value_getter_index(b"e ++bad"), Some(2));
        assert_eq!(argopt_value_getter_index(b"e ++bin"), None);
        assert_eq!(argopt_value_getter_index(b""), None);
    }

    #[test]
    fn append_command_into_formats_nbsp_utf8_and_truncation() {
        let mut buf = [0u8; 64];
        buf[..4].copy_from_slice(b"E492");
        append_command_into(&mut buf, b"foo\xc2\xa0bar");
        let end = buf.iter().position(|&b| b == 0).unwrap();
        assert_eq!(&buf[..end], b"E492: foo<a0>bar");

        let mut long_buf = [0u8; 120];
        long_buf[..25].fill(b'x');
        append_command_into(&mut long_buf, b"cmd");
        let end = long_buf.iter().position(|&b| b == 0).unwrap();
        assert_eq!(&long_buf[..end], b"xxxxxxxxxxxxxxxxxxxx...: cmd");
    }

    #[test]
    fn strip_extension_len_strips_only_after_tail_offset() {
        assert_eq!(strip_extension_len(b"dir.d/file.txt", 6), 10);
        assert_eq!(strip_extension_len(b"dir.d/file", 6), 10);
        assert_eq!(strip_extension_len(b"a.b.c", 0), 3);
    }
}
