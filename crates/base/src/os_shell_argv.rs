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

extern "C" fn alloc(size: usize) -> *mut u8 {
    // SAFETY: forwards to the live global editor allocator.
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

#[inline]
fn xquote_suffix(quote: &[u8]) -> &[u8] {
    match quote {
        b"(" => b")",
        b"\"(" => b")\"",
        _ => quote,
    }
}

#[inline]
fn wrap_with_xquote(dst: &mut [u8], quote: &[u8], text: &[u8]) {
    let suffix = xquote_suffix(quote);
    let q = quote.len();
    let t = text.len();
    dst[..q].copy_from_slice(quote);
    dst[q..q + t].copy_from_slice(text);
    dst[q + t..q + t + suffix.len()].copy_from_slice(suffix);
    dst[q + t + suffix.len()] = 0;
}

fn format_argv_preview<'a>(args: impl IntoIterator<Item = &'a [u8]>) -> [u8; 256] {
    let mut out = [0u8; 256];
    let mut pos = 0usize;
    for arg in args {
        let needed = pos + 1 + arg.len() + 2;
        if needed >= 256 {
            // Match `strlcat` truncation into 256-byte buffer followed by `"..."` at 252..256.
            for &b in b"'".iter().chain(arg.iter()).chain(b"' ".iter()) {
                if pos < 252 {
                    out[pos] = b;
                    pos += 1;
                }
            }
            out[252..256].copy_from_slice(b"...\0");
            return out;
        }
        out[pos] = b'\'';
        pos += 1;
        out[pos..pos + arg.len()].copy_from_slice(arg);
        pos += arg.len();
        out[pos..pos + 2].copy_from_slice(b"' ");
        pos += 2;
    }
    if pos > 0 {
        // Strip trailing space.
        out[pos - 1] = 0;
    }
    out
}

fn shell_xescape_xquote(cmd_cstr: &CStr) -> *mut u8 {
    let cmd: *const u8 = cmd_cstr.as_ptr().cast();
    // SAFETY: `p_sxq`/`p_sxe` are live editor option C strings; `cmd_cstr` is NUL-terminated.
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
        let suffix = xquote_suffix(quote);
        let len = length(text);
        let total = quote.len() + len + suffix.len() + 1;
        let out = alloc(total);
        wrap_with_xquote(
            core::slice::from_raw_parts_mut(out, total),
            quote,
            core::slice::from_raw_parts(text, len),
        );
        if text.cast_const() != cmd {
            xfree(text.cast());
        }
        out
    }
}

/// # Safety
/// `cmd` and `extra` must be null or valid NUL-terminated strings.
pub unsafe fn reovim_shell_build_argv(cmd: *const u8, extra: *const u8) -> *mut *mut u8 {
    // SAFETY: `p_sh`/`p_shcf` are live editor option C strings; `cmd`/`extra` are null or NUL-terminated.
    unsafe {
        let p_sh = *crate::startup::globals_retired::p_sh
            .get()
            .cast_const()
            .cast::<*mut u8>();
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
            *out.add(i) = shell_xescape_xquote(CStr::from_ptr(cmd.cast()));
            i += 1;
        }
        *out.add(i) = ptr::null_mut();
        debug_assert!(!(*out).is_null());
        out
    }
}

/// # Safety
/// `argv` must be null or a NUL-terminated array allocated by `reovim_shell_build_argv`.
pub unsafe fn reovim_shell_free_argv(argv: *mut *mut u8) {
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

pub use reovim_shell_build_argv as entry_shell_build_argv;
pub use reovim_shell_free_argv as entry_shell_free_argv;

/// # Safety
/// Retains Neovim's `shell_argv_to_str` C entry point contract.
pub unsafe fn entry_shell_argv_to_str(mut argv: *const *const u8) -> *mut u8 {
    // SAFETY: `argv` is a NULL-terminated array of NUL-terminated C strings; `out` is a 256-byte editor allocation.
    unsafe {
        let mut args = Vec::new();
        while !(*argv).is_null() {
            args.push(CStr::from_ptr((*argv).cast()).to_bytes());
            argv = argv.add(1);
        }
        let preview = format_argv_preview(args);
        let out = xcalloc(256, 1).cast::<u8>();
        core::slice::from_raw_parts_mut(out, 256).copy_from_slice(&preview);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenize_xquote_and_preview_helpers() {
        assert_eq!(
            tokenize_words(b"sh -c \"echo \\\"hi\\\"\" \t end"),
            vec![
                &b"sh"[..],
                &b"-c"[..],
                &b"\"echo \\\"hi\\\"\""[..],
                &b"end"[..]
            ]
        );

        let mut dst = [0u8; 16];
        wrap_with_xquote(&mut dst[..8], b"\"(", b"ls");
        assert_eq!(&dst[..7], b"\"(ls)\"\0");

        let preview = format_argv_preview([&b"sh"[..], &b"-c"[..], &b"echo hi"[..]]);
        let nul = preview.iter().position(|&b| b == 0).unwrap();
        assert_eq!(&preview[..nul], b"'sh' '-c' 'echo hi'");

        let long = [b'a'; 300];
        let truncated = format_argv_preview([&long[..]]);
        assert_eq!(&truncated[252..256], b"...\0");
        assert_eq!(truncated[0], b'\'');
        assert_eq!(truncated[1], b'a');
    }
}
