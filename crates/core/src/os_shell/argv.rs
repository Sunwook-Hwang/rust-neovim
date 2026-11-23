//! Building and displaying shell argument vectors with Vim's quote rules.
use crate::{
    allocation::{AllocationHost, reovim_xcalloc, reovim_xfree, reovim_xmalloc, reovim_xstrdup},
    text::{length, reovim_text_skipwhite, reovim_text_strlcat},
    text_unicode::reovim_text_unquote,
};
use core::{
    ffi::{CStr, c_char},
    ptr,
};

unsafe extern "C" {
    static reovim_allocation_host: AllocationHost;
    static mut p_sh: *mut u8;
    static mut p_shcf: *mut u8;
    static mut p_sxq: *mut u8;
    static mut p_sxe: *mut u8;
    fn vim_strsave_escaped_ext(s: *const u8, esc: *const u8, cc: c_char, bsl: bool) -> *mut u8;
}
unsafe extern "C" fn alloc(size: usize) -> *mut u8 {
    unsafe { reovim_xmalloc(size, &raw const reovim_allocation_host).cast() }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_word_length(word: *const u8) -> usize {
    unsafe {
        let mut p = word;
        let mut quoted = false;
        while *p != 0 && (quoted || !matches!(*p, b' ' | b'\t')) {
            if *p == b'"' {
                quoted = !quoted;
            } else if quoted && *p == b'\\' && *p.add(1) != 0 {
                p = p.add(1);
            }
            p = p.add(1);
        }
        p.offset_from(word) as usize
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tokenize(mut p: *const u8, out: *mut *mut u8) -> usize {
    unsafe {
        let mut count = 0;
        while *p != 0 {
            let len = reovim_word_length(p);
            if !out.is_null() {
                *out.add(count) = reovim_text_unquote(p, len, alloc);
            }
            count += 1;
            p = reovim_text_skipwhite(p.add(len));
        }
        count
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shell_xescape_xquote(cmd: *const u8) -> *mut u8 {
    unsafe {
        let quote = CStr::from_ptr(p_sxq.cast()).to_bytes();
        if quote.is_empty() {
            return reovim_xstrdup(cmd, &raw const reovim_allocation_host);
        }
        let text = if quote == b"(" && *p_sxe != 0 {
            vim_strsave_escaped_ext(cmd, p_sxe, b'^' as c_char, false)
        } else {
            cmd.cast_mut()
        };
        let suffix: &[u8] = match quote {
            b"(" => b")",
            b"\"(" => b")\"",
            _ => quote,
        };
        let len = length(text);
        let out = alloc(quote.len() + len + suffix.len() + 1);
        ptr::copy_nonoverlapping(quote.as_ptr(), out, quote.len());
        ptr::copy_nonoverlapping(text, out.add(quote.len()), len);
        ptr::copy_nonoverlapping(suffix.as_ptr(), out.add(quote.len() + len), suffix.len());
        *out.add(quote.len() + len + suffix.len()) = 0;
        if text.cast_const() != cmd {
            reovim_xfree(text.cast(), &raw const reovim_allocation_host);
        }
        out
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_shell_build_argv(
    cmd: *const u8,
    extra: *const u8,
) -> *mut *mut u8 {
    unsafe {
        let mut argc = reovim_tokenize(p_sh, ptr::null_mut());
        if !cmd.is_null() {
            argc += reovim_tokenize(p_shcf, ptr::null_mut());
        }
        let out = alloc((argc + 4) * size_of::<*mut u8>()).cast::<*mut u8>();
        let mut i = reovim_tokenize(p_sh, out);
        if !extra.is_null() {
            *out.add(i) = reovim_xstrdup(extra, &raw const reovim_allocation_host);
            i += 1;
        }
        if !cmd.is_null() {
            i += reovim_tokenize(p_shcf, out.add(i));
            *out.add(i) = reovim_shell_xescape_xquote(cmd);
            i += 1;
        }
        *out.add(i) = ptr::null_mut();
        debug_assert!(!(*out).is_null());
        out
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_shell_free_argv(argv: *mut *mut u8) {
    unsafe {
        if argv.is_null() {
            return;
        }
        let mut p = argv;
        while !(*p).is_null() {
            reovim_xfree((*p).cast(), &raw const reovim_allocation_host);
            p = p.add(1);
        }
        reovim_xfree(argv.cast(), &raw const reovim_allocation_host);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shell_argv_to_str(mut argv: *const *const u8) -> *mut u8 {
    unsafe {
        let out = reovim_xcalloc(256, 1, &raw const reovim_allocation_host).cast::<u8>();
        let mut used = 0;
        while !(*argv).is_null() {
            reovim_text_strlcat(out, c"'".as_ptr().cast(), 256);
            reovim_text_strlcat(out, *argv, 256);
            used = reovim_text_strlcat(out, c"' ".as_ptr().cast(), 256);
            if used >= 256 {
                ptr::copy_nonoverlapping(c"...".as_ptr().cast(), out.add(252), 4);
                return out;
            }
            argv = argv.add(1);
        }
        if used > 0 {
            *out.add(used - 1) = 0;
        }
        out
    }
}
