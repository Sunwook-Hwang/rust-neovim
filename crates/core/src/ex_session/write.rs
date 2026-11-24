//! Session/view/config file writer preserves Native filesystem and event ordering.
use super::{
    opens::{OpensHost, reovim_makeopens},
    path::reovim_get_view_file,
    reovim_put_line,
    view::reovim_put_view,
};
use crate::allocation::reovim_xmalloc;
use core::{ffi::c_void, ptr};
#[repr(transparent)]
pub struct WriteHost(pub(crate) u8);
impl WriteHost {
    #[inline(always)]
    pub(crate) fn opens(&self) -> *const OpensHost {
        &raw const super::retired::reovim_session_opens_host
    }
    #[inline(always)]
    pub(crate) fn argument_offsets(&self) -> *const usize {
        (&raw const super::retired::reovim_write_offsets).cast()
    }
    #[inline(always)]
    pub(crate) fn commands(&self) -> *const i32 {
        (&raw const super::retired::reovim_write_commands).cast()
    }
    #[inline(always)]
    pub(crate) fn defaults(&self) -> *const *const u8 {
        (&raw const super::retired::reovim_write_defaults).cast()
    }
    #[inline(always)]
    pub(crate) fn highlight_search(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_hls).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn no_highlight_search(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::no_hlsearch).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn is_directory(&self) -> unsafe extern "C" fn(*const u8) -> bool {
        super::retired::os_isdir
    }
    #[inline(always)]
    pub(crate) fn mkdir(&self) -> unsafe extern "C-unwind" fn(*const u8, i32) -> i32 {
        super::retired::reovim_write_mkdir
    }
    #[inline(always)]
    pub(crate) fn open(&self) -> unsafe extern "C-unwind" fn(*const u8, i32) -> *mut c_void {
        super::retired::reovim_write_open
    }
    #[inline(always)]
    pub(crate) fn dirname(&self) -> unsafe extern "C" fn(*mut u8, usize) -> i32 {
        super::retired::os_dirname
    }
    #[inline(always)]
    pub(crate) fn chdir(&self) -> unsafe extern "C-unwind" fn(*const u8) -> i32 {
        super::retired::reovim_write_chdir
    }
    #[inline(always)]
    pub(crate) fn file_directory(&self) -> unsafe extern "C-unwind" fn(*const u8) -> i32 {
        super::retired::reovim_write_file_directory
    }
    #[inline(always)]
    pub(crate) fn shorten_names(&self) -> unsafe extern "C-unwind" fn() {
        super::retired::reovim_write_shorten
    }
    #[inline(always)]
    pub(crate) fn close(&self) -> unsafe extern "C" fn(*mut c_void) -> i32 {
        super::retired::fclose
    }
    #[inline(always)]
    pub(crate) fn error(&self) -> unsafe extern "C-unwind" fn(i32) {
        super::retired::reovim_write_error
    }
    #[inline(always)]
    pub(crate) fn set_session(&self) -> unsafe extern "C-unwind" fn(*const u8) {
        super::retired::reovim_write_set_session
    }
    #[inline(always)]
    pub(crate) fn post(&self) -> unsafe extern "C-unwind" fn(*mut c_void) {
        super::retired::reovim_write_post
    }
}
unsafe extern "C" {
    fn fputs(text: *const u8, file: *mut c_void) -> i32;
}
unsafe fn arg_field<T: Copy>(argument: *const c_void, index: usize, h: &WriteHost) -> T {
    unsafe {
        argument
            .cast::<u8>()
            .add(*h.argument_offsets().add(index))
            .cast::<T>()
            .read()
    }
}
/// # Safety
/// Argument/options and host tables follow Native ex_mkrc contracts; services
/// preserve its borrowed filename lifetime and filesystem/event reentry rules.
pub unsafe extern "C-unwind" fn reovim_ex_mkrc(argument: *mut c_void, host: *const WriteHost) {
    unsafe {
        let h = &*host;
        let o = &*h.opens();
        let v = &*o.views();
        let paths = &*v.paths();
        let view = *h.commands();
        let session = *h.commands().add(1);
        let vimrc = *h.commands().add(2);
        let command = || arg_field::<i32>(argument, 0, h);
        let view_session = command() == session || command() == view;
        *v.did_lcd() = 0;
        let text = arg_field::<*const u8>(argument, 1, h);
        let mut owned = ptr::null_mut();
        let mut using_directory = false;
        let filename =
            if command() == view && (*text == 0 || (*text).is_ascii_digit() && *text.add(1) == 0) {
                argument
                    .cast::<u8>()
                    .add(*h.argument_offsets().add(2))
                    .cast::<i32>()
                    .write(1);
                let name = reovim_get_view_file(*text, v.paths());
                if name.is_null() {
                    return;
                }
                owned = name;
                using_directory = true;
                name.cast_const()
            } else if *text != 0 {
                text
            } else if command() == vimrc {
                *h.defaults()
            } else if command() == session {
                *h.defaults().add(1)
            } else {
                *h.defaults().add(2)
            };
        if using_directory && !(h.is_directory())(*paths.view_directory()) {
            (h.mkdir())(*paths.view_directory(), 0o755);
        }
        let file = (h.open())(filename, arg_field(argument, 2, h));
        if !file.is_null() {
            let mut failed = false;
            let flags = if command() == view {
                v.view_flags()
            } else {
                super::retired::ssop_flags_ptr()
            };
            if command() == vimrc {
                reovim_put_line(file, c"version 6.0".as_ptr().cast());
            }
            if command() == session
                && reovim_put_line(file, c"let SessionLoad = 1".as_ptr().cast()) == 0
            {
                failed = true;
            }
            if !view_session || command() == session && *flags & 32 != 0 {
                let mut options = 1;
                if command() == session && *flags & 131072 != 0 {
                    options |= 128;
                }
                failed |= (v.mappings())(file, ptr::null()) == 0
                    || (v.options())(file, options, false) == 0;
            }
            if !failed && view_session {
                if reovim_put_line(file,c"let s:so_save = &g:so | let s:siso_save = &g:siso | setg so=0 siso=0 | setl so=-1 siso=-1".as_ptr().cast())==0 {failed=true;}
                if command() == session {
                    let directory =
                        reovim_xmalloc(super::path::MAXPATHL, paths.allocation()).cast::<u8>();
                    if (h.dirname())(directory, super::path::MAXPATHL) == 0
                        || (h.chdir())(directory) != 0
                    {
                        *directory = 0;
                    }
                    if *directory != 0 && super::retired::ssop_flags() & 2048 != 0 {
                        if (h.file_directory())(filename) == 1 {
                            (h.shorten_names())();
                        }
                    } else if *directory != 0
                        && super::retired::ssop_flags() & 4096 != 0
                        && !(*o.global_directory()).is_null()
                        && (h.chdir())(*o.global_directory()) == 0
                    {
                        (h.shorten_names())();
                    }
                    failed |= reovim_makeopens(file, directory, h.opens()) == 0;
                    if *directory != 0
                        && (super::retired::ssop_flags() & 2048 != 0
                            || super::retired::ssop_flags() & 4096 != 0
                                && !(*o.global_directory()).is_null())
                    {
                        if (h.chdir())(directory) != 0 {
                            (h.error())(0);
                        }
                        (h.shorten_names())();
                    }
                    ((*paths.allocation()).free)(directory.cast());
                } else {
                    failed |= reovim_put_view(
                        file,
                        *v.current_window(),
                        *o.current_tab(),
                        !using_directory,
                        flags,
                        -1,
                        o.views(),
                    ) == 0;
                }
                if fputs(
                    c"let &g:so = s:so_save | let &g:siso = s:siso_save\n"
                        .as_ptr()
                        .cast(),
                    file,
                ) < 0
                {
                    failed = true;
                }
                if *h.highlight_search() != 0 && fputs(c"set hlsearch\n".as_ptr().cast(), file) < 0
                {
                    failed = true;
                }
                if *h.no_highlight_search() && fputs(c"nohlsearch\n".as_ptr().cast(), file) < 0 {
                    failed = true;
                }
                if fputs(c"doautoall SessionLoadPost\n".as_ptr().cast(), file) < 0 {
                    failed = true;
                }
                if command() == session && fputs(c"unlet SessionLoad\n".as_ptr().cast(), file) < 0 {
                    failed = true;
                }
            }
            if reovim_put_line(file, c"\" vim: set ft=vim :".as_ptr().cast()) == 0 {
                failed = true;
            }
            failed |= (h.close())(file) != 0;
            if failed {
                (h.error())(1);
            } else if command() == session {
                let full = reovim_xmalloc(super::path::MAXPATHL, paths.allocation()).cast::<u8>();
                if (paths.full_name())(filename, full, super::path::MAXPATHL, false) == 1 {
                    (h.set_session())(full);
                }
                ((*paths.allocation()).free)(full.cast());
            }
        }
        ((*paths.allocation()).free)(owned.cast());
        (h.post())(*v.current_buffer());
    }
}
