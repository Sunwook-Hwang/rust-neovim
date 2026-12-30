use reovim_base::os_win_pty_quote as quote;
use std::ffi::CString;

/// Encodes UTF-8 bytes as a NUL-terminated UTF-16 buffer (matching `MultiByteToWideChar(CP_UTF8, 0)`).
pub(super) fn utf8_to_wide_nul(bytes: &[u8]) -> Vec<u16> {
    String::from_utf8_lossy(bytes)
        .encode_utf16()
        .chain(core::iter::once(0))
        .collect()
}

pub(super) fn build_cmd_line(argv: &[CString], cmdexe: bool) -> Vec<u16> {
    let line = quote::quote_command(argv.iter().map(CString::as_bytes), cmdexe);
    let without_nul = line.strip_suffix(&[0]).unwrap_or(&line);
    utf8_to_wide_nul(without_nul)
}

pub(super) fn build_env_block(env: &[CString]) -> Vec<u16> {
    let mut block = Vec::new();
    for entry in env {
        block.extend(String::from_utf8_lossy(entry.as_bytes()).encode_utf16());
        block.push(0);
    }
    block.push(0);
    block
}
