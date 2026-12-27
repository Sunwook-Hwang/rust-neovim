//! Physical and continued Vimscript lines from a FILE or a buffer/string source cookie.
use super::{
    engine::Cookie,
    lines::{LineContinuation, classify_continued_line, reovim_concat_continued_line},
};
use crate::value::execution_stack;
use crate::{
    allocation::reovim_xcalloc as xcalloc,
    garray::{GArray, ga_append, ga_concat, ga_free, ga_grow},
    value::mbyte::reovim_string_convert_ext,
};
use core::{ffi::CStr, marker::PhantomData, ptr};
use reovim_base::line_source::{
    BodyKind, BodyState, LineSource, RunningBody, SourceCookie, SourceKind, SourceLine,
};

use reovim_expr::value::expression::evaluator::debugger::retired::{
    dbg_find_breakpoint, entry_dbg_breakpoint as dbg_breakpoint,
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
    if let Some(line) = set {
        execution_stack::set_line(line);
    }
    execution_stack::line()
}

fn reovim_get_one_sourceline(cookie: &mut Cookie) -> *mut u8 {
    // SAFETY: `cookie` is a valid `Cookie` on the main thread.
    unsafe {
        cookie.state.line.update(|line| line + 1);
        if cookie.from_memory && cookie.buffer_line >= cookie.lines.len {
            return ptr::null_mut();
        }
        // The room that the first `ga_grow` of an empty array makes.
        let mut arr = GArray {
            maxlen: 250,
            data: xcalloc(1, 250).cast(),
            ..byte_array(250)
        };
        let mut have_read = false;
        loop {
            ga_grow(&mut arr, 120);
            let len = if cookie.from_memory {
                if cookie.buffer_line >= cookie.lines.len {
                    break;
                }
                let lines = core::slice::from_raw_parts(
                    cookie.lines.data.cast::<*mut u8>(),
                    cookie.lines.len as usize,
                );
                let line = lines[cookie.buffer_line as usize];
                ga_concat(&mut arr, line);
                cookie.buffer_line += 1;
                ga_append(&mut arr, 0);
                arr.len
            } else {
                let Some(file) = cookie.file.as_mut() else {
                    break;
                };
                let capacity = (arr.maxlen - arr.len) as usize;
                let dest =
                    core::slice::from_raw_parts_mut(arr.data.add(arr.len as usize), capacity);
                let Some(n) = super::script_bytes::script_read_line(file, dest) else {
                    break;
                };
                arr.len + n as i32
            };
            let bytes = core::slice::from_raw_parts_mut(arr.data, len as usize);
            #[cfg(windows)]
            if bytes.ends_with(&[26])
                && (len == 1 || bytes[len as usize - 2] == b'\n')
                && cookie.fileformat == 1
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
                #[cfg(windows)]
                {
                    let dos = bytes.ends_with(b"\r\n");
                    if cookie.fileformat == -1 {
                        cookie.fileformat = i32::from(dos);
                    }
                    if cookie.fileformat == 1 {
                        if dos {
                            len -= 1;
                            arr.len = len;
                            bytes[len as usize - 1] = b'\n';
                        } else {
                            cookie.format_error = true;
                            cookie.fileformat = 0;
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
                    cookie.state.line.update(|line| line + 1);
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

/// The lines of a script. The commands that run between them reach its cookie too, so a borrow of it
/// ends with the line that it reads.
pub(super) struct ScriptSource<'a> {
    state: &'a BodyState,
    cookie: SourceCookie,
    owner: PhantomData<&'a mut Cookie>,
}
impl<'a> ScriptSource<'a> {
    pub(super) fn new(cookie: &'a mut Cookie) -> Self {
        let cookie = ptr::from_mut(cookie);
        // SAFETY: The cookie is lent to this source, and its state is all cells.
        unsafe {
            Self {
                state: &(*cookie).state,
                cookie: SourceCookie::new(SourceKind::Script, cookie.cast()),
                owner: PhantomData,
            }
        }
    }
}
impl LineSource for ScriptSource<'_> {
    fn next_line(&self, _: i32, _: i32, join: bool) -> Option<SourceLine> {
        // SAFETY: The cookie is lent to this source, and no command holds it while a line is read; the
        // line is an allocation of its own.
        unsafe { SourceLine::from_raw(read_script_line(&mut *self.cookie.as_ptr().cast(), join)) }
    }
    fn kind(&self) -> SourceKind {
        SourceKind::Script
    }
    fn body(&self) -> Option<RunningBody<'_>> {
        Some(RunningBody {
            kind: BodyKind::Script,
            state: self.state,
        })
    }
    fn line_number(&self) -> Option<i32> {
        Some(self.state.line.get())
    }
    fn cookie(&self) -> SourceCookie {
        self.cookie
    }
}

fn read_script_line(cookie: &mut Cookie, concat: bool) -> *mut u8 {
    // SAFETY: Main thread; the lines of the cookie are allocations of its own.
    unsafe {
        let from_buffer = cookie.from_memory;
        if cookie.state.is_outdated() && !from_buffer {
            cookie.state.set_breakpoint(dbg_find_breakpoint(
                true,
                CStr::from_ptr(cookie.filename.cast()),
                source_line(None),
            ));
        }
        if reovim_base::editor_globals::do_profiling() == 1 {
            crate::upcalls_features::reovim_upcall_feat_prof_script_line_end();
        }
        source_line(Some(cookie.state.line.get() + 1));
        let mut line = if cookie.state.finished.get() || (!from_buffer && cookie.file.is_none()) {
            ptr::null_mut()
        } else if cookie.next.is_null() {
            reovim_get_one_sourceline(cookie)
        } else {
            cookie.state.line.update(|line| line + 1);
            core::mem::replace(&mut cookie.next, ptr::null_mut())
        };
        if !line.is_null() && reovim_base::editor_globals::do_profiling() == 1 {
            crate::upcalls_features::reovim_upcall_feat_prof_script_line_start();
        }
        if !line.is_null() && concat && !super::retired::cpo_has_c() {
            cookie.state.line.update(|line| line - 1);
            cookie.next = reovim_get_one_sourceline(cookie);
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
                    cookie.next = reovim_get_one_sourceline(cookie);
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
        if !from_buffer && cookie.state.stops_at(|| source_line(None)) {
            let name = CStr::from_ptr(cookie.filename.cast());
            let lnum = source_line(None);
            dbg_breakpoint(name, lnum);
            cookie
                .state
                .set_breakpoint(dbg_find_breakpoint(true, name, lnum));
        }
        line
    }
}
