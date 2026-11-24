//! Physical and continued Vimscript lines from a FILE or a buffer/string source cookie.
use super::{StackEntry, exestack, lines::reovim_concat_continued_line};
use crate::{
    garray::{GArray, ga_append, ga_concat, ga_free, ga_grow},
    input::os::{OsHost, reovim_line_breakcheck},
    options::{field, load},
    profile::{script_line_end, script_line_start},
    text::reovim_text_skipwhite_len,
    value::mbyte::{Conversion, reovim_string_convert_ext},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

#[repr(C)]
pub(super) struct Reader {
    pub(super) file: usize,
    pub(super) next: usize,
    pub(super) name: usize,
    pub(super) conversion: usize,
    pub(super) format: usize,
    pub(super) error: usize,
    pub(super) read: unsafe extern "C" fn(*mut c_void, *mut u8, i32) -> i32,
    pub(super) warn_separator: unsafe extern "C-unwind" fn(),
}

use crate::{
    input::os::retired::reovim_os_input_host,
    value::{
        expression::evaluator::debugger::retired::{
            entry_dbg_breakpoint as dbg_breakpoint,
            entry_dbg_find_breakpoint as dbg_find_breakpoint,
        },
        mbyte::retired::reovim_mbyte_host,
    },
};

pub(crate) unsafe fn os_input_host() -> *const OsHost {
    &raw const reovim_os_input_host
}

fn byte_array(growsize: i32) -> GArray {
    GArray {
        len: 0,
        maxlen: 0,
        itemsize: 1,
        growsize,
        data: ptr::null_mut(),
    }
}

unsafe fn source_line() -> *mut i32 {
    unsafe {
        let entry = exestack
            .data
            .cast::<StackEntry>()
            .add(exestack.len as usize - 1);
        &raw mut (*entry).line
    }
}

unsafe extern "C-unwind" fn reovim_get_one_sourceline(
    cookie: *mut c_void,
    reader: *const Reader,
) -> *mut u8 {
    unsafe {
        let layout = super::retired::cookie();
        let reader = &*reader;
        let mut arr = byte_array(250);
        let mut have_read = false;
        let number = field::<i32>(cookie, layout.line);
        *number += 1;
        loop {
            ga_grow(&mut arr, 120);
            let mut len = if load::<bool>(cookie, layout.from_buffer) {
                let index = field::<i32>(cookie, layout.buf_line);
                let lines = field::<GArray>(cookie, layout.lines);
                if *index >= (*lines).len {
                    break;
                }
                let line = *(*lines).data.cast::<*mut u8>().add(*index as usize);
                ga_concat(&mut arr, line);
                *index += 1;
                ga_append(&mut arr, 0);
                arr.len
            } else {
                let file = load(cookie, reader.file);
                let dest = arr.data.add(arr.len as usize);
                let capacity = arr.maxlen - arr.len;
                let read = loop {
                    let status = (reader.read)(file, dest, capacity);
                    if status >= 0 {
                        break status != 0;
                    }
                };
                if !read {
                    break;
                }
                arr.len + CStr::from_ptr(dest.cast()).count_bytes() as i32
            };
            let bytes = core::slice::from_raw_parts_mut(arr.data, len as usize);
            if reader.format != usize::MAX
                && bytes.ends_with(&[26])
                && (len == 1 || bytes[len as usize - 2] == b'\n')
                && load::<i32>(cookie, reader.format) == 1
            {
                bytes[len as usize - 1] = 0;
                break;
            }
            have_read = true;
            arr.len = len;
            if arr.maxlen - len == 1 && !bytes.ends_with(b"\n") {
                continue;
            }
            if bytes.ends_with(b"\n") {
                if reader.format != usize::MAX {
                    let dos = bytes.ends_with(b"\r\n");
                    let format = field::<i32>(cookie, reader.format);
                    if *format == -1 {
                        *format = i32::from(dos);
                    }
                    if *format == 1 {
                        if dos {
                            len -= 1;
                            arr.len = len;
                            bytes[len as usize - 1] = b'\n';
                        } else {
                            let warned = field::<bool>(cookie, reader.error);
                            if !*warned {
                                (reader.warn_separator)();
                            }
                            *warned = true;
                            *format = 0;
                        }
                    }
                }
                let before_newline = &bytes[..len as usize - 1];
                let controls = before_newline
                    .iter()
                    .rev()
                    .take_while(|&&c| c == 22)
                    .count();
                if controls % 2 == 1 {
                    *number += 1;
                    continue;
                }
                bytes[len as usize - 1] = 0;
            }
            reovim_line_breakcheck(&raw const reovim_os_input_host);
            break;
        }
        if have_read {
            arr.data
        } else {
            ga_free(arr.data.cast());
            ptr::null_mut()
        }
    }
}

unsafe fn continued(p: *const u8) -> bool {
    unsafe {
        let bytes = CStr::from_ptr(p.cast()).to_bytes();
        let first = reovim_text_skipwhite_len(p, bytes.len());
        let suffix = &bytes[first.offset_from(p) as usize..];
        suffix.starts_with(b"\\") || suffix.starts_with(b"\"\\ ")
    }
}

pub(crate) unsafe extern "C-unwind" fn reovim_getsourceline(
    _c: i32,
    cookie: *mut c_void,
    _indent: i32,
    concat: bool,
) -> *mut u8 {
    unsafe {
        let reader = super::retired::reader_host();
        let layout = super::retired::cookie();
        let from_buffer = load::<bool>(cookie, layout.from_buffer);
        let tick = field::<i32>(cookie, layout.tick);
        let breakpoint = field::<i32>(cookie, layout.breakpoint);
        if *tick < *(&raw mut crate::startup::globals_retired::debug_tick).cast::<i32>()
            && !from_buffer
        {
            *breakpoint = dbg_find_breakpoint(true, load(cookie, reader.name), *source_line());
            *tick = *(&raw mut crate::startup::globals_retired::debug_tick).cast::<i32>();
        }
        if *(&raw mut crate::startup::globals_retired::do_profiling).cast::<i32>() == 1 {
            script_line_end();
        }
        let number = field::<i32>(cookie, layout.line);
        *source_line() = *number + 1;
        let next = field::<*mut u8>(cookie, reader.next);
        let mut line = if load::<bool>(cookie, layout.finished)
            || (!from_buffer && load::<*mut c_void>(cookie, reader.file).is_null())
        {
            ptr::null_mut()
        } else if (*next).is_null() {
            reovim_get_one_sourceline(cookie, reader)
        } else {
            *number += 1;
            next.replace(ptr::null_mut())
        };
        if !line.is_null()
            && *(&raw mut crate::startup::globals_retired::do_profiling).cast::<i32>() == 1
        {
            script_line_start();
        }
        if !line.is_null()
            && concat
            && !CStr::from_ptr(
                (*(&raw mut crate::startup::globals_retired::p_cpo).cast::<*mut u8>()).cast(),
            )
            .to_bytes()
            .contains(&b'C')
        {
            *number -= 1;
            *next = reovim_get_one_sourceline(cookie, reader);
            if !(*next).is_null() && continued(*next) {
                let mut arr = byte_array(400);
                ga_concat(&mut arr, line);
                while !(*next).is_null()
                    && reovim_concat_continued_line(
                        &mut arr,
                        400,
                        *next,
                        CStr::from_ptr((*next).cast()).count_bytes(),
                    )
                {
                    ga_free((*next).cast());
                    *next = reovim_get_one_sourceline(cookie, reader);
                }
                ga_append(&mut arr, 0);
                ga_free(line.cast());
                line = arr.data;
            }
        }
        let conversion = field::<Conversion>(cookie, reader.conversion);
        if !line.is_null() && (*conversion).kind != 0 {
            let converted = reovim_string_convert_ext(
                conversion,
                line,
                ptr::null_mut(),
                ptr::null_mut(),
                &raw const reovim_mbyte_host,
            );
            if !converted.is_null() {
                ga_free(line.cast());
                line = converted;
            }
        }
        if !from_buffer && *breakpoint != 0 && *breakpoint <= *source_line() {
            let name = load(cookie, reader.name);
            dbg_breakpoint(name, *source_line());
            *breakpoint = dbg_find_breakpoint(true, name, *source_line());
            *tick = *(&raw mut crate::startup::globals_retired::debug_tick).cast::<i32>();
        }
        line
    }
}
