//! Session/view/config file writer preserves Native filesystem and event ordering.
use super::{
    opens::reovim_makeopens, path::reovim_get_view_file, reovim_put_line, view::reovim_put_view,
};
use crate::allocation::reovim_xmalloc;
use crate::ffi::libc_ext::fputs;
use core::{ffi::c_void, ptr};
unsafe fn arg_field<T: Copy>(argument: *const c_void, index: usize) -> T {
    unsafe {
        argument
            .cast::<u8>()
            .add(super::retired::reovim_write_offsets[index])
            .cast::<T>()
            .read()
    }
}
/// # Safety
/// Argument/options and host tables follow Native ex_mkrc contracts; services
/// preserve its borrowed filename lifetime and filesystem/event reentry rules.
pub unsafe extern "C-unwind" fn reovim_ex_mkrc(argument: *mut c_void) {
    // SAFETY: Caller guarantees `argument`, editor globals, and filesystem services are valid.
    unsafe {
        let view_dir = crate::startup::globals_retired::p_vdir
            .get()
            .cast_const()
            .cast::<*const u8>();
        let view_flags = crate::startup::globals_retired::vop_flags
            .get()
            .cast_const()
            .cast::<u32>();
        let ssop_ptr = super::retired::ssop_flags_ptr();
        let global_directory = crate::startup::globals_retired::globaldir
            .get()
            .cast_const()
            .cast::<*const u8>();
        let current_window = crate::startup::globals_retired::curwin
            .get()
            .cast_const()
            .cast::<*mut c_void>();
        let current_buffer = crate::startup::globals_retired::curbuf
            .get()
            .cast_const()
            .cast::<*mut c_void>();
        let current_tab = crate::startup::globals_retired::curtab
            .get()
            .cast_const()
            .cast::<*const c_void>();
        let highlight_search = crate::startup::globals_retired::p_hls
            .get()
            .cast_const()
            .cast::<i32>();
        let no_highlight_search = crate::startup::globals_retired::no_hlsearch
            .get()
            .cast_const()
            .cast::<bool>();
        let view = super::retired::reovim_write_commands[0];
        let session = super::retired::reovim_write_commands[1];
        let vimrc = super::retired::reovim_write_commands[2];
        let command = || arg_field::<i32>(argument, 0);
        let view_session = command() == session || command() == view;
        *super::retired::did_lcd.get() = 0;
        let text = arg_field::<*const u8>(argument, 1);
        let mut owned = ptr::null_mut();
        let mut using_directory = false;
        let filename =
            if command() == view && (*text == 0 || (*text).is_ascii_digit() && *text.add(1) == 0) {
                argument
                    .cast::<u8>()
                    .add(super::retired::reovim_write_offsets[2])
                    .cast::<i32>()
                    .write(1);
                let name = reovim_get_view_file(*text);
                if name.is_null() {
                    return;
                }
                owned = name;
                using_directory = true;
                name.cast_const()
            } else if *text != 0 {
                text
            } else if command() == vimrc {
                super::retired::reovim_write_defaults[0].0
            } else if command() == session {
                super::retired::reovim_write_defaults[1].0
            } else {
                super::retired::reovim_write_defaults[2].0
            };
        if using_directory && !super::retired::os_isdir(*view_dir) {
            super::retired::vim_mkdir_emsg(*view_dir, 0o755);
        }
        let file = super::retired::open_exfile(
            filename.cast_mut(),
            arg_field(argument, 2),
            c"wb".as_ptr().cast_mut().cast(),
        );
        if !file.is_null() {
            let mut failed = false;
            let flags = if command() == view {
                view_flags
            } else {
                ssop_ptr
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
                failed |= super::retired::makemap(file, ptr::null_mut()) == 0
                    || crate::options::reovim_makeset(file, options, 0) == 0;
            }
            if !failed && view_session {
                if reovim_put_line(file,c"let s:so_save = &g:so | let s:siso_save = &g:siso | setg so=0 siso=0 | setl so=-1 siso=-1".as_ptr().cast())==0 {failed=true;}
                if command() == session {
                    let directory = reovim_xmalloc(super::path::MAXPATHL).cast::<u8>();
                    if super::retired::os_dirname(directory, super::path::MAXPATHL) == 0
                        || super::retired::os_chdir(directory) != 0
                    {
                        *directory = 0;
                    }
                    if *directory != 0 && *ssop_ptr & 2048 != 0 {
                        if super::retired::vim_chdirfile(
                            filename.cast(),
                            super::retired::CD_CAUSE_OTHER,
                        ) == 1
                        {
                            super::retired::shorten_fnames(1);
                        }
                    } else if *directory != 0
                        && *ssop_ptr & 4096 != 0
                        && !(*global_directory).is_null()
                        && super::retired::os_chdir(*global_directory) == 0
                    {
                        super::retired::shorten_fnames(1);
                    }
                    failed |= reovim_makeopens(file, directory) == 0;
                    if *directory != 0
                        && (*ssop_ptr & 2048 != 0
                            || *ssop_ptr & 4096 != 0 && !(*global_directory).is_null())
                    {
                        if super::retired::os_chdir(directory) != 0 {
                            let _ = super::retired::emsg(
                                c"E459: Cannot go back to previous directory"
                                    .as_ptr()
                                    .cast(),
                            );
                        }
                        super::retired::shorten_fnames(1);
                    }
                    reovim_base::allocation::ops::free(directory.cast());
                } else {
                    failed |= reovim_put_view(
                        file,
                        *current_window,
                        *current_tab,
                        !using_directory,
                        flags,
                        -1,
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
                if *highlight_search != 0 && fputs(c"set hlsearch\n".as_ptr().cast(), file) < 0 {
                    failed = true;
                }
                if *no_highlight_search && fputs(c"nohlsearch\n".as_ptr().cast(), file) < 0 {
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
            failed |= super::retired::fclose(file) != 0;
            if failed {
                let _ = super::retired::emsg(c"E80: Error while writing".as_ptr().cast());
            } else if command() == session {
                let full = reovim_xmalloc(super::path::MAXPATHL).cast::<u8>();
                if super::retired::vim_FullName(filename, full, super::path::MAXPATHL, false) == 1 {
                    super::retired::set_vim_var_string(super::retired::VV_THIS_SESSION, full, -1);
                }
                reovim_base::allocation::ops::free(full.cast());
            }
        }
        reovim_base::allocation::ops::free(owned.cast());
        let _ = super::retired::apply_autocmds(
            super::retired::EVENT_SESSIONWRITEPOST,
            ptr::null(),
            ptr::null(),
            false,
            *current_buffer,
        );
    }
}
