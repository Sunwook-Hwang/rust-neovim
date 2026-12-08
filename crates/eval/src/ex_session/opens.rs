//! Whole-session output connects Rust buffer, frame and window controllers.
use super::{
    globals::reovim_store_session_globals,
    path::{reovim_ses_arglist, reovim_ses_escape_fname, reovim_ses_put_fname, ses_fname},
    reovim_put_eol, reovim_put_line, ses_do_win, ses_win_rec, ses_winsizes,
    view::reovim_put_view,
};
use crate::ffi::libc_ext::{fprintf, fputs};
use core::ffi::c_void;
use reovim_base::typed_refs::{
    LiveTabpage, LiveWinInfo, LiveWindow, WindowRef, buf, fmark, tab, win,
};

// No callbacks occur in this predicate. Combine selection with edit eligibility
// so the same Native buffer/name/type fields need not be traversed twice.
fn edit_candidate(window: LiveWindow<'_>, flags: u32) -> bool {
    if window.is_floating() {
        return false;
    }
    let Some(buffer) = window.buffer() else {
        return false;
    };
    if buffer.read(buf::FULL_NAME).is_null()
        || buffer.is_help()
        || !buffer.read(buf::TERMINAL).is_null()
    {
        return false;
    }
    let buftype = buffer.read_cstr_bytes(buf::BUFTYPE);
    if super::is_non_editable_buftype(buftype) {
        return false;
    }
    if buffer.read(buf::FNAME).is_null() {
        // ses_do_win gives the blank selection precedence over terminal type.
        flags & 128 != 0
    } else {
        buftype.first() != Some(&b't') || flags & 65536 != 0
    }
}
/// # Safety
/// Native lists/frames, option slots and field offsets are live and valid.
/// FILE/services obey original makeopens reentry and list lifetime contracts.
pub unsafe extern "C-unwind" fn reovim_makeopens(file: *mut c_void, directory: *const u8) -> i32 {
    // SAFETY: Caller guarantees editor global lists, frames, options, and FILE are valid.
    unsafe {
        let ssop_ptr = super::retired::ssop_flags_ptr();
        let ssop_flags = *ssop_ptr;
        let alloc_free = |p: *mut c_void| reovim_base::allocation::ops::free(p);
        let global_directory = crate::startup::globals_retired::globaldir
            .get()
            .cast_const()
            .cast::<*const u8>();
        let global_arguments = crate::startup::globals_retired::global_alist
            .get()
            .cast_const()
            .cast();
        let show_tabline = crate::startup::globals_retired::p_stal
            .get()
            .cast_const()
            .cast::<i64>();
        let window_height = crate::startup::globals_retired::p_wh
            .get()
            .cast_const()
            .cast::<i64>();
        let window_width = crate::startup::globals_retired::p_wiw
            .get()
            .cast_const()
            .cast::<i64>();
        let short_messages = crate::startup::globals_retired::p_shm
            .get()
            .cast_const()
            .cast::<*const u8>();
        let only_windows = ssop_flags & 1 == 0;
        let mut restore_size = true;
        let mut edited: Option<WindowRef> = None;
        let mut current_argument = 0;
        let mut next_argument = 0;
        macro_rules! line {
            ($text:expr) => {
                if reovim_put_line(file, $text.as_ptr().cast()) == 0 {
                    return 0;
                }
            };
        }
        line!(c"let v:this_session=expand(\"<sfile>:p\")");
        line!(c"doautoall SessionLoadPre");
        if ssop_flags & 256 != 0 && reovim_store_session_globals(file) == 0 {
            return 0;
        }
        line!(c"silent only");
        if ssop_flags & 32768 != 0 {
            line!(c"silent tabonly");
        }
        if ssop_flags & 2048 != 0 {
            line!(c"exe \"cd \" . escape(expand(\"<sfile>:p:h\"), ' ')");
        } else if ssop_flags & 4096 != 0 {
            let name = super::retired::home_replace_save_c(
                core::ptr::null(),
                if (*global_directory).is_null() {
                    directory
                } else {
                    *global_directory
                },
            );
            let escaped = reovim_ses_escape_fname(name, ssop_ptr);
            let failed = fprintf(file, c"cd %s\n".as_ptr().cast(), escaped) < 0;
            alloc_free(escaped.cast());
            alloc_free(name.cast());
            if failed {
                return 0;
            }
        }
        if fprintf(file,c"%s".as_ptr().cast(),c"if expand('%') == '' && !&modified && line('$') <= 1 && getline(1) == ''\n  let s:wipebuf = bufnr('%')\nendif\n".as_ptr())<0 {return 0;}
        if ssop_flags & 32 == 0 {
            line!(c"let s:shortmess_save = &shortmess");
        }
        line!(c"set shortmess+=aoO");
        let mut buf_opt = crate::value::window::host::firstbuf_live();
        while let Some(buf) = buf_opt {
            if !(only_windows && buf.read(buf::WINDOWS) == 0)
                && !(buf.is_help() && ssop_flags & 64 == 0)
                && !(buf.read_cstr_bytes(buf::BUFTYPE).first() == Some(&b't')
                    && ssop_flags & 65536 == 0)
                && !buf.read(buf::FNAME).is_null()
                && buf.read(buf::LISTED) != 0
            {
                let line = if buf.read(buf::INFOS_SIZE) == 0 {
                    1i64
                } else {
                    let first_info = *buf.read(buf::INFOS_ITEMS).cast::<*mut c_void>();
                    LiveWinInfo::from_raw(first_info)
                        .map_or(1, |wi| i64::from(wi.mark().read(fmark::POSITION).line))
                };
                if fprintf(file, c"badd +%lld ".as_ptr().cast(), line) < 0
                    || ses_fname(file, buf, ssop_ptr, true) == 0
                {
                    return 0;
                }
            }
            buf_opt = buf.next();
        }
        if reovim_ses_arglist(
            file,
            c"argglobal".as_ptr().cast(),
            global_arguments,
            ssop_flags & 4096 == 0,
            ssop_ptr,
        ) == 0
        {
            return 0;
        }
        if ssop_flags & 4 != 0
            && fprintf(
                file,
                c"set lines=%lld columns=%lld\n".as_ptr().cast(),
                i64::from(crate::value::window::host::rows_val()),
                i64::from(crate::value::window::host::columns_val()),
            ) < 0
        {
            return 0;
        }
        let first_tab = crate::value::window::host::firsttab_live();
        let mut restore_tabline = false;
        if *show_tabline == 1 && first_tab.and_then(LiveTabpage::next).is_some() {
            line!(c"set stal=2");
            restore_tabline = true;
        }
        if ssop_flags & 32768 != 0 {
            let mut tab_opt = first_tab;
            while let Some(tab) = tab_opt {
                if tab.next().is_some() {
                    line!(c"tabnew +setlocal\\ bufhidden=wipe");
                }
                tab_opt = tab.next();
            }
            if first_tab.and_then(LiveTabpage::next).is_some() {
                line!(c"tabrewind");
            }
        }
        let current_tab = crate::value::window::host::curtab_live();
        let first_window = crate::value::window::host::firstwin_live();
        let current_window_ref = crate::value::window::host::curwin_live().map(LiveWindow::raw);
        let mut restore_dimensions = false;
        let mut tab_opt = first_tab;
        while let Some(mut tab) = tab_opt {
            let mut need_next = false;
            let mut current_number = 1;
            let first;
            let top;
            if ssop_flags & 32768 != 0 {
                if Some(tab) == current_tab {
                    first = first_window;
                    top = crate::value::window::host::topframe_live();
                } else {
                    first = tab.first_win();
                    top = tab.frame();
                }
                if Some(tab) != first_tab {
                    need_next = true;
                }
            } else {
                let Some(ct) = current_tab else {
                    break;
                };
                tab = ct;
                first = first_window;
                top = crate::value::window::host::topframe_live();
            }
            let mut win_opt = first;
            while let Some(window) = win_opt {
                if edit_candidate(window, ssop_flags) {
                    if need_next {
                        line!(c"tabnext");
                    }
                    need_next = false;
                    let Some(win_buf) = window.buffer() else {
                        return 0;
                    };
                    if fputs(c"edit ".as_ptr().cast(), file) < 0
                        || ses_fname(file, win_buf, ssop_ptr, true) == 0
                    {
                        return 0;
                    }
                    if window.read(win::ARG_IDX_INVALID) == 0 {
                        edited = Some(window.raw());
                    }
                    break;
                }
                win_opt = window.next();
            }
            if need_next {
                line!(c"tabnext");
            }
            if let Some(top_frame) = top
                && !top_frame.is_leaf()
            {
                line!(c"let s:save_splitbelow = &splitbelow");
                line!(c"let s:save_splitright = &splitright");
                line!(c"set splitbelow splitright");
                if ses_win_rec(file, top_frame, ssop_flags) == 0 {
                    return 0;
                }
                line!(c"let &splitbelow = s:save_splitbelow");
                line!(c"let &splitright = s:save_splitright");
            }
            let mut number = 0;
            win_opt = first;
            while let Some(window) = win_opt {
                if ses_do_win(window, ssop_flags) {
                    number += 1;
                } else if !window.is_floating() {
                    restore_size = false;
                }
                if current_window_ref == Some(window.raw()) {
                    current_number = number;
                }
                win_opt = window.next();
            }
            if first.and_then(LiveWindow::next).is_some() {
                line!(c"wincmd t");
                if !restore_dimensions {
                    line!(c"let s:save_winminheight = &winminheight");
                    line!(c"let s:save_winminwidth = &winminwidth");
                }
                if fprintf(
                    file,
                    c"set winminheight=0\nset winheight=1\nset winminwidth=0\nset winwidth=1\n"
                        .as_ptr()
                        .cast(),
                ) < 0
                {
                    return 0;
                }
                restore_dimensions = true;
            }
            if number > 1 && ses_winsizes(file, restore_size, first, ssop_flags) == 0 {
                return 0;
            }
            let tab_localdir = tab.read(tab::LOCALDIR);
            if ssop_flags & 4096 != 0 && !tab_localdir.is_null() {
                if fputs(c"tcd ".as_ptr().cast(), file) < 0
                    || reovim_ses_put_fname(file, tab_localdir, ssop_ptr) == 0
                    || reovim_put_eol(file) == 0
                {
                    return 0;
                }
                *super::retired::did_lcd.get() = 1;
            }
            win_opt = first;
            while let Some(window) = win_opt {
                if ses_do_win(window, ssop_flags) {
                    if reovim_put_view(
                        file,
                        window.as_ptr(),
                        tab.as_ptr(),
                        Some(window.raw()) != edited,
                        ssop_ptr,
                        current_argument,
                    ) == 0
                    {
                        return 0;
                    }
                    if number > 1 {
                        line!(c"wincmd w");
                    }
                    next_argument = window.read(win::ARG_INDEX);
                }
                win_opt = window.next();
            }
            current_argument = next_argument;
            if current_number > 1
                && fprintf(file, c"%dwincmd w\n".as_ptr().cast(), current_number) < 0
            {
                return 0;
            }
            if number > 1 && ses_winsizes(file, restore_size, first, ssop_flags) == 0 {
                return 0;
            }
            if ssop_flags & 32768 == 0 {
                break;
            }
            tab_opt = tab.next();
        }
        if ssop_flags & 32768 != 0
            && fprintf(
                file,
                c"tabnext %d\n".as_ptr().cast(),
                super::retired::tabpage_index(
                    current_tab.map_or(core::ptr::null_mut(), LiveTabpage::as_ptr),
                ),
            ) < 0
        {
            return 0;
        }
        if restore_tabline {
            line!(c"set stal=1");
        }
        if fprintf(file,c"%s".as_ptr().cast(),c"if exists('s:wipebuf') && len(win_findbuf(s:wipebuf)) == 0 && getbufvar(s:wipebuf, '&buftype') isnot# 'terminal'\n  silent exe 'bwipe ' . s:wipebuf\nendif\nunlet! s:wipebuf\n".as_ptr())<0 {return 0;}
        if fprintf(
            file,
            c"set winheight=%lld winwidth=%lld\n".as_ptr().cast(),
            *window_height,
            *window_width,
        ) < 0
        {
            return 0;
        }
        if ssop_flags & 32 != 0 {
            if fprintf(file, c"set shortmess=%s\n".as_ptr().cast(), *short_messages) < 0 {
                return 0;
            }
        } else {
            line!(c"let &shortmess = s:shortmess_save");
        }
        if restore_dimensions {
            line!(c"let &winminheight = s:save_winminheight");
            line!(c"let &winminwidth = s:save_winminwidth");
        }
        if fprintf(file,c"%s".as_ptr().cast(),c"let s:sx = expand(\"<sfile>:p:r\").\"x.vim\"\nif filereadable(s:sx)\n  exe \"source \" . fnameescape(s:sx)\nendif\n".as_ptr())<0 {return 0;}
        1
    }
}
