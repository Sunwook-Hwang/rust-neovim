//! Building and displaying shell argument vectors with Vim's quote rules.
use crate::{
    option_values,
    text_unicode::{escape_chars, unquote},
};
use core::ffi::CStr;
use std::ffi::CString;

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

/// What a message shows of the words of a command.
pub fn shell_argv_to_str(argv: &[CString]) -> CString {
    let preview = format_argv_preview(argv.iter().map(|word| word.to_bytes()));
    CStr::from_bytes_until_nul(&preview)
        .unwrap_or_default()
        .to_owned()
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
