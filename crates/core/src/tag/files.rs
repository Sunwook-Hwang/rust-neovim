//! Filename results own their copies; tag lines and Native expansion frames remain borrowed.
use super::{Pointers, TagHost};
use crate::{completion::boundary::BoundaryHost, garray::GArray};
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
#[repr(C)]
pub struct FileHost {
    pub tag: *const TagHost,
    pub command: *const BoundaryHost,
    pub relative: *const i32,
    pub buffer: *const *mut c_void,
    pub buffer_help: usize,
    pub max_path: usize,
    pub expansion: [i32; 3],
    pub simplify: unsafe extern "C" fn(*mut u8) -> usize,
    pub compare: unsafe extern "C" fn(*mut u8, *mut u8, bool, bool) -> i32,
    pub match_name: *mut *mut u8,
    pub names: *mut GArray,
    pub cleanup: unsafe extern "C" fn(*mut c_void),
}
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
unsafe fn duplicate(h: &FileHost, text: *const u8) -> *mut u8 {
    unsafe {
        let r = &*(*h.tag).regex;
        let size = crate::text::length(text) + 1;
        let result = (r.alloc)(size).cast();
        ptr::copy_nonoverlapping(text, result, size);
        result
    }
}
pub(super) unsafe fn expand(
    h: &FileHost,
    mut filename: *mut u8,
    tag_file: *mut u8,
    expand: bool,
    frame: *mut c_void,
) -> *mut u8 {
    unsafe {
        let r = &*(*h.tag).regex;
        let mut expanded = ptr::null_mut();
        if expand
            && crate::paths::reovim_path_wild(filename, PATH_FLAGS, 0)
            && crate::text_unicode::entry_vim_strchr(filename, b'`' as i32).is_null()
        {
            crate::completion::boundary::reovim_ExpandInit(frame, h.command);
            let options = (*h.command).base;
            *frame
                .cast::<u8>()
                .add((*options).expand_context)
                .cast::<i32>() = h.expansion[0];
            expanded = crate::completion::reovim_ExpandOne(
                frame,
                filename,
                ptr::null_mut(),
                h.expansion[1],
                h.expansion[2],
                options,
            );
            if !expanded.is_null() {
                filename = expanded;
            }
        }
        let result;
        if (*h.relative != 0 || *(*h.buffer).cast::<u8>().add(h.buffer_help).cast::<bool>())
            && !crate::paths::reovim_path_abs_name(filename, PATH_FLAGS)
        {
            let tail = crate::paths::path_tail(tag_file);
            if tail != tag_file {
                result = (r.alloc)(h.max_path).cast::<u8>();
                let offset = tail.offset_from(tag_file) as usize;
                ptr::copy_nonoverlapping(tag_file, result, offset);
                crate::text::reovim_text_strlcpy(result.add(offset), filename, h.max_path - offset);
                (h.simplify)(result);
            } else {
                result = duplicate(h, filename);
            }
        } else {
            result = duplicate(h, filename);
        }
        (r.free)(expanded.cast());
        result
    }
}
unsafe fn current(
    h: &FileHost,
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
        let fullname = expand(h, filename, tag_file, true, frame);
        let result = (h.compare)(fullname, buffer_file, true, true) & 1;
        ((*(*h.tag).regex).free)(fullname.cast());
        *end = saved;
        result
    }
}
unsafe fn full_name(h: &FileHost, tag: *mut Pointers, frame: *mut c_void) -> *mut u8 {
    unsafe {
        let saved = *(*tag).filename_end;
        *(*tag).filename_end = 0;
        let result = expand(h, (*tag).filename, (*tag).tag_filename, false, frame);
        *(*tag).filename_end = saved;
        result
    }
}
unsafe fn free_match(h: &FileHost) {
    unsafe {
        ((*(*h.tag).regex).free)((*h.match_name).cast());
        *h.match_name = ptr::null_mut();
    }
}
unsafe fn free_name(h: &FileHost, name: *mut NameState) {
    unsafe {
        ((*(*h.tag).regex).free)((*name).tags.cast());
        (h.cleanup)((*name).context);
        (*name).context = ptr::null_mut();
        crate::garray::reovim_ga_clear_strings((*(*(*h.tag).regex).values).array, h.names);
    }
}
macro_rules! export{
 ($name:ident,$inner:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Native filename slices,expansion frame and host state obey original allocation/callback lifetimes.
 #[allow(dead_code)] pub(crate) unsafe extern "C" fn $name($($arg:$ty,)*host:*const FileHost)->$ret{unsafe{$inner(&*host,$($arg),*)}}
 };
}
export!(reovim_tag_expand_filename,expand,(filename:*mut u8,tag_file:*mut u8,do_expand:bool,frame:*mut c_void)->*mut u8);
export!(reovim_tag_current_file,current,(filename:*mut u8,end:*mut u8,tag_file:*mut u8,buffer_file:*mut u8,frame:*mut c_void)->i32);
export!(reovim_tag_full_filename,full_name,(tag:*mut Pointers,frame:*mut c_void)->*mut u8);
export!(reovim_tag_free_match,free_match,()->());
export!(reovim_tag_free_name,free_name,(name:*mut NameState)->());
crate::foundations::layout!(
    reovim_tag_file_layout,
    NameState {
        tags,
        next,
        initialized,
        help_index,
        context
    },
    FileHost {
        tag,
        command,
        relative,
        buffer,
        buffer_help,
        max_path,
        expansion,
        simplify,
        compare,
        match_name,
        names,
        cleanup
    }
);
