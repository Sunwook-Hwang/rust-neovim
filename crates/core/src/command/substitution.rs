//! Replacement ownership, substitute flags and shell redirection builders.
use super::ranges::RangeHost;
use crate::{
    allocation::{AllocationHost, reovim_xcalloc, reovim_xfree, reovim_xmalloc, reovim_xrealloc},
    garray::string_len,
    text::{reovim_text_skiptowhite, reovim_text_strlcat, reovim_text_strlcpy},
};
use core::{ffi::c_void, ptr};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Replacement {
    pub sub: *mut u8,
    pub timestamp: i64,
    pub additional_data: *mut c_void,
}
#[repr(C)]
pub struct Flags {
    pub do_all: bool,
    pub do_ask: bool,
    pub do_count: bool,
    pub do_error: bool,
    pub do_print: bool,
    pub do_list: bool,
    pub do_number: bool,
    pub do_ic: i32,
}
#[repr(C)]
pub struct SubstitutionHost {
    pub range: *const RangeHost,
    pub replacement: *mut Replacement,
    pub previous: *mut *mut u8,
    pub global_default: *const i32,
    pub ids: *const i32,
    pub shell: *const *mut u8,
    pub shell_quote: *const *mut u8,
    pub shell_redir: *const *mut u8,
    pub unix: bool,
    pub identifier: unsafe extern "C" fn(i32) -> bool,
    pub rem_backslash: unsafe extern "C" fn(*const u8) -> bool,
    pub invocation: unsafe extern "C" fn(*mut u8, *mut usize) -> *mut u8,
}
unsafe fn format_percent_s(out: *mut u8, size: usize, fmt: *const u8, value: *const u8) {
    unsafe {
        if size == 0 {
            return;
        }
        let max = size - 1;
        let mut written = 0usize;
        let mut p = fmt;
        let mut replaced = false;
        while *p != 0 && written < max {
            if *p == b'%' && *p.add(1) == b'%' {
                *out.add(written) = b'%';
                written += 1;
                p = p.add(2);
            } else if !replaced && *p == b'%' && *p.add(1) == b's' {
                let mut v = value;
                while *v != 0 && written < max {
                    *out.add(written) = *v;
                    written += 1;
                    v = v.add(1);
                }
                replaced = true;
                p = p.add(2);
            } else {
                *out.add(written) = *p;
                written += 1;
                p = p.add(1);
            }
        }
        *out.add(written) = 0;
    }
}
unsafe fn format_redir_pair(out: *mut u8, size: usize, opt: *const u8, name: *const u8) {
    unsafe {
        if size == 0 {
            return;
        }
        let max = size - 1;
        let mut written = 0usize;
        let push_byte = |b: u8, w: &mut usize| {
            if *w < max {
                *out.add(*w) = b;
                *w += 1;
            }
        };
        let push_cstr = |mut s: *const u8, w: &mut usize| {
            while *s != 0 && *w < max {
                *out.add(*w) = *s;
                *w += 1;
                s = s.add(1);
            }
        };
        push_byte(b' ', &mut written);
        push_cstr(opt, &mut written);
        push_byte(b' ', &mut written);
        push_cstr(name, &mut written);
        *out.add(written) = 0;
    }
}
unsafe fn allocation(h: &SubstitutionHost) -> *const AllocationHost {
    unsafe { (*(*(*h.range).lookup).arguments).allocation }
}
unsafe fn id(h: &SubstitutionHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
unsafe fn prefix(p: *const u8, b: &[u8]) -> bool {
    unsafe { b.iter().enumerate().all(|(i, v)| *p.add(i) == *v) }
}
/// # Safety
/// Replacement points to readable storage; the returned value retains Native borrowed ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sub_get(output: *mut Replacement, host: *const SubstitutionHost) {
    unsafe {
        *output = *(*host).replacement;
    }
}
/// # Safety
/// Transferred string is allocated; unchanged additional_data is retained without freeing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sub_set(sub: Replacement, host: *const SubstitutionHost) {
    unsafe {
        let h = &*host;
        reovim_xfree((*h.replacement).sub.cast(), allocation(h));
        if sub.additional_data != (*h.replacement).additional_data {
            reovim_xfree((*h.replacement).additional_data, allocation(h));
        }
        *h.replacement = sub;
    }
}
/// # Safety
/// Current replacement allocations belong to the Native allocator.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sub_free(host: *const SubstitutionHost) {
    unsafe {
        reovim_sub_set(
            Replacement {
                sub: ptr::null_mut(),
                timestamp: 0,
                additional_data: ptr::null_mut(),
            },
            host,
        );
    }
}
/// # Safety
/// Capacity and needed_len satisfy Native signed-size preconditions; allocation is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sub_grow(
    start: *mut *mut u8,
    capacity: *mut i32,
    mut needed: i32,
    host: *const SubstitutionHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        if (*start).is_null() {
            *capacity = needed + 50;
            *start = reovim_xcalloc(1, *capacity as usize, allocation(h)).cast();
            **start = 0;
            *start
        } else {
            let len = string_len(*start);
            needed += len as i32;
            if needed > *capacity {
                let previous = *capacity as usize;
                *capacity = needed + 50;
                let added = *capacity as usize - previous;
                *start = reovim_xrealloc((*start).cast(), *capacity as usize, allocation(h)).cast();
                ptr::write_bytes((*start).add(previous), 0, added);
            }
            (*start).add(len)
        }
    }
}
/// # Safety
/// Flags and pattern selector are writable and command is terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sub_flags(
    mut cmd: *mut u8,
    f: *mut Flags,
    pattern: *mut i32,
    host: *const SubstitutionHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        if *cmd == b'&' {
            cmd = cmd.add(1);
        } else {
            (*f).do_all = *h.global_default != 0;
            (*f).do_ask = false;
            (*f).do_error = true;
            (*f).do_print = false;
            (*f).do_list = false;
            (*f).do_count = false;
            (*f).do_number = false;
            (*f).do_ic = 0;
        }
        while *cmd != 0 {
            match *cmd {
                b'g' => (*f).do_all = !(*f).do_all,
                b'c' => (*f).do_ask = !(*f).do_ask,
                b'n' => (*f).do_count = true,
                b'e' => (*f).do_error = !(*f).do_error,
                b'r' => *pattern = id(h, 0),
                b'p' => (*f).do_print = true,
                b'#' => {
                    (*f).do_print = true;
                    (*f).do_number = true;
                }
                b'l' => {
                    (*f).do_print = true;
                    (*f).do_list = true;
                }
                b'i' => (*f).do_ic = 1,
                b'I' => (*f).do_ic = 2,
                _ => break,
            }
            cmd = cmd.add(1);
        }
        if (*f).do_count {
            (*f).do_ask = false;
        }
        cmd
    }
}
/// # Safety
/// Delimiter follows Native ctype input requirements (unsigned byte or EOF).
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_sub_delimiter(
    c: i32,
    _host: *const SubstitutionHost,
) -> i32 {
    unsafe {
        unsafe extern "C" {
            fn isalpha(c: i32) -> i32;
        }
        if isalpha(c) != 0 {
            crate::message::emsg(
                c"E146: Regular expressions can't be delimited by letters"
                    .as_ptr()
                    .cast(),
            );
            0
        } else {
            1
        }
    }
}
/// # Safety
/// Replacement is writable through NUL and the composed-character service preserves Native stepping.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sub_skip(
    mut p: *mut u8,
    delimiter: i32,
    _host: *const SubstitutionHost,
) -> *mut u8 {
    unsafe {
        while *p != 0 {
            if i32::from(*p as i8) == delimiter {
                *p = 0;
                return p.add(1);
            }
            if *p == b'\\' && *p.add(1) != 0 {
                p = p.add(1);
            }
            p = p.add(crate::grapheme::utfc_ptr2len(p) as usize);
        }
        p
    }
}
/// # Safety
/// Pattern is writable and optional output/flags slots follow Native caller contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_vimgrep_pattern(
    mut p: *mut u8,
    subject: *mut *mut u8,
    flags: *mut i32,
    host: *const SubstitutionHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        if (h.identifier)(i32::from(*p)) {
            if !subject.is_null() {
                *subject = p;
            }
            p = reovim_text_skiptowhite(p);
            if !subject.is_null() && *p != 0 {
                *p = 0;
                p = p.add(1);
            }
        } else {
            if !subject.is_null() {
                *subject = p.add(1);
            }
            let c = i32::from(*p);
            p = crate::regex::reovim_skip_regexp_ex(
                p.add(1),
                c,
                1,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                crate::host_tables::regex(),
            );
            if i32::from(*p as i8) != c {
                return ptr::null_mut();
            }
            if !subject.is_null() {
                *p = 0;
            }
            p = p.add(1);
            while matches!(*p, b'g' | b'j' | b'f') {
                if !flags.is_null() {
                    *flags |= id(
                        h,
                        match *p {
                            b'g' => 1,
                            b'j' => 2,
                            _ => 3,
                        },
                    );
                }
                p = p.add(1);
            }
        }
        p
    }
}
/// # Safety
/// Shell command is terminated and rem_backslash observes current Native option state.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_filter_pipe(
    cmd: *const u8,
    host: *const SubstitutionHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let mut quoted = false;
        let mut p = cmd;
        while *p != 0 {
            if !quoted && *p == b'|' {
                return p.cast_mut();
            }
            if *p == b'"' {
                quoted = !quoted;
            } else if (h.rem_backslash)(p) {
                p = p.add(1);
            }
            p = p.add(1);
        }
        ptr::null_mut()
    }
}
/// # Safety
/// Shell redirection format satisfies the original printf contract; output has buflen capacity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_filter_append_redir(
    buf: *mut u8,
    len: usize,
    opt: *const u8,
    name: *const u8,
    _host: *const SubstitutionHost,
) {
    unsafe {
        let end = string_len(buf);
        let mut p = opt;
        let mut found = false;
        while *p != 0 {
            if *p != b'%' {
                p = p.add(1);
                continue;
            }
            if *p.add(1) == b's' {
                found = true;
                break;
            } else if *p.add(1) == b'%' {
                p = p.add(1);
            }
            p = p.add(1);
        }
        if found {
            *buf.add(end) = b' ';
            format_percent_s(buf.add(end + 1), len.wrapping_sub(end + 1), opt, name);
        } else {
            format_redir_pair(buf.add(end), len.wrapping_sub(end), opt, name);
        }
    }
}

