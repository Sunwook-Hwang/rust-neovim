//! Quickfix line input state owns its growing Rust `Vec<u8>` buffer and conversion descriptor.
use super::retired;
use crate::{
    storage::memline,
    value::{ListItem, Value, mbyte::Conversion},
};
use core::{ffi::c_void, ptr};

const MAX_LINE: usize = 4096;
const EINTR: i32 = 4;

/// Bounds a quickfix input line length to `MAX_LINE - 1` when exceeding `MAX_LINE`.
#[inline]
const fn cap_line_len(n: usize) -> usize {
    if n > MAX_LINE { MAX_LINE - 1 } else { n }
}

/// Computes the initial `fgets` buffer cap for a long file line, clamped to
/// `[2 * (IOSIZE - 1), MAX_LINE]` even if a prior encoding conversion expanded `growing` past `MAX_LINE`.
#[inline]
const fn initial_file_read_cap(current_len: usize) -> usize {
    let min_cap = 2 * (retired::IOSIZE - 1);
    if current_len < min_cap {
        min_cap
    } else if current_len > MAX_LINE {
        MAX_LINE
    } else {
        current_len
    }
}

/// Splits the next `\n`-terminated (or trailing) line from a byte slice.
/// Returns `(line_bytes, bytes_to_advance)`, or `None` when empty.
#[inline]
fn split_next_line(bytes: &[u8]) -> Option<(&[u8], usize)> {
    if bytes.is_empty() {
        return None;
    }
    let n = bytes
        .iter()
        .position(|&b| b == b'\n')
        .map_or(bytes.len(), |pos| pos + 1);
    Some((&bytes[..n], n))
}

/// Copies `capped_len` bytes from `src` into `dst` and writes a trailing NUL byte.
#[inline]
fn copy_bounded_into(dst: &mut [u8], src: &[u8], capped_len: usize) {
    dst[..capped_len].copy_from_slice(&src[..capped_len]);
    dst[capped_len] = 0;
}

pub(super) struct State {
    pub line: *mut u8,
    pub length: usize,
    growing: Vec<u8>,
    pub file: *mut c_void,
    value: *mut Value,
    string: *mut u8,
    string_rem: usize,
    item: *mut ListItem,
    buffer: *mut c_void,
    number: i32,
    last: i32,
    conversion: Conversion,
}

impl State {
    pub(super) fn new() -> Self {
        // SAFETY: `Conversion` is a `#[repr(C)]` POD struct whose all-zero state represents no conversion.
        let conversion = unsafe { core::mem::zeroed() };
        Self {
            line: ptr::null_mut(),
            length: 0,
            growing: Vec::new(),
            file: ptr::null_mut(),
            value: ptr::null_mut(),
            string: ptr::null_mut(),
            string_rem: 0,
            item: ptr::null_mut(),
            buffer: ptr::null_mut(),
            number: 0,
            last: 0,
            conversion,
        }
    }

    fn prepare_growing(&mut self, n: usize) -> &mut [u8] {
        let len = cap_line_len(n);
        self.length = len;
        if self.growing.len() < len + 1 {
            self.growing.resize(len + 1, 0);
        }
        self.line = self.growing.as_mut_ptr();
        &mut self.growing[..=len]
    }

    unsafe fn copy_source_bytes(&mut self, src: &[u8]) {
        if src.len() > retired::IOSIZE - 2 {
            let len = cap_line_len(src.len());
            let dst = self.prepare_growing(src.len());
            copy_bounded_into(dst, src, len);
        } else {
            // SAFETY: `iobuff_ptr()` provides at least `IOSIZE` writable bytes on the editor thread.
            unsafe {
                let io = retired::iobuff_ptr();
                self.line = io;
                self.length = src.len();
                let dst = core::slice::from_raw_parts_mut(io, src.len() + 1);
                copy_bounded_into(dst, src, src.len());
            }
        }
    }

    unsafe fn read_string(&mut self) -> i32 {
        // SAFETY: `self.string` points to `self.string_rem` readable bytes owned by `self.value`.
        unsafe {
            let p = self.string;
            if p.is_null() || self.string_rem == 0 {
                return 2;
            }
            let raw = core::slice::from_raw_parts(p, self.string_rem);
            let Some((line_bytes, advance)) = split_next_line(raw) else {
                return 2;
            };
            self.copy_source_bytes(line_bytes);
            self.string = p.add(advance);
            self.string_rem -= advance;
            1
        }
    }

