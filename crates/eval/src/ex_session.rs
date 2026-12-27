//! Session window selection, frame traversal and output on Native FILE storage.
use crate::ffi::libc_ext::{fprintf, fwrite, putc};
use core::{
    ffi::{CStr, c_void},
    ptr::NonNull,
};
use reovim_base::arena::FrameId;
use reovim_base::typed_refs::{FrameLayout, LiveBuffer, LiveWindow, buf, win};
use std::io::{self, Write};
/// # Safety
/// File is a live writable Native FILE stream.
pub unsafe extern "C" fn reovim_put_eol(file: *mut c_void) -> i32 {
    // SAFETY: Caller guarantees `file` is a live writable Native FILE stream.
    unsafe { i32::from(putc(10, file) >= 0) }
}
/// # Safety
/// File is a live writable Native FILE stream; text is NUL terminated.
pub unsafe extern "C" fn reovim_put_line(file: *mut c_void, text: *const u8) -> i32 {
    // SAFETY: Caller guarantees `file` is a live writable Native FILE stream and `text` is NUL-terminated.
    unsafe { i32::from(fprintf(file, c"%s\n".as_ptr().cast(), text) >= 0) }
}

/// Owned writable C `FILE *` stream for session and view script output.
pub(super) struct SessionFile {
    raw: NonNull<c_void>,
}

impl SessionFile {
    /// Opens a session or view output file via `open_exfile`.
    pub(super) fn open(filename: &CStr, force: bool, mode: &CStr) -> Option<Self> {
        NonNull::new(retired::open_exfile(filename, force, mode)).map(|raw| Self { raw })
    }

    pub(super) fn as_ptr(&mut self) -> *mut c_void {
        self.raw.as_ptr()
    }

    pub(super) fn into_raw(self) -> *mut c_void {
        self.raw.as_ptr()
    }

    pub(super) fn put_line(&mut self, text: &str) -> bool {
        self.write_all(text.as_bytes()).is_ok() && self.write_all(b"\n").is_ok()
    }

    pub(super) fn put_eol(&mut self) -> bool {
        self.write_all(b"\n").is_ok()
    }

    pub(super) fn put_bytes(&mut self, bytes: &[u8]) -> bool {
        self.write_all(bytes).is_ok()
    }

    /// Writes the commands that map again what `buffer` has, or what all buffers have.
    pub(super) fn put_mappings(&mut self, buffer: Option<LiveBuffer<'_>>) -> bool {
        let (commands, complete) = crate::upcalls_l5_input::reovim_upcall_l5i_map_makemap(buffer);
        self.put_bytes(&commands) && complete
    }
}

impl Write for SessionFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        // SAFETY: `self.raw` is a live writable `FILE *` stream and `buf` is valid for `buf.len()` bytes.
        let written = unsafe { fwrite(buf.as_ptr().cast(), 1, buf.len(), self.raw.as_ptr()) };
        if written == 0 {
            Err(io::Error::other("fwrite failed"))
        } else {
            Ok(written)
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) fn put_view_curpos(out: &mut impl Write, window: LiveWindow<'_>, spaces: &str) -> bool {
    let result = if window.read(win::CURSWANT) == i32::MAX {
        writeln!(out, "{spaces}normal! $")
    } else {
        writeln!(
            out,
            "{spaces}normal! 0{}|",
            window.read(win::VIRTUAL_COLUMN).wrapping_add(1)
        )
    };
    result.is_ok()
}
pub(crate) fn is_non_editable_buftype(buftype: &[u8]) -> bool {
    (buftype.first() == Some(&b'n') && buftype.get(2) == Some(&b'f'))
        || matches!(buftype.first(), Some(b'a' | b'p'))
}

fn ses_do_win_decision(
    is_floating: bool,
    has_fname: bool,
    has_terminal: bool,
    is_help: bool,
    buftype: &[u8],
    ssop_flags: u32,
) -> i32 {
    if is_floating {
        return 0;
    }
    if !has_fname || (!has_terminal && is_non_editable_buftype(buftype)) {
        return (ssop_flags & 128) as i32;
    }
    if is_help {
        return (ssop_flags & 64) as i32;
    }
    if buftype.first() == Some(&b't') {
        return (ssop_flags & 65536) as i32;
    }
    1
}

fn ses_frame_split_commands(frame_layout: FrameLayout) -> (&'static str, char) {
    if frame_layout == FrameLayout::Col {
        ("split\n", 'k')
    } else {
        ("vsplit\n", 'h')
    }
}

pub(super) fn ses_do_win(window: LiveWindow<'_>, ssop_flags: u32) -> bool {
    if window.is_floating() {
        return false;
    }
    let Some(buffer) = window.buffer() else {
        return false;
    };
    ses_do_win_decision(
        false,
        !buffer.text_ptr(buf::FNAME).is_null(),
        !buffer.read(buf::TERMINAL).is_null(),
        buffer.is_help(),
        &buffer.read_cstr_bytes(buf::BUFTYPE),
        ssop_flags,
    ) != 0
}

