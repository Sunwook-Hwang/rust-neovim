//! Building and displaying shell argument vectors with Vim's quote rules.
use crate::{
    allocation::{xcalloc, xfree, xmalloc, xstrdup},
    decoration_provider::reovim_message_core_host,
    text::{length, reovim_text_skipwhite, reovim_text_strlcat},
    text_unicode::{reovim_text_escape, reovim_text_unquote},
};
use core::{
    ffi::{CStr, c_char},
    ptr,
};

unsafe extern "C" fn alloc(size: usize) -> *mut u8 {
    unsafe { xmalloc(size).cast() }
}

unsafe extern "C" fn escape_rem_backslash(p: *const u8) -> bool {
    // SAFETY: `p` is a valid pointer inside the NUL-terminated buffer being escaped.
    unsafe {
        crate::value::expression::text::reovim_rem_backslash(reovim_message_core_host.text(), p)
    }
}

/// # Safety
/// `text` and `esc_chars` are NUL-terminated; the returned allocation uses the editor allocator.
pub(crate) unsafe fn escape_text(
    text: *const u8,
    esc_chars: *const u8,
    cc: c_char,
    bsl: bool,
) -> *mut u8 {
    // SAFETY: caller guarantees `text` and `esc_chars` are NUL-terminated and the message host is live.
    unsafe {
        let msg = &reovim_message_core_host;
        reovim_text_escape(
            text,
            esc_chars,
            cc,
            bsl,
            escape_rem_backslash,
            msg.breaks(),
            *msg.arabic() != 0 && *msg.bidi() == 0,
            alloc,
        )
    }
}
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
unsafe extern "C" fn reovim_shell_xescape_xquote(cmd: *const u8) -> *mut u8 {
    unsafe {
        let p_sxq = *(&raw const crate::startup::globals_retired::p_sxq).cast::<*mut u8>();
        let p_sxe = *(&raw const crate::startup::globals_retired::p_sxe).cast::<*mut u8>();
        let quote = CStr::from_ptr(p_sxq.cast()).to_bytes();
        if quote.is_empty() {
            return xstrdup(cmd);
        }
        let text = if quote == b"(" && *p_sxe != 0 {
            escape_text(cmd, p_sxe, b'^' as c_char, false)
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
            xfree(text.cast());
        }
        out
    }
}
pub(super) unsafe extern "C" fn reovim_shell_build_argv(
    cmd: *const u8,
    extra: *const u8,
) -> *mut *mut u8 {
    unsafe {
        let p_sh = *(&raw const crate::startup::globals_retired::p_sh).cast::<*mut u8>();
        let p_shcf = *(&raw const crate::startup::globals_retired::p_shcf).cast::<*mut u8>();
        let mut argc = reovim_tokenize(p_sh, ptr::null_mut());
        if !cmd.is_null() {
            argc += reovim_tokenize(p_shcf, ptr::null_mut());
        }
        let out = alloc((argc + 4) * size_of::<*mut u8>()).cast::<*mut u8>();
        let mut i = reovim_tokenize(p_sh, out);
        if !extra.is_null() {
            *out.add(i) = xstrdup(extra);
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
pub(crate) unsafe extern "C" fn reovim_shell_free_argv(argv: *mut *mut u8) {
    unsafe {
        if argv.is_null() {
            return;
        }
        let mut p = argv;
        while !(*p).is_null() {
            xfree((*p).cast());
            p = p.add(1);
        }
        xfree(argv.cast());
    }
}
unsafe extern "C" fn reovim_shell_argv_to_str(mut argv: *const *const u8) -> *mut u8 {
    unsafe {
        let out = xcalloc(256, 1).cast::<u8>();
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

/// # Safety
/// Retains Neovim's `shell_build_argv` C entry point contract.
#[unsafe(export_name = "shell_build_argv")]
pub unsafe extern "C" fn entry_shell_build_argv(
    cmd: *const u8,
    extra_args: *const u8,
) -> *mut *mut u8 {
    unsafe { reovim_shell_build_argv(cmd, extra_args) }
}

/// # Safety
/// Retains Neovim's `shell_free_argv` C entry point contract.
pub unsafe extern "C" fn entry_shell_free_argv(argv: *mut *mut u8) {
    unsafe { reovim_shell_free_argv(argv) }
}

/// # Safety
/// Retains Neovim's `shell_argv_to_str` C entry point contract.
pub unsafe extern "C" fn entry_shell_argv_to_str(argv: *const *const u8) -> *mut u8 {
    unsafe { reovim_shell_argv_to_str(argv) }
}
