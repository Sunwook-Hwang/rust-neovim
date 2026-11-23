//! Run editor diffs against in-memory inputs, a diff expression or temporary files.
use super::{DiffTabs, engine, hunk, reovim_allocation_host};
use crate::{
    allocation::reovim_xstrdup,
    garray::GArray,
    linematch::File,
    options::{field, load},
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
    fn frames_locked() -> bool;
    fn buf_write(
        buf: *mut c_void,
        name: *mut u8,
        shortname: *mut u8,
        start: i32,
        end: i32,
        cmd: *mut c_void,
        append: bool,
        force: bool,
        reset: bool,
        filtering: bool,
    ) -> i32;
    fn free_string_option(value: *mut u8);
    fn eval_diff(a: *const u8, b: *const u8, c: *const u8);
    fn append_redir(buf: *mut u8, size: usize, option: *const u8, name: *const u8);
    fn os_env_exists(name: *const u8, nonempty: bool) -> bool;
    fn os_unsetenv(name: *const u8) -> i32;
    fn block_autocmds();
    fn unblock_autocmds();
    fn call_shell(cmd: *mut u8, options: i32, extra: *mut u8) -> i32;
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
        if frames_locked() {
            return 0;
        }
        if end < 0 {
            end = load(buf, tabs.windows().buf_lines);
        }
        let flags = field::<i32>(buf, h.mem_flags);
        let format = field::<*mut u8>(buf, h.format);
        let saved_flags = *flags;
        let saved_format = *format;
        *format = reovim_xstrdup(c"unix".as_ptr().cast(), &raw const reovim_allocation_host);
        // The pinned editor stores this snapshot in a C bool.
        let had_modifiers = *h.modifiers != 0;
        *h.modifiers |= 0x0800;
        if end < start {
            end = start;
            *flags |= 1;
        }
        let result = buf_write(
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
        );
        *h.modifiers = i32::from(had_modifiers);
        free_string_option(*format);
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
            eval_diff(a, b, out);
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
        block_autocmds();
        call_shell(cmd.as_mut_ptr(), 13, ptr::null_mut());
        unblock_autocmds();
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
            let first = hunk::os_fopen(a, c"w".as_ptr().cast());
            if first.is_null() {
                io_error = true;
            } else {
                io_error |= !sample(first, b"line1\n");
                let second = hunk::os_fopen(b, c"w".as_ptr().cast());
                if second.is_null() {
                    io_error = true;
                } else {
                    io_error |= !sample(second, b"line2\n");
                    let output = if reovim_diff_file(io, h) != 0 {
                        hunk::os_fopen(out, c"r".as_ptr().cast())
                    } else {
                        ptr::null_mut()
                    };
                    if output.is_null() {
                        io_error = true;
                    } else {
                        let mut line = [0u8; 50];
                        while !hunk::vim_fgets(line.as_mut_ptr(), 50, output) {
                            ok |= line.starts_with(b"1c1") || line.starts_with(b"@@ -1 +1 @@");
                        }
                        hunk::fclose(output);
                    }
                    hunk::os_remove(out);
                    hunk::os_remove(b);
                }
                hunk::os_remove(a);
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
