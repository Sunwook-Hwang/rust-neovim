//! Run editor diffs against in-memory inputs, a diff expression or temporary files.
use super::{DiffTabs, engine, hunk, patch, windows};
use crate::{
    allocation::xstrdup,
    command::substitution::append_redir,
    environment::{reovim_os_env_exists as os_env_exists, reovim_os_unsetenv as os_unsetenv},
    fileio::vim_fgets,
    filesystem::{operations::reovim_os_remove as os_remove, reovim_os_fopen as os_fopen},
    garray::GArray,
    linematch::File,
    options::{field, load, strings::reovim_free_string_option},
    os_shell::reovim_call_shell as call_shell,
    value::{
        expression::evaluator::vars::reovim_vars_diff,
        window::{control::frames_locked, reovim_buf_write},
    },
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

#[repr(C)]
pub(super) struct Input {
    pub filename: *mut u8,
    pub memory: File,
}
#[repr(C)]
pub(super) struct Output {
    pub filename: *mut u8,
    pub hunks: GArray,
}
#[repr(C)]
pub(super) struct Io {
    pub original: Input,
    pub new: Input,
    pub output: Output,
    pub internal: i32,
}

#[repr(C)]
pub(super) struct Files {
    pub tabs: *const DiffTabs,
    format: usize,
    mem_flags: usize,
    modifiers: *mut i32,
    pub(super) expr: *const *const u8,
    redirect: *const *const u8,
    ascii_diff: *mut i32,
    pub(super) algorithm: *const i32,
    pub error: unsafe extern "C" fn(i32),
}

unsafe extern "C" {
    fn fwrite(data: *const c_void, size: usize, n: usize, file: *mut c_void) -> usize;
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_diff_write(
    buf: *mut c_void,
    input: *mut Input,
    start: i32,
    mut end: i32,
    h: &Files,
) -> i32 {
    unsafe {
        let tabs = &*h.tabs;
        if (*input).filename.is_null() {
            return i32::from(engine::reovim_diff_write_buffer(
                buf,
                &raw mut (*input).memory,
                start,
                end,
                *tabs.flags & 4 != 0,
            ));
        }
        let w = tabs.windows();
        if frames_locked(w) {
            return 0;
        }
        if end < 0 {
            end = load(buf, w.buf_lines);
        }
        let flags = field::<i32>(buf, h.mem_flags);
        let format = field::<*mut u8>(buf, h.format);
        let saved_flags = *flags;
        let saved_format = *format;
        *format = xstrdup(c"unix".as_ptr().cast());
        // The pinned editor stores this snapshot in a C bool.
        let had_modifiers = *h.modifiers != 0;
        *h.modifiers |= 0x0800;
        if end < start {
            end = start;
            *flags |= 1;
        }
        let result = reovim_buf_write(
            buf,
            (*input).filename,
            ptr::null_mut(),
            start,
            end,
            ptr::null_mut(),
            false,
            false,
            false,
            true,
            w,
        );
        *h.modifiers = i32::from(had_modifiers);
        reovim_free_string_option(*format, windows::option_string_host());
        *format = saved_format;
        *flags = (*flags & !1) | (saved_flags & 1);
        result
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_diff_file(io: *mut Io, h: &Files) -> i32 {
    unsafe {
        let (a, b, out) = (
            (*io).original.filename,
            (*io).new.filename,
            (*io).output.filename,
        );
        if **h.expr != 0 {
            reovim_vars_diff(a, b, out, patch::var_runtime_host());
            return 1;
        }
        let flags = *(*h.tabs).flags;
        if (*io).internal != 0 {
            let ok = engine::reovim_diff_file_internal(
                &raw mut (*io).original.memory,
                &raw mut (*io).new.memory,
                &raw mut (*io).output.hunks,
                *h.algorithm,
                flags,
            );
            if !ok {
                (h.error)(0);
            }
            return i32::from(ok);
        }
        let path = |p: *const u8| CStr::from_ptr(p.cast()).to_bytes();
        let capacity =
            path(a).len() + path(b).len() + path(out).len() + path(*h.redirect).len() + 27;
        let mut cmd = Vec::with_capacity(capacity);
        if os_env_exists(c"DIFF_OPTIONS".as_ptr().cast(), true) {
            os_unsetenv(c"DIFF_OPTIONS".as_ptr().cast());
        }
        cmd.extend_from_slice(b"diff ");
        if *h.ascii_diff != 0 {
            cmd.extend_from_slice(b"-a ");
        }
        for (mask, arg) in [
            (8, b"-b "),
            (16, b"-w "),
            (32, b"-Z "),
            (2, b"-B "),
            (4, b"-i "),
        ] {
            if flags & mask != 0 {
                cmd.extend_from_slice(arg);
            }
        }
        cmd.extend_from_slice(path(a));
        cmd.push(b' ');
        cmd.extend_from_slice(path(b));
        cmd.resize(capacity, 0);
        append_redir(cmd.as_mut_ptr(), capacity, *h.redirect, out);
        crate::autocmd::block_autocmds();
        call_shell(cmd.as_mut_ptr(), 13, ptr::null_mut());
        crate::autocmd::unblock_autocmds();
        1
    }
}

unsafe fn sample(file: *mut c_void, line: &[u8; 6]) -> bool {
    unsafe {
        let ok = fwrite(line.as_ptr().cast(), line.len(), 1, file) == 1;
        hunk::fclose(file);
        ok
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_check_external_diff(io: *mut Io, h: &Files) -> i32 {
    unsafe {
        let mut io_error = false;
        loop {
            let (a, b, out) = (
                (*io).original.filename,
                (*io).new.filename,
                (*io).output.filename,
            );
            let mut ok = false;
            let first = os_fopen(a, c"w".as_ptr().cast());
            if first.is_null() {
                io_error = true;
            } else {
                io_error |= !sample(first, b"line1\n");
                let second = os_fopen(b, c"w".as_ptr().cast());
                if second.is_null() {
                    io_error = true;
                } else {
                    io_error |= !sample(second, b"line2\n");
                    let output = if reovim_diff_file(io, h) != 0 {
                        os_fopen(out, c"r".as_ptr().cast())
                    } else {
                        ptr::null_mut()
                    };
                    if output.is_null() {
                        io_error = true;
                    } else {
                        let mut line = [0u8; 50];
                        while !vim_fgets(line.as_mut_ptr(), 50, output) {
                            ok |= line.starts_with(b"1c1") || line.starts_with(b"@@ -1 +1 @@");
                        }
                        hunk::fclose(output);
                    }
                    os_remove(out);
                    os_remove(b);
                }
                os_remove(a);
            }
            if **h.expr == 0 && *h.ascii_diff == -1 {
                *h.ascii_diff = i32::from(ok);
                if !ok {
                    continue;
                }
            }
            if !ok {
                if io_error {
                    (h.error)(1);
                }
                (h.error)(2);
                *h.ascii_diff = -1;
            }
            return i32::from(ok);
        }
    }
}
