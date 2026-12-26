//! Tag file enumeration snapshots options while retaining file-search callback ownership.
use super::files::NameState;
use core::{
    ffi::{CStr, c_void},
    ptr,
};
const BUFFER_TAGS: usize = 10856;
const RUNTIME_FLAGS: i32 = 1;
unsafe extern "C" fn found_cb(
    count: i32,
    names: *mut *mut u8,
    all: bool,
    _cookie: *mut c_void,
) -> bool {
    // SAFETY: Caller passes `count` valid NUL-terminated strings in `names`.
    unsafe {
        for i in 0..count {
            let src = CStr::from_ptr((*names.add(i as usize)).cast()).to_bytes();
            let mut copy = Vec::with_capacity(src.len() + 1);
            copy.extend_from_slice(src);
            if crate::paths::native::backslash_filenames() {
                super::files::adjust_slashes(&mut copy);
            }
            copy.push(0);
            super::retired::simplify_filename(copy.as_mut_ptr());
            let new_len = CStr::from_ptr(copy.as_ptr().cast()).to_bytes().len();
            copy.truncate(new_len + 1);
            super::retired::push_tag_fname(copy);
            if !all {
                break;
            }
        }
        count > 0
    }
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
/// Shifts the NUL-terminated string in `buf` one byte to the right,
/// inserting a leading NUL byte at `buf[0]`.
fn shift_right_one(buf: &mut [u8]) {
    let len = buf
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(buf.len().saturating_sub(1));
    if len + 1 < buf.len() {
        buf.copy_within(0..=len, 1);
        buf[0] = 0;
    }
}
pub(crate) fn reovim_tag_next_filename(n: *mut NameState, first: i32, buf: *mut u8) -> i32 {
    // SAFETY: Caller passes valid `NameState*` and `MAX_PATH`-sized `buf` on the editor main thread.
    unsafe {
        if first != 0 {
            n.write_bytes(0, 1);
        }
        if crate::value::window::host::curbuf_live()
            .is_some_and(|b| b.read(reovim_state::typed_refs::buf::HELP))
        {
            if first != 0 {
                super::retired::clear_tag_fnames();
                crate::upcalls_l4_eval::reovim_upcall_l4e_do_in_runtimepath(
                    c"doc/tags doc/tags-??".as_ptr().cast_mut().cast(),
                    RUNTIME_FLAGS,
                    found_cb,
                    ptr::null_mut(),
                );
            }
            let count = super::retired::tag_fnames_len() as i32;
            if (*n).help_index >= count {
                if (*n).help_index > count || reovim_base::option_values::HELPFILE.first_byte() == 0
                {
                    return 0;
                }
                (*n).help_index += 1;
                crate::text::reovim_text_strlcpy(
                    buf,
                    reovim_base::option_values::HELPFILE.read().as_ptr().cast(),
                    super::files::MAX_PATH - 4,
                );
                let tail = crate::paths::path_tail(buf);
                ptr::copy_nonoverlapping(c"tags".as_ptr().cast::<u8>(), tail, 5);
                if crate::paths::native::backslash_filenames() {
                    let len = CStr::from_ptr(buf.cast()).count_bytes();
                    super::files::adjust_slashes(core::slice::from_raw_parts_mut(buf, len));
                }
                super::retired::simplify_filename(buf);
                let buf_bytes = CStr::from_ptr(buf.cast()).to_bytes();
                if super::retired::tag_fnames_contains(buf_bytes) {
                    return 0;
                }
            } else if let Some(src) = super::retired::tag_fname_copy((*n).help_index as usize) {
                (*n).help_index += 1;
                crate::text::reovim_text_strlcpy(buf, src.as_ptr(), super::files::MAX_PATH);
            } else {
                return 0;
            }
            return 1;
        }
        if first != 0 {
            let local = *(reovim_base::live_state::current_buffer_ptr())
                .cast::<u8>()
                .add(BUFFER_TAGS)
                .cast::<*mut u8>();
            let tags = reovim_base::option_values::TAGS.read();
            let src = if *local != 0 {
                local.cast_const()
            } else {
                tags.as_ptr().cast()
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
                let stop = match split_stopdir_in_place(buf_slice) {
                    Some(off) => {
                        let full = core::slice::from_raw_parts_mut(buf, super::files::MAX_PATH);
                        shift_right_one(&mut full[off..]);
                        buf.add(off + 1)
                    }
                    None => ptr::null_mut(),
                };
                let tail_off = crate::paths::path_tail(buf).offset_from(buf) as usize;
                let full = core::slice::from_raw_parts_mut(buf, super::files::MAX_PATH);
                shift_right_one(&mut full[tail_off..]);
                let filename = buf.add(tail_off + 1);
                let relative = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    reovim_base::live_state::current_buffer_ptr(),
                )
                .read(reovim_state::typed_refs::buf::FULL_NAME);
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
    use super::{shift_right_one, split_stopdir_in_place};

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

    #[test]
    fn shift_right_one_inserts_leading_nul_and_preserves_string() {
        let mut buf = *b"tags\0\0";
        shift_right_one(&mut buf);
        assert_eq!(&buf, b"\0tags\0");
    }
}
