//! Command filename substitutions and findfunc callbacks retain Native reentry/ownership contracts.
use super::{
    arguments::reovim_cmd_check_nextcmd, ex_docmd_retired::filename_native as native,
    ranges::Exarg, substitution::reovim_vimgrep_pattern,
};
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc, reovim_xmemdupz},
    message::{emsg, emsg_cstr},
    options::strings::free_string_option,
    os_shell::utfc_ptr2len,
    paths::{full_name_save, native::path_tail_slice},
    value::{
        BOOL, Callback, List, Payload, STRING, Value, reovim_tv_list_copy, reovim_tv_list_find,
        reovim_tv_list_find_str, reovim_tv_list_free,
    },
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr, slice,
};
use reovim_base::editor_globals::SharedCStr;
use reovim_base::options_consts::{EXPAND_LINE, EXPAND_PATTERN, EXPAND_PATTERN_LENGTH, OptionSet};
use reovim_features::safe_facade::{ListRef, TypvalMut, TypvalRef};
use reovim_state::typed_refs::{FieldOffset, LiveBuffer, buf};
pub(super) fn filename_error_cstr(kind: i32) -> &'static CStr {
    match kind {
        0 => c"E194: No alternate file name to substitute for '#'",
        1 => c"E495: No autocommand file name to substitute for \"<afile>\"",
        2 => c"E496: No autocommand buffer number to substitute for \"<abuf>\"",
        3 => c"E497: No autocommand match name to substitute for \"<amatch>\"",
        4 => c"E498: No :source file name to substitute for \"<sfile>\"",
        5 => c"E489: No call stack to substitute for \"<stack>\"",
        6 => c"E1274: No script file name to substitute for \"<script>\"",
        7 => c"E842: No line number to use for \"<slnum>\"",
        8 => c"E961: No line number to use for \"<sflnum>\"",
        9 => c"E81: Using <SID> not in a script context",
        10 => c"E499: Empty file name for '%' or '#', only works with \":p:h\"",
        11 => c"E500: Evaluates to an empty string",
        12 => c"E1514: 'findfunc' did not return a List type",
        14 => c"E523: Not allowed here",
        15 => c"E192: Recursive use of :normal too deep",
        16 => c"E25: Nvim does not have a built-in GUI",
        _ => c"E474: Invalid argument",
    }
}
pub(super) fn filename_error_text(kind: i32) -> *const u8 {
    filename_error_cstr(kind).as_ptr().cast()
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

use native::id;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArgoptAction {
    None,
    ValueGetter(usize),
    FileFormatEquals,
    DefaultArgopt,
}

fn classify_argopt(
    before_pattern: Option<&[u8]>,
    pat_len: usize,
    pat_bytes: &[u8],
) -> ArgoptAction {
    if let Some(prefix) = before_pattern
        && let Some(before_eq) = prefix.strip_suffix(b"=")
    {
        return match argopt_value_getter_index(before_eq) {
            Some(index) => ArgoptAction::ValueGetter(index),
            None => ArgoptAction::None,
        };
    }
    if pat_len == 2 && pat_bytes.starts_with(b"ff") {
        ArgoptAction::FileFormatEquals
    } else {
        ArgoptAction::DefaultArgopt
    }
}

/// # Safety
/// Source is terminated; used points to writable storage and remains unchanged on no match.
pub unsafe extern "C" fn reovim_cmdline_variable(src: *const u8, used: *mut usize) -> isize {
    // SAFETY: `src` is a valid NUL-terminated C string and `used` is writable on match.
    unsafe {
        let bytes = CStr::from_ptr(src.cast()).to_bytes();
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
        let xp_bytes = xp.cast::<u8>();
        let pattern = xp_bytes.add(EXPAND_PATTERN).cast::<*mut u8>().read();
        let line = xp_bytes.add(EXPAND_LINE).cast::<*mut u8>().read();
        let pat_len = xp_bytes.add(EXPAND_PATTERN_LENGTH).cast::<usize>().read();
        let before_pattern = (pattern > line)
            .then(|| slice::from_raw_parts(line, pattern.offset_from(line) as usize));
        let pat_bytes = CStr::from_ptr(pattern.cast()).to_bytes();
        match classify_argopt(before_pattern, pat_len, pat_bytes) {
            ArgoptAction::None => 0,
            ArgoptAction::ValueGetter(index) => {
                let getter = super::ex_docmd_retired::ARGOPT_GETTERS[index];
                crate::upcalls_features::reovim_upcall_feat_cmp_expand_generic(
                    pat, xp, regex, matches, count, getter, false,
                );
                1
            }
            ArgoptAction::FileFormatEquals => {
                const FILEFORMAT_EQ: &[u8] = b"fileformat=";
                *matches = reovim_xmalloc(mem::size_of::<*mut u8>()).cast();
                *count = 1;
                **matches =
                    reovim_xmemdupz(FILEFORMAT_EQ.as_ptr().cast(), FILEFORMAT_EQ.len()).cast();
                1
            }
            ArgoptAction::DefaultArgopt => {
                crate::upcalls_features::reovim_upcall_feat_cmp_expand_generic(
                    pat,
                    xp,
                    regex,
                    matches,
                    count,
                    super::ex_docmd_retired::ARGOPT_GETTERS[3],
                    false,
                );
                1
            }
        }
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
#[inline]
fn adjust_arg_offset(
    old_offset: isize,
    replace_offset: usize,
    source_len: usize,
    repl_len: usize,
) -> isize {
    if replace_offset >= old_offset as usize {
        old_offset
    } else {
        old_offset + repl_len.wrapping_sub(source_len) as isize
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
        let e = &mut *e;
        let old_cmdline = *cmdline;
        let repl_bytes = CStr::from_ptr(replacement.cast()).to_bytes();
        let len = repl_bytes.len();
        let offset = src.offset_from(old_cmdline) as usize;
        let tail_ptr = src.add(source_len);
        let tail_bytes = CStr::from_ptr(tail_ptr.cast()).to_bytes();
        let next_bytes = if e.nextcmd.is_null() {
            None
        } else {
            Some(CStr::from_ptr(e.nextcmd.cast()).to_bytes())
        };
        let next_len = next_bytes.map_or(0, <[u8]>::len);
        let total_alloc = offset + tail_bytes.len() + len + 3 + next_len;
        let new = reovim_xmalloc(total_alloc).cast::<u8>();
        let next_start = {
            let new_buf = slice::from_raw_parts_mut(new, total_alloc);
            new_buf[..offset].copy_from_slice(slice::from_raw_parts(old_cmdline, offset));
            new_buf[offset..offset + len].copy_from_slice(repl_bytes);
            let tail_end = offset + len + tail_bytes.len() + 1;
            new_buf[offset + len..tail_end]
                .copy_from_slice(slice::from_raw_parts(tail_ptr, tail_bytes.len() + 1));
            next_bytes.map(|next| {
                let start = new_buf[..tail_end]
                    .iter()
                    .position(|&b| b == 0)
                    .map_or(tail_end, |i| i + 1);
                new_buf[start..start + next.len()].copy_from_slice(next);
                new_buf[start + next.len()] = 0;
                start
            })
        };
        let resume = new.add(offset + len);
        if let Some(start) = next_start {
            e.nextcmd = new.add(start);
        }
        e.cmd = new.offset(e.cmd.offset_from(old_cmdline));
        e.arg = new.offset(e.arg.offset_from(old_cmdline));
        if e.argc > 0 && !e.args.is_null() {
            for arg in slice::from_raw_parts_mut(e.args, e.argc) {
                let old = (*arg).offset_from(old_cmdline);
                *arg = new.offset(adjust_arg_offset(old, offset, source_len, len));
            }
        }
        if !e.do_ecmd_cmd.is_null() && e.do_ecmd_cmd != native::dollar_command() {
            e.do_ecmd_cmd = new.offset(e.do_ecmd_cmd.offset_from(old_cmdline));
        }
        // `do_cmdline` frees the line it runs from when the command is done.
        if old_cmdline != e.line_kept {
            reovim_xfree(old_cmdline.cast());
        }
        e.line_end = ptr::null_mut();
        *cmdline = new;
        resume
    }
}

fn format_makeprg_command(program: &[u8], arg: &[u8]) -> Vec<u8> {
    if let Some(replaced) = reovim_base::text::strrep_bytes(program, b"$*", arg) {
        return replaced;
    }
    let mut out = Vec::with_capacity(program.len() + 1 + arg.len());
    out.extend_from_slice(program);
    out.push(b' ');
    out.extend_from_slice(arg);
    out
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
        let cmdidx = (*e).cmdidx;
        let grep = (0..4).any(|i| cmdidx == id(i));
        if (grep || cmdidx == id(4) || cmdidx == id(5)) && native::grep_internal(cmdidx) == 0 {
            let cur = crate::value::window::host::curbuf_live().expect("curbuf is non-null");
            let local = cur.read_cstr_bytes(FieldOffset::new(if grep {
                crate::value::window::CLEANUP_B_P_GP
            } else {
                crate::value::window::CLEANUP_B_P_MP
            }));
            let global = if grep {
                &reovim_base::option_values::GREPPRG
            } else {
                &reovim_base::option_values::MAKEPRG
            }
            .read();
            let program = if local.is_empty() {
                global.to_bytes()
            } else {
                local
            };
            arg = crate::text::reovim_text_skipwhite(arg);
            let arg_bytes = CStr::from_ptr(arg.cast()).to_bytes();
            let formatted = format_makeprg_command(program, arg_bytes);
            let new = reovim_xmemdupz(formatted.as_ptr().cast(), formatted.len()).cast::<u8>();
            super::ex_docmd_retired::msg_make(arg);
            // `do_cmdline` frees the line it runs from when the command is done.
            if *cmdline != (*e).line_kept {
                reovim_xfree((*cmdline).cast());
            }
            (*e).line_end = ptr::null_mut();
            *cmdline = new;
            arg = new;
        }
        arg
    }
}

/// Parses `#` / `#<` / `#N` / `#<N` filename specifiers.
/// Returns `(index, used_bytes, is_oldfiles)`.
fn parse_hash_spec(src: &[u8]) -> (i32, usize, bool) {
    let is_oldfiles = src.get(1) == Some(&b'<');
    let start = if is_oldfiles { 2 } else { 1 };
    let (n, consumed) = reovim_base::text::getdigits_i32_bytes(&src[start..], false, 0);
    let mut used = start + consumed;
    if used == 2 && src.get(1) == Some(&b'-') {
        used = 1;
    }
    (n, used, is_oldfiles)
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
        let src_bytes = CStr::from_ptr(src.cast()).to_bytes();
        let Some((spec, matched_len)) = match_cmdline_variable(src_bytes) else {
            *used = 1;
            return ptr::null_mut();
        };
        *used = matched_len;
        if src.cast_const() > start && *src.sub(1) == b'\\' {
            *used = 0;
            ptr::copy(src, src.sub(1), src_bytes.len() + 1);
            return ptr::null_mut();
        }
        let mut result = c"".as_ptr().cast_mut().cast::<u8>();
        let mut owned = ptr::null_mut();
        let mut valid = id(6);
        let mut tilde = false;
        let mut skip_mod = false;
        let mut number = [0u8; 30];
        let held_name;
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
                    let cur =
                        crate::value::window::host::curbuf_live().expect("curbuf is non-null");
                    let fname = cur.read(buf::FNAME);
                    if fname.is_null() {
                        result = c"".as_ptr().cast_mut().cast();
                        valid = 0;
                    } else {
                        result = fname;
                        tilde = cur.read_cstr_bytes(buf::FNAME) == b"~";
                    }
                }
                1 => {
                    if src_bytes.get(1) == Some(&b'#') {
                        result = super::ex_docmd_retired::arg_all();
                        owned = result;
                        *used = 2;
                        if !escaped.is_null() {
                            *escaped = 1;
                        }
                        skip_mod = true;
                    } else {
                        let (n, parsed_used, is_oldfiles) = parse_hash_spec(src_bytes);
                        *used = parsed_used;
                        if is_oldfiles && n != 0 {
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
                            if n == 0 && is_oldfiles && *used > 1 {
                                *used = 1;
                            }
                            let Some(live_b) =
                                LiveBuffer::from_raw(super::ex_docmd_retired::buflist_findnr(n))
                            else {
                                *error = filename_error_text(0);
                                return ptr::null_mut();
                            };
                            if !line.is_null() {
                                *line = id(10);
                            }
                            let fname = live_b.read(buf::FNAME);
                            if fname.is_null() {
                                result = c"".as_ptr().cast_mut().cast();
                                valid = 0;
                            } else {
                                result = fname;
                                tilde = live_b.read_cstr_bytes(buf::FNAME) == b"~";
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
                    held_name = afile();
                    let Some(name) = &held_name else {
                        *error = filename_error_text(1);
                        return ptr::null_mut();
                    };
                    result = super::ex_docmd_retired::path_try_shorten_fname(
                        name.as_c_str().as_ptr().cast_mut().cast(),
                    );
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
                    held_name = reovim_base::editor_globals::AUTOCMD_MATCH.get();
                    let Some(name) = &held_name else {
                        *error = filename_error_text(3);
                        return ptr::null_mut();
                    };
                    result = name.as_c_str().as_ptr().cast_mut().cast();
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
                    format_number_slice(&mut number, l, false);
                    result = number.as_mut_ptr();
                }
                13 => {
                    let l = (*native::context()).line
                        + super::ex_docmd_retired::reovim_filename_source_line();
                    if l == 0 {
                        *error = filename_error_text(8);
                        return ptr::null_mut();
                    }
                    format_number_slice(&mut number, l, false);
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
            let result_bytes = CStr::from_ptr(result.cast()).to_bytes();
            length = result_bytes.len();
            if *src.add(*used) == b'<' {
                *used += 1;
                let tail_off = result_bytes.len() - path_tail_slice(result_bytes).len();
                length = strip_extension_len(result_bytes, tail_off);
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
/// `<afile>`: the autocommand file name, turned into a full path on first use
/// (postponed by the autocommand to avoid the delay when `<afile>` is unused).
fn afile() -> Option<SharedCStr> {
    let name = reovim_base::editor_globals::AUTOCMD_FNAME.get()?;
    if reovim_base::editor_globals::autocmd_fname_full() != 0 {
        return Some(name);
    }
    reovim_base::editor_globals::set_autocmd_fname_full(1);
    let full = crate::paths::resolve::save_full_name_bytes(
        name.as_c_str(),
        false,
        crate::paths::HOST_PATH_FLAGS,
    );
    let full = CStr::from_bytes_until_nul(&full).map_or(&[][..], CStr::to_bytes);
    // Cut to the `xstrlcpy(autocmd_fname, full, MAXPATHL)` capacity.
    let [full_name] = SharedCStr::pack(
        [Some(&full[..full.len().min(native::PATH_SIZE - 1)])],
        |_, _| {},
    );
    let name = full_name.expect("a present name is packed");
    reovim_base::editor_globals::AUTOCMD_FNAME.replace(Some(name.clone()));
    Some(name)
}
/// # Safety
/// Input is terminated; each replacement transfers Native allocation ownership and repositions scan pointers.
pub unsafe extern "C-unwind" fn reovim_expand_sfile(arg: *mut u8) -> *mut u8 {
    // SAFETY: `arg` is a NUL-terminated C string on the editor main thread.
    unsafe {
        let mut buf = CStr::from_ptr(arg.cast()).to_bytes().to_vec();
        buf.push(0);
        let mut pos = 0usize;
        while pos < buf.len() - 1 {
            if !buf[pos..buf.len() - 1].starts_with(b"<sfile>") {
                pos += 1;
                continue;
            }
            let mut used = 0;
            let mut error = ptr::null();
            let start_ptr = buf.as_ptr();
            let cur_ptr = buf.as_mut_ptr().add(pos);
            let replacement = reovim_eval_filename(
                cur_ptr,
                start_ptr,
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
                return ptr::null_mut();
            }
            if replacement.is_null() {
                if used == 0 {
                    let new_len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len() - 1);
                    buf.truncate(new_len + 1);
                } else {
                    pos += used;
                }
                continue;
            }
            let repl_bytes = CStr::from_ptr(replacement.cast()).to_bytes();
            let repl_len = repl_bytes.len();
            buf.splice(pos..pos + used, repl_bytes.iter().copied());
            reovim_xfree(replacement.cast());
            pos += repl_len;
        }
        reovim_xmemdupz(buf.as_ptr().cast(), buf.len() - 1).cast()
    }
}

fn skip_grep_pattern(e: &Exarg, arg_nonempty: bool) -> *mut u8 {
    let mut p = e.arg;
    if arg_nonempty && ((15..19).any(|i| e.cmdidx == id(i)) || native::grep_internal(e.cmdidx) != 0)
    {
        p = reovim_vimgrep_pattern(p, ptr::null_mut(), ptr::null_mut());
        if p.is_null() {
            p = e.arg;
        }
    }
    p
}

fn is_nextcmd_separator(
    byte: u8,
    cmdidx: i32,
    argt: u32,
    at_arg_start: bool,
    at_at_prefix: bool,
) -> bool {
    (byte == b'"'
        && argt & id(21) as u32 == 0
        && (cmdidx != id(22) || !at_arg_start)
        && (cmdidx != id(23) || !at_at_prefix))
        || (byte == b'|' && !(24..27).any(|i| cmdidx == id(i)))
        || byte == b'\n'
}

/// Takes the byte at `p` out of the command's line.
///
/// # Safety
/// `p` is in the writable line of `e`, before its NUL.
pub(super) unsafe fn drop_byte(e: &mut Exarg, p: *mut u8) {
    // SAFETY: the bytes from `p` through the NUL are one writable allocation.
    unsafe {
        let len = if e.line_end.is_null() {
            CStr::from_ptr(p.cast()).count_bytes()
        } else {
            e.line_end = e.line_end.sub(1);
            e.line_end.offset_from(p) as usize + 1
        };
        ptr::copy(p.add(1), p, len);
    }
}

/// # Safety
/// Returns the NUL that ends the line, and with it the next command, or null when it is not known.
/// Argument is writable; expression and character callbacks borrow live Native state synchronously.
pub unsafe extern "C-unwind" fn reovim_separate_nextcmd(e: *mut Exarg) -> *mut u8 {
    // SAFETY: `e` is a valid `Exarg*` with a writable NUL-terminated `arg` buffer.
    unsafe {
        let e_ref = &mut *e;
        let mut p = skip_grep_pattern(e_ref, !e_ref.arg.is_null() && *e_ref.arg != 0);
        while *p != 0 {
            if *p == 22 {
                if e_ref.argt & (id(19) | id(20)) as u32 != 0 {
                    p = p.add(1);
                } else {
                    drop_byte(e_ref, p);
                }
                if *p == 0 {
                    break;
                }
            } else if *p == b'`' && *p.add(1) == b'=' && e_ref.argt & id(20) as u32 != 0 {
                p = p.add(2);
                super::ex_docmd_retired::skip_expr((&raw mut p).cast(), ptr::null_mut());
                if *p == 0 {
                    break;
                }
            } else if is_nextcmd_separator(
                *p,
                e_ref.cmdidx,
                e_ref.argt,
                p == e_ref.arg,
                p == e_ref.arg.add(1) && *e_ref.arg == b'@',
            ) {
                // The preceding byte belongs to the command prefix even when p equals arg.
                if (!reovim_base::option_values::CPOPTIONS.has_flag(id(27) as u8)
                    || e_ref.argt & id(19) as u32 == 0)
                    && *p.sub(1) == b'\\'
                {
                    p = p.sub(1);
                    drop_byte(e_ref, p);
                } else {
                    e_ref.nextcmd = reovim_cmd_check_nextcmd(p);
                    *p = 0;
                    break;
                }
            }
            p = p.add(utfc_ptr2len(p) as usize);
        }
        // The argument may end before the line now.
        let line_end = core::mem::replace(&mut e_ref.line_end, ptr::null_mut());
        if e_ref.argt & id(21) as u32 == 0 {
            super::ex_docmd_retired::del_trailing_spaces(e_ref.arg);
        }
        line_end
    }
}

fn should_escape_filename_chars(cmdidx: i32, usefilter: i32, argt: u32, escaped: i32) -> bool {
    usefilter == 0
        && escaped == 0
        && !((0..6).any(|i| cmdidx == id(i)) || cmdidx == id(28) || cmdidx == id(29))
        && argt & id(30) as u32 == 0
}

fn should_escape_bang(cmdidx: i32, usefilter: i32) -> bool {
    usefilter != 0 || cmdidx == id(28) || cmdidx == id(29)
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
        let mut p = skip_grep_pattern(&*e, !(*e).arg.is_null() && *(*e).arg != 0);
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
            let repl_slice = CStr::from_ptr(repl.cast()).to_bytes();
            if repl_slice.contains(&b'$') || repl_slice.contains(&b'~') {
                let old = repl;
                repl = super::ex_docmd_retired::expand_env_save(repl);
                reovim_xfree(old.cast());
            }
            if should_escape_filename_chars((*e).cmdidx, (*e).usefilter, (*e).argt, escaped) {
                let esc = native::escape_chars();
                let esc_slice = esc.to_bytes();
                let repl_slice = CStr::from_ptr(repl.cast()).to_bytes();
                if repl_slice.iter().any(|b| esc_slice.contains(b)) {
                    let old = repl;
                    repl = super::ex_docmd_retired::vim_strsave_escaped(repl, esc.as_ptr().cast());
                    reovim_xfree(old.cast());
                }
            }
            if should_escape_bang((*e).cmdidx, (*e).usefilter)
                && CStr::from_ptr(repl.cast()).to_bytes().contains(&b'!')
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
                let arg_bytes = CStr::from_ptr((*e).arg.cast()).to_bytes();
                if arg_bytes.contains(&b'$') || arg_bytes.contains(&b'~') {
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
                    let arg_len = CStr::from_ptr((*e).arg.cast()).count_bytes();
                    reovim_replace_cmdline(e, (*e).arg, arg_len, p, cmdline);
                }
            }
            if !cfg!(unix) || !wild {
                super::ex_docmd_retired::backslash_halve((*e).arg);
            }
            if wild {
                let flags = id(31)
                    + if reovim_base::option_values::WILDIGNORECASE.get() {
                        id(32)
                    } else {
                        0
                    };
                p = crate::upcalls_features::reovim_upcall_feat_cmp_expand_text(
                    id(33),
                    CStr::from_ptr((*e).arg.cast()),
                    flags,
                    id(34),
                );
                if p.is_null() {
                    return 0;
                }
                let arg_len = CStr::from_ptr((*e).arg.cast()).count_bytes();
                reovim_replace_cmdline(e, (*e).arg, arg_len, p, cmdline);
                reovim_xfree(p.cast());
            }
        }
        1
    }
}
/// Selects the buffer-local or global `findfunc` callback slot.
pub fn reovim_find_callback() -> *mut Callback {
    let cur = crate::value::window::host::curbuf_live().expect("curbuf is non-null");
    if !cur.read_cstr_bytes(buf::FIND_FUNCTION).is_empty() {
        cur.field_ptr(FieldOffset::new(crate::value::window::CLEANUP_B_FFU_CB))
    } else {
        native::find_callback()
    }
}
/// # Safety
/// Callback invocation may reenter; original script context and textlock are restored before result processing.
pub unsafe extern "C-unwind" fn reovim_call_findfunc(pattern: *mut u8, complete: i32) -> *mut List {
    // SAFETY: `pattern` is NUL-terminated and main-thread findfunc callback state is initialized.
    unsafe {
        let saved = *native::context();
        let mut args = [
            Value {
                kind: STRING,
                lock: 0,
                data: Payload { string: pattern },
            },
            Value {
                kind: BOOL,
                lock: 0,
                data: Payload { small: complete },
            },
            Value::unknown(),
        ];
        native::set_textlock(native::textlock() + 1);
        let context = super::ex_docmd_retired::get_option_sctx(id(35));
        if !context.is_null() {
            *native::context() = *context.cast();
        }
        let cb = reovim_find_callback();
        let mut result = Value::unknown();
        let status = native::callback_call(cb, 2, args.as_mut_ptr(), &raw mut result);
        *native::context() = saved;
        native::set_textlock(native::textlock() - 1);
        let mut list = ptr::null_mut();
        if status {
            if let Some(res_list) = TypvalRef::from_ref(&result).as_list_ptr() {
                list = reovim_tv_list_copy(
                    ptr::null(),
                    res_list,
                    false,
                    super::ex_docmd_retired::get_copyID(),
                );
            } else {
                emsg_cstr(filename_error_cstr(12));
            }
            TypvalMut::from_mut(&mut result).clear();
        }
        list
    }
}

fn collect_list_strings<'a>(list: ListRef<'a>) -> Vec<&'a [u8]> {
    list.iter().filter_map(|item| item.as_str_bytes()).collect()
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
        let Some(list_ref) = ListRef::from_ptr(list) else {
            return 0;
        };
        let len = list_ref.len();
        if len <= 0 {
            reovim_tv_list_free(list);
            return 0;
        }
        let strings = collect_list_strings(list_ref);
        let out_ptr = reovim_xmalloc(mem::size_of::<*mut u8>() * len as usize).cast::<*mut u8>();
        let out_slice = slice::from_raw_parts_mut(out_ptr, len as usize);
        for (slot, bytes) in out_slice.iter_mut().zip(&strings) {
            *slot = reovim_xmemdupz(bytes.as_ptr().cast(), bytes.len()).cast();
        }
        *files = out_ptr;
        *count = strings.len() as i32;
        reovim_tv_list_free(list);
        1
    }
}

