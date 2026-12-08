//! Session window selection, frame traversal and output on Native FILE storage.
use crate::ffi::libc_ext::{fprintf, putc};
use core::ffi::{CStr, c_void};
use reovim_base::typed_refs::{LiveFrame, LiveWindow, buf, win};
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
/// # Safety
/// `file` is a live writable Native FILE stream.
pub(super) unsafe fn put_view_curpos(
    file: *mut c_void,
    window: LiveWindow<'_>,
    spaces: &CStr,
) -> i32 {
    // SAFETY: Caller guarantees `file` is a live writable Native FILE stream.
    unsafe {
        let result = if window.read(win::CURSWANT) == i32::MAX {
            fprintf(file, c"%snormal! $\n".as_ptr().cast(), spaces.as_ptr())
        } else {
            fprintf(
                file,
                c"%snormal! 0%d|\n".as_ptr().cast(),
                spaces.as_ptr(),
                window.read(win::VIRTUAL_COLUMN) + 1,
            )
        };
        i32::from(result >= 0)
    }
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

fn ses_frame_split_commands(frame_layout: u8) -> (&'static CStr, &'static CStr) {
    if frame_layout == 2 {
        (c"split\n", c"%dwincmd k\n")
    } else {
        (c"vsplit\n", c"%dwincmd h\n")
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
        !buffer.read(buf::FNAME).is_null(),
        !buffer.read(buf::TERMINAL).is_null(),
        buffer.is_help(),
        buffer.read_cstr_bytes(buf::BUFTYPE),
        ssop_flags,
    ) != 0
}

fn ses_do_frame(frame: LiveFrame<'_>, ssop_flags: u32) -> bool {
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

fn ses_skipframe<'a>(mut frame: Option<LiveFrame<'a>>, ssop_flags: u32) -> Option<LiveFrame<'a>> {
    while let Some(fr) = frame {
        if ses_do_frame(fr, ssop_flags) {
            return Some(fr);
        }
        frame = fr.next();
    }
    None
}

/// # Safety
/// `file` is a live writable Native FILE stream and window/frame globals are valid.
pub(super) unsafe fn ses_winsizes(
    file: *mut c_void,
    restore: bool,
    mut window: Option<LiveWindow<'_>>,
    ssop_flags: u32,
) -> i32 {
    // SAFETY: Caller guarantees `file` is a live writable Native FILE stream and globals are valid.
    unsafe {
        if restore && ssop_flags & 8 != 0 {
            let mut index = 0;
            let topframe_height =
                crate::value::window::host::topframe_live().map_or(0, LiveFrame::height);
            let rows = crate::value::window::host::rows_val();
            let columns = crate::value::window::host::columns_val();
            while let Some(win) = window {
                if ses_do_win(win, ssop_flags) {
                    index += 1;
                    if win.outer_height() < topframe_height
                        && fprintf(
                            file,
                            c"exe '%dresize ' . ((&lines * %lld + %lld) / %lld)\n"
                                .as_ptr()
                                .cast(),
                            index,
                            i64::from(win.height()),
                            i64::from(rows) / 2,
                            i64::from(rows),
                        ) < 0
                    {
                        return 0;
                    }
                    if win.width() < columns
                        && fprintf(
                            file,
                            c"exe 'vert %dresize ' . ((&columns * %lld + %lld) / %lld)\n"
                                .as_ptr()
                                .cast(),
                            index,
                            i64::from(win.width()),
                            i64::from(columns) / 2,
                            i64::from(columns),
                        ) < 0
                    {
                        return 0;
                    }
                }
                window = win.next();
            }
        } else if reovim_put_line(file, c"wincmd =".as_ptr().cast()) == 0 {
            return 0;
        }
        1
    }
}

/// # Safety
/// `file` is a live writable Native FILE stream and `frame` is an acyclic live frame tree.
pub(super) unsafe fn ses_win_rec(
    file: *mut c_void,
    frame: LiveFrame<'_>,
    ssop_flags: u32,
) -> i32 {
    // SAFETY: Caller guarantees `file` is a live writable Native FILE stream and `frame` is acyclic.
    unsafe {
        let layout = frame.layout_raw();
        if layout == 0 {
            return 1;
        }
        let (split, move_back) = ses_frame_split_commands(layout);
        let mut count = 0;
        let mut child = ses_skipframe(frame.child(), ssop_flags);
        while let Some(fr) = child {
            child = ses_skipframe(fr.next(), ssop_flags);
            if child.is_none() {
                break;
            }
            if fprintf(
                file,
                c"%s%s".as_ptr().cast(),
                c"wincmd _ | wincmd |\n".as_ptr(),
                split.as_ptr(),
            ) < 0
            {
                return 0;
            }
            count += 1;
        }
        if count > 0 && fprintf(file, move_back.as_ptr().cast(), count) < 0 {
            return 0;
        }
        child = ses_skipframe(frame.child(), ssop_flags);
        while let Some(fr) = child {
            // Native deliberately ignores the recursive return value.
            ses_win_rec(file, fr, ssop_flags);
            child = ses_skipframe(fr.next(), ssop_flags);
            if child.is_some() && reovim_put_line(file, c"wincmd w".as_ptr().cast()) == 0 {
                return 0;
            }
        }
        1
    }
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
        assert_eq!(ses_frame_split_commands(2), (c"split\n", c"%dwincmd k\n"));
        assert_eq!(ses_frame_split_commands(1), (c"vsplit\n", c"%dwincmd h\n"));
    }
}
