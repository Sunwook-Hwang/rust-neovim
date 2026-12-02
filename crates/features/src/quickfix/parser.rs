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
unsafe fn write(out: *mut u8, text: &[u8]) -> *mut u8 {
    unsafe {
        ptr::copy_nonoverlapping(text.as_ptr(), out, text.len());
        out.add(text.len())
    }
}
unsafe fn specifier(
    input: *const u8,
    mut output: *mut u8,
    info: *mut Format,
    index: i32,
    round: i32,
) -> *mut u8 {
    unsafe {
        let idx = index as usize;
        if (*info).captures[idx] != 0 {
            parser_error(372, i32::from(*input));
            return ptr::null_mut();
        }
        if (index != 0 && index < 9 && b"DXOPQ".contains(&((*info).prefix as u8)))
            || (index == 9 && !b"OPQ".contains(&((*info).prefix as u8)))
        {
            parser_error(373, i32::from(*input));
            return ptr::null_mut();
        }
        (*info).captures[idx] = round.wrapping_add(1) as i8;
        output = write(output, b"\\(");
        if *input == b'f' && *input.add(1) != 0 {
            output = append(
                output,
                if !matches!(*input.add(1), b'\\' | b'%') {
                    b".\\{-1,}"
                } else {
                    b"\\f\\+"
                },
            );
        } else {
            output = append(output, PATTERNS[idx]);
        }
        write(output, b"\\)")
    }
}
unsafe fn scanf(slot: *mut *const u8, base: *const u8, len: i32, mut output: *mut u8) -> *mut u8 {
    unsafe {
        let mut p = *slot;
        let end = base.add(len as usize);
        if matches!(*p, b'[' | b'\\') {
            let first = *p;
            *output = first;
            output = output.add(1);
            if first == b'[' {
                if *p.add(1) == b'^' {
                    p = p.add(1);
                    *output = *p;
                    output = output.add(1);
                }
                if p < end {
                    p = p.add(1);
                    *output = *p;
                    output = output.add(1);
                    while p < end {
                        p = p.add(1);
                        *output = *p;
                        output = output.add(1);
                        if *p == b']' {
                            break;
                        }
                    }
                    if p == end {
                        parser_error(374, 0);
                        return ptr::null_mut();
                    }
                }
            } else if p < end {
                p = p.add(1);
                *output = *p;
                output = output.add(1);
            }
            output = write(output, b"\\+");
        } else {
            parser_error(375, i32::from(*p));
            return ptr::null_mut();
        }
        *slot = p;
        output
    }
}
unsafe fn prefix(mut p: *const u8, info: *mut Format) -> *const u8 {
    unsafe {
        if matches!(*p, b'+' | b'-') {
            (*info).flags = *p as i8;
            p = p.add(1);
        }
        if b"DXAEWINCZGOPQ".contains(&*p) {
            (*info).prefix = *p as i8;
        } else {
            parser_error(376, i32::from(*p));
            return ptr::null();
        }
        p
    }
}
unsafe fn compile_pattern(base: *const u8, len: i32, info: *mut Format, mut out: *mut u8) -> i32 {
    unsafe {
        *out = b'^';
        out = out.add(1);
        let mut round = 0;
        let mut p = base;
        let end = base.add(len as usize);
        while p < end {
            if *p == b'%' {
                p = p.add(1);
                if let Some(i) = CODES.iter().position(|c| *c == *p) {
                    out = specifier(p, out, info, i as i32, round);
                    if out.is_null() {
                        return 0;
                    }
                    round += 1;
                } else if *p == b'*' {
                    p = p.add(1);
                    out = scanf(&mut p, base, len, out);
                    if out.is_null() {
                        return 0;
                    }
                } else if b"%\\.^$~[".contains(&*p) {
                    *out = *p;
                    out = out.add(1);
                } else if *p == b'#' {
                    *out = b'*';
                    out = out.add(1);
                } else if *p == b'>' {
                    (*info).continue_here = 1;
                } else if p == base.add(1) {
                    p = prefix(p, info);
                    if p.is_null() {
                        return 0;
                    }
                } else {
                    parser_error(377, i32::from(*p));
                    return 0;
                }
            } else {
                if *p == b'\\' && p.add(1) < end {
                    p = p.add(1);
                } else if b".*^$~[".contains(&*p) {
                    *out = b'\\';
                    out = out.add(1);
                }
                if *p != 0 {
                    *out = *p;
                    out = out.add(1);
                }
            }
            p = p.add(1);
        }
        *out = b'$';
        *out.add(1) = 0;
        1
    }
}
unsafe fn free_formats(slot: *mut *mut Format) {
    unsafe {
        let _v = &retired::reovim_value_host;
        while !(*slot).is_null() {
            let f = *slot;
            *slot = (*f).next;
            crate::regex::boundaries::reovim_regex_free_program(
                (*f).program,
                &raw const retired::reovim_regex_boundary_host,
            );
            crate::allocation::xfree(f.cast());
        }
        retired::fmt_start = ptr::null_mut();
    }
}
unsafe fn buffer_size(input: *const u8) -> usize {
    unsafe {
        42 + (crate::text::length(input) << 2) + PATTERNS.iter().map(|p| p.len()).sum::<usize>() + 2
    }
}
unsafe fn part_length(mut input: *const u8) -> i32 {
    unsafe {
        let base = input;
        let mut literals = 0;
        while !matches!(*input, 0 | b',') {
            if *input == b'\\' {
                if *input.add(1) != 0 {
                    input = input.add(1);
                }
                literals = 0;
            } else if literals == 8 {
                let comma = crate::text::reovim_text_find_nul(input, b',' as _).cast_const();
                input = comma;
                if *comma == 0 {
                    break;
                }
                let mut slash = comma;
                while slash > base && *slash.sub(1) == b'\\' {
                    slash = slash.sub(1);
                }
                if comma.offset_from(slash) % 2 == 0 {
                    break;
                }
                input = comma.add(1);
                literals = 0;
                continue;
            } else {
                literals += 1;
            }
            input = input.add(1);
        }
        input.offset_from(base) as i32
    }
}
unsafe fn parse(mut input: *mut u8) -> *mut Format {
    unsafe {
        let _v = &retired::reovim_value_host;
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
            (*f).program = crate::regex::reovim_vim_regcomp(
                buffer,
                COMPILE_FLAGS,
                &raw const crate::regex::reovim_regex_host,
            );
            if (*f).program.is_null() {
                free_formats(&mut first);
                break;
            }
            input = crate::options::reovim_skip_to_option_part(
                input.add(len as usize),
                retired::option_host() as *const _,
            );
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
        let _v = &retired::reovim_value_host;
        (*f).filename = crate::allocation::xmalloc(COMMAND_SIZE + 1).cast();
        (*f).module = crate::allocation::xmalloc(COMMAND_SIZE + 1).cast();
        (*f).message_capacity = COMMAND_SIZE + 1;
        (*f).message = crate::allocation::xmalloc((*f).message_capacity).cast();
        (*f).pattern = crate::allocation::xmalloc(COMMAND_SIZE + 1).cast();
    }
}
unsafe fn free_fields(f: *mut Fields) {
    unsafe {
        let _v = &retired::reovim_value_host;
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
                if crate::value::window::reovim_buflist_findnr(n, retired::option_host().windows())
                    .is_null()
                {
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
        let matched = crate::regex::boundaries::reovim_regex_exec(
            m,
            input,
            0,
            &raw const retired::reovim_regex_boundary_host,
        );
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
    unsafe { tail(m, index, out) }
}
