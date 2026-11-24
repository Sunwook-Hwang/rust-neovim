//! Whole-session output connects Rust buffer, frame and window controllers.
use super::{
    field,
    globals::{GlobalsHost, reovim_store_session_globals},
    path::{reovim_ses_arglist, reovim_ses_escape_fname, reovim_ses_fname, reovim_ses_put_fname},
    reovim_put_eol, reovim_put_line, reovim_ses_do_win, reovim_ses_win_rec, reovim_ses_winsizes,
    view::{ViewHost, address, buffer, read, reovim_put_view},
};
use core::ffi::c_void;
#[repr(transparent)]
pub struct OpensHost(pub(crate) u8);
impl OpensHost {
    #[inline(always)]
    pub(crate) fn views(&self) -> *const ViewHost {
        &raw const super::retired::reovim_session_view_host
    }
    #[inline(always)]
    pub(crate) fn globals(&self) -> *const GlobalsHost {
        &raw const super::retired::reovim_session_globals_host
    }
    #[inline(always)]
    pub(crate) fn first_buffer(&self) -> *const *const c_void {
        ((&raw const crate::startup::globals_retired::firstbuf).cast::<*const c_void>()).cast()
    }
    #[inline(always)]
    pub(crate) fn first_tab(&self) -> *const *const c_void {
        ((&raw const crate::startup::globals_retired::first_tabpage).cast::<*const c_void>()).cast()
    }
    #[inline(always)]
    pub(crate) fn current_tab(&self) -> *const *const c_void {
        ((&raw const crate::startup::globals_retired::curtab).cast::<*const c_void>()).cast()
    }
    #[inline(always)]
    pub(crate) fn first_window(&self) -> *const *mut c_void {
        (&raw const crate::startup::globals_retired::firstwin).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn global_directory(&self) -> *const *const u8 {
        ((&raw const crate::startup::globals_retired::globaldir).cast::<*const u8>()).cast()
    }
    #[inline(always)]
    pub(crate) fn show_tabline(&self) -> *const i64 {
        (&raw const crate::startup::globals_retired::p_stal).cast::<i64>()
    }
    #[inline(always)]
    pub(crate) fn window_height(&self) -> *const i64 {
        (&raw const crate::startup::globals_retired::p_wh).cast::<i64>()
    }
    #[inline(always)]
    pub(crate) fn window_width(&self) -> *const i64 {
        (&raw const crate::startup::globals_retired::p_wiw).cast::<i64>()
    }
    #[inline(always)]
    pub(crate) fn short_messages(&self) -> *const *const u8 {
        ((&raw const crate::startup::globals_retired::p_shm).cast::<*const u8>()).cast()
    }
    #[inline(always)]
    pub(crate) fn offsets(&self) -> *const usize {
        (&raw const super::retired::reovim_opens_offsets).cast()
    }
    #[inline(always)]
    pub(crate) fn tab_index(&self) -> unsafe extern "C" fn(*const c_void) -> i32 {
        super::retired::reovim_session_tab_index
    }
}
unsafe extern "C" {
    fn fprintf(file: *mut c_void, format: *const u8, ...) -> i32;
    fn fputs(text: *const u8, file: *mut c_void) -> i32;
}
unsafe fn load<T: Copy>(object: *const c_void, index: usize, h: &OpensHost) -> T {
    unsafe {
        object
            .cast::<u8>()
            .add(*h.offsets().add(index))
            .cast::<T>()
            .read()
    }
}
// No callbacks occur in this predicate. Combine selection with edit eligibility
// so the same Native buffer/name/type fields need not be traversed twice.
unsafe fn edit_candidate(window: *const c_void, h: &OpensHost) -> bool {
    unsafe {
        let v = &*h.views();
        if field::<bool>(window, 7) {
            return false;
        }
        let b = buffer(window, v);
        if read::<*const u8>(b, 10, v).is_null()
            || field::<bool>(b, 16)
            || !field::<*const c_void>(b, 15).is_null()
        {
            return false;
        }
        let kind = field::<*const u8>(b, 17);
        if (*kind == b'n' && *kind.add(2) == b'f') || matches!(*kind, b'a' | b'p') {
            return false;
        }
        let flags = super::retired::ssop_flags();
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
pub unsafe extern "C-unwind" fn reovim_makeopens(
    file: *mut c_void,
    directory: *const u8,
    host: *const OpensHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let v = &*h.views();
        let ssop_ptr = super::retired::ssop_flags_ptr();
        let paths = &*v.paths();
        let only_windows = super::retired::ssop_flags() & 1 == 0;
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
        if super::retired::ssop_flags() & 256 != 0
            && reovim_store_session_globals(file, h.globals()) == 0
        {
            return 0;
        }
        line!(c"silent only");
        if super::retired::ssop_flags() & 32768 != 0 {
            line!(c"silent tabonly");
        }
        if super::retired::ssop_flags() & 2048 != 0 {
            line!(c"exe \"cd \" . escape(expand(\"<sfile>:p:h\"), ' ')");
        } else if super::retired::ssop_flags() & 4096 != 0 {
            let name = (paths.home())(if (*h.global_directory()).is_null() {
                directory
            } else {
                *h.global_directory()
            });
            let escaped = reovim_ses_escape_fname(name, ssop_ptr, v.paths());
            let failed = fprintf(file, c"cd %s\n".as_ptr().cast(), escaped) < 0;
            ((*paths.allocation()).free)(escaped.cast());
            ((*paths.allocation()).free)(name.cast());
            if failed {
                return 0;
            }
        }
        if fprintf(file,c"%s".as_ptr().cast(),c"if expand('%') == '' && !&modified && line('$') <= 1 && getline(1) == ''\n  let s:wipebuf = bufnr('%')\nendif\n".as_ptr())<0 {return 0;}
        if super::retired::ssop_flags() & 32 == 0 {
            line!(c"let s:shortmess_save = &shortmess");
        }
        line!(c"set shortmess+=aoO");
        let mut buf = *h.first_buffer();
        while !buf.is_null() {
            if !(only_windows && load::<i32>(buf, 1, h) == 0)
                && !(field::<bool>(buf, 16) && super::retired::ssop_flags() & 64 == 0)
                && !(*field::<*const u8>(buf, 17) == b't'
                    && super::retired::ssop_flags() & 65536 == 0)
                && !field::<*const u8>(buf, 14).is_null()
                && read::<i32>(buf, 12, v) != 0
            {
                let line = if load::<usize>(buf, 2, h) == 0 {
                    1i64
                } else {
                    i64::from(load::<i32>(*load::<*const *const c_void>(buf, 3, h), 4, h))
                };
                if fprintf(file, c"badd +%lld ".as_ptr().cast(), line) < 0
                    || reovim_ses_fname(file, buf, ssop_ptr, true, v.paths()) == 0
                {
                    return 0;
                }
            }
            buf = load(buf, 0, h);
        }
        if reovim_ses_arglist(
            file,
            c"argglobal".as_ptr().cast(),
            address(v.global_arguments(), 1, v).cast(),
            super::retired::ssop_flags() & 4096 == 0,
            ssop_ptr,
            v.paths(),
        ) == 0
        {
            return 0;
        }
        if super::retired::ssop_flags() & 4 != 0
            && fprintf(
                file,
                c"set lines=%lld columns=%lld\n".as_ptr().cast(),
                i64::from(super::retired::rows()),
                i64::from(super::retired::columns()),
            ) < 0
        {
            return 0;
        }
        let mut restore_tabline = false;
        if *h.show_tabline() == 1 && !load::<*const c_void>(*h.first_tab(), 5, h).is_null() {
            line!(c"set stal=2");
            restore_tabline = true;
        }
        if super::retired::ssop_flags() & 32768 != 0 {
            let mut tab = *h.first_tab();
            while !tab.is_null() {
                if !load::<*const c_void>(tab, 5, h).is_null() {
                    line!(c"tabnew +setlocal\\ bufhidden=wipe");
                }
                tab = load(tab, 5, h);
            }
            if !load::<*const c_void>(*h.first_tab(), 5, h).is_null() {
                line!(c"tabrewind");
            }
        }
        let mut restore_dimensions = false;
        let mut tab = *h.first_tab();
        while !tab.is_null() {
            let mut need_next = false;
            let mut current_number = 1;
            let first;
            let top;
            if super::retired::ssop_flags() & 32768 != 0 {
                if tab == *h.current_tab() {
                    first = *h.first_window();
                    top = super::retired::topframe();
                } else {
                    first = load(tab, 6, h);
                    top = load(tab, 7, h);
                }
                if tab != *h.first_tab() {
                    need_next = true;
                }
            } else {
                tab = *h.current_tab();
                first = *h.first_window();
                top = super::retired::topframe();
            }
            let mut window = first;
            while !window.is_null() {
                if edit_candidate(window, h) {
                    if need_next {
                        line!(c"tabnext");
                    }
                    need_next = false;
                    if fputs(c"edit ".as_ptr().cast(), file) < 0
                        || reovim_ses_fname(file, buffer(window, v), ssop_ptr, true, v.paths()) == 0
                    {
                        return 0;
                    }
                    if read::<i32>(window, 5, v) == 0 {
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
                if *v.current_window() == window {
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
            if super::retired::ssop_flags() & 4096 != 0 && !read::<*const u8>(tab, 2, v).is_null() {
                if fputs(c"tcd ".as_ptr().cast(), file) < 0
                    || reovim_ses_put_fname(file, read(tab, 2, v), ssop_ptr, v.paths()) == 0
                    || reovim_put_eol(file) == 0
                {
                    return 0;
                }
                *v.did_lcd() = 1;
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
                        h.views(),
                    ) == 0
                    {
                        return 0;
                    }
                    if number > 1 {
                        line!(c"wincmd w");
                    }
                    next_argument = read(window, 4, v);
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
            if super::retired::ssop_flags() & 32768 == 0 {
                break;
            }
            tab = load(tab, 5, h);
        }
        if super::retired::ssop_flags() & 32768 != 0
            && fprintf(
                file,
                c"tabnext %d\n".as_ptr().cast(),
                (h.tab_index())(*h.current_tab()),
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
            *h.window_height(),
            *h.window_width(),
        ) < 0
        {
            return 0;
        }
        if super::retired::ssop_flags() & 32 != 0 {
            if fprintf(
                file,
                c"set shortmess=%s\n".as_ptr().cast(),
                *h.short_messages(),
            ) < 0
            {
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
