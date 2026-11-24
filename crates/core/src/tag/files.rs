//! Filename results own their copies; tag lines and Native expansion frames remain borrowed.
use super::Pointers;
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct NameState {
    pub tags: *mut u8,
    pub next: *mut u8,
    pub initialized: i32,
    pub help_index: i32,
    pub context: *mut c_void,
}
#[cfg(unix)]
const PATH_FLAGS: u32 = 1;
#[cfg(windows)]
const PATH_FLAGS: u32 = 6;
pub(super) const BUFFER_HELP: usize = 11170;
pub(super) const MAX_PATH: usize = 4096;
pub(super) unsafe fn adjust_slashes(path: *mut u8) {
    unsafe {
        if crate::paths::reovim_path_with_url(path) != 0 {
            return;
        }
        let len = crate::text::length(path);
        if *path == b'`' && len > 2 && *path.add(len - 1) == b'`' {
            return;
        }
        let normal = crate::paths::native_paths().separator_byte();
        let opposite = if normal == b'/' { b'\\' } else { b'/' };
        let mut p = path;
        while *p != 0 {
            if *p == opposite {
                *p = normal;
            }
            p = p.add(1);
        }
    }
}
#[inline]
unsafe fn duplicate(text: *const u8) -> *mut u8 {
    unsafe {
        let r = &super::retired::reovim_regex_host;
        let size = crate::text::length(text) + 1;
        let result = r.alloc(size).cast();
        ptr::copy_nonoverlapping(text, result, size);
        result
    }
}
pub(super) unsafe fn expand(
    mut filename: *mut u8,
    tag_file: *mut u8,
    expand: bool,
    frame: *mut c_void,
) -> *mut u8 {
    unsafe {
        let r = &super::retired::reovim_regex_host;
        let mut expanded = ptr::null_mut();
        if expand
            && crate::paths::reovim_path_wild(filename, PATH_FLAGS, 0)
            && crate::text_unicode::entry_vim_strchr(filename, b'`' as i32).is_null()
        {
            let command = &raw const super::retired::reovim_command_boundary_host;
            crate::completion::boundary::reovim_ExpandInit(frame, command);
            let options = crate::host_tables::option();
            *frame
                .cast::<u8>()
                .add(crate::options::EXPAND_CONTEXT)
                .cast::<i32>() = 2;
            expanded = crate::completion::reovim_ExpandOne(
                frame,
                filename,
                ptr::null_mut(),
                65,
                2,
                options,
            );
            if !expanded.is_null() {
                filename = expanded;
            }
        }
        let result;
        if (*super::retired::p_tr_ptr() != 0
            || *(*super::retired::curbuf_ptr())
                .cast::<u8>()
                .add(BUFFER_HELP)
                .cast::<bool>())
            && !crate::paths::reovim_path_abs_name(filename, PATH_FLAGS)
        {
            let tail = crate::paths::path_tail(tag_file);
            if tail != tag_file {
                result = r.alloc(MAX_PATH).cast::<u8>();
                let offset = tail.offset_from(tag_file) as usize;
                ptr::copy_nonoverlapping(tag_file, result, offset);
                crate::text::reovim_text_strlcpy(result.add(offset), filename, MAX_PATH - offset);
                super::retired::simplify_filename(result);
            } else {
                result = duplicate(filename);
            }
        } else {
            result = duplicate(filename);
        }
        r.free(expanded.cast());
        result
    }
}
pub(crate) unsafe fn reovim_tag_current_file(
    filename: *mut u8,
    end: *mut u8,
    tag_file: *mut u8,
    buffer_file: *mut u8,
    frame: *mut c_void,
) -> i32 {
    unsafe {
        if buffer_file.is_null() {
            return 0;
        }
        let saved = *end;
        *end = 0;
        let fullname = expand(filename, tag_file, true, frame);
        let result = super::retired::path_full_compare(fullname, buffer_file, true, true) & 1;
        super::retired::reovim_regex_host.free(fullname.cast());
        *end = saved;
        result
    }
}
pub(crate) unsafe fn reovim_tag_full_filename(tag: *mut Pointers, frame: *mut c_void) -> *mut u8 {
    unsafe {
        let saved = *(*tag).filename_end;
        *(*tag).filename_end = 0;
        let result = expand((*tag).filename, (*tag).tag_filename, false, frame);
        *(*tag).filename_end = saved;
        result
    }
}
pub(crate) unsafe fn reovim_tag_free_match() {
    unsafe {
        super::retired::reovim_regex_host.free(super::retired::tagmatchname.cast());
        super::retired::tagmatchname = ptr::null_mut();
    }
}
pub(crate) unsafe fn reovim_tag_free_name(name: *mut NameState) {
    unsafe {
        super::retired::reovim_regex_host.free((*name).tags.cast());
        super::retired::vim_findfile_cleanup((*name).context);
        (*name).context = ptr::null_mut();
        crate::garray::reovim_ga_clear_strings(
            (*super::retired::reovim_regex_host.values()).array(),
            &raw mut super::retired::tag_fnames,
        );
    }
}