pub(crate) unsafe fn append_redir(buf: *mut u8, len: usize, opt: *const u8, name: *const u8) {
    unsafe {
        reovim_filter_append_redir(
            buf,
            len,
            opt,
            name,
            (*(*crate::quickfix::dummy::host()).shell).substitution,
        );
    }
}
/// # Safety
/// Previous command allocation is released without changing Native's borrowed global pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_filter_free_previous(host: *const SubstitutionHost) {
    unsafe {
        let h = &*host;
        reovim_xfree((*h.previous).cast(), allocation(h));
    }
}
/// # Safety
/// Previous command global and error service retain Native contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_filter_has_previous(host: *const SubstitutionHost) -> i32 {
    unsafe {
        if (*(*host).previous).is_null() {
            crate::message::emsg(c"E34: No previous command".as_ptr().cast());
            0
        } else {
            1
        }
    }
}
/// # Safety
/// Shell globals and input strings remain readable across Native allocation callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_filter_command(
    cmd: *mut u8,
    input: *mut u8,
    output: *mut u8,
    do_in: bool,
    host: *const SubstitutionHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let fish = h.unix && prefix((h.invocation)(*h.shell, ptr::null_mut()), b"fish");
        let pwsh = prefix((h.invocation)(*h.shell, ptr::null_mut()), b"pwsh")
            || prefix((h.invocation)(*h.shell, ptr::null_mut()), b"powershell");
        let mut len = string_len(cmd) + 1;
        len += if fish {
            b"begin; ; end".len()
        } else if !pwsh {
            2
        } else {
            0
        };
        if !input.is_null() {
            len += string_len(input)
                + if pwsh {
                    b"& { Get-Content  | &  }".len() + 6
                } else {
                    b" {  <  } ".len()
                };
        }
        if do_in && pwsh {
            len += b" $input | \0".len();
        }
        if !output.is_null() {
            len += string_len(output) + string_len(*h.shell_redir) + 2;
        }
        let buf = reovim_xmalloc(len, allocation(h)).cast::<u8>();
        if pwsh {
            if !input.is_null() {
                reovim_text_strlcpy(buf, c"& { Get-Content ".as_ptr().cast(), len - 1);
                reovim_text_strlcat(buf, input, len - 1);
                reovim_text_strlcat(buf, c" | & ".as_ptr().cast(), len - 1);
                reovim_text_strlcat(buf, cmd, len - 1);
                reovim_text_strlcat(buf, c" }".as_ptr().cast(), len - 1);
            } else if do_in {
                reovim_text_strlcpy(buf, c" $input | ".as_ptr().cast(), len - 1);
                reovim_text_strlcat(buf, cmd, len);
            } else {
                reovim_text_strlcpy(buf, cmd, len);
            }
        } else if h.unix {
            if !input.is_null() || !output.is_null() {
                format_percent_s(
                    buf,
                    len,
                    if fish {
                        c"begin; %s; end".as_ptr().cast()
                    } else {
                        c"(%s)".as_ptr().cast()
                    },
                    cmd,
                );
            } else {
                reovim_text_strlcpy(buf, cmd, len);
            }
            if !input.is_null() {
                reovim_text_strlcat(buf, c" < ".as_ptr().cast(), len - 1);
                reovim_text_strlcat(buf, input, len - 1);
            }
        } else {
            reovim_text_strlcpy(buf, cmd, len);
            if !input.is_null() {
                if **h.shell_quote == 0 {
                    let pipe = reovim_filter_pipe(buf, host);
                    if !pipe.is_null() {
                        *pipe = 0;
                    }
                }
                reovim_text_strlcat(buf, c" < ".as_ptr().cast(), len);
                reovim_text_strlcat(buf, input, len);
                if **h.shell_quote == 0 {
                    let pipe = reovim_filter_pipe(cmd, host);
                    if !pipe.is_null() {
                        reovim_text_strlcat(buf, c" ".as_ptr().cast(), len - 1);
                        reovim_text_strlcat(buf, pipe, len - 1);
                    }
                }
            }
        }
        if !output.is_null() {
            reovim_filter_append_redir(buf, len, *h.shell_redir, output, host);
        }
        buf
    }
}

crate::foundations::layout!(
    reovim_ex_substitution_replacement_layout,
    Replacement {
        sub,
        timestamp,
        additional_data
    }
);

crate::foundations::layout!(
    reovim_ex_substitution_flags_layout,
    Flags {
        do_all,
        do_ask,
        do_count,
        do_error,
        do_print,
        do_list,
        do_number,
        do_ic
    }
);

crate::foundations::layout!(
    reovim_ex_substitution_substitutionhost_layout,
    SubstitutionHost {
        range,
        replacement,
        previous,
        global_default,
        ids,
        shell,
        shell_quote,
        shell_redir,
        unix,
        identifier,
        rem_backslash,
        invocation
    }
);
