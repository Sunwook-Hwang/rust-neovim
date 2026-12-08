//! Window view serialization retains live Native window and option state.
use super::{
    SessionFile,
    path::{ses_arglist, ses_escape_fname, ses_fname, ses_get_fname, ses_put_fname},
    put_view_curpos,
};
use crate::garray::GArray;
use core::ffi::{CStr, c_void};
use reovim_base::typed_refs::{LiveBuffer, LiveTabpage, LiveWindow, buf, tab, win};
use std::io::Write;
/// `sizeof(taggy_T)`
const TAGGY_SIZE: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ViewOptions {
    Session(u32),
    View(u32),
}

impl ViewOptions {
    const fn is_session(self) -> bool {
        matches!(self, Self::Session(_))
    }

    const fn is_view(self) -> bool {
        matches!(self, Self::View(_))
    }

    const fn bits(self) -> u32 {
        match self {
            Self::Session(bits) | Self::View(bits) => bits,
        }
    }
}

fn editable_buffer(buffer: LiveBuffer<'_>) -> bool {
    if !buffer.read(buf::TERMINAL).is_null() {
        return true;
    }
    !super::is_non_editable_buftype(buffer.read_cstr_bytes(buf::BUFTYPE))
}

pub(super) fn put_view(
    out: &mut SessionFile<'_>,
    window: LiveWindow<'_>,
    tab: LiveTabpage<'_>,
    add_edit: bool,
    options: ViewOptions,
    current_argument: i32,
) -> bool {
    // SAFETY: Caller guarantees `window`, `tab`, `out`, and editor globals are live and valid.
    unsafe {
        let global_arguments = crate::startup::globals_retired::global_alist
            .get()
            .cast_const()
            .cast::<c_void>();
        let current_window = crate::startup::globals_retired::curwin
            .get()
            .cast::<*mut c_void>();
        let current_buffer = crate::startup::globals_retired::curbuf
            .get()
            .cast::<*mut c_void>();
        let autochdir = *crate::startup::globals_retired::p_acd
            .get()
            .cast_const()
            .cast::<i32>();
        let mut did_next = false;
        let mut do_cursor = options.is_session() || options.bits() & 16384 != 0;
        let arguments = window.alist();
        if arguments.map_or(core::ptr::null(), |a| a.as_ptr().cast_const()) == global_arguments {
            if !out.put_line("argglobal") {
                return false;
            }
        } else if !ses_arglist(
            out,
            "arglocal",
            arguments.map_or(core::ptr::null(), |a| a.as_ptr().cast()),
            options.is_view()
                || options.bits() & 4096 == 0
                || !tab.read(tab::LOCALDIR).is_null()
                || !window.read(win::LOCALDIR).is_null(),
        ) {
            return false;
        }
        let argument_index = window.read(win::ARG_INDEX);
        if argument_index != current_argument
            && arguments.is_some_and(|a| argument_index < (*a.as_ptr().cast::<GArray>()).len)
            && options.is_session()
        {
            if writeln!(out, "{}argu", i64::from(argument_index) + 1).is_err() {
                return false;
            }
            did_next = true;
        }
        if add_edit && (!did_next || window.read(win::ARG_IDX_INVALID) != 0) {
            let Some(win_buf) = window.buffer() else {
                return false;
            };
            if win_buf.is_help() {
                let mut tag_bytes: &[u8] = b"";
                let index = window.read(win::TAGSTACK_INDEX);
                if index > 0 && index <= window.read(win::TAGSTACK_LEN) {
                    let tag = window
                        .field_ptr(win::TAGSTACK)
                        .cast::<u8>()
                        .add((index as usize - 1) * TAGGY_SIZE)
                        .cast::<*const u8>()
                        .read();
                    if !tag.is_null() {
                        tag_bytes = CStr::from_ptr(tag.cast()).to_bytes();
                    }
                }
                if !out.put_line("enew | setl bt=help")
                    || !out.put_bytes(b"help ")
                    || !out.put_bytes(tag_bytes)
                    || !out.put_eol()
                {
                    return false;
                }
            } else if !win_buf.read(buf::FULL_NAME).is_null() && editable_buffer(win_buf) {
                let Some(escaped) = ses_escape_fname(ses_get_fname(
                    win_buf,
                    options.is_session(),
                    options.bits(),
                    autochdir,
                )) else {
                    return false;
                };
                let eb = escaped.to_bytes();
                if !out.put_bytes(b"if bufexists(fnamemodify(\"")
                    || !out.put_bytes(eb)
                    || !out.put_bytes(b"\", \":p\")) | buffer ")
                    || !out.put_bytes(eb)
                    || !out.put_bytes(b" | else | edit ")
                    || !out.put_bytes(eb)
                    || !out.put_bytes(b" | endif\nif &buftype ==# 'terminal'\n  silent file ")
                    || !out.put_bytes(eb)
                    || !out.put_bytes(b"\nendif\n")
                {
                    return false;
                }
            } else {
                if !out.put_line("enew") {
                    return false;
                }
                if !win_buf.read(buf::FULL_NAME).is_null() {
                    let Some(escaped) = ses_escape_fname(ses_get_fname(
                        win_buf,
                        options.is_session(),
                        options.bits(),
                        autochdir,
                    )) else {
                        return false;
                    };
                    if !out.put_bytes(b"file ")
                        || !out.put_bytes(escaped.to_bytes())
                        || !out.put_eol()
                    {
                        return false;
                    }
                }
                do_cursor = false;
            }
        }
        let alt_fnum = window.read(win::ALT_FNUM);
        if alt_fnum != 0 {
            let alternate = LiveBuffer::from_raw(super::retired::buflist_findnr(alt_fnum));
            if options.is_session()
                && let Some(alt) = alternate
                && !alt.read_cstr_bytes(buf::FNAME).is_empty()
                && alt.read(buf::LISTED) != 0
                && !(alt.read_cstr_bytes(buf::BUFTYPE).first() == Some(&b't')
                    && options.bits() & 65536 == 0)
                && (!out.put_bytes(b"balt ")
                    || !ses_fname(out, alt, true, options.bits(), autochdir, true))
            {
                return false;
            }
        }
        if options.bits() & 48 != 0
            && let Some(win_buf) = window.buffer()
            && super::retired::makemap(out.as_ptr(), win_buf.as_ptr()) == 0
        {
            return false;
        }
        let saved = *current_window;
        let result = if options.bits() & (48 | 8192) != 0 {
            *current_window = window.as_ptr();
            *current_buffer = window
                .buffer()
                .map_or(core::ptr::null_mut(), LiveBuffer::as_ptr);
            let result = if options.bits() & 48 != 0 {
                crate::options::reovim_makeset(
                    out.as_ptr(),
                    2,
                    i32::from(options.is_view() || options.bits() & 32 == 0),
                )
            } else {
                crate::options::reovim_makefoldset(out.as_ptr())
            };
            *current_window = saved;
            result
        } else {
            // No service observes the temporary window in this branch.
            1
        };
        // Preserve the original curbuf normalization even without an option service.
        *current_buffer = LiveWindow::from_raw(*current_window)
            .and_then(LiveWindow::buffer)
            .map_or(core::ptr::null_mut(), LiveBuffer::as_ptr);
        if result == 0 {
            return false;
        }
        if options.bits() & 8192 != 0
            && let Some(win_buf) = window.buffer()
            && !win_buf.read(buf::FULL_NAME).is_null()
            && (win_buf.read_cstr_bytes(buf::BUFTYPE).is_empty() || win_buf.is_help())
            && super::retired::put_folds(out.as_ptr(), window.as_ptr()) == 0
        {
            return false;
        }
        if do_cursor {
            let height = window.view_height();
            let cursor = window.read(win::CURSOR);
            let line = cursor.line;
            if height <= 0 {
                if writeln!(out, "let s:l = {line}").is_err() {
                    return false;
                }
            } else if writeln!(
                out,
                "let s:l = {line} - (({} * winheight(0) + {}) / {height})",
                line - window.topline(),
                height / 2,
            )
            .is_err()
            {
                return false;
            }
            if writeln!(
                out,
                "if s:l < 1 | let s:l = 1 | endif\n\
                 keepjumps exe s:l\n\
                 normal! zt\n\
                 keepjumps {line}"
            )
            .is_err()
            {
                return false;
            }
            if cursor.col == 0 {
                if !out.put_line("normal! 0") {
                    return false;
                }
            } else if window.read(win::WRAP) == 0 && window.leftcol() > 0 && window.width() > 0 {
                let column = window.read(win::VIRTUAL_COLUMN);
                let width = window.width();
                let col1 = i64::from(column) + 1;
                let offset = i64::from(column - window.leftcol());
                let half_w = i64::from(width / 2);
                let full_w = i64::from(width);
                if writeln!(
                    out,
                    "let s:c = {col1} - (({offset} * winwidth(0) + {half_w}) / {full_w})\n\
                     if s:c > 0\n  \
                     exe 'normal! ' . s:c . '|zs' . {col1} . '|'\n\
                     else"
                )
                .is_err()
                    || !put_view_curpos(out, window, "  ")
                    || !out.put_line("endif")
                {
                    return false;
                }
            } else if !put_view_curpos(out, window, "") {
                return false;
            }
        }
        let localdir = window.read(win::LOCALDIR);
        if !localdir.is_null() && (!options.is_view() || options.bits() & 4096 != 0) {
            if !out.put_bytes(b"lcd ") || !ses_put_fname(out, localdir) || !out.put_eol() {
                return false;
            }
            super::retired::set_did_lcd(true);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::ViewOptions;

    #[test]
    fn view_options_distinguishes_session_and_view_modes() {
        let s = ViewOptions::Session(0x1234);
        assert!(s.is_session());
        assert!(!s.is_view());
        assert_eq!(s.bits(), 0x1234);

        let v = ViewOptions::View(0x5678);
        assert!(!v.is_session());
        assert!(v.is_view());
        assert_eq!(v.bits(), 0x5678);
    }
}
