//! Input state owns only its growing line buffer and conversion descriptor.
use super::retired;
use crate::{
    storage::memline,
    value::{List, ListItem, Value, mbyte::Conversion},
};
use core::{ffi::c_void, ptr};
const MAX_LINE: usize = 4096;
const EINTR: i32 = 4;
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
unsafe fn grow(s: *mut State, n: usize) -> *mut u8 {
    unsafe {
        (*s).length = if n > MAX_LINE { MAX_LINE - 1 } else { n };
        if (*s).growing.is_null() {
            (*s).growing = (retired::reovim_value_host.malloc)((*s).length + 1).cast();
            (*s).capacity = (*s).length;
        } else if (*s).length > (*s).capacity {
            (*s).growing = crate::allocation::xrealloc((*s).growing.cast(), (*s).length + 1).cast();
            (*s).capacity = (*s).length;
        }
        (*s).growing
    }
}
unsafe fn select(s: *mut State, n: usize) {
    unsafe {
        if n > retired::IOSIZE - 2 {
            (*s).line = grow(s, n);
        } else {
            (*s).line = &raw mut retired::IObuff;
            (*s).length = n;
        }
    }
}
unsafe fn string(s: *mut State) -> i32 {
    unsafe {
        let p = (*s).string;
        if *p == 0 {
            return 2;
        }
        let end = crate::text::reovim_text_find_nul(p, b'\n' as _);
        let n = end.offset_from(p) as usize + usize::from(*end != 0);
        select(s, n);
        ptr::copy_nonoverlapping(p, (*s).line, (*s).length);
        *(*s).line.add((*s).length) = 0;
        (*s).string = p.add(n);
        1
    }
}
unsafe fn list(s: *mut State) -> i32 {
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
            strnlen(
                text.cast(),
                MAX_LINE.max(retired::IOSIZE - 2).saturating_add(1),
            ),
        );
        ptr::copy_nonoverlapping(text, (*s).line, (*s).length);
        *(*s).line.add((*s).length) = 0;
        (*s).item = (*p).next;
        1
    }
}
unsafe fn buffer(s: *mut State) -> i32 {
    unsafe {
        if (*s).number > (*s).last {
            return 2;
        }
        let ml = &raw const retired::reovim_memline_host;
        let p = memline::reovim_ml_get_buf((*s).buffer, (*s).number, ml);
        let n = memline::reovim_ml_get_length((*s).buffer, (*s).number, ml) as usize;
        (*s).number = (*s).number.wrapping_add(1);
        select(s, n);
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
unsafe fn file(s: *mut State) -> i32 {
    unsafe {
        let io = &raw mut retired::IObuff;
        loop {
            *retired::reovim_qf_input_errno() = 0;
            if !retired::fgets(io, retired::IOSIZE as i32, (*s).file).is_null() {
                break;
            }
            if *retired::reovim_qf_input_errno() != EINTR {
                return 2;
            }
        }
        let mut discard = false;
        (*s).length = crate::text::length(io);
        if (*s).length == retired::IOSIZE - 1 && *io.add((*s).length - 1) != b'\n' {
            if (*s).growing.is_null() {
                (*s).capacity = 2 * (retired::IOSIZE - 1);
                (*s).growing = (retired::reovim_value_host.malloc)((*s).capacity).cast();
            }
            ptr::copy_nonoverlapping(io, (*s).growing, retired::IOSIZE - 1);
            let mut n = (*s).length;
            *(*s).growing.add(n) = 0;
            loop {
                *retired::reovim_qf_input_errno() = 0;
                if retired::fgets((*s).growing.add(n), ((*s).capacity - n) as i32, (*s).file)
                    .is_null()
                {
                    if *retired::reovim_qf_input_errno() == EINTR {
                        continue;
                    }
                    break;
                }
                (*s).length = crate::text::length((*s).growing.add(n));
                n += (*s).length;
                if *(*s).growing.add(n - 1) == b'\n' {
                    break;
                }
                if (*s).capacity == MAX_LINE {
                    discard = true;
                    break;
                }
                (*s).capacity = (2 * (*s).capacity).min(MAX_LINE);
                (*s).growing =
                    crate::allocation::xrealloc((*s).growing.cast(), (*s).capacity).cast();
            }
            if discard {
                loop {
                    *retired::reovim_qf_input_errno() = 0;
                    if retired::fgets(io, retired::IOSIZE as i32, (*s).file).is_null() {
                        if *retired::reovim_qf_input_errno() == EINTR {
                            continue;
                        }
                        break;
                    }
                    if crate::text::length(io) < retired::IOSIZE - 1
                        || *io.add(retired::IOSIZE - 2) == b'\n'
                    {
                        break;
                    }
                }
            }
            (*s).line = (*s).growing;
            (*s).length = n;
        } else {
            (*s).line = io;
        }
        if (*s).conversion.kind != 0
            && crate::text::reovim_text_nonascii((*s).line, usize::MAX, true)
        {
            let p = crate::value::mbyte::reovim_string_convert_ext(
                &raw const (*s).conversion,
                (*s).line,
                &raw mut (*s).length,
                ptr::null_mut(),
                &raw const retired::reovim_mbyte_host,
            );
            if !p.is_null() {
                if (*s).length < retired::IOSIZE {
                    crate::text::reovim_text_strlcpy((*s).line, p, (*s).length + 1);
                    (retired::reovim_value_host.free)(p.cast());
                } else {
                    (retired::reovim_value_host.free)((*s).growing.cast());
                    (*s).line = p;
                    (*s).growing = p;
                    (*s).capacity = (*s).length.min(MAX_LINE);
                }
            }
        }
        1
    }
}
unsafe fn next(s: *mut State) -> i32 {
    unsafe {
        let status = if !(*s).file.is_null() {
            file(s)
        } else if !(*s).value.is_null() {
            match (*(*s).value).kind {
                2 => string(s),
                4 => list(s),
                _ => 0,
            }
        } else {
            buffer(s)
        };
        if status != 1 {
            return status;
        }
        if (*s).length > 0 && *(*s).line.add((*s).length - 1) == b'\n' {
            *(*s).line.add((*s).length - 1) = 0;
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
) -> i32 {
    unsafe {
        (*s).conversion.kind = 0;
        if !enc.is_null() && *enc != 0 {
            crate::value::mbyte::reovim_convert_setup_ext(
                &raw mut (*s).conversion,
                enc,
                true,
                *retired::reovim_mbyte_host.internal_encoding,
                true,
                &raw const retired::reovim_mbyte_host,
            );
        }
        if !path.is_null() {
            (*s).file = if *path == b'-' && *path.add(1) == 0 {
                retired::fdopen(retired::os_open_stdin_fd(), c"r".as_ptr().cast())
            } else {
                crate::filesystem::reovim_os_fopen(path, c"r".as_ptr().cast())
            };
            if (*s).file.is_null() {
                crate::message::semsg_fmt(
                    c"E40: Can't open errorfile %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(path)],
                );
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
unsafe fn cleanup(s: *mut State) {
    unsafe {
        if !(*s).file.is_null() {
            retired::fclose((*s).file);
        }
        (retired::reovim_value_host.free)((*s).growing.cast());
        if (*s).conversion.kind != 0 {
            crate::value::mbyte::reovim_convert_setup_ext(
                &raw mut (*s).conversion,
                ptr::null_mut(),
                true,
                ptr::null_mut(),
                true,
                &raw const retired::reovim_mbyte_host,
            );
        }
    }
}
macro_rules! export{($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Arguments obey the corresponding Native input-state contract.
 #[allow(clippy::too_many_arguments)]
 pub unsafe extern "C" fn $symbol($($arg:$ty),*)->$ret{unsafe{$kernel($($arg),*)}}
};}
export!(reovim_qf_input_grow,grow,(s:*mut State,n:usize)->*mut u8);
export!(reovim_qf_input_string,string,(s:*mut State)->i32);
export!(reovim_qf_input_list,list,(s:*mut State)->i32);
export!(reovim_qf_input_buffer,buffer,(s:*mut State)->i32);
export!(reovim_qf_input_file,file,(s:*mut State)->i32);
export!(reovim_qf_input_next,next,(s:*mut State)->i32);
export!(reovim_qf_input_setup,setup,(s:*mut State,enc:*mut u8,path:*const u8,v:*mut Value,b:*mut c_void,first:i32,last:i32)->i32);
export!(reovim_qf_input_cleanup,cleanup,(s:*mut State)->());
