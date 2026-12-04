//! Tag file enumeration snapshots options while retaining file-search callback ownership.
use super::files::NameState;
use core::{ffi::c_void, mem, ptr};
const BUFFER_TAGS: usize = 10856;
pub(super) const BUFFER_FILENAME: usize = 160;
const RUNTIME_FLAGS: i32 = 1;
use crate::ffi::libc_ext::strcmp;
unsafe extern "C" fn found_cb(
    count: i32,
    names: *mut *mut u8,
    all: bool,
    _cookie: *mut c_void,
) -> bool {
    unsafe { found(count, names, all) }
}
unsafe fn split_stopdir(mut src: *mut u8) -> *mut u8 {
    unsafe {
        let mut dst = src;
        while *src != 0 && *src != b';' {
            if *src == b'\\' && *src.add(1) == b';' {
                src = src.add(1);
            }
            *dst = *src;
            dst = dst.add(1);
            src = src.add(1);
        }
        let has_next = *src == b';';
        *dst = 0;
        if has_next {
            *src = 0;
            src.add(1)
        } else {
            ptr::null_mut()
        }
    }
}
unsafe fn found(count: i32, names: *mut *mut u8, all: bool) -> bool {
    unsafe {
        let r = &super::retired::reovim_regex_host;
        let array = &raw mut super::retired::tag_fnames;
        let mut i = 0;
        while i < count {
            let src = *names.add(i as usize);
            let len = crate::text::length(src) + 1;
            let copy = r.alloc(len).cast::<u8>();
            ptr::copy_nonoverlapping(src, copy, len);
            if crate::paths::native_paths().backslash_filenames() {
                super::files::adjust_slashes(copy);
            }
            super::retired::simplify_filename(copy);
            crate::garray::reovim_ga_grow(
                &raw const crate::foundations::garray_retired::reovim_array_host,
                array,
                1,
            );
            *(*array).data.cast::<*mut u8>().add((*array).len as usize) = copy;
            (*array).len += 1;
            if !all {
                break;
            }
            i += 1;
        }
        count > 0
    }
}
#[inline]
unsafe fn shift(p: *mut u8) {
    unsafe {
        ptr::copy(p, p.add(1), crate::text::length(p) + 1);
    }
}
pub(crate) unsafe fn reovim_tag_next_filename(n: *mut NameState, first: i32, buf: *mut u8) -> i32 {
    unsafe {
        let r = &super::retired::reovim_regex_host;
        let arrays = &raw const crate::foundations::garray_retired::reovim_array_host;
        let names = &raw mut super::retired::tag_fnames;
        if first != 0 {
            n.write_bytes(0, 1);
        }
        if *(*super::retired::curbuf_ptr())
            .cast::<u8>()
            .add(super::files::BUFFER_HELP)
            .cast::<bool>()
        {
            if first != 0 {
                crate::garray::reovim_ga_clear_strings(arrays, names);
                crate::garray::reovim_ga_init(arrays, names, mem::size_of::<*mut u8>() as i32, 10);
                crate::upcalls_l4_eval::reovim_upcall_l4e_do_in_runtimepath(
                    c"doc/tags doc/tags-??".as_ptr().cast_mut().cast(),
                    RUNTIME_FLAGS,
                    found_cb,
                    ptr::null_mut(),
                );
            }
            if (*n).help_index >= (*names).len {
                if (*n).help_index > (*names).len || **super::retired::p_hf_ptr() == 0 {
                    return 0;
                }
                (*n).help_index += 1;
                crate::text::reovim_text_strlcpy(
                    buf,
                    *super::retired::p_hf_ptr(),
                    super::files::MAX_PATH - 4,
                );
                let tail = crate::paths::path_tail(buf);
                ptr::copy_nonoverlapping(c"tags".as_ptr().cast::<u8>(), tail, 5);
                if crate::paths::native_paths().backslash_filenames() {
                    super::files::adjust_slashes(buf);
                }
                super::retired::simplify_filename(buf);
                let mut i = 0;
                while i < (*names).len {
                    if strcmp(
                        buf.cast(),
                        (*(*names).data.cast::<*mut u8>().add(i as usize)).cast(),
                    ) == 0
                    {
                        return 0;
                    }
                    i += 1;
                }
            } else {
                let src = *(*names)
                    .data
                    .cast::<*mut u8>()
                    .add((*n).help_index as usize);
                (*n).help_index += 1;
                crate::text::reovim_text_strlcpy(buf, src, super::files::MAX_PATH);
            }
            return 1;
        }
        if first != 0 {
            let local = *(*super::retired::curbuf_ptr())
                .cast::<u8>()
                .add(BUFFER_TAGS)
                .cast::<*mut u8>();
            let src = if *local != 0 {
                local
            } else {
                *super::retired::p_tags_ptr()
            };
            let len = crate::text::length(src) + 1;
            (*n).tags = r.alloc(len).cast();
            ptr::copy_nonoverlapping(src, (*n).tags, len);
            (*n).next = (*n).tags;
        }
        let result;
        loop {
            if (*n).initialized != 0 {
                let p = super::retired::vim_findfile((*n).context);
                if !p.is_null() {
                    result = p;
                    break;
                }
                (*n).initialized = 0;
            } else {
                if *(*n).next == 0 {
                    super::retired::vim_findfile_cleanup((*n).context);
                    (*n).context = ptr::null_mut();
                    return 0;
                }
                *buf = 0;
                crate::options::reovim_copy_option_part(
                    ptr::addr_of_mut!((*n).next),
                    buf,
                    super::files::MAX_PATH - 1,
                    c" ,".as_ptr().cast_mut().cast(),
                    super::retired::option_host() as *const _,
                );
                let mut stop = split_stopdir(buf);
                let mut filename = crate::paths::path_tail(buf);
                if !stop.is_null() {
                    shift(stop);
                    stop = stop.add(1);
                }
                shift(filename);
                *filename = 0;
                filename = filename.add(1);
                let relative = *(*super::retired::curbuf_ptr())
                    .cast::<u8>()
                    .add(BUFFER_FILENAME)
                    .cast::<*mut u8>();
                (*n).context = super::retired::vim_findfile_init(
                    buf,
                    filename,
                    crate::text::length(filename),
                    stop,
                    100,
                    0,
                    0,
                    (*n).context,
                    1,
                    relative,
                );
                if !(*n).context.is_null() {
                    (*n).initialized = 1;
                }
            }
        }
        ptr::copy_nonoverlapping(result, buf, crate::text::length(result) + 1);
        r.free(result.cast());
        1
    }
}
