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
    value::window::{control::frames_locked, reovim_buf_write},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::typed_refs::LiveBuffer;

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

fn normalize_write_end(start: i32, end: i32) -> (i32, bool) {
    if end < start {
        (start, true)
    } else {
        (end, false)
    }
}

fn build_diff_command_buf(
    orig: &[u8],
    new: &[u8],
    out_len: usize,
    redir_len: usize,
    flags: i32,
    ascii_diff: bool,
) -> Vec<u8> {
    let capacity = orig.len() + new.len() + out_len + redir_len + 27;
    let mut cmd = Vec::with_capacity(capacity);
    cmd.extend_from_slice(b"diff ");
    if ascii_diff {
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
    cmd.extend_from_slice(orig);
    cmd.push(b' ');
    cmd.extend_from_slice(new);
    cmd.resize(capacity, 0);
    cmd
}

fn is_external_diff_header(line: &[u8]) -> bool {
    line.starts_with(b"1c1") || line.starts_with(b"@@ -1 +1 @@")
}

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
                super::retired::diff_flags() & 4 != 0,
            );
        }
        if frames_locked() {
            return false;
        }
        if end < 0 {
            end = LiveBuffer::from_raw(buf).map_or(0, LiveBuffer::line_count);
        }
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
        let result = reovim_buf_write(
            buf,
            input.filename,
            ptr::null_mut(),
            start,
            write_end,
            ptr::null_mut(),
            false,
            false,
            false,
            true,
        );
        *h.modifiers = i32::from(had_modifiers);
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
        let flags = super::retired::diff_flags();
        if io.internal != 0 {
            let ok = engine::reovim_diff_file_internal(
                &raw mut io.original.memory,
                &raw mut io.new.memory,
                (&raw mut io.output.hunks).cast(),
                super::retired::diff_algorithm(),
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
            super::retired::diff_a_works() != 0,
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
            if **h.expr == 0 && super::retired::diff_a_works() == -1 {
                super::retired::set_diff_a_works(i32::from(ok));
                if !ok {
                    continue;
                }
            }
            if !ok {
                if io_error {
                    (h.error)(1);
                }
                (h.error)(2);
                super::retired::set_diff_a_works(-1);
            }
            return ok;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_write_end_marks_empty_when_end_before_start() {
        assert_eq!(normalize_write_end(5, 10), (10, false));
        assert_eq!(normalize_write_end(5, 5), (5, false));
        assert_eq!(normalize_write_end(5, 4), (5, true));
        assert_eq!(normalize_write_end(1, 0), (1, true));
    }

    #[test]
    fn build_diff_command_buf_formats_plain_and_ascii_flags() {
        let buf = build_diff_command_buf(b"/tmp/a", b"/tmp/b", 6, 4, 0, false);
        assert_eq!(buf.len(), 6 + 6 + 6 + 4 + 27);
        assert!(buf.starts_with(b"diff /tmp/a /tmp/b\0"));

        let buf_ascii = build_diff_command_buf(b"a", b"b", 3, 2, 8 | 4 | 2, true);
        assert!(buf_ascii.starts_with(b"diff -a -b -B -i a b\0"));
    }

    #[test]
    fn build_diff_command_buf_preserves_flag_order() {
        let all_flags = 2 | 4 | 8 | 16 | 32;
        let buf = build_diff_command_buf(b"orig", b"new", 3, 3, all_flags, false);
        assert!(buf.starts_with(b"diff -b -w -Z -B -i orig new\0"));
    }

    #[test]
    fn is_external_diff_header_accepts_ed_and_unified_headers() {
        assert!(is_external_diff_header(b"1c1\n"));
        assert!(is_external_diff_header(b"@@ -1 +1 @@\n"));
        assert!(!is_external_diff_header(b"--- a/file\n"));
        assert!(!is_external_diff_header(b"2c2\n"));
        assert!(!is_external_diff_header(b""));
    }

    #[test]
    fn build_diff_command_buf_zero_pads_tail_for_redirect() {
        let buf = build_diff_command_buf(b"x", b"y", 5, 3, 0, false);
        let prefix = b"diff x y";
        assert_eq!(&buf[..prefix.len()], prefix);
        assert!(buf[prefix.len()..].iter().all(|&b| b == 0));
    }
}
