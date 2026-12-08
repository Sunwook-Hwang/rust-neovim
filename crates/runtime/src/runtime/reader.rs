//! Physical and continued Vimscript lines from a FILE or a buffer/string source cookie.
use super::{
    StackEntry, exestack,
    lines::{LineContinuation, classify_continued_line, reovim_concat_continued_line},
};
use crate::{
    garray::{GArray, ga_append, ga_concat, ga_free, ga_grow},
    options::{field, load},
    value::mbyte::reovim_string_convert_ext,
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
    pub(super) read: unsafe fn(*mut c_void, *mut u8, i32) -> i32,
}

use reovim_expr::value::expression::evaluator::debugger::retired::{
    entry_dbg_breakpoint as dbg_breakpoint, entry_dbg_find_breakpoint as dbg_find_breakpoint,
};

fn byte_array(growsize: i32) -> GArray {
    GArray {
        len: 0,
        maxlen: 0,
        itemsize: 1,
        growsize,
        data: ptr::null_mut(),
    }
}

fn source_line(set: Option<i32>) -> i32 {
    // SAFETY: Main-thread access to the top `StackEntry` in global `exestack`.
    unsafe {
        let entry = (*exestack.get())
            .data
            .cast::<StackEntry>()
            .add((*exestack.get()).len as usize - 1);
        if let Some(line) = set {
            (*entry).line = line;
        }
        (*entry).line
    }
}

fn reovim_get_one_sourceline(cookie: &mut super::engine::Cookie, reader: &Reader) -> *mut u8 {
    let cookie_raw = ptr::from_mut(cookie).cast::<c_void>();
    // SAFETY: `cookie` is a valid `Cookie` with `CookieLayout` matching `reader`, on the main thread.
    unsafe {
        let mut arr = byte_array(250);
        let mut have_read = false;
        cookie.line += 1;
        loop {
            ga_grow(&mut arr, 120);
            let mut len = if cookie.from_memory {
                if cookie.buffer_line >= cookie.lines.len {
                    break;
                }
                let line = *cookie
                    .lines
                    .data
                    .cast::<*mut u8>()
                    .add(cookie.buffer_line as usize);
                ga_concat(&mut arr, line);
                cookie.buffer_line += 1;
                ga_append(&mut arr, 0);
                arr.len
            } else {
                let file = cookie.file;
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
                && load::<i32>(cookie_raw, reader.format) == 1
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
                    let format = field::<i32>(cookie_raw, reader.format);
                    if *format == -1 {
                        *format = i32::from(dos);
                    }
                    if *format == 1 {
                        if dos {
                            len -= 1;
                            arr.len = len;
                            bytes[len as usize - 1] = b'\n';
                        } else {
                            *field::<bool>(cookie_raw, reader.error) = true;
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
                    cookie.line += 1;
                    continue;
                }
                bytes[len as usize - 1] = 0;
            }
            crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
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

fn continued(bytes: &[u8]) -> bool {
    !matches!(
        classify_continued_line(bytes),
        LineContinuation::NotContinued
    )
}

pub(crate) unsafe fn reovim_getsourceline(
    _c: i32,
    cookie: *mut c_void,
    _indent: i32,
    concat: bool,
) -> *mut u8 {
    // SAFETY: `cookie` points to a valid `Cookie` on the main thread.
    unsafe {
        let reader = super::retired::reader_host();
        let cookie = &mut *cookie.cast::<super::engine::Cookie>();
        let from_buffer = cookie.from_memory;
        if cookie.tick < reovim_base::editor_globals::debug_tick() && !from_buffer {
            cookie.breakpoint = dbg_find_breakpoint(true, cookie.filename, source_line(None));
            cookie.tick = reovim_base::editor_globals::debug_tick();
        }
        if reovim_base::editor_globals::do_profiling() == 1 {
            crate::upcalls_features::reovim_upcall_feat_prof_script_line_end();
        }
        source_line(Some(cookie.line + 1));
        let mut line = if cookie.finished || (!from_buffer && cookie.file.is_null()) {
            ptr::null_mut()
        } else if cookie.next.is_null() {
            reovim_get_one_sourceline(cookie, reader)
        } else {
            cookie.line += 1;
            core::mem::replace(&mut cookie.next, ptr::null_mut())
        };
        if !line.is_null() && reovim_base::editor_globals::do_profiling() == 1 {
            crate::upcalls_features::reovim_upcall_feat_prof_script_line_start();
        }
        if !line.is_null()
            && concat
            && !CStr::from_ptr(
                (*crate::startup::globals_retired::p_cpo
                    .get()
                    .cast::<*mut u8>())
                .cast(),
            )
            .to_bytes()
            .contains(&b'C')
        {
            cookie.line -= 1;
            cookie.next = reovim_get_one_sourceline(cookie, reader);
            if !cookie.next.is_null() && continued(CStr::from_ptr(cookie.next.cast()).to_bytes()) {
                let mut arr = byte_array(400);
                ga_concat(&mut arr, line);
                while !cookie.next.is_null()
                    && reovim_concat_continued_line(
                        &mut arr,
                        400,
                        CStr::from_ptr(cookie.next.cast()).to_bytes(),
                    )
                {
                    ga_free(cookie.next.cast());
                    cookie.next = reovim_get_one_sourceline(cookie, reader);
                }
                ga_append(&mut arr, 0);
                ga_free(line.cast());
                line = arr.data;
            }
        }
        if !line.is_null() && cookie.conversion.kind != 0 {
            let converted = reovim_string_convert_ext(
                &raw mut cookie.conversion,
                line,
                ptr::null_mut(),
                ptr::null_mut(),
            );
            if !converted.is_null() {
                ga_free(line.cast());
                line = converted;
            }
        }
        if !from_buffer && cookie.breakpoint != 0 && cookie.breakpoint <= source_line(None) {
            let name = cookie.filename;
            let lnum = source_line(None);
            dbg_breakpoint(name, lnum);
            cookie.breakpoint = dbg_find_breakpoint(true, name, lnum);
            cookie.tick = reovim_base::editor_globals::debug_tick();
        }
        line
    }
}
