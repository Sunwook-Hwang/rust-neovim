//! Window view serialization retains live Native window and option state.
use super::{
    field,
    path::{
        reovim_ses_arglist, reovim_ses_escape_fname, reovim_ses_fname, reovim_ses_get_fname,
        reovim_ses_put_fname,
    },
    reovim_put_eol, reovim_put_line, reovim_put_view_curpos,
};
use crate::ffi::libc_ext::{fprintf, fputs};
use crate::garray::GArray;
use core::ffi::c_void;
/// `sizeof(taggy_T)`
const TAGGY_SIZE: usize = 64;

pub(super) unsafe fn read<T: Copy>(object: *const c_void, index: usize) -> T {
    unsafe { address(object, index).cast::<T>().read() }
}
pub(super) unsafe fn address(object: *const c_void, index: usize) -> *const u8 {
    // SAFETY: Caller guarantees `object` is live and `reovim_view_offsets[index]` is in-bounds.
    unsafe {
        object
            .cast::<u8>()
            .add(super::retired::reovim_view_offsets[index])
    }
}
unsafe fn editable_buffer(buffer: *const c_void) -> bool {
    unsafe {
        if !field::<*const c_void>(buffer, 15).is_null() {
            return true;
        }
        let kind = field::<*const u8>(buffer, 17);
        !((*kind == b'n' && *kind.add(2) == b'f') || matches!(*kind, b'a' | b'p'))
    }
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
        let ssop_ptr = super::retired::ssop_flags_ptr();
        let view_flags = crate::startup::globals_retired::vop_flags
            .get()
            .cast_const()
            .cast::<u32>();
        let global_arguments = crate::startup::globals_retired::global_alist
            .get()
            .cast_const()
            .cast();
        let current_window = crate::startup::globals_retired::curwin
            .get()
            .cast::<*mut c_void>();
        let current_buffer = crate::startup::globals_retired::curbuf
            .get()
            .cast::<*mut c_void>();
        let alloc_free = |p: *mut c_void| reovim_base::allocation::ops::free(p);
        let mut did_next = false;
        let mut do_cursor = flags == ssop_ptr || *flags & 16384 != 0;
        let arguments = read::<*const c_void>(window, 0);
        if arguments == global_arguments {
            if reovim_put_line(file, c"argglobal".as_ptr().cast()) == 0 {
                return 0;
            }
        } else if reovim_ses_arglist(
            file,
            c"arglocal".as_ptr().cast(),
            address(arguments, 1).cast(),
            flags == view_flags
                || *flags & 4096 == 0
                || !read::<*const c_void>(tab, 2).is_null()
                || !read::<*const c_void>(window, 3).is_null(),
            flags,
        ) == 0
        {
            return 0;
        }
        let argument_index = read::<i32>(window, 4);
        if argument_index != current_argument
            && argument_index < (*address(read(window, 0), 1).cast::<GArray>()).len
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
        if add_edit && (!did_next || read::<i32>(window, 5) != 0) {
            let win_buf = field::<*const c_void>(window, 8);
            let escaped = reovim_ses_escape_fname(reovim_ses_get_fname(win_buf, flags), flags);
            if field::<bool>(win_buf, 16) {
                let mut tag = c"".as_ptr().cast::<u8>();
                let index = read::<i32>(window, 6);
                if index > 0 && index <= read::<i32>(window, 7) {
                    tag = read(
                        address(window, 8)
                            .add((index as usize - 1) * TAGGY_SIZE)
                            .cast(),
                        9,
                    );
                }
                if reovim_put_line(file, c"enew | setl bt=help".as_ptr().cast()) == 0
                    || fprintf(file, c"help %s".as_ptr().cast(), tag) < 0
                    || reovim_put_eol(file) == 0
                {
                    alloc_free(escaped.cast());
                    return 0;
                }
            } else if !read::<*const u8>(win_buf, 10).is_null() && editable_buffer(win_buf) {
                if fprintf(file,c"if bufexists(fnamemodify(\"%s\", \":p\")) | buffer %s | else | edit %s | endif\nif &buftype ==# 'terminal'\n  silent file %s\nendif\n".as_ptr().cast(),escaped,escaped,escaped,escaped)<0 {
                    alloc_free(escaped.cast());return 0;
                }
            } else {
                // Preserve the original early-output failure's allocation behavior.
                if reovim_put_line(file, c"enew".as_ptr().cast()) == 0 {
                    return 0;
                }
                if !read::<*const u8>(win_buf, 10).is_null()
                    && fprintf(file, c"file %s\n".as_ptr().cast(), escaped) < 0
                {
                    alloc_free(escaped.cast());
                    return 0;
                }
                do_cursor = false;
            }
            alloc_free(escaped.cast());
        }
        if read::<i32>(window, 11) != 0 {
            let alternate = super::retired::buflist_findnr(read(window, 11))
                .cast_const()
                .cast::<c_void>();
            if flags == ssop_ptr
                && !alternate.is_null()
                && !field::<*const u8>(alternate, 14).is_null()
                && *field::<*const u8>(alternate, 14) != 0
                && read::<i32>(alternate, 12) != 0
                && !(*field::<*const u8>(alternate, 17) == b't' && *ssop_ptr & 65536 == 0)
                && (fputs(c"balt ".as_ptr().cast(), file) < 0
                    || reovim_ses_fname(file, alternate, flags, true) == 0)
            {
                return 0;
            }
        }
        if *flags & 48 != 0
            && super::retired::makemap(file, field::<*const c_void>(window, 8).cast_mut()) == 0
        {
            return 0;
        }
        let saved = *current_window;
        let result = if *flags & (48 | 8192) != 0 {
            *current_window = window;
            *current_buffer = field::<*const c_void>(*current_window, 8).cast_mut();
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
        *current_buffer = field::<*const c_void>(*current_window, 8).cast_mut();
        if result == 0 {
            return 0;
        }
        let win_buf = field::<*const c_void>(window, 8);
        if *flags & 8192 != 0
            && !read::<*const u8>(win_buf, 10).is_null()
            && (*field::<*const u8>(win_buf, 17) == 0 || field::<bool>(win_buf, 16))
            && super::retired::put_folds(file, window) == 0
        {
            return 0;
        }
        if do_cursor {
            let height = read::<i32>(window, 13);
            let line = read::<i32>(window, 14);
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
                line - read::<i32>(window, 15),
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
                read::<i32>(window, 14),
            ) < 0
            {
                return 0;
            }
            if read::<i32>(window, 16) == 0 {
                if reovim_put_line(file, c"normal! 0".as_ptr().cast()) == 0 {
                    return 0;
                }
            } else if read::<i32>(window, 17) == 0
                && read::<i32>(window, 18) > 0
                && field::<i32>(window, 6) > 0
            {
                let column = field::<i32>(window, 1);
                let width = field::<i32>(window, 6);
                if fprintf(file,c"let s:c = %lld - ((%lld * winwidth(0) + %lld) / %lld)\nif s:c > 0\n  exe 'normal! ' . s:c . '|zs' . %lld . '|'\nelse\n".as_ptr().cast(),i64::from(column)+1,i64::from(column-read::<i32>(window,18)),i64::from(width/2),i64::from(width),i64::from(column)+1)<0 || reovim_put_view_curpos(file,window,c"  ".as_ptr().cast())==0 || reovim_put_line(file,c"endif".as_ptr().cast())==0 {return 0;}
            } else if reovim_put_view_curpos(file, window, c"".as_ptr().cast()) == 0 {
                return 0;
            }
        }
        if !read::<*const u8>(window, 3).is_null() && (flags != view_flags || *flags & 4096 != 0) {
            if fputs(c"lcd ".as_ptr().cast(), file) < 0
                || reovim_ses_put_fname(file, read(window, 3), flags) == 0
                || fprintf(file, c"\n".as_ptr().cast()) < 0
            {
                return 0;
            }
            *super::retired::did_lcd.get() = 1;
        }
        1
    }
}
