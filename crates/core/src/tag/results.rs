//! Tag results become completion strings or dictionaries under one Rust owner.
use super::{Pointers, search::SearchControllerHost};
use crate::{
    message::Host,
    value::{self, Dict, List},
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
#[repr(C)]
pub struct ResultHost {
    pub search: *const SearchControllerHost,
    pub message: *const Host,
    pub verbose: *const i64,
}
unsafe extern "C" {
    fn strncmp(a: *const core::ffi::c_char, b: *const core::ffi::c_char, n: usize) -> i32;
    fn snprintf(buffer: *mut u8, size: usize, format: *const u8, ...) -> i32;
}
unsafe fn duplicate(m: *const Host, field: *const u8) {
    unsafe {
        crate::message::reovim_verbose_enter(m);
        let fmt = ((*(*m).prompt_input).translate)(c"Duplicate field name: %s".as_ptr().cast());
        let arg = if field.is_null() {
            c"[NULL]".as_ptr().cast()
        } else {
            field
        };
        snprintf((*m).io_buffer, (*m).io_capacity, fmt, arg);
        crate::message::reovim_smsg(0, m);
        crate::message::reovim_verbose_leave(m);
    }
}
#[inline]
pub(super) unsafe fn prefix(p: *const u8, s: *const u8, n: usize) -> bool {
    unsafe { strncmp(p.cast(), s.cast(), n) == 0 }
}
unsafe fn expand(
    h: &ResultHost,
    names: bool,
    pat: *mut u8,
    count: *mut i32,
    output: *mut *mut *mut u8,
    frame: *mut c_void,
) -> i32 {
    unsafe {
        let search = &*h.search;
        let ch = &*search.collect;
        let files = &*ch.files;
        let r = &*(*files.tag).regex;
        let mut size = 100;
        let mut buffer = (r.alloc)(size).cast::<u8>();
        let slash = *pat == b'/';
        let flags = 4 | 32 | 256 | if names { 2 } else { 0 } | if slash { 0 } else { 8 };
        let filename = *(*files.buffer)
            .cast::<u8>()
            .add((*search.enumerate).buffer_filename)
            .cast::<*mut u8>();
        let result = super::search::reovim_tag_find(
            if slash { pat.add(1) } else { pat },
            count,
            output,
            flags,
            300,
            filename,
            frame,
            h.search,
        );
        if result == 1 && !names {
            let mut i = 0;
            while i < *count {
                let mut tag = MaybeUninit::<Pointers>::uninit();
                let t = tag.as_mut_ptr();
                super::parse_match(&*files.tag, *(*output).add(i as usize), t);
                let mut len = (*t).name_end.offset_from((*t).name) as usize;
                if len > size - 3 {
                    size = len + 3;
                    buffer = crate::regex::reovim_regex_realloc(buffer.cast(), size).cast();
                }
                ptr::copy((*t).name, buffer, len);
                *buffer.add(len) = 0;
                len += 1;
                *buffer.add(len) = if !(*t).kind.is_null() && *(*t).kind != 0 {
                    *(*t).kind
                } else {
                    b'f'
                };
                len += 1;
                *buffer.add(len) = 0;
                len += 1;
                let record = *(*output).add(i as usize);
                let filename_len = (*t).filename_end.offset_from((*t).filename) as usize;
                ptr::copy((*t).filename, record.add(len), filename_len);
                *record.add(len + filename_len) = 0;
                ptr::copy(buffer, record, len);
                i += 1;
            }
        }
        (r.free)(buffer.cast());
        result
    }
}
unsafe fn field(
    h: &ResultHost,
    d: *mut Dict,
    key: *const u8,
    start: *const u8,
    mut end: *const u8,
) -> i32 {
    unsafe {
        let ch = &*(*h.search).collect;
        let files = &*ch.files;
        let r = &*(*files.tag).regex;
        let v = r.values;
        if !value::reovim_tv_dict_find(v, d, key, -1).is_null() {
            if *h.verbose > 0 {
                duplicate(h.message, key);
            }
            return 0;
        }
        let buffer = (r.alloc)(files.max_path).cast::<u8>();
        let mut len = 0;
        if !start.is_null() {
            if end.is_null() {
                end = start.add(crate::text::length(start));
                while end > start && matches!(*end.sub(1), b'\r' | b'\n') {
                    end = end.sub(1);
                }
            }
            len = (end.offset_from(start) as i32).min((files.max_path - 1) as i32) as usize;
            ptr::copy_nonoverlapping(start, buffer, len);
            *buffer.add(len) = 0;
        }
        *buffer.add(len) = 0;
        let result =
            value::reovim_tv_dict_add_str_len(v, d, key, crate::text::length(key), buffer, -1);
        (r.free)(buffer.cast());
        result
    }
}
unsafe fn get(
    h: &ResultHost,
    list: *mut List,
    pat: *mut u8,
    filename: *mut u8,
    frame: *mut c_void,
) -> i32 {
    unsafe {
        let ch = &*(*h.search).collect;
        let files = &*ch.files;
        let r = &*(*files.tag).regex;
        let v = r.values;
        let mut count = MaybeUninit::<i32>::uninit();
        let mut matches = MaybeUninit::<*mut *mut u8>::uninit();
        let mut result = super::search::reovim_tag_find(
            pat,
            count.as_mut_ptr(),
            matches.as_mut_ptr(),
            4 | 8,
            i32::MAX,
            filename,
            frame,
            h.search,
        );
        let count = count.assume_init();
        let matches = matches.assume_init();
        if result != 1 || count <= 0 {
            return result;
        }
        let mut tag = MaybeUninit::<Pointers>::uninit();
        let t = tag.as_mut_ptr();
        for i in 0..count {
            let record = *matches.add(i as usize);
            if super::parse_match(&*files.tag, record, t) == 0 {
                (r.free)(record.cast());
                continue;
            }
            let static_tag = super::static_tag(t);
            if prefix((*t).name, c"!_TAG_".as_ptr().cast(), 6) {
                (r.free)(record.cast());
                continue;
            }
            let d = value::reovim_tv_dict_alloc(v);
            value::reovim_tv_list_append_dict(v, list, d);
            let full = super::files::reovim_tag_full_filename(t, frame, ch.files);
            if field(h, d, c"name".as_ptr().cast(), (*t).name, (*t).name_end) == 0
                || field(h, d, c"filename".as_ptr().cast(), full, ptr::null()) == 0
                || field(h, d, c"cmd".as_ptr().cast(), (*t).command, (*t).command_end) == 0
                || field(
                    h,
                    d,
                    c"kind".as_ptr().cast(),
                    (*t).kind,
                    if (*t).kind.is_null() {
                        ptr::null()
                    } else {
                        (*t).kind_end
                    },
                ) == 0
                || value::reovim_tv_dict_add_nr(
                    v,
                    d,
                    c"static".as_ptr().cast(),
                    6,
                    i64::from(static_tag),
                ) == 0
            {
                result = 0;
            }
            (r.free)(full.cast());
            if !(*t).command_end.is_null() {
                let mut p = (*t).command_end.add(3);
                while !matches!(*p, 0 | b'\n' | b'\r') {
                    if p == (*t).kind
                        || (p.wrapping_add(5) == (*t).kind
                            && prefix(p, c"kind:".as_ptr().cast(), 5))
                    {
                        p = (*t).kind_end.sub(1);
                    } else if prefix(p, c"file:".as_ptr().cast(), 5) {
                        p = p.add(4);
                    } else if !matches!(*p, b' ' | b'\t') {
                        let key = p;
                        while (b' '..127).contains(&*p) && *p != b':' {
                            p = p.add(1);
                        }
                        let len = p.offset_from(key) as i32;
                        if *p == b':' && len > 0 {
                            p = p.add(1);
                            let start = p;
                            while *p >= b' ' {
                                p = p.add(1);
                            }
                            *key.add(len as usize) = 0;
                            if field(h, d, key, start, p) == 0 {
                                result = 0;
                            }
                            *key.add(len as usize) = b':';
                        } else {
                            while *p >= b' ' {
                                p = p.add(1);
                            }
                        }
                        if *p == 0 {
                            break;
                        }
                    }
                    p = p.add(crate::utf8::reovim_utf_ptr2len(p) as usize);
                }
            }
            (r.free)(record.cast());
        }
        (r.free)(matches.cast());
        result
    }
}
unsafe fn advance(h: &ResultHost, length: i32) {
    unsafe {
        if length == i32::MAX {
            crate::message::reovim_msg_putchar(i32::from(b'\n'), h.message);
            crate::message::reovim_msg_advance(24, h.message);
        } else {
            crate::message::reovim_msg_advance(length.wrapping_add(13), h.message);
        }
    }
}
macro_rules! export{($name:ident,$inner:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
/// # Safety
/// Packed records, mutable field delimiters, canonical containers and expansion frame retain Native lifetimes.
#[allow(dead_code)] pub(crate) unsafe extern "C" fn $name($($arg:$ty,)*host:*const ResultHost)->$ret{unsafe{$inner(&*host,$($arg),*)}}
};}
export!(reovim_tag_expand,expand,(names:bool,pattern:*mut u8,count:*mut i32,output:*mut *mut *mut u8,frame:*mut c_void)->i32);
export!(reovim_tag_add_field,field,(dict:*mut Dict,key:*const u8,start:*const u8,end:*const u8)->i32);
export!(reovim_tag_get_results,get,(list:*mut List,pattern:*mut u8,filename:*mut u8,frame:*mut c_void)->i32);
export!(reovim_tag_length_advance,advance,(length:i32)->());
crate::foundations::layout!(
    reovim_tag_result_layout,
    ResultHost {
        search,
        message,
        verbose
    }
);
