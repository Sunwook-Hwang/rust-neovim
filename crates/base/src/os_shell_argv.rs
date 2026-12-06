//! Building and displaying shell argument vectors with Vim's quote rules.
use crate::{
    allocation::{xcalloc, xfree, xmalloc, xstrdup},
    text::length,
    text_unicode::reovim_text_unquote,
};
use core::{
    ffi::{CStr, c_char},
    ptr,
};

unsafe extern "C" fn alloc(size: usize) -> *mut u8 {
    // SAFETY: forwards to editor allocator.
    unsafe { xmalloc(size).cast() }
}

/// # Safety
/// `text` and `esc_chars` are NUL-terminated; the returned allocation uses the editor allocator.
pub unsafe fn escape_text(text: *const u8, esc_chars: *const u8, cc: c_char, bsl: bool) -> *mut u8 {
    // SAFETY: caller guarantees `text` and `esc_chars` are valid NUL-terminated C strings.
    unsafe { crate::upcalls::reovim_upcall_l0_escape_text(text, esc_chars, cc, bsl) }
}

fn word_length(bytes: &[u8]) -> usize {
    let mut i = 0;
    let mut quoted = false;
    while i < bytes.len() && (quoted || !matches!(bytes[i], b' ' | b'\t')) {
        if bytes[i] == b'"' {
            quoted = !quoted;
        } else if quoted && bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 1;
        }
        i += 1;
    }
    i
}

fn tokenize_words(mut bytes: &[u8]) -> Vec<&[u8]> {
    let mut words = Vec::new();
    while !bytes.is_empty() {
        let len = word_length(bytes);
        words.push(&bytes[..len]);
        let mut rest = &bytes[len..];
        while let Some((&b, tail)) = rest.split_first() {
            if matches!(b, b' ' | b'\t') {
                rest = tail;
            } else {
                break;
            }
        }
        bytes = rest;
    }
    words
}

unsafe fn shell_xescape_xquote(cmd: *const u8) -> *mut u8 {
    // SAFETY: `p_sxq`/`p_sxe` are live editor option C strings; `cmd` is NUL-terminated.
    unsafe {
        let p_sxq = *crate::startup::globals_retired::p_sxq
            .get()
            .cast::<*mut u8>();
        let p_sxe = *crate::startup::globals_retired::p_sxe
            .get()
            .cast::<*mut u8>();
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
        let total = quote.len() + len + suffix.len() + 1;
        let out = alloc(total);
        let dst = core::slice::from_raw_parts_mut(out, total);
        dst[..quote.len()].copy_from_slice(quote);
        dst[quote.len()..quote.len() + len].copy_from_slice(core::slice::from_raw_parts(text, len));
        dst[quote.len() + len..quote.len() + len + suffix.len()].copy_from_slice(suffix);
        dst[total - 1] = 0;
        if text.cast_const() != cmd {
            xfree(text.cast());
        }
        out
    }
}

/// # Safety
/// `cmd` and `extra` must be null or valid NUL-terminated strings.
pub unsafe extern "C" fn reovim_shell_build_argv(cmd: *const u8, extra: *const u8) -> *mut *mut u8 {
    // SAFETY: `p_sh`/`p_shcf` are live editor option C strings; `cmd`/`extra` are null or NUL-terminated.
    unsafe {
        let p_sh = *(&raw const crate::startup::globals_retired::p_sh).cast::<*mut u8>();
        let p_shcf = *crate::startup::globals_retired::p_shcf
            .get()
            .cast::<*mut u8>();
        let sh_words = tokenize_words(CStr::from_ptr(p_sh.cast()).to_bytes());
        let shcf_words = if !cmd.is_null() {
            tokenize_words(CStr::from_ptr(p_shcf.cast()).to_bytes())
        } else {
            Vec::new()
        };
        let argc = sh_words.len() + shcf_words.len();
        let out = alloc((argc + 4) * size_of::<*mut u8>()).cast::<*mut u8>();
        let mut i = 0;
        for word in sh_words {
            *out.add(i) = reovim_text_unquote(word.as_ptr(), word.len(), alloc);
            i += 1;
        }
        if !extra.is_null() {
            *out.add(i) = xstrdup(extra);
            i += 1;
        }
        if !cmd.is_null() {
            for word in shcf_words {
                *out.add(i) = reovim_text_unquote(word.as_ptr(), word.len(), alloc);
                i += 1;
            }
            *out.add(i) = shell_xescape_xquote(cmd);
            i += 1;
        }
        *out.add(i) = ptr::null_mut();
        debug_assert!(!(*out).is_null());
        out
    }
}

/// # Safety
/// `argv` must be null or a NUL-terminated array allocated by `reovim_shell_build_argv`.
pub unsafe extern "C" fn reovim_shell_free_argv(argv: *mut *mut u8) {
    if argv.is_null() {
        return;
    }
    // SAFETY: `argv` is a NULL-terminated array of editor-allocated strings.
    unsafe {
        let mut p = argv;
        while !(*p).is_null() {
            xfree((*p).cast());
            p = p.add(1);
        }
        xfree(argv.cast());
    }
}

/// # Safety
/// Retains Neovim's `shell_build_argv` C entry point contract.
pub unsafe extern "C" fn entry_shell_build_argv(
    cmd: *const u8,
    extra_args: *const u8,
) -> *mut *mut u8 {
    // SAFETY: Caller upholds `shell_build_argv` C contract.
    unsafe { reovim_shell_build_argv(cmd, extra_args) }
}

/// # Safety
/// Retains Neovim's `shell_free_argv` C entry point contract.
pub unsafe extern "C" fn entry_shell_free_argv(argv: *mut *mut u8) {
    // SAFETY: Caller upholds `shell_free_argv` C contract.
    unsafe { reovim_shell_free_argv(argv) }
}

/// # Safety
/// Retains Neovim's `shell_argv_to_str` C entry point contract.
pub unsafe extern "C" fn entry_shell_argv_to_str(mut argv: *const *const u8) -> *mut u8 {
    let mut buf = Vec::with_capacity(256);
    let mut truncated = false;
    // SAFETY: `argv` is a NULL-terminated array of NUL-terminated C strings; `out` is 256-byte editor allocation.
    unsafe {
        while !(*argv).is_null() {
            let arg = CStr::from_ptr((*argv).cast()).to_bytes();
            let needed = buf.len() + 1 + arg.len() + 2;
            if needed >= 256 {
                // Match `strlcat` truncation into 256-byte buffer followed by `"..."` at 252..256.
                for &b in b"'".iter().chain(arg.iter()).chain(b"' ".iter()) {
                    if buf.len() < 255 {
                        buf.push(b);
                    }
                }
                truncated = true;
                break;
            }
            buf.push(b'\'');
            buf.extend_from_slice(arg);
            buf.extend_from_slice(b"' ");
            argv = argv.add(1);
        }
        let out = xcalloc(256, 1).cast::<u8>();
        let dst = core::slice::from_raw_parts_mut(out, 256);
        if truncated {
            let copy_len = buf.len().min(252);
            dst[..copy_len].copy_from_slice(&buf[..copy_len]);
            dst[252..256].copy_from_slice(b"...\0");
        } else if !buf.is_empty() {
            // Strip trailing space.
            let len = buf.len() - 1;
            dst[..len].copy_from_slice(&buf[..len]);
        }
        out
    }
}
