//! Building and displaying shell argument vectors with Vim's quote rules.
use crate::{
    allocation::{xcalloc, xfree, xmemdupz},
    option_values,
    text_unicode::{escape_chars, unquote},
};
use core::ffi::CStr;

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

/// `command` inside the quotes of 'shellxquote'; with `(` the characters of 'shellxescape' get a `^`.
fn xquote(command: &[u8], quote: &[u8], escape: &[u8]) -> Vec<u8> {
    if quote == b"(" && !escape.is_empty() {
        let arabic = crate::live_state::arabic_shaping();
        let escaped = escape_chars(command, escape, b'^', arabic);
        [quote, &escaped, xquote_suffix(quote)].concat()
    } else {
        [quote, command, xquote_suffix(quote)].concat()
    }
}

/// The words of 'shell', `extra` and, for a `command`, the words of 'shellcmdflag' and the quoted
/// command.
fn shell_words(command: Option<&[u8]>, extra: Option<&[u8]>) -> Vec<Vec<u8>> {
    let unquoted =
        |words: &[u8]| -> Vec<Vec<u8>> { tokenize_words(words).into_iter().map(unquote).collect() };
    let mut argv = unquoted(option_values::SHELL.read().to_bytes());
    argv.extend(extra.map(<[u8]>::to_vec));
    if let Some(command) = command {
        argv.extend(unquoted(option_values::SHELLCMDFLAG.read().to_bytes()));
        argv.push(xquote(
            command,
            option_values::SHELLXQUOTE.read().to_bytes(),
            option_values::SHELLXESCAPE.read().to_bytes(),
        ));
    }
    argv
}

/// The words that run `command` in 'shell' with `extra`, or 'shell' alone.
pub fn shell_argv(command: Option<&CStr>, extra: Option<&CStr>) -> Vec<Vec<u8>> {
    shell_words(command.map(CStr::to_bytes), extra.map(CStr::to_bytes))
}

/// # Safety
/// `cmd` and `extra` must be null or valid NUL-terminated strings.
pub unsafe fn reovim_shell_build_argv(cmd: *const u8, extra: *const u8) -> *mut *mut u8 {
    // SAFETY: `cmd`/`extra` are null or NUL-terminated.
    let (command, extra) = unsafe {
        let bytes = |p: *const u8| (!p.is_null()).then(|| CStr::from_ptr(p.cast()).to_bytes());
        (bytes(cmd), bytes(extra))
    };
    let words = shell_words(command, extra);
    debug_assert!(!words.is_empty());
    // SAFETY: the array has room for every word and its closing NULL; the caller frees all of it
    // with `reovim_shell_free_argv`.
    unsafe {
        let out: *mut *mut u8 = xcalloc(words.len() + 1, size_of::<*mut u8>()).cast();
        for (i, word) in words.iter().enumerate() {
            out.add(i).write(xmemdupz(word.as_ptr().cast(), word.len()));
        }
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

        assert_eq!(xquote(b"ls", b"", b"&"), b"ls");
        assert_eq!(xquote(b"ls", b"\"(", b"&"), b"\"(ls)\"");
        assert_eq!(xquote(b"a&b", b"(", b""), b"(a&b)");
        assert_eq!(
            xquote("a&한|b".as_bytes(), b"(", b"&|"),
            "(a^&한^|b)".as_bytes()
        );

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
