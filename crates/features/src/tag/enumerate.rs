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
/// Unescapes `\;` in-place up to the first unescaped `;` or NUL byte,
/// NUL-terminates the prefix, and returns the offset of the next segment
/// after `;` if present.
fn split_stopdir_in_place(buf: &mut [u8]) -> Option<usize> {
    let mut src = 0usize;
    let mut dst = 0usize;
    while src < buf.len() && buf[src] != 0 && buf[src] != b';' {
        if buf[src] == b'\\' && buf.get(src + 1) == Some(&b';') {
            src += 1;
        }
        buf[dst] = buf[src];
        dst += 1;
        src += 1;
    }
    let has_next = src < buf.len() && buf[src] == b';';
    if dst < buf.len() {
        buf[dst] = 0;
    }
    if has_next {
        buf[src] = 0;
        Some(src + 1)
    } else {
        None
    }
}
unsafe fn found(count: i32, names: *mut *mut u8, all: bool) -> bool {
    unsafe {
        let array = super::retired::tag_fnames.get();
        let mut i = 0;
        while i < count {
            let src = *names.add(i as usize);
            let len = crate::text::length(src) + 1;
            let copy = crate::regex::alloc(len).cast::<u8>();
            ptr::copy_nonoverlapping(src, copy, len);
            if crate::paths::native::backslash_filenames() {
                super::files::adjust_slashes(copy);
            }
            super::retired::simplify_filename(copy);
            crate::garray::reovim_ga_grow(array, 1);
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
        let names = super::retired::tag_fnames.get();
        if first != 0 {
            n.write_bytes(0, 1);
        }
        if *(*super::retired::curbuf_ptr())
            .cast::<u8>()
            .add(super::files::BUFFER_HELP)
            .cast::<bool>()
        {
            if first != 0 {
                crate::garray::reovim_ga_clear_strings(names);
                crate::garray::reovim_ga_init(names, mem::size_of::<*mut u8>() as i32, 10);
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
                if crate::paths::native::backslash_filenames() {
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
            (*n).tags = crate::regex::alloc(len).cast();
            ptr::copy_nonoverlapping(src, (*n).tags, len);
            (*n).next = (*n).tags;
        }
        let result;
        loop {
            if (*n).initialized != 0 {
                let p = crate::paths::file_search::vim_findfile((*n).context.cast());
                if !p.is_null() {
                    result = p;
                    break;
                }
                (*n).initialized = 0;
            } else {
                if *(*n).next == 0 {
                    crate::paths::file_search::vim_findfile_cleanup((*n).context.cast());
                    (*n).context = ptr::null_mut();
                    return 0;
                }
                *buf = 0;
                crate::options::reovim_copy_option_part(
                    ptr::addr_of_mut!((*n).next),
                    buf,
                    super::files::MAX_PATH - 1,
                    c" ,".as_ptr().cast_mut().cast(),
                );
                let buf_len = core::ffi::CStr::from_ptr(buf.cast())
                    .to_bytes_with_nul()
                    .len();
                let buf_slice = core::slice::from_raw_parts_mut(buf, buf_len);
                let mut stop = match split_stopdir_in_place(buf_slice) {
                    Some(off) => buf.add(off),
                    None => ptr::null_mut(),
                };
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
                (*n).context = crate::paths::file_search::vim_findfile_init(
                    buf,
                    filename,
                    crate::text::length(filename),
                    stop,
                    100,
                    0,
                    0,
                    (*n).context.cast(),
                    1,
                    relative,
                )
                .cast();
                if !(*n).context.is_null() {
                    (*n).initialized = 1;
                }
            }
        }
        ptr::copy_nonoverlapping(result, buf, crate::text::length(result) + 1);
        crate::regex::free(result.cast());
        1
    }
}

#[cfg(test)]
mod stopdir_tests {
    use super::split_stopdir_in_place;

    #[test]
    fn split_stopdir_unescapes_semicolons_and_splits_on_unescaped() {
        let mut buf = b"a\\;b;stopdir\0".to_vec();
        let next = split_stopdir_in_place(&mut buf);
        assert_eq!(next, Some(5));
        assert_eq!(&buf[..4], b"a;b\0");
        assert_eq!(&buf[5..], b"stopdir\0");

        let mut no_semi = b"tags\\;file\0".to_vec();
        assert_eq!(split_stopdir_in_place(&mut no_semi), None);
        assert_eq!(&no_semi[..10], b"tags;file\0");
    }
}
