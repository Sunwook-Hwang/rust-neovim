//! Whole-session output connects Rust buffer, frame and window controllers.
use super::{
    field,
    globals::reovim_store_session_globals,
    path::{reovim_ses_arglist, reovim_ses_escape_fname, reovim_ses_fname, reovim_ses_put_fname},
    reovim_put_eol, reovim_put_line, reovim_ses_do_win, reovim_ses_win_rec, reovim_ses_winsizes,
    view::{address, read, reovim_put_view},
};
use crate::ffi::libc_ext::{fprintf, fputs};
use core::ffi::c_void;
unsafe fn load<T: Copy>(object: *const c_void, index: usize) -> T {
    unsafe {
        object
            .cast::<u8>()
            .add(super::retired::reovim_opens_offsets[index])
            .cast::<T>()
            .read()
    }
}
// No callbacks occur in this predicate. Combine selection with edit eligibility
// so the same Native buffer/name/type fields need not be traversed twice.
unsafe fn edit_candidate(window: *const c_void) -> bool {
    // SAFETY: Caller guarantees `window` and its buffer fields are valid Native objects.
    unsafe {
        if field::<bool>(window, 7) {
            return false;
        }
        let b = field::<*const c_void>(window, 8);
        if read::<*const u8>(b, 10).is_null()
            || field::<bool>(b, 16)
            || !field::<*const c_void>(b, 15).is_null()
        {
            return false;
        }
        let kind = field::<*const u8>(b, 17);
        if (*kind == b'n' && *kind.add(2) == b'f') || matches!(*kind, b'a' | b'p') {
            return false;
        }
        let flags = *super::retired::ssop_flags_ptr();
        if field::<*const u8>(b, 14).is_null() {
            // ses_do_win gives the blank selection precedence over terminal type.
            flags & 128 != 0
        } else {
            *kind != b't' || flags & 65536 != 0
        }
    }
}
/// # Safety
/// Native lists/frames, option slots and field offsets are live and valid.
/// FILE/services obey original makeopens reentry and list lifetime contracts.
pub unsafe extern "C-unwind" fn reovim_makeopens(file: *mut c_void, directory: *const u8) -> i32 {
    // SAFETY: Caller guarantees editor global lists, frames, options, and FILE are valid.
    unsafe {
        let ssop_ptr = super::retired::ssop_flags_ptr();
        let alloc_free = |p: *mut c_void| reovim_base::allocation::ops::free(p);
        let first_buffer = crate::startup::globals_retired::firstbuf
            .get()
            .cast_const()
            .cast::<*const c_void>();
        let first_tab = crate::startup::globals_retired::first_tabpage
            .get()
            .cast_const()
            .cast::<*const c_void>();
        let current_tab = crate::startup::globals_retired::curtab
            .get()
            .cast_const()
            .cast::<*const c_void>();
        let first_window = crate::startup::globals_retired::firstwin
            .get()
            .cast_const()
            .cast::<*mut c_void>();
        let current_window = crate::startup::globals_retired::curwin
            .get()
            .cast_const()
            .cast::<*mut c_void>();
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
        let only_windows = *ssop_ptr & 1 == 0;
        let mut restore_size = true;
        let mut edited = core::ptr::null_mut();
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
        if *ssop_ptr & 256 != 0 && reovim_store_session_globals(file) == 0 {
            return 0;
        }
        line!(c"silent only");
        if *ssop_ptr & 32768 != 0 {
            line!(c"silent tabonly");
        }
        if *ssop_ptr & 2048 != 0 {
            line!(c"exe \"cd \" . escape(expand(\"<sfile>:p:h\"), ' ')");
        } else if *ssop_ptr & 4096 != 0 {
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
        if *ssop_ptr & 32 == 0 {
            line!(c"let s:shortmess_save = &shortmess");
        }
        line!(c"set shortmess+=aoO");
        let mut buf = *first_buffer;
        while !buf.is_null() {
            if !(only_windows && load::<i32>(buf, 1) == 0)
                && !(field::<bool>(buf, 16) && *ssop_ptr & 64 == 0)
                && !(*field::<*const u8>(buf, 17) == b't' && *ssop_ptr & 65536 == 0)
                && !field::<*const u8>(buf, 14).is_null()
                && read::<i32>(buf, 12) != 0
            {
                let line = if load::<usize>(buf, 2) == 0 {
                    1i64
                } else {
                    i64::from(load::<i32>(*load::<*const *const c_void>(buf, 3), 4))
                };
                if fprintf(file, c"badd +%lld ".as_ptr().cast(), line) < 0
                    || reovim_ses_fname(file, buf, ssop_ptr, true) == 0
                {
                    return 0;
                }
            }
            buf = load(buf, 0);
        }
        if reovim_ses_arglist(
            file,
            c"argglobal".as_ptr().cast(),
            address(global_arguments, 1).cast(),
            *ssop_ptr & 4096 == 0,
            ssop_ptr,
        ) == 0
        {
            return 0;
        }
        if *ssop_ptr & 4 != 0
            && fprintf(
                file,
                c"set lines=%lld columns=%lld\n".as_ptr().cast(),
                i64::from(*super::retired::rows_ptr()),
                i64::from(*super::retired::columns_ptr()),
            ) < 0
        {
            return 0;
        }
        let mut restore_tabline = false;
        if *show_tabline == 1 && !load::<*const c_void>(*first_tab, 5).is_null() {
            line!(c"set stal=2");
            restore_tabline = true;
        }
        if *ssop_ptr & 32768 != 0 {
            let mut tab = *first_tab;
            while !tab.is_null() {
                if !load::<*const c_void>(tab, 5).is_null() {
                    line!(c"tabnew +setlocal\\ bufhidden=wipe");
                }
                tab = load(tab, 5);
            }
            if !load::<*const c_void>(*first_tab, 5).is_null() {
                line!(c"tabrewind");
            }
        }
        let mut restore_dimensions = false;
        let mut tab = *first_tab;
        while !tab.is_null() {
            let mut need_next = false;
            let mut current_number = 1;
            let first;
            let top;
            if *ssop_ptr & 32768 != 0 {
                if tab == *current_tab {
                    first = *first_window;
                    top = *super::retired::topframe_ptr();
                } else {
                    first = load(tab, 6);
                    top = load(tab, 7);
                }
                if tab != *first_tab {
                    need_next = true;
                }
            } else {
                tab = *current_tab;
                first = *first_window;
                top = *super::retired::topframe_ptr();
            }
            let mut window = first;
            while !window.is_null() {
                if edit_candidate(window) {
                    if need_next {
                        line!(c"tabnext");
                    }
                    need_next = false;
                    if fputs(c"edit ".as_ptr().cast(), file) < 0
                        || reovim_ses_fname(file, field::<*const c_void>(window, 8), ssop_ptr, true)
                            == 0
                    {
                        return 0;
                    }
                    if read::<i32>(window, 5) == 0 {
                        edited = window;
                    }
                    break;
                }
                window = field::<*mut c_void>(window, 2);
            }
            if need_next {
                line!(c"tabnext");
            }
            if field::<u8>(top, 9) != 0 {
                line!(c"let s:save_splitbelow = &splitbelow");
                line!(c"let s:save_splitright = &splitright");
                line!(c"set splitbelow splitright");
                if reovim_ses_win_rec(file, top) == 0 {
                    return 0;
                }
                line!(c"let &splitbelow = s:save_splitbelow");
                line!(c"let &splitright = s:save_splitright");
            }
            let mut number = 0;
            window = first;
            while !window.is_null() {
                if reovim_ses_do_win(window) != 0 {
                    number += 1;
                } else if !field::<bool>(window, 7) {
                    restore_size = false;
                }
                if *current_window == window {
                    current_number = number;
                }
                window = field(window, 2);
            }
            if !first.is_null() && !field::<*const c_void>(first, 2).is_null() {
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
            if number > 1 && reovim_ses_winsizes(file, restore_size, first) == 0 {
                return 0;
            }
            if *ssop_ptr & 4096 != 0 && !read::<*const u8>(tab, 2).is_null() {
                if fputs(c"tcd ".as_ptr().cast(), file) < 0
                    || reovim_ses_put_fname(file, read(tab, 2), ssop_ptr) == 0
                    || reovim_put_eol(file) == 0
                {
                    return 0;
                }
                *super::retired::did_lcd.get() = 1;
            }
            window = first;
            while !window.is_null() {
                if reovim_ses_do_win(window) != 0 {
                    if reovim_put_view(
                        file,
                        window,
                        tab,
                        window != edited,
                        ssop_ptr,
                        current_argument,
                    ) == 0
                    {
                        return 0;
                    }
                    if number > 1 {
                        line!(c"wincmd w");
                    }
                    next_argument = read(window, 4);
                }
                window = field(window, 2);
            }
            current_argument = next_argument;
            if current_number > 1
                && fprintf(file, c"%dwincmd w\n".as_ptr().cast(), current_number) < 0
            {
                return 0;
            }
            if number > 1 && reovim_ses_winsizes(file, restore_size, first) == 0 {
                return 0;
            }
            if *ssop_ptr & 32768 == 0 {
                break;
            }
            tab = load(tab, 5);
        }
        if *ssop_ptr & 32768 != 0
            && fprintf(
                file,
                c"tabnext %d\n".as_ptr().cast(),
                super::retired::tabpage_index((*current_tab).cast_mut()),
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
        if *ssop_ptr & 32 != 0 {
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
