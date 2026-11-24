//! Command filename substitutions and findfunc callbacks retain Native reentry/ownership contracts.
use super::{
    arguments::reovim_cmd_check_nextcmd,
    ranges::{Exarg, RangeHost},
    substitution::{SubstitutionHost, reovim_vimgrep_pattern},
};
use crate::{
    allocation::{AllocationHost, reovim_xfree, reovim_xmalloc, reovim_xmemdupz, reovim_xstrdup},
    garray::string_len,
    grapheme::utfc_ptr2len,
    message::{FormatArg, emsg, semsg_fmt},
    options::strings::free_string_option,
    paths::{full_name_save, path_tail},
    value::expression::{
        evaluator::parser::ScriptContext,
        text::{reovim_getdigits_int, reovim_strrep},
    },
    value::{
        Callback, List, Value, ValueHost, reovim_tv_list_copy, reovim_tv_list_find,
        reovim_tv_list_find_str, reovim_tv_list_free,
    },
};
use core::{ffi::c_void, mem, ptr};
pub type CompleteGetter = unsafe extern "C" fn(*mut c_void, i32) -> *mut u8;
#[repr(C)]
pub struct FilenameHost {
    pub range: *const RangeHost,
    pub substitution: *const SubstitutionHost,
    pub values: *const ValueHost,
    pub offsets: *const usize,
    pub ids: *const i32,
    pub dollar_command: *mut u8,
    pub io: *mut u8,
    pub io_size: usize,
    pub name: *mut u8,
    pub path_size: usize,
    pub unix: bool,
    pub escape_chars: *const *mut u8,
    pub cpoptions: *const *mut u8,
    pub wildcard_ignore_case: *const i32,
    pub grep_program: *const *mut u8,
    pub make_program: *const *mut u8,
    pub context: *mut ScriptContext,
    pub textlock: *mut i32,
    pub find_option: *const *mut u8,
    pub find_callback: *mut Callback,
    pub autocmd_name: *const *mut u8,
    pub autocmd_full: *mut bool,
    pub autocmd_buffer: *const i32,
    pub autocmd_match: *const *mut u8,
    pub complete: unsafe extern "C-unwind" fn(
        *const u8,
        *mut c_void,
        *mut c_void,
        *mut *mut *mut u8,
        *mut i32,
        Option<CompleteGetter>,
        bool,
    ),
    pub complete_getters: *const Option<CompleteGetter>,
    pub head_offset: unsafe extern "C" fn(*const u8, *const u8) -> i32,
    pub copy_character: unsafe extern "C" fn(*mut *const u8, *mut *mut u8),
    pub grep_internal: unsafe extern "C" fn(i32) -> i32,
    pub make_message: unsafe extern "C" fn(*const u8),
    pub error: unsafe extern "C-unwind" fn(*const u8) -> bool,
    pub identifier: unsafe extern "C" fn(*mut *mut u8, i32, *mut i32) -> usize,
    pub cursor_filename: unsafe extern "C" fn(i32, i32, *mut i32) -> *mut u8,
    pub all_arguments: unsafe extern "C" fn() -> *mut u8,
    pub oldfiles: unsafe extern "C" fn() -> *mut List,
    pub find_buffer: unsafe extern "C" fn(i32) -> *mut c_void,
    pub shorten: unsafe extern "C" fn(*mut u8) -> *mut u8,
    pub stack_file: unsafe extern "C" fn(i32) -> *mut u8,
    pub sourcing_name: unsafe extern "C" fn() -> *const u8,
    pub sourcing_line: unsafe extern "C" fn() -> i32,
    pub modify: unsafe extern "C" fn(
        *mut u8,
        bool,
        *mut usize,
        *mut *mut u8,
        *mut *mut u8,
        *mut usize,
    ) -> i32,
    pub wildcard: unsafe extern "C" fn(*const u8) -> bool,
    pub skip_expression: unsafe extern "C-unwind" fn(*mut *mut u8, *mut c_void) -> i32,
    pub expand_environment: unsafe extern "C" fn(*mut u8) -> *mut u8,
    pub expand_environment_escape:
        unsafe extern "C" fn(*const u8, *mut u8, i32, bool, bool, *mut u8) -> usize,
    pub escaped: unsafe extern "C" fn(*const u8, *const u8) -> *mut u8,
    pub halve_backslashes: unsafe extern "C" fn(*mut u8),
    pub expand_one: unsafe extern "C-unwind" fn(*mut u8, i32, i32, i32) -> *mut u8,
    pub trailing_spaces: unsafe extern "C" fn(*mut u8),
    pub option_context: unsafe extern "C" fn(i32) -> *mut ScriptContext,
    pub callback_call:
        unsafe extern "C-unwind" fn(*mut Callback, i32, *mut Value, *mut Value) -> bool,
    pub clear_value: unsafe extern "C" fn(*mut Value),
    pub copy_id: unsafe extern "C" fn() -> i32,
    pub set_callback: unsafe extern "C" fn(*mut u8, *mut Callback) -> i32,
    pub free_callback: unsafe extern "C" fn(*mut Callback),
    pub local_function_name: unsafe extern "C" fn(*mut u8) -> *mut u8,
    pub reference: unsafe extern "C" fn(*mut Callback, i32, *mut c_void, *mut c_void) -> bool,
}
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
unsafe fn format_number(out: *mut u8, size: usize, value: i32, script: bool) {
    unsafe {
        if size == 0 {
            return;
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
        let n = len.min(size - 1);
        ptr::copy_nonoverlapping(buf.as_ptr(), out, n);
        *out.add(n) = 0;
    }
}
unsafe fn id(h: &FilenameHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
unsafe fn slot<T>(p: *mut c_void, i: usize, h: &FilenameHost) -> *mut T {
    unsafe { p.cast::<u8>().add(*h.offsets.add(i)).cast() }
}
unsafe fn buf(h: &FilenameHost) -> *mut c_void {
    unsafe { *(*h.range).buffer }
}
unsafe fn allocation(h: &FilenameHost) -> *const AllocationHost {
    unsafe { (*(*(*h.range).lookup).arguments).allocation }
}
unsafe fn free(p: *mut u8, h: &FilenameHost) {
    unsafe { reovim_xfree(p.cast(), allocation(h)) }
}
unsafe fn duplicate(p: *const u8, h: &FilenameHost) -> *mut u8 {
    unsafe { reovim_xstrdup(p, allocation(h)) }
}
unsafe fn prefix(p: *const u8, s: &[u8]) -> bool {
    unsafe { s.iter().enumerate().all(|(i, v)| *p.add(i) == *v) }
}
unsafe fn contains(p: *const u8, byte: u8) -> bool {
    unsafe {
        let mut p = p;
        while *p != 0 {
            if *p == byte {
                return true;
            }
            p = p.add(1);
        }
        false
    }
}
/// # Safety
/// Source is terminated; used points to writable storage and remains unchanged on no match.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmdline_variable(src: *const u8, used: *mut usize) -> isize {
    unsafe {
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
            if prefix(src, s) {
                *used = s.len();
                return i as isize;
            }
        }
        -1
    }
}
/// # Safety
/// Completion and option buffers follow Native expand_T contracts; returned matches transfer allocator ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_expand_argopt(
    pat: *mut u8,
    xp: *mut c_void,
    regex: *mut c_void,
    matches: *mut *mut *mut u8,
    count: *mut i32,
    host: *const FilenameHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let pattern = *slot::<*mut u8>(xp, 0, h);
        let line = *slot::<*mut u8>(xp, 1, h);
        if pattern > line && *pattern.sub(1) == b'=' {
            let end = pattern.sub(1);
            let len = end.offset_from(line) as usize;
            let mut getter = None;
            for (name, index) in [
                (b"ff".as_slice(), 0),
                (b"fileformat".as_slice(), 0),
                (b"enc".as_slice(), 1),
                (b"encoding".as_slice(), 1),
                (b"bad".as_slice(), 2),
            ] {
                if len >= name.len() && prefix(end.sub(name.len()), name) {
                    getter = *h.complete_getters.add(index);
                    break;
                }
            }
            if getter.is_none() {
                return 0;
            }
            (h.complete)(pat, xp, regex, matches, count, getter, false);
            return 1;
        }
        if *slot::<usize>(xp, 2, h) == 2 && prefix(pattern, b"ff") {
            *matches = reovim_xmalloc(mem::size_of::<*mut u8>(), allocation(h)).cast();
            *count = 1;
            **matches = duplicate(c"fileformat=".as_ptr().cast(), h);
            return 1;
        }
        (h.complete)(
            pat,
            xp,
            regex,
            matches,
            count,
            *h.complete_getters.add(3),
            false,
        );
        1
    }
}
/// # Safety
/// Shared message buffer has Native IOSIZE capacity; character helpers preserve grapheme boundaries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_append_command(cmd: *const u8, host: *const FilenameHost) {
    unsafe {
        let h = &*host;
        let len = string_len(h.io);
        let mut src = cmd;
        if len > h.io_size - 100 {
            let mut dst = h.io.add(h.io_size - 100);
            dst = dst.sub((h.head_offset)(h.io, dst) as usize);
            ptr::copy_nonoverlapping(c"...".as_ptr().cast::<u8>(), dst, 4);
        }
        crate::text::reovim_text_strlcat(h.io, c": ".as_ptr().cast(), h.io_size);
        let mut dst = h.io.add(string_len(h.io));
        while *src != 0 && dst.offset_from(h.io) as usize + 5 < h.io_size {
            if *src == 0xc2 && *src.add(1) == 0xa0 {
                src = src.add(2);
                ptr::copy_nonoverlapping(c"<a0>".as_ptr().cast::<u8>(), dst, 5);
                dst = dst.add(4);
            } else if dst.offset_from(h.io) as usize + utfc_ptr2len(src) as usize + 1 >= h.io_size {
                break;
            } else {
                (h.copy_character)(&mut src, &mut dst);
            }
        }
        *dst = 0;
    }
}
/// # Safety
/// src and all Exarg pointers refer to cmdline's allocation; replacement may be separately owned or borrowed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_replace_cmdline(
    e: *mut Exarg,
    src: *mut u8,
    source_len: usize,
    replacement: *mut u8,
    cmdline: *mut *mut u8,
    host: *const FilenameHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let len = string_len(replacement);
        let offset = src.offset_from(*cmdline) as usize;
        let tail = string_len(src.add(source_len));
        let next = if (*e).nextcmd.is_null() {
            0
        } else {
            string_len((*e).nextcmd)
        };
        let new = reovim_xmalloc(offset + tail + len + 3 + next, allocation(h)).cast::<u8>();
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
        if !(*e).do_ecmd_cmd.is_null() && (*e).do_ecmd_cmd != h.dollar_command {
            (*e).do_ecmd_cmd = new.offset((*e).do_ecmd_cmd.offset_from(*cmdline));
        }
        free(*cmdline, h);
        *cmdline = new;
        resume
    }
}
/// # Safety
/// Program options are read before message callbacks; new cmdline owns its terminated command.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_replace_makeprg(
    e: *mut Exarg,
    mut arg: *mut u8,
    cmdline: *mut *mut u8,
    host: *const FilenameHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let grep = (0..4).any(|i| (*e).cmdidx == id(h, i));
        if (grep || (*e).cmdidx == id(h, 4) || (*e).cmdidx == id(h, 5))
            && (h.grep_internal)((*e).cmdidx) == 0
        {
            let local = *slot::<*mut u8>(buf(h), if grep { 3 } else { 4 }, h);
            let program = if *local == 0 {
                if grep {
                    *h.grep_program
                } else {
                    *h.make_program
                }
            } else {
                local
            };
            arg = crate::text::reovim_text_skipwhite(arg);
            let mut new = reovim_strrep((*h.range).text, program, c"$*".as_ptr().cast(), arg);
            if new.is_null() {
                let n = string_len(program);
                let m = string_len(arg);
                new = reovim_xmalloc(n + m + 2, allocation(h)).cast();
                ptr::copy_nonoverlapping(program, new, n);
                *new.add(n) = b' ';
                ptr::copy_nonoverlapping(arg, new.add(n + 1), m + 1);
            }
            (h.make_message)(arg);
            free(*cmdline, h);
            *cmdline = new;
            arg = new;
        }
        arg
    }
}
/// # Safety
/// Current filename/autocommand/script state and returned allocations follow Native modifier contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_eval_filename(
    src: *mut u8,
    start: *const u8,
    used: *mut usize,
    line: *mut i32,
    error: *mut *const u8,
    escaped: *mut i32,
    empty_error: bool,
    host: *const FilenameHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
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
        let mut valid = id(h, 6);
        let mut tilde = false;
        let mut skip_mod = false;
        let mut number = [0u8; 30];
        let mut length;
        if matches!(spec, 2..=4) {
            length = (h.identifier)(
                &mut result,
                match spec {
                    2 => id(h, 7),
                    4 => id(h, 8),
                    _ => id(h, 9),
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
                    result = *slot::<*mut u8>(buf(h), 5, h);
                    if result.is_null() {
                        result = c"".as_ptr().cast_mut().cast();
                        valid = 0;
                    } else {
                        tilde = *result == b'~' && *result.add(1) == 0;
                    }
                }
                1 => {
                    if *src.add(1) == b'#' {
                        result = (h.all_arguments)();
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
                        let n = reovim_getdigits_int((*h.range).text, &mut p, false, 0);
                        if p == src.add(2) && *src.add(1) == b'-' {
                            p = p.sub(1);
                        }
                        *used = p.offset_from(src) as usize;
                        if *src.add(1) == b'<' && n != 0 {
                            if *used < 2 {
                                *used = 1;
                                return ptr::null_mut();
                            }
                            result =
                                reovim_tv_list_find_str(h.values, (h.oldfiles)(), n - 1).cast_mut();
                            if result.is_null() {
                                *error = c"".as_ptr().cast();
                                return ptr::null_mut();
                            }
                        } else {
                            if n == 0 && *src.add(1) == b'<' && *used > 1 {
                                *used = 1;
                            }
                            let b = (h.find_buffer)(n);
                            if b.is_null() {
                                *error = filename_error_text(0);
                                return ptr::null_mut();
                            }
                            if !line.is_null() {
                                *line = id(h, 10);
                            }
                            result = *slot::<*mut u8>(b, 5, h);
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
                    result = (h.cursor_filename)(id(h, 11), 1, ptr::null_mut());
                    if result.is_null() {
                        *error = c"".as_ptr().cast();
                        return ptr::null_mut();
                    }
                    owned = result;
                }
                10 => {
                    if !(*h.autocmd_name).is_null() && !*h.autocmd_full {
                        *h.autocmd_full = true;
                        result = full_name_save(*h.autocmd_name, false);
                        crate::text::reovim_text_strlcpy(*h.autocmd_name, result, h.path_size);
                        free(result, h);
                    }
                    result = *h.autocmd_name;
                    if result.is_null() {
                        *error = filename_error_text(1);
                        return ptr::null_mut();
                    }
                    result = (h.shorten)(result);
                }
                11 => {
                    if *h.autocmd_buffer <= 0 {
                        *error = filename_error_text(2);
                        return ptr::null_mut();
                    }
                    format_number(number.as_mut_ptr(), number.len(), *h.autocmd_buffer, false);
                    result = number.as_mut_ptr();
                }
                12 => {
                    result = *h.autocmd_match;
                    if result.is_null() {
                        *error = filename_error_text(3);
                        return ptr::null_mut();
                    }
                }
                6 | 8 | 9 => {
                    result = (h.stack_file)(id(
                        h,
                        match spec {
                            6 => 12,
                            8 => 13,
                            _ => 14,
                        },
                    ));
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
                    let l = (h.sourcing_line)();
                    if (h.sourcing_name)().is_null() || l == 0 {
                        *error = filename_error_text(7);
                        return ptr::null_mut();
                    }
                    format_number(
                        number.as_mut_ptr(),
                        number.len(),
                        (h.sourcing_line)(),
                        false,
                    );
                    result = number.as_mut_ptr();
                }
                13 => {
                    let l = (*h.context).line + (h.sourcing_line)();
                    if l == 0 {
                        *error = filename_error_text(8);
                        return ptr::null_mut();
                    }
                    format_number(
                        number.as_mut_ptr(),
                        number.len(),
                        (*h.context).line + (h.sourcing_line)(),
                        false,
                    );
                    result = number.as_mut_ptr();
                }
                14 => {
                    if (*h.context).id <= 0 {
                        *error = filename_error_text(9);
                        return ptr::null_mut();
                    }
                    format_number(number.as_mut_ptr(), number.len(), (*h.context).id, true);
                    result = number.as_mut_ptr();
                }
                _ => {
                    *error = c"".as_ptr().cast();
                }
            }
            length = string_len(result);
            if *src.add(*used) == b'<' {
                *used += 1;
                let mut last = ptr::null_mut();
                for i in 0..length {
                    if *result.add(i) == b'.' {
                        last = result.add(i);
                    }
                }
                if !last.is_null() && last >= path_tail(result) {
                    length = last.offset_from(result) as usize;
                }
            } else if !skip_mod {
                valid |= (h.modify)(src, tilde, used, &mut result, &mut owned, &mut length);
                if result.is_null() {
                    *error = c"".as_ptr().cast();
                    return ptr::null_mut();
                }
            }
        }
        if length == 0 || valid != id(h, 6) {
            if empty_error {
                *error = filename_error_text(if valid != id(h, 6) { 10 } else { 11 });
            }
            result = ptr::null_mut();
        } else {
            result = reovim_xmemdupz(result.cast(), length, allocation(h)).cast();
        }
        free(owned, h);
        result
    }
}
/// # Safety
/// Input is terminated; each replacement transfers Native allocation ownership and repositions scan pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_expand_sfile(
    arg: *mut u8,
    host: *const FilenameHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let mut result = duplicate(arg, h);
        let mut p = result;
        while *p != 0 {
            if !prefix(p, b"<sfile>") {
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
                host,
            );
            if !error.is_null() {
                if *error != 0 {
                    emsg(error);
                }
                free(result, h);
                return ptr::null_mut();
            }
            if replacement.is_null() {
                p = p.add(used);
                continue;
            }
            let n = string_len(result) - used + string_len(replacement) + 1;
            let new = reovim_xmalloc(n, allocation(h)).cast::<u8>();
            let offset = p.offset_from(result) as usize;
            ptr::copy_nonoverlapping(result, new, offset);
            let len = string_len(replacement);
            ptr::copy_nonoverlapping(replacement, new.add(offset), len + 1);
            let resume = string_len(new);
            let tail = p.add(used);
            ptr::copy_nonoverlapping(tail, new.add(resume), string_len(tail) + 1);
            free(replacement, h);
            free(result, h);
            result = new;
            p = new.add(resume);
        }
        result
    }
}
/// # Safety
/// Exarg's argument is terminated and regex helper returns a pointer into it or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_skip_grep_pattern(
    e: *mut Exarg,
    host: *const FilenameHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let mut p = (*e).arg;
        if *p != 0
            && ((15..19).any(|i| (*e).cmdidx == id(h, i)) || (h.grep_internal)((*e).cmdidx) != 0)
        {
            p = reovim_vimgrep_pattern(p, ptr::null_mut(), ptr::null_mut(), h.substitution);
            if p.is_null() {
                p = (*e).arg;
            }
        }
        p
    }
}
/// # Safety
/// Argument is writable; expression and character callbacks borrow live Native state synchronously.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_separate_nextcmd(e: *mut Exarg, host: *const FilenameHost) {
    unsafe {
        let h = &*host;
        let mut p = reovim_skip_grep_pattern(e, host);
        while *p != 0 {
            if *p == 22 {
                if (*e).argt & (id(h, 19) | id(h, 20)) as u32 != 0 {
                    p = p.add(1);
                } else {
                    ptr::copy(p.add(1), p, string_len(p.add(1)) + 1);
                }
                if *p == 0 {
                    break;
                }
            } else if *p == b'`' && *p.add(1) == b'=' && (*e).argt & id(h, 20) as u32 != 0 {
                p = p.add(2);
                (h.skip_expression)(&mut p, ptr::null_mut());
                if *p == 0 {
                    break;
                }
            } else if (*p == b'"'
                && (*e).argt & id(h, 21) as u32 == 0
                && ((*e).cmdidx != id(h, 22) || p != (*e).arg)
                && ((*e).cmdidx != id(h, 23) || p != (*e).arg.add(1) || *p.sub(1) != b'@'))
                || (*p == b'|' && !(24..27).any(|i| (*e).cmdidx == id(h, i)))
                || *p == b'\n'
            {
                // The preceding byte belongs to the command prefix even when p equals arg.
                if (!contains(*h.cpoptions, id(h, 27) as u8) || (*e).argt & id(h, 19) as u32 == 0)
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
        if (*e).argt & id(h, 21) as u32 == 0 {
            (h.trailing_spaces)((*e).arg);
        }
    }
}
/// # Safety
/// Wildcard and evaluation callbacks retain original option and command-line mutation order.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_expand_filename(
    e: *mut Exarg,
    cmdline: *mut *mut u8,
    error: *mut *const u8,
    host: *const FilenameHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let mut p = reovim_skip_grep_pattern(e, host);
        let mut wild = (h.wildcard)(p);
        while *p != 0 {
            if *p == b'`' && *p.add(1) == b'=' {
                p = p.add(2);
                (h.skip_expression)(&mut p, ptr::null_mut());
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
                host,
            );
            if !(*error).is_null() {
                return 0;
            }
            if repl.is_null() {
                p = p.add(used);
                continue;
            }
            if contains(repl, b'$') || contains(repl, b'~') {
                let old = repl;
                repl = (h.expand_environment)(repl);
                free(old, h);
            }
            if (*e).usefilter == 0
                && escaped == 0
                && !((0..6).any(|i| (*e).cmdidx == id(h, i))
                    || (*e).cmdidx == id(h, 28)
                    || (*e).cmdidx == id(h, 29))
                && (*e).argt & id(h, 30) as u32 == 0
            {
                let mut scan = repl;
                while *scan != 0 {
                    if contains(*h.escape_chars, *scan) {
                        let old = repl;
                        repl = (h.escaped)(repl, *h.escape_chars);
                        free(old, h);
                        break;
                    }
                    scan = scan.add(1);
                }
            }
            if ((*e).usefilter != 0 || (*e).cmdidx == id(h, 28) || (*e).cmdidx == id(h, 29))
                && contains(repl, b'!')
            {
                let old = repl;
                repl = (h.escaped)(repl, c"!".as_ptr().cast());
                free(old, h);
            }
            p = reovim_replace_cmdline(e, p, used, repl, cmdline, host);
            free(repl, h);
        }
        if (*e).argt & id(h, 30) as u32 != 0 && (*e).usefilter == 0 {
            if wild {
                if contains((*e).arg, b'$') || contains((*e).arg, b'~') {
                    (h.expand_environment_escape)(
                        (*e).arg,
                        h.name,
                        h.path_size as i32,
                        true,
                        true,
                        ptr::null_mut(),
                    );
                    wild = (h.wildcard)(h.name);
                    p = h.name;
                } else {
                    p = ptr::null_mut();
                }
                if !p.is_null() {
                    reovim_replace_cmdline(e, (*e).arg, string_len((*e).arg), p, cmdline, host);
                }
            }
            if !h.unix || !wild {
                (h.halve_backslashes)((*e).arg);
            }
            if wild {
                let flags = id(h, 31)
                    + if *h.wildcard_ignore_case != 0 {
                        id(h, 32)
                    } else {
                        0
                    };
                p = (h.expand_one)((*e).arg, id(h, 33), flags, id(h, 34));
                if p.is_null() {
                    return 0;
                }
                reovim_replace_cmdline(e, (*e).arg, string_len((*e).arg), p, cmdline, host);
                free(p, h);
            }
        }
        1
    }
}
unsafe fn list_len(list: *const List) -> i32 {
    unsafe { if list.is_null() { 0 } else { (*list).len } }
}
/// # Safety
/// Callback selection borrows current buffer/global option storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_find_callback(host: *const FilenameHost) -> *mut Callback {
    unsafe {
        let h = &*host;
        if **slot::<*mut u8>(buf(h), 6, h) != 0 {
            slot::<Callback>(buf(h), 7, h)
        } else {
            h.find_callback
        }
    }
}
/// # Safety
/// Callback invocation may reenter; original script context and textlock are restored before result processing.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_call_findfunc(
    pattern: *mut u8,
    complete: i32,
    host: *const FilenameHost,
) -> *mut List {
    unsafe {
        let h = &*host;
        let saved = *h.context;
        let mut args = mem::MaybeUninit::<[Value; 3]>::uninit();
        let a = args.as_mut_ptr().cast::<Value>();
        // Only active Native typval fields are initialized; UNKNOWN terminates the argument vector.
        ptr::addr_of_mut!((*a).kind).write(2);
        ptr::addr_of_mut!((*a).data.string).write(pattern);
        ptr::addr_of_mut!((*a.add(1)).kind).write(7);
        ptr::addr_of_mut!((*a.add(1)).data.small).write(complete);
        ptr::addr_of_mut!((*a.add(2)).kind).write(0);
        *h.textlock += 1;
        let context = (h.option_context)(id(h, 35));
        if !context.is_null() {
            *h.context = *context;
        }
        let cb = reovim_find_callback(host);
        let mut result = mem::MaybeUninit::<Value>::uninit();
        let status = (h.callback_call)(cb, 2, a, result.as_mut_ptr());
        *h.context = saved;
        *h.textlock -= 1;
        let mut list = ptr::null_mut();
        if status {
            let result = result.as_mut_ptr();
            if (*result).kind == 4 {
                list = reovim_tv_list_copy(
                    h.values,
                    ptr::null(),
                    (*result).data.list,
                    false,
                    (h.copy_id)(),
                );
            } else {
                emsg(filename_error_text(12));
            }
            (h.clear_value)(result);
        }
        list
    }
}
/// # Safety
/// Output matches own duplicated strings; callback result list is consumed once.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_expand_findfunc(
    pattern: *mut u8,
    files: *mut *mut *mut u8,
    count: *mut i32,
    host: *const FilenameHost,
) -> i32 {
    unsafe {
        let h = &*host;
        *count = 0;
        *files = ptr::null_mut();
        let list = reovim_call_findfunc(pattern, 1, host);
        if list.is_null() {
            return 0;
        }
        let len = list_len(list);
        if len == 0 {
            reovim_tv_list_free(h.values, list);
            return 0;
        }
        *files = reovim_xmalloc(mem::size_of::<*mut u8>() * len as usize, allocation(h)).cast();
        let mut index = 0;
        let mut item = (*list).first;
        while !item.is_null() {
            if (*item).value.kind == 2 {
                *(*files).add(index) = duplicate((*item).value.data.string, h);
                index += 1;
            }
            item = (*item).next;
        }
        *count = index as i32;
        reovim_tv_list_free(h.values, list);
        1
    }
}
/// # Safety
/// Pattern storage is writable through the temporary terminator and restored after callback/error processing.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_findfunc_file(
    arg: *mut u8,
    len: usize,
    count: i32,
    host: *const FilenameHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let old = *arg.add(len);
        *arg.add(len) = 0;
        let list = reovim_call_findfunc(arg, 0, host);
        let n = list_len(list);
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
            let item = reovim_tv_list_find(h.values, list, count - 1);
            if !item.is_null() && (*item).value.kind == 2 {
                result = duplicate((*item).value.data.string, h);
            }
        }
        if !list.is_null() {
            reovim_tv_list_free(h.values, list);
        }
        *arg.add(len) = old;
        result
    }
}
/// # Safety
/// Native optset field offsets identify live option storage; callback cleanup preserves scope semantics.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_set_findfunc(
    args: *mut c_void,
    host: *const FilenameHost,
) -> *const u8 {
    unsafe {
        let h = &*host;
        let b = *slot::<*mut c_void>(args, 8, h);
        let flags = *slot::<i32>(args, 9, h);
        let status = if flags & id(h, 36) != 0 {
            (h.set_callback)(*slot::<*mut u8>(b, 6, h), slot::<Callback>(b, 7, h))
        } else {
            let status = (h.set_callback)(*h.find_option, h.find_callback);
            if flags & id(h, 37) == 0 {
                (h.free_callback)(slot::<Callback>(b, 7, h));
            }
            status
        };
        if status == 0 {
            return filename_error_text(13);
        }
        let var = (*slot::<*mut c_void>(args, 10, h)).cast::<*mut u8>();
        let name = (h.local_function_name)(*var);
        if !name.is_null() {
            free_string_option(*var);
            *var = name;
        }
        ptr::null()
    }
}
/// # Safety
/// Global callback storage is live and cleanup is delegated to Native callback ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_free_findfunc(host: *const FilenameHost) {
    unsafe {
        let h = &*host;
        (h.free_callback)(h.find_callback);
    }
}
/// # Safety
/// Callback tracing follows Native GC's copy identifier and null auxiliary stack contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ref_findfunc(copy: i32, host: *const FilenameHost) -> bool {
    unsafe {
        let h = &*host;
        (h.reference)(h.find_callback, copy, ptr::null_mut(), ptr::null_mut())
    }
}

crate::foundations::layout!(
    reovim_ex_filename_filenamehost_layout,
    FilenameHost {
        range,
        substitution,
        values,
        offsets,
        ids,
        dollar_command,
        io,
        io_size,
        name,
        path_size,
        unix,
        escape_chars,
        cpoptions,
        wildcard_ignore_case,
        grep_program,
        make_program,
        context,
        textlock,
        find_option,
        find_callback,
        autocmd_name,
        autocmd_full,
        autocmd_buffer,
        autocmd_match,
        complete,
        complete_getters,
        head_offset,
        copy_character,
        grep_internal,
        make_message,
        error,
        identifier,
        cursor_filename,
        all_arguments,
        oldfiles,
        find_buffer,
        shorten,
        stack_file,
        sourcing_name,
        sourcing_line,
        modify,
        wildcard,
        skip_expression,
        expand_environment,
        expand_environment_escape,
        escaped,
        halve_backslashes,
        expand_one,
        trailing_spaces,
        option_context,
        callback_call,
        clear_value,
        copy_id,
        set_callback,
        free_callback,
        local_function_name,
        reference
    }
);
