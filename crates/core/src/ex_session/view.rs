//! Window view serialization retains live Native window and option state.
use super::{
    SessionHost, field,
    path::{
        PathHost, reovim_ses_arglist, reovim_ses_escape_fname, reovim_ses_fname,
        reovim_ses_get_fname, reovim_ses_put_fname,
    },
    reovim_put_eol, reovim_put_line, reovim_put_view_curpos,
};
use crate::garray::GArray;
use core::ffi::c_void;
#[repr(C)]
pub struct ViewHost {
    pub session: *const SessionHost,
    pub paths: *const PathHost,
    pub view_flags: *const u32,
    pub global_arguments: *const c_void,
    pub current_window: *mut *mut c_void,
    pub current_buffer: *mut *mut c_void,
    pub did_lcd: *mut i32,
    pub offsets: *const usize,
    pub tag_size: usize,
    pub find_buffer: unsafe extern "C" fn(i32) -> *const c_void,
    pub mappings: unsafe extern "C-unwind" fn(*mut c_void, *const c_void) -> i32,
    pub options: unsafe extern "C-unwind" fn(*mut c_void, i32, bool) -> i32,
    pub fold_options: unsafe extern "C-unwind" fn(*mut c_void) -> i32,
    pub folds: unsafe extern "C-unwind" fn(*mut c_void, *const c_void) -> i32,
}
unsafe extern "C" {
    fn fprintf(file: *mut c_void, format: *const u8, ...) -> i32;
    fn fputs(text: *const u8, file: *mut c_void) -> i32;
}
pub(super) unsafe fn read<T: Copy>(object: *const c_void, index: usize, h: &ViewHost) -> T {
    unsafe { address(object, index, h).cast::<T>().read() }
}
pub(super) unsafe fn address(object: *const c_void, index: usize, h: &ViewHost) -> *const u8 {
    unsafe { object.cast::<u8>().add(*h.offsets.add(index)) }
}
pub(super) unsafe fn buffer(window: *const c_void, h: &ViewHost) -> *const c_void {
    unsafe { field(window, 8, &*h.session) }
}
unsafe fn editable_buffer(buffer: *const c_void, h: &ViewHost) -> bool {
    unsafe {
        let s = &*h.session;
        if !field::<*const c_void>(buffer, 15, s).is_null() {
            return true;
        }
        let kind = field::<*const u8>(buffer, 17, s);
        !((*kind == b'n' && *kind.add(2) == b'f') || matches!(*kind, b'a' | b'p'))
    }
}
/// # Safety
/// Native field offsets, window/tab objects, FILE and host services obey the
/// original put_view lifetime/reentry contract. Writer callbacks must not
/// invalidate live window storage. Current window/buffer slots are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_put_view(
    file: *mut c_void,
    window: *mut c_void,
    tab: *const c_void,
    add_edit: bool,
    flags: *const u32,
    current_argument: i32,
    host: *const ViewHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let s = &*h.session;
        let paths = &*h.paths;
        let mut did_next = false;
        let mut do_cursor = flags == s.flags || *flags & 16384 != 0;
        let arguments = read::<*const c_void>(window, 0, h);
        if arguments == h.global_arguments {
            if reovim_put_line(file, c"argglobal".as_ptr().cast()) == 0 {
                return 0;
            }
        } else if reovim_ses_arglist(
            file,
            c"arglocal".as_ptr().cast(),
            address(arguments, 1, h).cast(),
            flags == h.view_flags
                || *flags & 4096 == 0
                || !read::<*const c_void>(tab, 2, h).is_null()
                || !read::<*const c_void>(window, 3, h).is_null(),
            flags,
            h.paths,
        ) == 0
        {
            return 0;
        }
        let argument_index = read::<i32>(window, 4, h);
        if argument_index != current_argument
            && argument_index < (*address(read(window, 0, h), 1, h).cast::<GArray>()).len
            && flags == s.flags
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
        if add_edit && (!did_next || read::<i32>(window, 5, h) != 0) {
            let escaped = reovim_ses_escape_fname(
                reovim_ses_get_fname(buffer(window, h), flags, h.paths),
                flags,
                h.paths,
            );
            if field::<bool>(buffer(window, h), 16, s) {
                let mut tag = c"".as_ptr().cast::<u8>();
                let index = read::<i32>(window, 6, h);
                if index > 0 && index <= read::<i32>(window, 7, h) {
                    tag = read(
                        address(window, 8, h)
                            .add((index as usize - 1) * h.tag_size)
                            .cast(),
                        9,
                        h,
                    );
                }
                if reovim_put_line(file, c"enew | setl bt=help".as_ptr().cast()) == 0
                    || fprintf(file, c"help %s".as_ptr().cast(), tag) < 0
                    || reovim_put_eol(file) == 0
                {
                    ((*paths.allocation).free)(escaped.cast());
                    return 0;
                }
            } else if !read::<*const u8>(buffer(window, h), 10, h).is_null()
                && editable_buffer(buffer(window, h), h)
            {
                if fprintf(file,c"if bufexists(fnamemodify(\"%s\", \":p\")) | buffer %s | else | edit %s | endif\nif &buftype ==# 'terminal'\n  silent file %s\nendif\n".as_ptr().cast(),escaped,escaped,escaped,escaped)<0 {
                    ((*paths.allocation).free)(escaped.cast());return 0;
                }
            } else {
                // Preserve the original early-output failure's allocation behavior.
                if reovim_put_line(file, c"enew".as_ptr().cast()) == 0 {
                    return 0;
                }
                if !read::<*const u8>(buffer(window, h), 10, h).is_null()
                    && fprintf(file, c"file %s\n".as_ptr().cast(), escaped) < 0
                {
                    ((*paths.allocation).free)(escaped.cast());
                    return 0;
                }
                do_cursor = false;
            }
            ((*paths.allocation).free)(escaped.cast());
        }
        if read::<i32>(window, 11, h) != 0 {
            let alternate = (h.find_buffer)(read(window, 11, h));
            if flags == s.flags
                && !alternate.is_null()
                && !field::<*const u8>(alternate, 14, s).is_null()
                && *field::<*const u8>(alternate, 14, s) != 0
                && read::<i32>(alternate, 12, h) != 0
                && !(*field::<*const u8>(alternate, 17, s) == b't' && *s.flags & 65536 == 0)
                && (fputs(c"balt ".as_ptr().cast(), file) < 0
                    || reovim_ses_fname(file, alternate, flags, true, h.paths) == 0)
            {
                return 0;
            }
        }
        if *flags & 48 != 0 && (h.mappings)(file, buffer(window, h)) == 0 {
            return 0;
        }
        let saved = *h.current_window;
        let result = if *flags & (48 | 8192) != 0 {
            *h.current_window = window;
            *h.current_buffer = buffer(*h.current_window, h).cast_mut();
            let result = if *flags & 48 != 0 {
                (h.options)(file, 2, flags == h.view_flags || *flags & 32 == 0)
            } else {
                (h.fold_options)(file)
            };
            *h.current_window = saved;
            result
        } else {
            // No service observes the temporary window in this branch.
            1
        };
        // Preserve the original curbuf normalization even without an option service.
        *h.current_buffer = buffer(*h.current_window, h).cast_mut();
        if result == 0 {
            return 0;
        }
        if *flags & 8192 != 0
            && !read::<*const u8>(buffer(window, h), 10, h).is_null()
            && (*field::<*const u8>(buffer(window, h), 17, s) == 0
                || field::<bool>(buffer(window, h), 16, s))
            && (h.folds)(file, window) == 0
        {
            return 0;
        }
        if do_cursor {
            let height = read::<i32>(window, 13, h);
            let line = read::<i32>(window, 14, h);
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
                line - read::<i32>(window, 15, h),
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
                read::<i32>(window, 14, h),
            ) < 0
            {
                return 0;
            }
            if read::<i32>(window, 16, h) == 0 {
                if reovim_put_line(file, c"normal! 0".as_ptr().cast()) == 0 {
                    return 0;
                }
            } else if read::<i32>(window, 17, h) == 0
                && read::<i32>(window, 18, h) > 0
                && field::<i32>(window, 6, s) > 0
            {
                let column = field::<i32>(window, 1, s);
                let width = field::<i32>(window, 6, s);
                if fprintf(file,c"let s:c = %lld - ((%lld * winwidth(0) + %lld) / %lld)\nif s:c > 0\n  exe 'normal! ' . s:c . '|zs' . %lld . '|'\nelse\n".as_ptr().cast(),i64::from(column)+1,i64::from(column-read::<i32>(window,18,h)),i64::from(width/2),i64::from(width),i64::from(column)+1)<0 || reovim_put_view_curpos(file,window,c"  ".as_ptr().cast(),h.session)==0 || reovim_put_line(file,c"endif".as_ptr().cast())==0 {return 0;}
            } else if reovim_put_view_curpos(file, window, c"".as_ptr().cast(), h.session) == 0 {
                return 0;
            }
        }
        if !read::<*const u8>(window, 3, h).is_null()
            && (flags != h.view_flags || *flags & 4096 != 0)
        {
            if fputs(c"lcd ".as_ptr().cast(), file) < 0
                || reovim_ses_put_fname(file, read(window, 3, h), flags, h.paths) == 0
                || fprintf(file, c"\n".as_ptr().cast()) < 0
            {
                return 0;
            }
            *h.did_lcd = 1;
        }
        1
    }
}
crate::foundations::layout!(
    reovim_session_view_host_layout,
    ViewHost {
        session,
        paths,
        view_flags,
        global_arguments,
        current_window,
        current_buffer,
        did_lcd,
        offsets,
        tag_size,
        find_buffer,
        mappings,
        options,
        fold_options,
        folds
    }
);
