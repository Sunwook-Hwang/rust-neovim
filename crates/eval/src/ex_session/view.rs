//! Window view serialization retains live Native window and option state.
use super::{
    path::{
        reovim_ses_arglist, reovim_ses_escape_fname, reovim_ses_put_fname, ses_fname, ses_get_fname,
    },
    put_view_curpos, reovim_put_eol, reovim_put_line,
};
use crate::ffi::libc_ext::{fprintf, fputs};
use crate::garray::GArray;
use core::ffi::c_void;
use reovim_base::typed_refs::{LiveBuffer, LiveTabpage, LiveWindow, buf, tab, win};
/// `sizeof(taggy_T)`
const TAGGY_SIZE: usize = 64;

fn editable_buffer(buffer: LiveBuffer<'_>) -> bool {
    if !buffer.read(buf::TERMINAL).is_null() {
        return true;
    }
    !super::is_non_editable_buftype(buffer.read_cstr_bytes(buf::BUFTYPE))
}

/// # Safety
/// Native field offsets, window/tab objects, FILE and host services obey the
/// original put_view lifetime/reentry contract. Writer callbacks must not
/// invalidate live window storage. Current window/buffer slots are writable.
pub unsafe extern "C-unwind" fn reovim_put_view(
    file: *mut c_void,
    window: *mut c_void,
    tab: *const c_void,
    add_edit: bool,
    flags: *const u32,
    current_argument: i32,
) -> i32 {
    // SAFETY: Caller guarantees window, tab, FILE, and option pointers are live and valid.
    unsafe {
        let Some(window) = LiveWindow::from_raw(window) else {
            return 0;
        };
        let Some(tab) = LiveTabpage::from_raw(tab.cast_mut()) else {
            return 0;
        };
        let ssop_ptr = super::retired::ssop_flags_ptr();
        let view_flags = crate::startup::globals_retired::vop_flags
            .get()
            .cast_const()
            .cast::<u32>();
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
        let alloc_free = |p: *mut c_void| reovim_base::allocation::ops::free(p);
        let mut did_next = false;
        let mut do_cursor = flags == ssop_ptr || *flags & 16384 != 0;
        let arguments = window.alist();
        if arguments.map_or(core::ptr::null(), |a| a.as_ptr().cast_const()) == global_arguments {
            if reovim_put_line(file, c"argglobal".as_ptr().cast()) == 0 {
                return 0;
            }
        } else if reovim_ses_arglist(
            file,
            c"arglocal".as_ptr().cast(),
            arguments.map_or(core::ptr::null(), |a| a.as_ptr().cast()),
            flags == view_flags
                || *flags & 4096 == 0
                || !tab.read(tab::LOCALDIR).is_null()
                || !window.read(win::LOCALDIR).is_null(),
            flags,
        ) == 0
        {
            return 0;
        }
        let argument_index = window.read(win::ARG_INDEX);
        if argument_index != current_argument
            && arguments.is_some_and(|a| argument_index < (*a.as_ptr().cast::<GArray>()).len)
            && flags == ssop_ptr
        {
            if fprintf(
                file,
                c"%lldargu\n".as_ptr().cast(),
                i64::from(argument_index) + 1,
            ) < 0
            {
                return 0;
            }
            did_next = true;
        }
        if add_edit && (!did_next || window.read(win::ARG_IDX_INVALID) != 0) {
            let Some(win_buf) = window.buffer() else {
                return 0;
            };
            let escaped = reovim_ses_escape_fname(ses_get_fname(win_buf, flags), flags);
            if win_buf.is_help() {
                let mut tag = c"".as_ptr().cast::<u8>();
                let index = window.read(win::TAGSTACK_INDEX);
                if index > 0 && index <= window.read(win::TAGSTACK_LEN) {
                    tag = window
                        .field_ptr(win::TAGSTACK)
                        .cast::<u8>()
                        .add((index as usize - 1) * TAGGY_SIZE)
                        .cast::<*const u8>()
                        .read();
                }
                if reovim_put_line(file, c"enew | setl bt=help".as_ptr().cast()) == 0
                    || fprintf(file, c"help %s".as_ptr().cast(), tag) < 0
                    || reovim_put_eol(file) == 0
                {
                    alloc_free(escaped.cast());
                    return 0;
                }
            } else if !win_buf.read(buf::FULL_NAME).is_null() && editable_buffer(win_buf) {
                if fprintf(file,c"if bufexists(fnamemodify(\"%s\", \":p\")) | buffer %s | else | edit %s | endif\nif &buftype ==# 'terminal'\n  silent file %s\nendif\n".as_ptr().cast(),escaped,escaped,escaped,escaped)<0 {
                    alloc_free(escaped.cast());return 0;
                }
            } else {
                // Preserve the original early-output failure's allocation behavior.
                if reovim_put_line(file, c"enew".as_ptr().cast()) == 0 {
                    return 0;
                }
                if !win_buf.read(buf::FULL_NAME).is_null()
                    && fprintf(file, c"file %s\n".as_ptr().cast(), escaped) < 0
                {
                    alloc_free(escaped.cast());
                    return 0;
                }
                do_cursor = false;
            }
            alloc_free(escaped.cast());
        }
        let alt_fnum = window.read(win::ALT_FNUM);
        if alt_fnum != 0 {
            let alternate = LiveBuffer::from_raw(super::retired::buflist_findnr(alt_fnum));
            if flags == ssop_ptr
                && let Some(alt) = alternate
                && !alt.read_cstr_bytes(buf::FNAME).is_empty()
                && alt.read(buf::LISTED) != 0
                && !(alt.read_cstr_bytes(buf::BUFTYPE).first() == Some(&b't')
                    && *ssop_ptr & 65536 == 0)
                && (fputs(c"balt ".as_ptr().cast(), file) < 0
                    || ses_fname(file, alt, flags, true) == 0)
            {
                return 0;
            }
        }
        if *flags & 48 != 0
            && let Some(win_buf) = window.buffer()
            && super::retired::makemap(file, win_buf.as_ptr()) == 0
        {
            return 0;
        }
        let saved = *current_window;
        let result = if *flags & (48 | 8192) != 0 {
            *current_window = window.as_ptr();
            *current_buffer = window
                .buffer()
                .map_or(core::ptr::null_mut(), LiveBuffer::as_ptr);
            let result = if *flags & 48 != 0 {
                crate::options::reovim_makeset(
                    file,
                    2,
                    i32::from(flags == view_flags || *flags & 32 == 0),
                )
            } else {
                crate::options::reovim_makefoldset(file)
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
            return 0;
        }
        if *flags & 8192 != 0
            && let Some(win_buf) = window.buffer()
            && !win_buf.read(buf::FULL_NAME).is_null()
            && (win_buf.read_cstr_bytes(buf::BUFTYPE).is_empty() || win_buf.is_help())
            && super::retired::put_folds(file, window.as_ptr()) == 0
        {
            return 0;
        }
        if do_cursor {
            let height = window.view_height();
            let cursor = window.read(win::CURSOR);
            let line = cursor.line;
            if height <= 0 {
                if fprintf(file, c"let s:l = %d\n".as_ptr().cast(), line) < 0 {
                    return 0;
                }
            } else if fprintf(
                file,
                c"let s:l = %d - ((%d * winheight(0) + %d) / %d)\n"
                    .as_ptr()
                    .cast(),
                line,
                line - window.topline(),
                height / 2,
                height,
            ) < 0
            {
                return 0;
            }
            if fprintf(
                file,
                c"if s:l < 1 | let s:l = 1 | endif\nkeepjumps exe s:l\nnormal! zt\nkeepjumps %d\n"
                    .as_ptr()
                    .cast(),
                line,
            ) < 0
            {
                return 0;
            }
            if cursor.col == 0 {
                if reovim_put_line(file, c"normal! 0".as_ptr().cast()) == 0 {
                    return 0;
                }
            } else if window.read(win::WRAP) == 0 && window.leftcol() > 0 && window.width() > 0 {
                let column = window.read(win::VIRTUAL_COLUMN);
                let width = window.width();
                if fprintf(file,c"let s:c = %lld - ((%lld * winwidth(0) + %lld) / %lld)\nif s:c > 0\n  exe 'normal! ' . s:c . '|zs' . %lld . '|'\nelse\n".as_ptr().cast(),i64::from(column)+1,i64::from(column-window.leftcol()),i64::from(width/2),i64::from(width),i64::from(column)+1)<0 || put_view_curpos(file,window,c"  ")==0 || reovim_put_line(file,c"endif".as_ptr().cast())==0 {return 0;}
            } else if put_view_curpos(file, window, c"") == 0 {
                return 0;
            }
        }
        let localdir = window.read(win::LOCALDIR);
        if !localdir.is_null() && (flags != view_flags || *flags & 4096 != 0) {
            if fputs(c"lcd ".as_ptr().cast(), file) < 0
                || reovim_ses_put_fname(file, localdir, flags) == 0
                || fprintf(file, c"\n".as_ptr().cast()) < 0
            {
                return 0;
            }
            *super::retired::did_lcd.get() = 1;
        }
        1
    }
}
