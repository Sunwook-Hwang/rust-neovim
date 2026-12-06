//! Errorformat grammar compiles directly into the canonical regex owner.
use super::retired;
use crate::regex::Prog;
use core::{mem::size_of, ptr};
const COMPILE_FLAGS: i32 = 3;
const COMMAND_SIZE: usize = 1024;
#[repr(C)]
pub struct Format {
    pub program: *mut Prog,
    pub next: *mut Format,
    pub captures: [i8; 14],
    pub prefix: i8,
    pub flags: i8,
    pub continue_here: i32,
}
#[repr(C)]
pub struct Fields {
    pub filename: *mut u8,
    pub buffer: i32,
    pub module: *mut u8,
    pub message: *mut u8,
    pub message_capacity: usize,
    pub line: i32,
    pub end_line: i32,
    pub column: i32,
    pub end_column: i32,
    pub visual: bool,
    pub pattern: *mut u8,
    pub number: i32,
    pub kind: i8,
    pub user: *mut crate::value::Value,
    pub valid: bool,
}
unsafe fn parser_error(code: i32, c: i32) {
    let (prefix, suffix): (&[u8], &[u8]) = match code {
        372 => (b"E372: Too many %", b" in format string"),
        373 => (b"E373: Unexpected %", b" in format string"),
        374 => {
            unsafe { crate::message::emsg(c"E374: Missing ] in format string".as_ptr().cast()) };
            return;
        }
        375 => (b"E375: Unsupported %", b" in format string"),
        376 => (b"E376: Invalid %", b" in format string prefix"),
        377 => (b"E377: Invalid %", b" in format string"),
        378 => {
            unsafe {
                crate::message::emsg(c"E378: 'errorformat' contains no pattern".as_ptr().cast())
            };
            return;
        }
        _ => return,
    };
    let mut buf = [0u8; 64];
    let mut len = prefix.len();
    buf[..len].copy_from_slice(prefix);
    buf[len] = c as u8;
    len += 1;
    buf[len..len + suffix.len()].copy_from_slice(suffix);
    len += suffix.len();
    unsafe {
        crate::message::semsg_bytes(&buf[..len]);
    }
}
const CODES: &[u8; 14] = b"fbnlecktmrpvso";
const PATTERNS: [&[u8]; 14] = [
    b".\\+",
    b"\\d\\+",
    b"\\d\\+",
    b"\\d\\+",
    b"\\d\\+",
    b"\\d\\+",
    b"\\d\\+",
    b".",
    b".\\+",
    b".*",
    b"[-\t .]*",
    b"\\d\\+",
    b".\\+",
    b".\\+",
];
unsafe fn append(mut out: *mut u8, text: &[u8]) -> *mut u8 {
    unsafe {
        ptr::copy_nonoverlapping(text.as_ptr(), out, text.len());
        out = out.add(text.len());
        *out = 0;
        out
    }
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct EfmState {
    captures: [i8; 14],
    prefix: i8,
    flags: i8,
    continue_here: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct EfmError {
    code: i32,
    ch: i32,
}

fn byte_at(slice: &[u8], index: usize) -> u8 {
    slice.get(index).copied().unwrap_or(0)
}

fn efm_specifier_safe(
    code_byte: u8,
    next_byte: u8,
    state: &mut EfmState,
    index: usize,
    round: i32,
    out: &mut Vec<u8>,
) -> Result<(), EfmError> {
    if state.captures[index] != 0 {
        return Err(EfmError {
            code: 372,
            ch: i32::from(code_byte),
        });
    }
    if (index != 0 && index < 9 && b"DXOPQ".contains(&(state.prefix as u8)))
        || (index == 9 && !b"OPQ".contains(&(state.prefix as u8)))
    {
        return Err(EfmError {
            code: 373,
            ch: i32::from(code_byte),
        });
    }
    state.captures[index] = round.wrapping_add(1) as i8;
    out.extend_from_slice(b"\\(");
    if code_byte == b'f' && next_byte != 0 {
        out.extend_from_slice(if !matches!(next_byte, b'\\' | b'%') {
            b".\\{-1,}"
        } else {
            b"\\f\\+"
        });
    } else {
        out.extend_from_slice(PATTERNS[index]);
    }
    out.extend_from_slice(b"\\)");
    Ok(())
}

fn efm_scanf_safe(
    full: &[u8],
    pos: &mut usize,
    end: usize,
    out: &mut Vec<u8>,
) -> Result<(), EfmError> {
    let mut i = *pos;
    let first = byte_at(full, i);
    if !matches!(first, b'[' | b'\\') {
        return Err(EfmError {
            code: 375,
            ch: i32::from(first),
        });
    }
    out.push(first);
    if first == b'[' {
        if byte_at(full, i + 1) == b'^' {
            i += 1;
            out.push(byte_at(full, i));
        }
        if i < end {
            i += 1;
            out.push(byte_at(full, i));
            while i < end {
                i += 1;
                let b = byte_at(full, i);
                out.push(b);
                if b == b']' {
                    break;
                }
            }
            if i == end {
                return Err(EfmError { code: 374, ch: 0 });
            }
        }
    } else if i < end {
        i += 1;
        out.push(byte_at(full, i));
    }
    out.extend_from_slice(b"\\+");
    *pos = i;
    Ok(())
}

fn efm_prefix_safe(full: &[u8], pos: &mut usize, state: &mut EfmState) -> Result<(), EfmError> {
    let mut i = *pos;
    let mut b = byte_at(full, i);
    if matches!(b, b'+' | b'-') {
        state.flags = b as i8;
        i += 1;
        b = byte_at(full, i);
    }
    if b"DXAEWINCZGOPQ".contains(&b) {
        state.prefix = b as i8;
        *pos = i;
        Ok(())
    } else {
        Err(EfmError {
            code: 376,
            ch: i32::from(b),
        })
    }
}

fn compile_efm_pattern(full: &[u8], len: usize, state: &mut EfmState) -> Result<Vec<u8>, EfmError> {
    let mut out = Vec::with_capacity(len * 2 + 16);
    out.push(b'^');
    let mut round = 0;
    let mut i = 0;
    while i < len {
        let mut b = byte_at(full, i);
        if b == b'%' {
            i += 1;
            let code = byte_at(full, i);
            if let Some(idx) = CODES.iter().position(|&c| c == code) {
                efm_specifier_safe(code, byte_at(full, i + 1), state, idx, round, &mut out)?;
                round += 1;
            } else if code == b'*' {
                i += 1;
                efm_scanf_safe(full, &mut i, len, &mut out)?;
            } else if b"%\\.^$~[".contains(&code) {
                out.push(code);
            } else if code == b'#' {
                out.push(b'*');
            } else if code == b'>' {
                state.continue_here = 1;
            } else if i == 1 {
                efm_prefix_safe(full, &mut i, state)?;
            } else {
                return Err(EfmError {
                    code: 377,
                    ch: i32::from(code),
                });
            }
        } else {
            if b == b'\\' && i + 1 < len {
                i += 1;
                b = byte_at(full, i);
            } else if b".*^$~[".contains(&b) {
                out.push(b'\\');
            }
            if b != 0 {
                out.push(b);
            }
        }
        i += 1;
    }
    out.push(b'$');
    Ok(out)
}

fn efm_part_length(input: &[u8]) -> usize {
    let mut i = 0;
    while i < input.len() {
        match input[i] {
            b',' => break,
            b'\\' => {
                i += 1;
                if i < input.len() {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    i
}

unsafe fn specifier(
    input: *const u8,
    output: *mut u8,
    info: *mut Format,
    index: i32,
    round: i32,
) -> *mut u8 {
    // SAFETY: `input` is a NUL-terminated errorformat tail, `info` is a live `Format`,
    // and `output` has capacity allocated by `buffer_size`.
    unsafe {
        let mut state = EfmState {
            captures: (*info).captures,
            prefix: (*info).prefix,
            flags: (*info).flags,
            continue_here: (*info).continue_here,
        };
        let code_byte = *input;
        let next_byte = if code_byte == 0 { 0 } else { *input.add(1) };
        let mut buf = Vec::with_capacity(16);
        let result = efm_specifier_safe(
            code_byte,
            next_byte,
            &mut state,
            index as usize,
            round,
            &mut buf,
        );
        (*info).captures = state.captures;
        match result {
            Ok(()) => {
                ptr::copy_nonoverlapping(buf.as_ptr(), output, buf.len());
                output.add(buf.len())
            }
            Err(err) => {
                parser_error(err.code, err.ch);
                ptr::null_mut()
            }
        }
    }
}
unsafe fn scanf(slot: *mut *const u8, base: *const u8, len: i32, output: *mut u8) -> *mut u8 {
    // SAFETY: `base` is NUL-terminated with `*slot` inside `base..=base+len`, and `output`
    // has capacity allocated by `buffer_size`.
    unsafe {
        let full = core::ffi::CStr::from_ptr(base.cast()).to_bytes();
        let mut pos = (*slot).offset_from(base) as usize;
        let mut buf = Vec::with_capacity(16);
        match efm_scanf_safe(full, &mut pos, len as usize, &mut buf) {
            Ok(()) => {
                ptr::copy_nonoverlapping(buf.as_ptr(), output, buf.len());
                *slot = base.add(pos);
                output.add(buf.len())
            }
            Err(err) => {
                parser_error(err.code, err.ch);
                ptr::null_mut()
            }
        }
    }
}
unsafe fn prefix(p: *const u8, info: *mut Format) -> *const u8 {
    // SAFETY: `p` is a NUL-terminated errorformat tail and `info` is a live `Format`.
    unsafe {
        let full = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
        let mut pos = 0;
        let mut state = EfmState {
            captures: (*info).captures,
            prefix: (*info).prefix,
            flags: (*info).flags,
            continue_here: (*info).continue_here,
        };
        let result = efm_prefix_safe(full, &mut pos, &mut state);
        (*info).flags = state.flags;
        (*info).prefix = state.prefix;
        match result {
            Ok(()) => p.add(pos),
            Err(err) => {
                parser_error(err.code, err.ch);
                ptr::null()
            }
        }
    }
}
unsafe fn compile_pattern(base: *const u8, len: i32, info: *mut Format, out: *mut u8) -> i32 {
    // SAFETY: `base` is a NUL-terminated errorformat string of at least `len` bytes,
    // `info` is a live `Format`, and `out` has capacity from `buffer_size`.
    unsafe {
        let full = core::ffi::CStr::from_ptr(base.cast()).to_bytes();
        let mut state = EfmState {
            captures: (*info).captures,
            prefix: (*info).prefix,
            flags: (*info).flags,
            continue_here: (*info).continue_here,
        };
        let result = compile_efm_pattern(full, len as usize, &mut state);
        (*info).captures = state.captures;
        (*info).prefix = state.prefix;
        (*info).flags = state.flags;
        (*info).continue_here = state.continue_here;
        match result {
            Ok(compiled) => {
                ptr::copy_nonoverlapping(compiled.as_ptr(), out, compiled.len());
                *out.add(compiled.len()) = 0;
                1
            }
            Err(err) => {
                parser_error(err.code, err.ch);
                0
            }
        }
    }
}
unsafe fn free_formats(slot: *mut *mut Format) {
    // SAFETY: `*slot` is a valid singly-linked list of `Format` nodes allocated by `parse`.
    unsafe {
        while !(*slot).is_null() {
            let f = *slot;
            *slot = (*f).next;
            crate::regex::boundaries::reovim_regex_free_program((*f).program);
            crate::allocation::xfree(f.cast());
        }
        *retired::fmt_start.get() = ptr::null_mut();
    }
}
unsafe fn buffer_size(input: *const u8) -> usize {
    // SAFETY: `input` is a NUL-terminated errorformat string.
    unsafe {
        42 + (crate::text::length(input) << 2) + PATTERNS.iter().map(|p| p.len()).sum::<usize>() + 2
    }
}
unsafe fn part_length(input: *const u8) -> i32 {
    // SAFETY: `input` is a NUL-terminated errorformat string.
    unsafe { efm_part_length(core::ffi::CStr::from_ptr(input.cast()).to_bytes()) as i32 }
}
unsafe fn parse(mut input: *mut u8) -> *mut Format {
    unsafe {
        let buffer = crate::allocation::xmalloc(buffer_size(input)).cast::<u8>();
        let mut first: *mut Format = ptr::null_mut();
        let mut last: *mut Format = ptr::null_mut();
        while *input != 0 {
            let f = crate::allocation::xcalloc(1, size_of::<Format>()).cast::<Format>();
            if first.is_null() {
                first = f;
            } else {
                (*last).next = f;
            }
            last = f;
            let len = part_length(input);
            if compile_pattern(input, len, f, buffer) == 0 {
                free_formats(&mut first);
                break;
            }
            (*f).program = crate::regex::reovim_vim_regcomp(buffer, COMPILE_FLAGS);
            if (*f).program.is_null() {
                free_formats(&mut first);
                break;
            }
            input = crate::options::reovim_skip_to_option_part(input.add(len as usize));
        }
        // The empty-pattern error only applies to an initially empty option, not parse failures.
        if last.is_null() {
            parser_error(378, 0);
        }
        crate::allocation::xfree(buffer.cast());
        first
    }
}
unsafe fn allocate_fields(f: *mut Fields) {
    unsafe {
        (*f).filename = crate::allocation::xmalloc(COMMAND_SIZE + 1).cast();
        (*f).module = crate::allocation::xmalloc(COMMAND_SIZE + 1).cast();
        (*f).message_capacity = COMMAND_SIZE + 1;
        (*f).message = crate::allocation::xmalloc((*f).message_capacity).cast();
        (*f).pattern = crate::allocation::xmalloc(COMMAND_SIZE + 1).cast();
    }
}
unsafe fn free_fields(f: *mut Fields) {
    unsafe {
        crate::allocation::xfree((*f).filename.cast());
        crate::allocation::xfree((*f).module.cast());
        crate::allocation::xfree((*f).message.cast());
        crate::allocation::xfree((*f).pattern.cast());
    }
}
macro_rules! export {($name:ident,$inner:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
/// # Safety
/// Format/input/output memory and canonical regex state follow the Native parser contract.
#[allow(clippy::too_many_arguments)]pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$inner($($arg),*)}}
};}
export!(reovim_qf_efm_specifier,specifier,(input:*const u8,out:*mut u8,info:*mut Format,index:i32,round:i32)->*mut u8);
export!(reovim_qf_efm_scanf,scanf,(input:*mut *const u8,base:*const u8,len:i32,out:*mut u8)->*mut u8);
export!(reovim_qf_efm_prefix,prefix,(input:*const u8,info:*mut Format)->*const u8);
export!(reovim_qf_efm_compile,compile_pattern,(input:*const u8,len:i32,info:*mut Format,out:*mut u8)->i32);
export!(reovim_qf_efm_free,free_formats,(slot:*mut *mut Format)->());
export!(reovim_qf_efm_buffer_size,buffer_size,(input:*const u8)->usize);
/// # Safety
/// Input is terminated;the returned byte length must fit the Native int contract.
pub unsafe extern "C" fn reovim_qf_efm_part_length(input: *const u8) -> i32 {
    unsafe { part_length(input) }
}
export!(reovim_qf_efm_parse,parse,(input:*mut u8)->*mut Format);
export!(reovim_qf_fields_alloc,allocate_fields,(fields:*mut Fields)->());
export!(reovim_qf_fields_free,free_fields,(fields:*mut Fields)->());
use crate::ffi::libc_ext::atol;
unsafe fn copy_message(input: *const u8, len: usize, f: *mut Fields) -> i32 {
    unsafe {
        if len >= (*f).message_capacity {
            (*f).message = crate::allocation::xrealloc((*f).message.cast(), len + 1).cast();
            (*f).message_capacity = len + 1;
        }
        use crate::ffi::libc_ext::strnlen;
        let copied = strnlen(input.cast(), len);
        let out = (*f).message;
        ptr::copy_nonoverlapping(input, out, copied);
        *out.add(copied) = 0;
        1
    }
}
unsafe fn field(
    m: *mut crate::regex::Match,
    index: i32,
    f: *mut Fields,
    code: usize,
    prefix: i32,
) -> i32 {
    unsafe {
        let p = (*m).start[index as usize];
        let end = (*m).end[index as usize];
        if p.is_null() {
            return 0;
        }
        match code {
            0 => {
                if end.is_null() {
                    return 0;
                }
                let c = *end;
                *end = 0;
                crate::options::retired::expand_environment(
                    p,
                    (*f).filename,
                    COMMAND_SIZE,
                    false,
                    false,
                    ptr::null(),
                );
                *end = c;
                if b"OPQ".contains(&(prefix as u8))
                    && !crate::filesystem::reovim_os_path_exists((*f).filename)
                {
                    return 0;
                }
            }
            1 => {
                let n = atol(p) as i32;
                if crate::value::window::reovim_buflist_findnr(n).is_null() {
                    return 0;
                }
                (*f).buffer = n;
            }
            2 => (*f).number = atol(p) as i32,
            3 => (*f).line = atol(p) as i32,
            4 => (*f).end_line = atol(p) as i32,
            5 => (*f).column = atol(p) as i32,
            6 => (*f).end_column = atol(p) as i32,
            7 => (*f).kind = *p as i8,
            8 => {
                if end.is_null() {
                    return 0;
                }
                return copy_message(p, end.offset_from(p) as usize, f);
            }
            10 => {
                if end.is_null() {
                    return 0;
                }
                let first_tab =
                    crate::text::reovim_text_memscan(p, b'\t' as _, end.offset_from(p) as usize);
                (*f).column = first_tab.offset_from(p) as i32;
                let mut p = first_tab;
                while p != end {
                    (*f).column += 1;
                    if *p == b'\t' {
                        (*f).column += 7;
                        (*f).column -= (*f).column % 8;
                    }
                    p = p.add(1);
                }
                (*f).column += 1;
                (*f).visual = true;
            }
            11 => {
                (*f).column = atol(p) as i32;
                (*f).visual = true;
            }
            12 => {
                if end.is_null() {
                    return 0;
                }
                let len = (end.offset_from(p) as usize).min(COMMAND_SIZE - 5);
                let output = (*f).pattern;
                append(output, b"^\\V");
                crate::text::reovim_text_strlcat(output, p, len + 4);
                *output.add(len + 3) = b'\\';
                *output.add(len + 4) = b'$';
                *output.add(len + 5) = 0;
            }
            13 => {
                if end.is_null() {
                    return 0;
                }
                let len = end.offset_from(p) as usize;
                let size = (crate::text::length((*f).module) + len + 1).min(COMMAND_SIZE);
                crate::text::reovim_text_strlcat((*f).module, p, size);
            }
            _ => unreachable!(),
        }
        1
    }
}
unsafe fn tail(m: *mut crate::regex::Match, index: i32, slot: *mut *mut u8) -> i32 {
    unsafe {
        let p = (*m).start[index as usize];
        if p.is_null() {
            return 0;
        }
        *slot = p;
        1
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn extract(
    input: *const u8,
    len: usize,
    fmt: *mut Format,
    m: *mut crate::regex::Match,
    f: *mut Fields,
    multiline: i32,
    multiscan: i32,
    out: *mut *mut u8,
) -> i32 {
    unsafe {
        let prefix = (*fmt).prefix as u8;
        if matches!(prefix, b'C' | b'Z') && multiline == 0 {
            return 0;
        }
        (*f).kind = if b"EWIN".contains(&prefix) {
            prefix as i8
        } else {
            0
        };
        for i in 0..14 {
            let n = i32::from((*fmt).captures[i]);
            let status = if i == 0 && n > 0 {
                field(m, n, f, 0, i32::from(prefix))
            } else if i == 8 {
                if (*fmt).flags == b'+' as i8 && multiscan == 0 {
                    copy_message(input, len, f)
                } else if n > 0 {
                    field(m, n, f, 8, 0)
                } else {
                    1
                }
            } else if i == 9 && n > 0 {
                tail(m, n, out)
            } else if n > 0 {
                field(m, n, f, i, 0)
            } else {
                1
            };
            if status != 1 {
                return status;
            }
        }
        1
    }
}
#[allow(clippy::too_many_arguments)] // Native whole-match parser arguments.
unsafe fn get_fields(
    input: *mut u8,
    len: usize,
    fmt: *mut Format,
    f: *mut Fields,
    multiline: i32,
    multiscan: i32,
    out: *mut *mut u8,
) -> i32 {
    unsafe {
        if multiscan != 0 && !b"OPQ".contains(&((*fmt).prefix as u8)) {
            return 0;
        }
        *(*f).filename = 0;
        (*f).buffer = 0;
        *(*f).module = 0;
        *(*f).pattern = 0;
        if multiscan == 0 {
            *(*f).message = 0;
        }
        (*f).line = 0;
        (*f).end_line = 0;
        (*f).column = 0;
        (*f).end_column = 0;
        (*f).visual = false;
        (*f).number = -1;
        (*f).kind = 0;
        *out = ptr::null_mut();
        let mut m = core::mem::MaybeUninit::<crate::regex::Match>::uninit();
        let m = m.as_mut_ptr();
        (*m).ic = true;
        (*m).prog = (*fmt).program;
        let matched = crate::regex::boundaries::reovim_regex_exec(m, input, 0);
        (*fmt).program = (*m).prog;
        if matched {
            extract(input, len, fmt, m, f, multiline, multiscan, out)
        } else {
            0
        }
    }
}
unsafe fn nomatch(input: *const u8, len: usize, f: *mut Fields) -> i32 {
    unsafe {
        *(*f).filename = 0;
        (*f).line = 0;
        (*f).valid = false;
        copy_message(input, len, f)
    }
}
export!(reovim_qf_copy_nonerror,copy_message,(input:*const u8,len:usize,fields:*mut Fields)->i32);
export!(reovim_qf_nomatch,nomatch,(input:*const u8,len:usize,fields:*mut Fields)->i32);
export!(reovim_qf_parse_fields,get_fields,(input:*mut u8,len:usize,fmt:*mut Format,fields:*mut Fields,multiline:i32,multiscan:i32,tail:*mut *mut u8)->i32);
/// # Safety
/// Captures and borrowed fields follow the original regex parser contract.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_qf_extract(
    input: *const u8,
    len: usize,
    fmt: *mut Format,
    matched: *mut crate::regex::Match,
    fields: *mut Fields,
    multiline: i32,
    multiscan: i32,
    tail: *mut *mut u8,
) -> i32 {
    unsafe { extract(input, len, fmt, matched, fields, multiline, multiscan, tail) }
}
macro_rules! field_export {
    ($name:ident,$code:expr) => {
        /// # Safety
        /// The capture index is valid and the output buffers follow the Native field allocation contract.
        pub unsafe extern "C" fn $name(
            m: *mut crate::regex::Match,
            index: i32,
            f: *mut Fields,
        ) -> i32 {
            unsafe { field(m, index, f, $code, 0) }
        }
    };
}
field_export!(reovim_qf_field_b, 1);
field_export!(reovim_qf_field_n, 2);
field_export!(reovim_qf_field_l, 3);
field_export!(reovim_qf_field_e, 4);
field_export!(reovim_qf_field_c, 5);
field_export!(reovim_qf_field_k, 6);
field_export!(reovim_qf_field_t, 7);
field_export!(reovim_qf_field_m, 8);
field_export!(reovim_qf_field_p, 10);
field_export!(reovim_qf_field_v, 11);
field_export!(reovim_qf_field_s, 12);
field_export!(reovim_qf_field_o, 13);
/// # Safety
/// The filename capture can be temporarily NUL terminated and restored.
pub unsafe extern "C" fn reovim_qf_field_f(
    m: *mut crate::regex::Match,
    index: i32,
    f: *mut Fields,
    prefix: i32,
) -> i32 {
    unsafe { field(m, index, f, 0, prefix) }
}
/// # Safety
/// The capture index and tail output slot are valid.
pub unsafe extern "C" fn reovim_qf_field_r(
    m: *mut crate::regex::Match,
    index: i32,
    out: *mut *mut u8,
) -> i32 {
    // SAFETY: Caller provides valid regex match and output slot.
    unsafe { tail(m, index, out) }
}

#[cfg(test)]
mod tests {
    use super::{EfmError, EfmState, compile_efm_pattern, efm_part_length};

    #[test]
    fn efm_part_length_respects_backslash_escaped_commas() {
        assert_eq!(efm_part_length(b""), 0);
        assert_eq!(efm_part_length(b"%f:%l:%m,%f:%m"), 8);
        assert_eq!(efm_part_length(b"foo\\,bar,baz"), 8);
        assert_eq!(efm_part_length(b"foo\\\\,bar"), 5);
        assert_eq!(efm_part_length(b"trailing\\"), 9);
    }

    #[test]
    fn efm_compile_pattern_builds_regex_and_reports_errors() {
        let mut state = EfmState::default();
        let regex = compile_efm_pattern(b"%f:%l:%c: %m", 12, &mut state).unwrap();
        assert_eq!(
            regex,
            b"^\\(.\\{-1,}\\):\\(\\d\\+\\):\\(\\d\\+\\): \\(.\\+\\)$"
        );
        assert_eq!(state.captures[0], 1); // %f
        assert_eq!(state.captures[3], 2); // %l
        assert_eq!(state.captures[5], 3); // %c
        assert_eq!(state.captures[8], 4); // %m

        let mut dup_state = EfmState::default();
        assert_eq!(
            compile_efm_pattern(b"%l:%l", 5, &mut dup_state),
            Err(EfmError {
                code: 372,
                ch: i32::from(b'l')
            })
        );

        let mut bracket_state = EfmState::default();
        assert_eq!(
            compile_efm_pattern(b"%*[a-z", 6, &mut bracket_state),
            Err(EfmError { code: 374, ch: 0 })
        );

        let mut prefix_state = EfmState::default();
        let prefixed = compile_efm_pattern(b"%-Gignore.%#", 12, &mut prefix_state).unwrap();
        assert_eq!(prefixed, b"^ignore\\.*$");
        assert_eq!(prefix_state.flags, b'-' as i8);
        assert_eq!(prefix_state.prefix, b'G' as i8);
    }
}
