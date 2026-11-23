//! Tag file enumeration snapshots options while retaining file-search callback ownership.
use super::files::{FileHost, NameState};
use crate::options::OptionHost;
use core::{ffi::c_void, mem, ptr};
#[repr(C)]
pub struct EnumerateHost {
    pub files: *const FileHost,
    pub options: *const OptionHost,
    pub buffer_tags: usize,
    pub buffer_filename: usize,
    pub tags: *const *mut u8,
    pub help_file: *const *mut u8,
    pub runtime_flags: i32,
    pub next: unsafe extern "C" fn(*mut c_void) -> *mut u8,
    pub init: unsafe extern "C" fn(
        *mut u8,
        *mut u8,
        usize,
        *mut u8,
        i32,
        i32,
        i32,
        *mut c_void,
        i32,
        *mut u8,
    ) -> *mut c_void,
}
unsafe extern "C" {
    fn strcmp(a: *const u8, b: *const u8) -> i32;
}
unsafe extern "C" fn found_cb(
    count: i32,
    names: *mut *mut u8,
    all: bool,
    cookie: *mut c_void,
) -> bool {
    unsafe {
        found(
            &*cookie.cast::<EnumerateHost>(),
            count,
            names,
            all,
            ptr::null_mut(),
        )
    }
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
unsafe fn found(
    h: &EnumerateHost,
    count: i32,
    names: *mut *mut u8,
    all: bool,
    _cookie: *mut c_void,
) -> bool {
    unsafe {
        let f = &*h.files;
        let r = &*(*f.tag).regex;
        let mut i = 0;
        while i < count {
            let src = *names.add(i as usize);
            let len = crate::text::length(src) + 1;
            let copy = (r.alloc)(len).cast::<u8>();
            ptr::copy_nonoverlapping(src, copy, len);
            if crate::paths::native_paths().backslash_filenames() {
                super::files::adjust_slashes(copy);
            }
            (f.simplify)(copy);
            crate::garray::reovim_ga_grow((*r.values).array, f.names, 1);
            let array = f.names;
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
unsafe fn next(h: &EnumerateHost, n: *mut NameState, first: i32, buf: *mut u8) -> i32 {
    unsafe {
        let f = &*h.files;
        let r = &*(*f.tag).regex;
        let arrays = (*r.values).array;
        if first != 0 {
            n.write_bytes(0, 1);
        }
        if *(*f.buffer).cast::<u8>().add(f.buffer_help).cast::<bool>() {
            if first != 0 {
                crate::garray::reovim_ga_clear_strings(arrays, f.names);
                crate::garray::reovim_ga_init(
                    arrays,
                    f.names,
                    mem::size_of::<*mut u8>() as i32,
                    10,
                );
                crate::runtime::reovim_do_in_runtimepath(
                    c"doc/tags doc/tags-??".as_ptr().cast_mut().cast(),
                    h.runtime_flags,
                    found_cb,
                    ptr::from_ref(h).cast_mut().cast(),
                );
            }
            if (*n).help_index >= (*f.names).len {
                if (*n).help_index > (*f.names).len || **h.help_file == 0 {
                    return 0;
                }
                (*n).help_index += 1;
                crate::text::reovim_text_strlcpy(buf, *h.help_file, f.max_path - 4);
                let tail = crate::paths::path_tail(buf);
                ptr::copy_nonoverlapping(c"tags".as_ptr().cast::<u8>(), tail, 5);
                if crate::paths::native_paths().backslash_filenames() {
                    super::files::adjust_slashes(buf);
                }
                (f.simplify)(buf);
                let mut i = 0;
                while i < (*f.names).len {
                    if strcmp(
                        buf.cast(),
                        (*(*f.names).data.cast::<*mut u8>().add(i as usize)).cast(),
                    ) == 0
                    {
                        return 0;
                    }
                    i += 1;
                }
            } else {
                let src = *(*f.names)
                    .data
                    .cast::<*mut u8>()
                    .add((*n).help_index as usize);
                (*n).help_index += 1;
                crate::text::reovim_text_strlcpy(buf, src, f.max_path);
            }
            return 1;
        }
        if first != 0 {
            let local = *(*f.buffer)
                .cast::<u8>()
                .add(h.buffer_tags)
                .cast::<*mut u8>();
            let src = if *local != 0 { local } else { *h.tags };
            let len = crate::text::length(src) + 1;
            (*n).tags = (r.alloc)(len).cast();
            ptr::copy_nonoverlapping(src, (*n).tags, len);
            (*n).next = (*n).tags;
        }
        let result;
        loop {
            if (*n).initialized != 0 {
                let p = (h.next)((*n).context);
                if !p.is_null() {
                    result = p;
                    break;
                }
                (*n).initialized = 0;
            } else {
                if *(*n).next == 0 {
                    (f.cleanup)((*n).context);
                    (*n).context = ptr::null_mut();
                    return 0;
                }
                *buf = 0;
                crate::options::reovim_copy_option_part(
                    ptr::addr_of_mut!((*n).next),
                    buf,
                    f.max_path - 1,
                    c" ,".as_ptr().cast_mut().cast(),
                    h.options,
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
                let relative = *(*f.buffer)
                    .cast::<u8>()
                    .add(h.buffer_filename)
                    .cast::<*mut u8>();
                (*n).context = (h.init)(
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
        (r.free)(result.cast());
        1
    }
}
macro_rules! export{($name:ident,$inner:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
/// # Safety
/// Native filename buffers,option snapshots,runtime callback and file search context retain their owners.
#[allow(dead_code)] pub(crate) unsafe extern "C" fn $name($($arg:$ty,)*host:*const EnumerateHost)->$ret{unsafe{$inner(&*host,$($arg),*)}}
};}
export!(reovim_tag_found_file,found,(count:i32,names:*mut *mut u8,all:bool,cookie:*mut c_void)->bool);
export!(reovim_tag_next_filename,next,(name:*mut NameState,first:i32,buffer:*mut u8)->i32);
crate::foundations::layout!(
    reovim_tag_enumerate_layout,
    EnumerateHost {
        files,
        options,
        buffer_tags,
        buffer_filename,
        tags,
        help_file,
        runtime_flags,
        next,
        init
    }
);