fn format_findfunc_error(more: bool, pattern: &[u8]) -> Option<std::ffi::CString> {
    use crate::paths::file_search::{E_CANT_FIND_FILE, E_NO_MORE_FILE};
    let template = if more {
        E_NO_MORE_FILE
    } else {
        E_CANT_FIND_FILE
    }
    .to_bytes();
    let at = template.windows(2).position(|w| w == b"%s")?;
    let mut msg = Vec::with_capacity(template.len() + pattern.len());
    msg.extend_from_slice(&template[..at]);
    msg.extend_from_slice(pattern);
    msg.extend_from_slice(&template[at + 2..]);
    std::ffi::CString::new(msg).ok()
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
        let n = ListRef::from_ptr(list).map_or(0, |l| l.len());
        let mut result = ptr::null_mut();
        if n == 0 {
            if let Some(msg) = format_findfunc_error(false, slice::from_raw_parts(arg, len)) {
                emsg_cstr(&msg);
            }
        } else if count > n {
            if let Some(msg) = format_findfunc_error(true, slice::from_raw_parts(arg, len)) {
                emsg_cstr(&msg);
            }
        } else {
            let item = reovim_tv_list_find(list, count - 1);
            if let Some(item_ref) = item.as_ref()
                && let Some(bytes) = TypvalRef::from_ref(&item_ref.value).as_str_bytes()
            {
                result = reovim_xmemdupz(bytes.as_ptr().cast(), bytes.len()).cast();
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
    // SAFETY: `args` is a live `OptionSet*` on the editor main thread.
    unsafe {
        let optset = &mut *args.cast::<OptionSet>();
        let buf = LiveBuffer::from_raw(optset.buffer).expect("optset buffer is non-null");
        let cb_slot = buf.field_ptr(FieldOffset::new(crate::value::window::CLEANUP_B_FFU_CB));
        let status = if optset.flags & id(36) != 0 {
            native::set_callback(buf.read(buf::FIND_FUNCTION), cb_slot)
        } else {
            let status = native::set_callback(
                reovim_base::option_values::FINDFUNC
                    .read()
                    .as_ptr()
                    .cast_mut()
                    .cast(),
                native::find_callback(),
            );
            if optset.flags & id(37) == 0 {
                native::free_callback(cb_slot);
            }
            status
        };
        if status == 0 {
            return filename_error_text(13);
        }
        let var = optset.variable.cast::<*mut u8>();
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

    #[test]
    fn classify_argopt_routes_eq_ff_and_default() {
        assert_eq!(
            classify_argopt(Some(b"e ++ff="), 0, b""),
            ArgoptAction::ValueGetter(0)
        );
        assert_eq!(
            classify_argopt(Some(b"e ++encoding="), 3, b"utf"),
            ArgoptAction::ValueGetter(1)
        );
        assert_eq!(
            classify_argopt(Some(b"e ++unknown="), 0, b""),
            ArgoptAction::None
        );
        assert_eq!(
            classify_argopt(Some(b"e ++"), 2, b"ff"),
            ArgoptAction::FileFormatEquals
        );
        assert_eq!(
            classify_argopt(None, 3, b"enc"),
            ArgoptAction::DefaultArgopt
        );
    }

    #[test]
    fn adjust_arg_offset_shifts_only_after_replacement_point() {
        assert_eq!(adjust_arg_offset(4, 4, 2, 10), 4);
        assert_eq!(adjust_arg_offset(2, 4, 2, 10), 2);
        assert_eq!(adjust_arg_offset(10, 4, 2, 7), 15);
        assert_eq!(adjust_arg_offset(10, 4, 6, 2), 6);
    }

    #[test]
    fn format_makeprg_command_substitutes_dollar_star_or_appends() {
        assert_eq!(
            format_makeprg_command(b"rg --vimgrep $* --json", b"needle"),
            b"rg --vimgrep needle --json"
        );
        assert_eq!(format_makeprg_command(b"make", b"-j4"), b"make -j4");
    }

    #[test]
    fn parse_hash_spec_handles_alternate_and_oldfiles() {
        assert_eq!(parse_hash_spec(b"#"), (0, 1, false));
        assert_eq!(parse_hash_spec(b"#12x"), (12, 3, false));
        assert_eq!(parse_hash_spec(b"#<3"), (3, 3, true));
        assert_eq!(parse_hash_spec(b"#<0"), (0, 3, true));
        assert_eq!(parse_hash_spec(b"#-4"), (-4, 3, false));
        assert_eq!(parse_hash_spec(b"#-x"), (0, 1, false));
    }

    #[test]
    fn collect_list_strings_filters_non_strings_without_unsafe() {
        use crate::value::{ListItem, NUMBER};
        let s1 = b"alpha.rs\0";
        let s2 = b"beta.rs\0";
        let mut item4 = ListItem {
            next: ptr::null_mut(),
            prev: ptr::null_mut(),
            value: Value {
                kind: STRING,
                lock: 0,
                data: Payload {
                    string: ptr::null_mut(),
                },
            },
        };
        let mut item3 = ListItem {
            next: &raw mut item4,
            prev: ptr::null_mut(),
            value: Value {
                kind: STRING,
                lock: 0,
                data: Payload {
                    string: s2.as_ptr().cast_mut(),
                },
            },
        };
        let mut item2 = ListItem {
            next: &raw mut item3,
            prev: ptr::null_mut(),
            value: Value {
                kind: NUMBER,
                lock: 0,
                data: Payload { number: 99 },
            },
        };
        let mut item1 = ListItem {
            next: &raw mut item2,
            prev: ptr::null_mut(),
            value: Value {
                kind: STRING,
                lock: 0,
                data: Payload {
                    string: s1.as_ptr().cast_mut(),
                },
            },
        };
        let list = List {
            first: &raw mut item1,
            last: &raw mut item4,
            watch: ptr::null_mut(),
            idx_item: ptr::null_mut(),
            copy_list: ptr::null_mut(),
            used_next: ptr::null_mut(),
            used_prev: ptr::null_mut(),
            refs: 1,
            len: 4,
            idx: 0,
            copy_id: 0,
            lock: 0,
            lua_ref: 0,
        };
        let collected = collect_list_strings(ListRef::from_ref(&list));
        assert_eq!(
            collected,
            vec![
                b"alpha.rs".as_slice(),
                b"beta.rs".as_slice(),
                b"".as_slice()
            ]
        );
    }

    #[test]
    fn format_findfunc_error_formats_and_rejects_interior_nul() {
        assert_eq!(
            format_findfunc_error(false, b"foo.rs").as_deref(),
            Some(c"E345: Can't find file \"foo.rs\" in path")
        );
        assert_eq!(
            format_findfunc_error(true, b"foo.rs").as_deref(),
            Some(c"E347: No more file \"foo.rs\" found in path")
        );
        assert!(format_findfunc_error(false, b"foo\0bar").is_none());
    }
}
