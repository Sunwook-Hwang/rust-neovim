//! Run editor diffs against in-memory inputs, a diff expression or temporary files.
use super::{engine, hunk};
use crate::{
    allocation::xstrdup,
    environment::{reovim_os_env_exists as os_env_exists, reovim_os_unsetenv as os_unsetenv},
    fileio::vim_fgets,
    filesystem::{operations::os_remove, reovim_os_fopen as os_fopen},
    linematch::File,
    options::{field, strings::reovim_free_string_option},
    os_shell::reovim_call_shell as call_shell,
    upcalls_l4_eval::reovim_upcall_l4e_append_redir as append_redir,
    value::window::{WriteName, control::frames_locked, reovim_buf_write},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::buffer_store::BufferNumber;
use reovim_base::diff_external::{
    build_diff_command_buf, is_external_diff_header, normalize_write_end,
};
use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut};

#[repr(C)]
pub(super) struct Input {
    pub filename: *mut u8,
    pub memory: File,
}
pub(super) struct Output {
    pub filename: *mut u8,
    pub hunks: Vec<super::hunk::Hunk>,
}
pub(super) struct Io {
    pub original: Input,
    pub new: Input,
    pub output: Output,
    pub internal: i32,
}

impl Io {
    pub(super) fn new(internal: i32) -> Self {
        Self {
            original: Input {
                filename: ptr::null_mut(),
                memory: File {
                    data: ptr::null_mut(),
                    size: 0,
                },
            },
            new: Input {
                filename: ptr::null_mut(),
                memory: File {
                    data: ptr::null_mut(),
                    size: 0,
                },
            },
            output: Output {
                filename: ptr::null_mut(),
                hunks: Vec::new(),
            },
            internal,
        }
    }
}

pub(super) struct Files {
    pub(super) format: usize,
    pub(super) mem_flags: usize,
    pub(super) modifiers: *mut i32,
    pub(super) expr: *const *const u8,
    pub(super) redirect: *const *const u8,
    pub error: fn(i32),
}

use crate::ffi::libc_ext::fwrite;

pub(super) fn reovim_diff_write(
    buf: *mut c_void,
    input: &mut Input,
    start: i32,
    mut end: i32,
    h: &Files,
) -> bool {
    // SAFETY: Caller provides a live buffer `buf`, valid `Input`, and initialized `Files` table.
    unsafe {
        if input.filename.is_null() {
            return engine::reovim_diff_write_buffer(
                buf,
                &raw mut input.memory,
                start,
                end,
                reovim_base::diff_state::diff_flags() & 4 != 0,
            );
        }
        if frames_locked() {
            return false;
        }
        if end < 0 {
            end = LiveBuffer::from_raw(buf).map_or(0, LiveBuffer::line_count);
        }
        let number = BufferNumber::of_opt(LiveBuffer::from_raw(buf));
        let flags = field::<i32>(buf, h.mem_flags);
        let format = field::<*mut u8>(buf, h.format);
        let saved_flags = *flags;
        let saved_format = *format;
        *format = xstrdup(c"unix".as_ptr().cast());
        // The pinned editor stores this snapshot in a C bool.
        let had_modifiers = *h.modifiers != 0;
        *h.modifiers |= 0x0800;
        let (write_end, set_empty) = normalize_write_end(start, end);
        if set_empty {
            *flags |= 1;
        }
        let result = LiveBufferMut::from_raw(buf).map_or(0, |buf| {
            reovim_buf_write(
                buf,
                WriteName::File(CStr::from_ptr(input.filename.cast())),
                None,
                start,
                write_end,
                None,
                false,
                false,
                false,
                true,
            )
        });
        *h.modifiers = i32::from(had_modifiers);
        if !number.is_live() {
            // The FilterWrite autocommands have wiped it out.
            reovim_free_string_option(saved_format);
            return false;
        }
        reovim_free_string_option(*format);
        *format = saved_format;
        *flags = (*flags & !1) | (saved_flags & 1);
        result != 0
    }
}

pub(super) fn reovim_diff_file(io: &mut Io, h: &Files) -> bool {
    // SAFETY: Caller provides valid `Io` with NUL-terminated filenames and initialized `Files`.
    unsafe {
        let (a, b, out) = (io.original.filename, io.new.filename, io.output.filename);
        if **h.expr != 0 {
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_diff(a, b, out);
            return true;
        }
        let flags = reovim_base::diff_state::diff_flags();
        if io.internal != 0 {
            let ok = engine::reovim_diff_file_internal(
                &raw mut io.original.memory,
                &raw mut io.new.memory,
                (&raw mut io.output.hunks).cast(),
                reovim_base::diff_state::diff_algorithm(),
                flags,
            );
            if !ok {
                (h.error)(0);
            }
            return ok;
        }
        let path = |p: *const u8| CStr::from_ptr(p.cast()).to_bytes();
        if os_env_exists(c"DIFF_OPTIONS".as_ptr().cast(), true) {
            os_unsetenv(c"DIFF_OPTIONS".as_ptr().cast());
        }
        let mut cmd = build_diff_command_buf(
            path(a),
            path(b),
            path(out).len(),
            path(*h.redirect).len(),
            flags,
            reovim_base::diff_state::diff_a_works() != 0,
        );
        let capacity = cmd.len();
        append_redir(cmd.as_mut_ptr(), capacity, *h.redirect, out);
        crate::autocmd::block_autocmds();
        call_shell(cmd.as_mut_ptr(), 13, ptr::null_mut());
        crate::autocmd::unblock_autocmds();
        true
    }
}

fn sample(file: *mut c_void, line: &[u8; 6]) -> bool {
    // SAFETY: Caller passes an open writable `FILE*` stream.
    unsafe {
        let ok = fwrite(line.as_ptr().cast(), line.len(), 1, file) == 1;
        hunk::fclose(file);
        ok
    }
}

pub(super) fn reovim_check_external_diff(io: &mut Io, h: &Files) -> bool {
    // SAFETY: Caller provides valid `Io` with NUL-terminated filenames and initialized `Files`.
    unsafe {
        let mut io_error = false;
        loop {
            let (a, b, out) = (io.original.filename, io.new.filename, io.output.filename);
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
                    let output = if reovim_diff_file(io, h) {
                        os_fopen(out, c"r".as_ptr().cast())
                    } else {
                        ptr::null_mut()
                    };
                    if output.is_null() {
                        io_error = true;
                    } else {
                        let mut line = [0u8; 50];
                        while !vim_fgets(line.as_mut_ptr(), 50, output) {
                            ok |= is_external_diff_header(&line);
                        }
                        hunk::fclose(output);
                    }
                    os_remove(CStr::from_ptr(out.cast()));
                    os_remove(CStr::from_ptr(b.cast()));
                }
                os_remove(CStr::from_ptr(a.cast()));
            }
            if **h.expr == 0 && reovim_base::diff_state::diff_a_works() == -1 {
                reovim_base::diff_state::set_diff_a_works(i32::from(ok));
                if !ok {
                    continue;
                }
            }
            if !ok {
                if io_error {
                    (h.error)(1);
                }
                (h.error)(2);
                reovim_base::diff_state::set_diff_a_works(-1);
            }
            return ok;
        }
    }
}
