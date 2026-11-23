//! Input state owns only its growing line buffer and conversion descriptor.
use super::Host;
use crate::{
    storage::memline,
    value::{
        List, ListItem, Value,
        mbyte::{Conversion, MbyteHost},
    },
};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct State {
    pub line: *mut u8,
    pub length: usize,
    pub growing: *mut u8,
    pub capacity: usize,
    pub file: *mut c_void,
    pub value: *mut Value,
    pub string: *mut u8,
    pub list: *mut List,
    pub item: *mut ListItem,
    pub buffer: *mut c_void,
    pub number: i32,
    pub last: i32,
    pub conversion: Conversion,
}
#[repr(C)]
pub struct InputHost {
    pub ownership: *const Host,
    pub mbyte: *const MbyteHost,
    pub memline: *const memline::Host,
    pub io: *mut u8,
    pub io_size: usize,
    pub max_line: usize,
    pub crnl: bool,
    pub errno: unsafe extern "C" fn() -> *mut i32,
    pub interrupted: i32,
    pub read: unsafe extern "C" fn(*mut u8, i32, *mut c_void) -> *mut u8,
    pub close: unsafe extern "C" fn(*mut c_void) -> i32,
    pub open: unsafe extern "C" fn(*const u8, *const u8) -> *mut c_void,
    pub stdin_fd: unsafe extern "C" fn() -> i32,
    pub fdopen: unsafe extern "C" fn(i32, *const u8) -> *mut c_void,
    pub open_error: unsafe extern "C" fn(*const u8),
}
unsafe fn grow(s: *mut State, n: usize, h: &InputHost) -> *mut u8 {
    unsafe {
        (*s).length = if n > h.max_line { h.max_line - 1 } else { n };
        if (*s).growing.is_null() {
            (*s).growing = ((*(*h.ownership).values).malloc)((*s).length + 1).cast();
            (*s).capacity = (*s).length;
        } else if (*s).length > (*s).capacity {
            (*s).growing = ((*h.ownership).reallocate)((*s).growing.cast(), (*s).length + 1).cast();
            (*s).capacity = (*s).length;
        }
        (*s).growing
    }
}
unsafe fn select(s: *mut State, n: usize, h: &InputHost) {
    unsafe {
        if n > h.io_size - 2 {
            (*s).line = grow(s, n, h);
        } else {
            (*s).line = h.io;
            (*s).length = n;
        }
    }
}
unsafe fn string(s: *mut State, h: &InputHost) -> i32 {
    unsafe {
        let p = (*s).string;
        if *p == 0 {
            return 2;
        }
        let end = crate::text::reovim_text_find_nul(p, b'\n' as _);
        let n = end.offset_from(p) as usize + usize::from(*end != 0);
        select(s, n, h);
        ptr::copy_nonoverlapping(p, (*s).line, (*s).length);
        *(*s).line.add((*s).length) = 0;
        (*s).string = p.add(n);
        1
    }
}
unsafe fn list(s: *mut State, h: &InputHost) -> i32 {
    unsafe {
        let mut p = (*s).item;
        while !p.is_null() && ((*p).value.kind != 2 || (*p).value.data.string.is_null()) {
            p = (*p).next;
        }
        if p.is_null() {
            (*s).item = ptr::null_mut();
            return 2;
        }
        let text = (*p).value.data.string;
        unsafe extern "C" {
            fn strnlen(text: *const core::ffi::c_char, max: usize) -> usize;
        }
        select(
            s,
            strnlen(text.cast(), h.max_line.max(h.io_size - 2).saturating_add(1)),
            h,
        );
        ptr::copy_nonoverlapping(text, (*s).line, (*s).length);
        *(*s).line.add((*s).length) = 0;
        (*s).item = (*p).next;
        1
    }
}
unsafe fn buffer(s: *mut State, h: &InputHost) -> i32 {
    unsafe {
        if (*s).number > (*s).last {
            return 2;
        }
        let p = memline::reovim_ml_get_buf((*s).buffer, (*s).number, h.memline);
        let n = memline::reovim_ml_get_length((*s).buffer, (*s).number, h.memline) as usize;
        (*s).number = (*s).number.wrapping_add(1);
        select(s, n, h);
        let length = (*s).length;
        let destination = (*s).line;
        // Both ends stay within the known source length; no padding is read.
        match length {
            0 => {}
            1 => *destination = *p,
            2..=3 => {
                let first = ptr::read_unaligned(p.cast::<u16>());
                let last = ptr::read_unaligned(p.add(length - 2).cast::<u16>());
                ptr::write_unaligned(destination.cast::<u16>(), first);
                ptr::write_unaligned(destination.add(length - 2).cast::<u16>(), last);
            }
            4..=7 => {
                let first = ptr::read_unaligned(p.cast::<u32>());
                let last = ptr::read_unaligned(p.add(length - 4).cast::<u32>());
                ptr::write_unaligned(destination.cast::<u32>(), first);
                ptr::write_unaligned(destination.add(length - 4).cast::<u32>(), last);
            }
            8 => {
                let word = ptr::read_unaligned(p.cast::<u64>());
                ptr::write_unaligned(destination.cast::<u64>(), word);
            }
            _ => ptr::copy_nonoverlapping(p, destination, length),
        }
        *(*s).line.add((*s).length) = 0;
        1
    }
}
unsafe fn file(s: *mut State, h: &InputHost) -> i32 {
    unsafe {
        loop {
            *(h.errno)() = 0;
            if !(h.read)(h.io, h.io_size as i32, (*s).file).is_null() {
                break;
            }
            if *(h.errno)() != h.interrupted {
                return 2;
            }
        }
        let mut discard = false;
        (*s).length = crate::text::length(h.io);
        if (*s).length == h.io_size - 1 && *h.io.add((*s).length - 1) != b'\n' {
            if (*s).growing.is_null() {
                (*s).capacity = 2 * (h.io_size - 1);
                (*s).growing = ((*(*h.ownership).values).malloc)((*s).capacity).cast();
            }
            ptr::copy_nonoverlapping(h.io, (*s).growing, h.io_size - 1);
            let mut n = (*s).length;
            *(*s).growing.add(n) = 0;
            loop {
                *(h.errno)() = 0;
                if (h.read)((*s).growing.add(n), ((*s).capacity - n) as i32, (*s).file).is_null() {
                    if *(h.errno)() == h.interrupted {
                        continue;
                    }
                    break;
                }
                (*s).length = crate::text::length((*s).growing.add(n));
                n += (*s).length;
                if *(*s).growing.add(n - 1) == b'\n' {
                    break;
                }
                if (*s).capacity == h.max_line {
                    discard = true;
                    break;
                }
                (*s).capacity = (2 * (*s).capacity).min(h.max_line);
                (*s).growing =
                    ((*h.ownership).reallocate)((*s).growing.cast(), (*s).capacity).cast();
            }
            if discard {
                loop {
                    *(h.errno)() = 0;
                    if (h.read)(h.io, h.io_size as i32, (*s).file).is_null() {
                        if *(h.errno)() == h.interrupted {
                            continue;
                        }
                        break;
                    }
                    if crate::text::length(h.io) < h.io_size - 1
                        || *h.io.add(h.io_size - 2) == b'\n'
                    {
                        break;
                    }
                }
            }
            (*s).line = (*s).growing;
            (*s).length = n;
        } else {
            (*s).line = h.io;
        }
        if (*s).conversion.kind != 0
            && crate::text::reovim_text_nonascii((*s).line, usize::MAX, true)
        {
            let p = crate::value::mbyte::reovim_string_convert_ext(
                &raw const (*s).conversion,
                (*s).line,
                &raw mut (*s).length,
                ptr::null_mut(),
                h.mbyte,
            );
            if !p.is_null() {
                if (*s).length < h.io_size {
                    crate::text::reovim_text_strlcpy((*s).line, p, (*s).length + 1);
                    ((*(*h.ownership).values).free)(p.cast());
                } else {
                    ((*(*h.ownership).values).free)((*s).growing.cast());
                    (*s).line = p;
                    (*s).growing = p;
                    (*s).capacity = (*s).length.min(h.max_line);
                }
            }
        }
        1
    }
}
unsafe fn next(s: *mut State, h: &InputHost) -> i32 {
    unsafe {
        let status = if !(*s).file.is_null() {
            file(s, h)
        } else if !(*s).value.is_null() {
            match (*(*s).value).kind {
                2 => string(s, h),
                4 => list(s, h),
                _ => 0,
            }
        } else {
            buffer(s, h)
        };
        if status != 1 {
            return status;
        }
        if (*s).length > 0 && *(*s).line.add((*s).length - 1) == b'\n' {
            *(*s).line.add((*s).length - 1) = 0;
            if h.crnl && (*s).length > 1 && *(*s).line.add((*s).length - 2) == b'\r' {
                *(*s).line.add((*s).length - 2) = 0;
            }
        }
        crate::text_unicode::reovim_text_remove_bom((*s).line);
        1
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn setup(
    s: *mut State,
    enc: *mut u8,
    path: *const u8,
    v: *mut Value,
    b: *mut c_void,
    first: i32,
    last: i32,
    h: &InputHost,
) -> i32 {
    unsafe {
        (*s).conversion.kind = 0;
        if !enc.is_null() && *enc != 0 {
            crate::value::mbyte::reovim_convert_setup_ext(
                &raw mut (*s).conversion,
                enc,
                true,
                *(*h.mbyte).internal_encoding,
                true,
                h.mbyte,
            );
        }
        if !path.is_null() {
            (*s).file = if *path == b'-' && *path.add(1) == 0 {
                (h.fdopen)((h.stdin_fd)(), c"r".as_ptr().cast())
            } else {
                (h.open)(path, c"r".as_ptr().cast())
            };
            if (*s).file.is_null() {
                (h.open_error)(path);
                return 0;
            }
        }
        if !v.is_null() {
            if (*v).kind == 2 {
                (*s).string = (*v).data.string;
            } else if (*v).kind == 4 {
                let l = (*v).data.list;
                (*s).item = if l.is_null() {
                    ptr::null_mut()
                } else {
                    (*l).first
                };
            }
            (*s).value = v;
        }
        (*s).buffer = b;
        (*s).number = first;
        (*s).last = last;
        1
    }
}
unsafe fn cleanup(s: *mut State, h: &InputHost) {
    unsafe {
        if !(*s).file.is_null() {
            (h.close)((*s).file);
        }
        ((*(*h.ownership).values).free)((*s).growing.cast());
        if (*s).conversion.kind != 0 {
            crate::value::mbyte::reovim_convert_setup_ext(
                &raw mut (*s).conversion,
                ptr::null_mut(),
                true,
                ptr::null_mut(),
                true,
                h.mbyte,
            );
        }
    }
}
macro_rules! export{($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Arguments and borrowed host obey the corresponding Native input-state contract.
 #[unsafe(no_mangle)]#[allow(clippy::too_many_arguments)]
 pub unsafe extern "C" fn $symbol($($arg:$ty,)*host:*const InputHost)->$ret{unsafe{$kernel($($arg,)*&*host)}}
};}
export!(reovim_qf_input_grow,grow,(s:*mut State,n:usize)->*mut u8);
export!(reovim_qf_input_string,string,(s:*mut State)->i32);
export!(reovim_qf_input_list,list,(s:*mut State)->i32);
export!(reovim_qf_input_buffer,buffer,(s:*mut State)->i32);
export!(reovim_qf_input_file,file,(s:*mut State)->i32);
export!(reovim_qf_input_next,next,(s:*mut State)->i32);
export!(reovim_qf_input_setup,setup,(s:*mut State,enc:*mut u8,path:*const u8,v:*mut Value,b:*mut c_void,first:i32,last:i32)->i32);
export!(reovim_qf_input_cleanup,cleanup,(s:*mut State)->());
/// # Safety
/// Output capacity is at least the returned count when writing is requested.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_qf_input_layout(out: *mut usize, capacity: usize) -> usize {
    let v = [
        core::mem::size_of::<State>(),
        core::mem::align_of::<State>(),
        core::mem::offset_of!(State, line),
        core::mem::offset_of!(State, length),
        core::mem::offset_of!(State, growing),
        core::mem::offset_of!(State, capacity),
        core::mem::offset_of!(State, file),
        core::mem::offset_of!(State, value),
        core::mem::offset_of!(State, string),
        core::mem::offset_of!(State, list),
        core::mem::offset_of!(State, item),
        core::mem::offset_of!(State, buffer),
        core::mem::offset_of!(State, number),
        core::mem::offset_of!(State, last),
        core::mem::offset_of!(State, conversion),
        core::mem::size_of::<InputHost>(),
        core::mem::align_of::<InputHost>(),
        core::mem::offset_of!(InputHost, ownership),
        core::mem::offset_of!(InputHost, mbyte),
        core::mem::offset_of!(InputHost, memline),
        core::mem::offset_of!(InputHost, io),
        core::mem::offset_of!(InputHost, io_size),
        core::mem::offset_of!(InputHost, max_line),
        core::mem::offset_of!(InputHost, crnl),
        core::mem::offset_of!(InputHost, errno),
        core::mem::offset_of!(InputHost, interrupted),
        core::mem::offset_of!(InputHost, read),
        core::mem::offset_of!(InputHost, close),
        core::mem::offset_of!(InputHost, open),
        core::mem::offset_of!(InputHost, stdin_fd),
        core::mem::offset_of!(InputHost, fdopen),
        core::mem::offset_of!(InputHost, open_error),
    ];
    if capacity >= v.len() {
        unsafe {
            ptr::copy_nonoverlapping(v.as_ptr(), out, v.len());
        }
    }
    v.len()
}