fn ses_do_frame(frame: FrameId, ssop_flags: u32) -> bool {
    if frame.is_leaf() {
        return frame.win().is_some_and(|w| ses_do_win(w, ssop_flags));
    }
    let mut child = frame.child();
    while let Some(fr) = child {
        if ses_do_frame(fr, ssop_flags) {
            return true;
        }
        child = fr.next();
    }
    false
}

fn ses_skipframe(mut frame: Option<FrameId>, ssop_flags: u32) -> Option<FrameId> {
    while let Some(fr) = frame {
        if ses_do_frame(fr, ssop_flags) {
            return Some(fr);
        }
        frame = fr.next();
    }
    None
}

pub(super) fn ses_winsizes(
    out: &mut impl Write,
    restore: bool,
    mut window: Option<LiveWindow<'_>>,
    ssop_flags: u32,
) -> bool {
    if restore && ssop_flags & 8 != 0 {
        let mut index = 0;
        let topframe_height = reovim_base::frame_store::topframe().map_or(0, FrameId::height);
        let rows = crate::value::window::host::rows_val();
        let columns = crate::value::window::host::columns_val();
        while let Some(win) = window {
            if ses_do_win(win, ssop_flags) {
                index += 1;
                if win.outer_height() < topframe_height
                    && writeln!(
                        out,
                        "exe '{index}resize ' . ((&lines * {} + {}) / {})",
                        i64::from(win.height()),
                        i64::from(rows) / 2,
                        i64::from(rows),
                    )
                    .is_err()
                {
                    return false;
                }
                if win.width() < columns
                    && writeln!(
                        out,
                        "exe 'vert {index}resize ' . ((&columns * {} + {}) / {})",
                        i64::from(win.width()),
                        i64::from(columns) / 2,
                        i64::from(columns),
                    )
                    .is_err()
                {
                    return false;
                }
            }
            window = win.next();
        }
    } else if out.write_all(b"wincmd =\n").is_err() {
        return false;
    }
    true
}

pub(super) fn ses_win_rec(out: &mut impl Write, frame: FrameId, ssop_flags: u32) -> bool {
    let layout = frame.layout();
    if layout.is_leaf() {
        return true;
    }
    let (split, dir) = ses_frame_split_commands(layout);
    let mut count = 0;
    let mut child = ses_skipframe(frame.child(), ssop_flags);
    while let Some(fr) = child {
        child = ses_skipframe(fr.next(), ssop_flags);
        if child.is_none() {
            break;
        }
        if write!(out, "wincmd _ | wincmd |\n{split}").is_err() {
            return false;
        }
        count += 1;
    }
    if count > 0 && writeln!(out, "{count}wincmd {dir}").is_err() {
        return false;
    }
    child = ses_skipframe(frame.child(), ssop_flags);
    while let Some(fr) = child {
        // Native deliberately ignores the recursive return value.
        let _ = ses_win_rec(out, fr, ssop_flags);
        child = ses_skipframe(fr.next(), ssop_flags);
        if child.is_some() && out.write_all(b"wincmd w\n").is_err() {
            return false;
        }
    }
    true
}
pub mod path;

pub mod globals;

pub mod view;

pub mod opens;

pub mod write;

pub mod retired;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_non_editable_buftype_handles_all_vim_buftypes_and_short_strings() {
        assert!(is_non_editable_buftype(b"nofile"));
        assert!(is_non_editable_buftype(b"acwrite"));
        assert!(is_non_editable_buftype(b"prompt"));
        assert!(!is_non_editable_buftype(b"nowrite"));
        assert!(!is_non_editable_buftype(b"quickfix"));
        assert!(!is_non_editable_buftype(b"terminal"));
        assert!(!is_non_editable_buftype(b""));
        assert!(!is_non_editable_buftype(b"n"));
        assert!(!is_non_editable_buftype(b"no"));
    }

    #[test]
    fn ses_do_win_decision_respects_floating_blank_help_terminal_precedence() {
        assert_eq!(
            ses_do_win_decision(true, true, false, false, b"", u32::MAX),
            0
        );
        // Blank/nofile uses SSOP_BLANK (128)
        assert_eq!(
            ses_do_win_decision(false, false, false, false, b"", 128),
            128
        );
        assert_eq!(ses_do_win_decision(false, false, false, false, b"", 0), 0);
        assert_eq!(
            ses_do_win_decision(false, true, false, false, b"nofile", 128),
            128
        );
        // Terminal buffer with b_term != null ignores nofile check and uses SSOP_TERMINAL (65536)
        assert_eq!(
            ses_do_win_decision(false, true, true, false, b"terminal", 65536),
            65536
        );
        assert_eq!(
            ses_do_win_decision(false, true, true, false, b"terminal", 0),
            0
        );
        // Help buffer uses SSOP_HELP (64)
        assert_eq!(
            ses_do_win_decision(false, true, false, true, b"help", 64),
            64
        );
        // Normal editable buffer returns 1
        assert_eq!(ses_do_win_decision(false, true, false, false, b"", 0), 1);
    }

    #[test]
    fn ses_frame_split_commands_maps_column_and_row_frames() {
        assert_eq!(ses_frame_split_commands(FrameLayout::Col), ("split\n", 'k'));
        assert_eq!(
            ses_frame_split_commands(FrameLayout::Row),
            ("vsplit\n", 'h')
        );
    }
}
