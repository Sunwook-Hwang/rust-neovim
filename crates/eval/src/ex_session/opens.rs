//! Whole-session output connects Rust buffer, frame and window controllers.
use super::{
    SessionFile,
    globals::store_session_globals,
    path::{ses_arglist, ses_escape_fname, ses_fname, ses_put_fname},
    ses_do_win, ses_win_rec, ses_winsizes,
    view::{ViewOptions, put_view},
};
use core::ffi::{CStr, c_void};
use reovim_base::typed_refs::{
    LiveBuffer, LiveTabpage, LiveWinInfo, LiveWindow, WindowRef, buf, fmark, tab, win,
};
use std::io::Write;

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

fn should_write_badd(buf: LiveBuffer<'_>, only_windows: bool, ssop_flags: u32) -> bool {
    !(only_windows && buf.read(buf::WINDOWS) == 0)
        && !(buf.is_help() && ssop_flags & 64 == 0)
        && !(buf.read_cstr_bytes(buf::BUFTYPE).first() == Some(&b't') && ssop_flags & 65536 == 0)
        && !buf.read(buf::FNAME).is_null()
        && buf.read(buf::LISTED) != 0
}

pub(super) fn makeopens(out: &mut SessionFile<'_>, directory: *const u8) -> bool {
    // SAFETY: Editor global lists, frames, options, and `directory` are live on the main thread.
    unsafe {
        let ssop_flags = *super::retired::ssop_flags_ptr();
        let autochdir = *crate::startup::globals_retired::p_acd
            .get()
            .cast_const()
            .cast::<i32>();
        let global_directory = crate::startup::globals_retired::globaldir
            .get()
            .cast_const()
            .cast::<*const u8>();
        let global_arguments = crate::startup::globals_retired::global_alist
            .get()
            .cast_const()
            .cast();
        let show_tabline = *crate::startup::globals_retired::p_stal
            .get()
            .cast_const()
            .cast::<i64>();
        let window_height = *crate::startup::globals_retired::p_wh
            .get()
            .cast_const()
            .cast::<i64>();
        let window_width = *crate::startup::globals_retired::p_wiw
            .get()
            .cast_const()
            .cast::<i64>();
        let short_messages = *crate::startup::globals_retired::p_shm
            .get()
            .cast_const()
            .cast::<*const u8>();
        let only_windows = ssop_flags & 1 == 0;
        let mut restore_size = true;
        let mut edited: Option<WindowRef> = None;
        let mut current_argument = 0;
        let mut next_argument = 0;
        if !out.put_line("let v:this_session=expand(\"<sfile>:p\")")
            || !out.put_line("doautoall SessionLoadPre")
        {
            return false;
        }
        if ssop_flags & 256 != 0 && !store_session_globals(out) {
            return false;
        }
        if !out.put_line("silent only") {
            return false;
        }
        if ssop_flags & 32768 != 0 && !out.put_line("silent tabonly") {
            return false;
        }
        if ssop_flags & 2048 != 0 {
            if !out.put_line("exe \"cd \" . escape(expand(\"<sfile>:p:h\"), ' ')") {
                return false;
            }
        } else if ssop_flags & 4096 != 0 {
            let name = super::retired::home_replace_save_c(
                core::ptr::null(),
                if (*global_directory).is_null() {
                    directory
                } else {
                    *global_directory
                },
            );
            let escaped = ses_escape_fname(name);
            reovim_base::allocation::ops::free(name.cast());
            let Some(escaped) = escaped else {
                return false;
            };
            if !out.put_bytes(b"cd ") || !out.put_bytes(escaped.to_bytes()) || !out.put_eol() {
                return false;
            }
        }
        if !out.put_bytes(
            b"if expand('%') == '' && !&modified && line('$') <= 1 && getline(1) == ''\n  \
              let s:wipebuf = bufnr('%')\n\
              endif\n",
        ) {
            return false;
        }
        if ssop_flags & 32 == 0 && !out.put_line("let s:shortmess_save = &shortmess") {
            return false;
        }
        if !out.put_line("set shortmess+=aoO") {
            return false;
        }
        let mut buf_opt = crate::value::window::host::firstbuf_live();
        while let Some(buf) = buf_opt {
            if should_write_badd(buf, only_windows, ssop_flags) {
                let line = if buf.read(buf::INFOS_SIZE) == 0 {
                    1i64
                } else {
                    let first_info = *buf.read(buf::INFOS_ITEMS).cast::<*mut c_void>();
                    LiveWinInfo::from_raw(first_info)
                        .map_or(1, |wi| i64::from(wi.mark().read(fmark::POSITION).line))
                };
                if write!(out, "badd +{line} ").is_err()
                    || !ses_fname(out, buf, true, ssop_flags, autochdir, true)
                {
                    return false;
                }
            }
            buf_opt = buf.next();
        }
        if !ses_arglist(out, "argglobal", global_arguments, ssop_flags & 4096 == 0) {
            return false;
        }
        if ssop_flags & 4 != 0
            && writeln!(
                out,
                "set lines={} columns={}",
                i64::from(crate::value::window::host::rows_val()),
                i64::from(crate::value::window::host::columns_val()),
            )
            .is_err()
        {
            return false;
        }
        let first_tab = crate::value::window::host::firsttab_live();
        let mut restore_tabline = false;
        if show_tabline == 1 && first_tab.and_then(LiveTabpage::next).is_some() {
            if !out.put_line("set stal=2") {
                return false;
            }
            restore_tabline = true;
        }
        if ssop_flags & 32768 != 0 {
            let mut tab_opt = first_tab;
            while let Some(tab) = tab_opt {
                if tab.next().is_some() && !out.put_line("tabnew +setlocal\\ bufhidden=wipe") {
                    return false;
                }
                tab_opt = tab.next();
            }
            if first_tab.and_then(LiveTabpage::next).is_some() && !out.put_line("tabrewind") {
                return false;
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
                    if need_next && !out.put_line("tabnext") {
                        return false;
                    }
                    need_next = false;
                    let Some(win_buf) = window.buffer() else {
                        return false;
                    };
                    if !out.put_bytes(b"edit ")
                        || !ses_fname(out, win_buf, true, ssop_flags, autochdir, true)
                    {
                        return false;
                    }
                    if window.read(win::ARG_IDX_INVALID) == 0 {
                        edited = Some(window.raw());
                    }
                    break;
                }
                win_opt = window.next();
            }
            if need_next && !out.put_line("tabnext") {
                return false;
            }
            if let Some(top_frame) = top
                && !top_frame.is_leaf()
                && (!out.put_line("let s:save_splitbelow = &splitbelow")
                    || !out.put_line("let s:save_splitright = &splitright")
                    || !out.put_line("set splitbelow splitright")
                    || !ses_win_rec(out, top_frame, ssop_flags)
                    || !out.put_line("let &splitbelow = s:save_splitbelow")
                    || !out.put_line("let &splitright = s:save_splitright"))
            {
                return false;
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
                if !out.put_line("wincmd t") {
                    return false;
                }
                if !restore_dimensions
                    && (!out.put_line("let s:save_winminheight = &winminheight")
                        || !out.put_line("let s:save_winminwidth = &winminwidth"))
                {
                    return false;
                }
                if !out.put_bytes(
                    b"set winminheight=0\nset winheight=1\nset winminwidth=0\nset winwidth=1\n",
                ) {
                    return false;
                }
                restore_dimensions = true;
            }
            if number > 1 && !ses_winsizes(out, restore_size, first, ssop_flags) {
                return false;
            }
            let tab_localdir = tab.read(tab::LOCALDIR);
            if ssop_flags & 4096 != 0 && !tab_localdir.is_null() {
                if !out.put_bytes(b"tcd ") || !ses_put_fname(out, tab_localdir) || !out.put_eol() {
                    return false;
                }
                super::retired::set_did_lcd(true);
            }
            win_opt = first;
            while let Some(window) = win_opt {
                if ses_do_win(window, ssop_flags) {
                    if !put_view(
                        out,
                        window,
                        tab,
                        Some(window.raw()) != edited,
                        ViewOptions::Session(ssop_flags),
                        current_argument,
                    ) {
                        return false;
                    }
                    if number > 1 && !out.put_line("wincmd w") {
                        return false;
                    }
                    next_argument = window.read(win::ARG_INDEX);
                }
                win_opt = window.next();
            }
            current_argument = next_argument;
            if current_number > 1 && writeln!(out, "{current_number}wincmd w").is_err() {
                return false;
            }
            if number > 1 && !ses_winsizes(out, restore_size, first, ssop_flags) {
                return false;
            }
            if ssop_flags & 32768 == 0 {
                break;
            }
            tab_opt = tab.next();
        }
        if ssop_flags & 32768 != 0 {
            let tab_index = super::retired::tabpage_index(
                current_tab.map_or(core::ptr::null_mut(), LiveTabpage::as_ptr),
            );
            if writeln!(out, "tabnext {tab_index}").is_err() {
                return false;
            }
        }
        if restore_tabline && !out.put_line("set stal=1") {
            return false;
        }
        if !out.put_bytes(
            b"if exists('s:wipebuf') && len(win_findbuf(s:wipebuf)) == 0 && getbufvar(s:wipebuf, '&buftype') isnot# 'terminal'\n  \
              silent exe 'bwipe ' . s:wipebuf\n\
              endif\n\
              unlet! s:wipebuf\n",
        ) {
            return false;
        }
        if writeln!(out, "set winheight={window_height} winwidth={window_width}").is_err() {
            return false;
        }
        if ssop_flags & 32 != 0 {
            let shm = if short_messages.is_null() {
                b"".as_slice()
            } else {
                CStr::from_ptr(short_messages.cast()).to_bytes()
            };
            if !out.put_bytes(b"set shortmess=") || !out.put_bytes(shm) || !out.put_eol() {
                return false;
            }
        } else if !out.put_line("let &shortmess = s:shortmess_save") {
            return false;
        }
        if restore_dimensions
            && (!out.put_line("let &winminheight = s:save_winminheight")
                || !out.put_line("let &winminwidth = s:save_winminwidth"))
        {
            return false;
        }
        out.put_bytes(
            b"let s:sx = expand(\"<sfile>:p:r\").\"x.vim\"\n\
              if filereadable(s:sx)\n  \
              exe \"source \" . fnameescape(s:sx)\n\
              endif\n",
        )
    }
}