    unsafe fn read_list(&mut self) -> i32 {
        // SAFETY: `self.item` walks a live `List` owned by `self.value` on the editor thread.
        unsafe {
            let mut p = self.item;
            while !p.is_null() && ((*p).value.kind != 2 || (*p).value.data.string.is_null()) {
                p = (*p).next;
            }
            if p.is_null() {
                self.item = ptr::null_mut();
                return 2;
            }
            let text = (*p).value.data.string;
            let limit = MAX_LINE.max(retired::IOSIZE - 2).saturating_add(1);
            let len = crate::ffi::libc_ext::strnlen(text.cast(), limit);
            let src = core::slice::from_raw_parts(text, len);
            self.copy_source_bytes(src);
            self.item = (*p).next;
            1
        }
    }

    unsafe fn read_buffer(&mut self) -> i32 {
        // SAFETY: `self.buffer` is a valid `buf_T*` and `self.number..=self.last` are valid line numbers.
        unsafe {
            if self.number > self.last {
                return 2;
            }
            let p = memline::reovim_ml_get_buf(self.buffer, self.number);
            let n = memline::reovim_ml_get_length(self.buffer, self.number) as usize;
            self.number = self.number.wrapping_add(1);
            let src = if n == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(p, n)
            };
            self.copy_source_bytes(src);
            1
        }
    }

    unsafe fn read_file(&mut self) -> i32 {
        // SAFETY: `self.file` is an open C `FILE*` and `iobuff_ptr()` has `IOSIZE` writable bytes.
        unsafe {
            let io = retired::iobuff_ptr();
            loop {
                *retired::reovim_qf_input_errno() = 0;
                if !retired::fgets(io, retired::IOSIZE as i32, self.file).is_null() {
                    break;
                }
                if *retired::reovim_qf_input_errno() != EINTR {
                    return 2;
                }
            }
            let mut discard = false;
            self.length = crate::text::length(io);
            if self.length == retired::IOSIZE - 1 && *io.add(self.length - 1) != b'\n' {
                let mut cap = initial_file_read_cap(self.growing.len());
                if self.growing.len() < cap {
                    self.growing.resize(cap, 0);
                }
                let io_slice = core::slice::from_raw_parts(io, retired::IOSIZE - 1);
                self.growing[..retired::IOSIZE - 1].copy_from_slice(io_slice);
                let mut n = self.length;
                self.growing[n] = 0;
                loop {
                    *retired::reovim_qf_input_errno() = 0;
                    if retired::fgets(
                        self.growing.as_mut_ptr().add(n),
                        (cap - n) as i32,
                        self.file,
                    )
                    .is_null()
                    {
                        if *retired::reovim_qf_input_errno() == EINTR {
                            continue;
                        }
                        break;
                    }
                    self.length = crate::text::length(self.growing.as_ptr().add(n));
                    n += self.length;
                    if n > 0 && self.growing[n - 1] == b'\n' {
                        break;
                    }
                    if cap >= MAX_LINE {
                        discard = true;
                        break;
                    }
                    cap = (2 * cap).min(MAX_LINE);
                    if self.growing.len() < cap {
                        self.growing.resize(cap, 0);
                    }
                }
                if discard {
                    loop {
                        *retired::reovim_qf_input_errno() = 0;
                        if retired::fgets(io, retired::IOSIZE as i32, self.file).is_null() {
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
                self.line = self.growing.as_mut_ptr();
                self.length = n;
            } else {
                self.line = io;
            }
            if self.conversion.kind != 0
                && crate::text::reovim_text_nonascii(self.line, usize::MAX, true)
            {
                let p = crate::value::mbyte::reovim_string_convert_ext(
                    &raw const self.conversion,
                    self.line,
                    &raw mut self.length,
                    ptr::null_mut(),
                );
                if !p.is_null() {
                    if self.length < retired::IOSIZE {
                        crate::text::reovim_text_strlcpy(self.line, p, self.length + 1);
                    } else {
                        let converted = core::slice::from_raw_parts(p, self.length + 1);
                        self.growing.clear();
                        self.growing.extend_from_slice(converted);
                        self.line = self.growing.as_mut_ptr();
                    }
                    crate::allocation::xfree(p.cast());
                }
            }
            1
        }
    }

    pub(super) unsafe fn next_line(&mut self) -> i32 {
        // SAFETY: `self` was initialized by `setup` and remains live on the editor thread.
        unsafe {
            let status = if !self.file.is_null() {
                self.read_file()
            } else if !self.value.is_null() {
                match (*self.value).kind {
                    2 => self.read_string(),
                    4 => self.read_list(),
                    _ => 0,
                }
            } else {
                self.read_buffer()
            };
            if status != 1 {
                return status;
            }
            if self.length > 0 && *self.line.add(self.length - 1) == b'\n' {
                *self.line.add(self.length - 1) = 0;
            }
            crate::text_unicode::reovim_text_remove_bom(self.line);
            1
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn setup(
        &mut self,
        enc: *mut u8,
        path: *const u8,
        v: *mut Value,
        b: *mut c_void,
        first: i32,
        last: i32,
    ) -> i32 {
        // SAFETY: Caller passes valid optional C strings, `Value*`, and `buf_T*` on the editor thread.
        unsafe {
            self.conversion.kind = 0;
            if !enc.is_null() && *enc != 0 {
                crate::value::mbyte::reovim_convert_setup_ext(
                    &raw mut self.conversion,
                    enc,
                    true,
                    *crate::startup::globals_retired::p_enc
                        .get()
                        .cast_const()
                        .cast::<*mut u8>(),
                    true,
                );
            }
            if !path.is_null() {
                self.file = if *path == b'-' && *path.add(1) == 0 {
                    retired::fdopen(retired::os_open_stdin_fd(), c"r".as_ptr().cast())
                } else {
                    crate::filesystem::reovim_os_fopen(path, c"r".as_ptr().cast())
                };
                if self.file.is_null() {
                    crate::message::semsg_fmt(
                        c"E40: Can't open errorfile %s".as_ptr().cast(),
                        &[crate::message::FormatArg::Str(path)],
                    );
                    return 0;
                }
            }
            if !v.is_null() {
                if (*v).kind == 2 {
                    self.string = (*v).data.string;
                    self.string_rem = if self.string.is_null() {
                        0
                    } else {
                        core::ffi::CStr::from_ptr(self.string.cast())
                            .to_bytes()
                            .len()
                    };
                } else if (*v).kind == 4 {
                    let l = (*v).data.list;
                    self.item = if l.is_null() {
                        ptr::null_mut()
                    } else {
                        (*l).first
                    };
                }
                self.value = v;
            }
            self.buffer = b;
            self.number = first;
            self.last = last;
            1
        }
    }

    pub(super) unsafe fn cleanup(&mut self) {
        // SAFETY: Closes owned `FILE*` and tears down owned `Conversion` at most once.
        unsafe {
            if !self.file.is_null() {
                retired::fclose(self.file);
                self.file = ptr::null_mut();
            }
            self.growing.clear();
            if self.conversion.kind != 0 {
                crate::value::mbyte::reovim_convert_setup_ext(
                    &raw mut self.conversion,
                    ptr::null_mut(),
                    true,
                    ptr::null_mut(),
                    true,
                );
                self.conversion.kind = 0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cap_line_len_matches_neovim_max_line_boundary() {
        assert_eq!(cap_line_len(0), 0);
        assert_eq!(cap_line_len(MAX_LINE - 1), MAX_LINE - 1);
        assert_eq!(cap_line_len(MAX_LINE), MAX_LINE);
        assert_eq!(cap_line_len(MAX_LINE + 1), MAX_LINE - 1);
        assert_eq!(cap_line_len(100_000), MAX_LINE - 1);
    }

    #[test]
    fn split_next_line_handles_empty_trailing_and_embedded_newlines() {
        assert_eq!(split_next_line(b""), None);
        assert_eq!(split_next_line(b"\n"), Some((b"\n".as_slice(), 1)));
        assert_eq!(
            split_next_line(b"err1\nerr2"),
            Some((b"err1\n".as_slice(), 5))
        );
        assert_eq!(split_next_line(b"err2"), Some((b"err2".as_slice(), 4)));
    }

    #[test]
    fn prepare_growing_and_copy_bounded_terminate_and_truncate() {
        let mut state = State::new();
        let src = vec![b'x'; MAX_LINE + 50];
        let len = cap_line_len(src.len());
        let dst = state.prepare_growing(src.len());
        copy_bounded_into(dst, &src, len);
        assert_eq!(state.length, MAX_LINE - 1);
        assert_eq!(state.growing[MAX_LINE - 1], 0);
        assert!(state.growing[..MAX_LINE - 1].iter().all(|&b| b == b'x'));
    }

    #[test]
    fn initial_file_read_cap_clamps_post_conversion_overflow_to_max_line() {
        let min_cap = 2 * (retired::IOSIZE - 1);
        assert_eq!(initial_file_read_cap(0), min_cap);
        assert_eq!(initial_file_read_cap(100), min_cap);
        assert_eq!(initial_file_read_cap(min_cap), min_cap);
        assert_eq!(initial_file_read_cap(3000), 3000);
        assert_eq!(initial_file_read_cap(MAX_LINE), MAX_LINE);
        // After latin1->utf8 expands `growing` to > MAX_LINE, next line read must cap at MAX_LINE.
        assert_eq!(initial_file_read_cap(5007), MAX_LINE);
        assert_eq!(initial_file_read_cap(16384), MAX_LINE);
    }
}
