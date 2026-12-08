//! Counted binary values and truncated text lines in editor-owned stdio streams.
use core::ffi::c_void;

use crate::ffi::libc_ext::{feof, ferror, fgetc, fgets};
use crate::filesystem_buffered::errno_ptr;

const EINTR: i32 = 4;

#[inline]
fn line_was_truncated(sentinel: u8) -> bool {
    !matches!(sentinel, 0 | b'\n')
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ChunkRead {
    Data,
    Eof,
    Retry,
}

fn fgets_with(out: &mut [u8], mut read_chunk: impl FnMut(&mut [u8]) -> ChunkRead) -> bool {
    debug_assert!(!out.is_empty());
    if out.len() > 1 {
        out[out.len() - 2] = 0;
    }
    let mut is_eof;
    loop {
        match read_chunk(out) {
            ChunkRead::Data => {
                is_eof = false;
                break;
            }
            ChunkRead::Eof => {
                is_eof = true;
                break;
            }
            ChunkRead::Retry => {}
        }
    }
    if out.len() > 1 && line_was_truncated(out[out.len() - 2]) {
        out[out.len() - 1] = 0;
        let mut rest = [0u8; 200];
        loop {
            rest[198] = 0;
            match read_chunk(&mut rest) {
                ChunkRead::Eof => {
                    is_eof = true;
                    break;
                }
                ChunkRead::Retry => {}
                ChunkRead::Data => {
                    is_eof = false;
                    if !line_was_truncated(rest[198]) {
                        break;
                    }
                }
            }
        }
    }
    is_eof
}

/// # Safety
/// Caller provides writable `buf[..size]` and a valid `FILE*` `stream`.
pub unsafe fn vim_fgets(buf: *mut u8, size: i32, stream: *mut c_void) -> bool {
    // SAFETY: Caller provides writable `buf[..size]` and a valid `FILE*` `stream`.
    unsafe { reovim_fileio_fgets(buf, size, stream, errno_ptr(), EINTR) }
}

pub(crate) fn reovim_fileio_read_number(stream: *mut c_void, width: u32) -> i64 {
    let mut value = 0u64;
    for _ in 0..width {
        // SAFETY: Caller passes a valid readable `FILE*` stream.
        let byte = unsafe { fgetc(stream) };
        if byte < 0 {
            return -1;
        }
        value = (value << 8) | u64::from(byte as u8);
    }
    value as i64
}

/// # Safety
/// Caller provides writable `buf[..size]`, valid `FILE*` `stream`, and writable `errno`.
pub unsafe extern "C" fn reovim_fileio_fgets(
    buf: *mut u8,
    size: i32,
    stream: *mut c_void,
    errno: *mut i32,
    eintr: i32,
) -> bool {
    // SAFETY: Caller provides writable `buf[..size]`, valid `FILE*` `stream`, and writable `errno`.
    unsafe {
        debug_assert!(size > 0);
        let out = core::slice::from_raw_parts_mut(buf, size as usize);
        let mut initial = true;
        fgets_with(out, |chunk| {
            *errno = 0;
            let result = fgets(chunk.as_mut_ptr(), chunk.len() as i32, stream);
            if !result.is_null() {
                initial = false;
                return ChunkRead::Data;
            }
            let retry = if initial {
                *errno == eintr && ferror(stream) != 0
            } else {
                feof(stream) == 0 && *errno == eintr
            };
            if retry {
                ChunkRead::Retry
            } else {
                initial = false;
                ChunkRead::Eof
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cstr_prefix(buf: &[u8]) -> &[u8] {
        let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        &buf[..len]
    }

    #[test]
    fn vim_fgets_reads_truncates_and_reaches_eof() {
        #[cfg(unix)]
        assert_eq!(
            std::io::Error::from_raw_os_error(EINTR).kind(),
            std::io::ErrorKind::Interrupted
        );
        let payload = b"short\nabcdefghij\ntail";
        let mut cursor = 0usize;
        let mut retries_left = 1usize;
        let mut read_from_payload = |chunk: &mut [u8]| {
            if retries_left > 0 {
                retries_left -= 1;
                return ChunkRead::Retry;
            }
            if cursor >= payload.len() || chunk.len() <= 1 {
                return ChunkRead::Eof;
            }
            let max_take = (chunk.len() - 1).min(payload.len() - cursor);
            let taken = match payload[cursor..cursor + max_take]
                .iter()
                .position(|&b| b == b'\n')
            {
                Some(nl) => nl + 1,
                None => max_take,
            };
            chunk[..taken].copy_from_slice(&payload[cursor..cursor + taken]);
            chunk[taken] = 0;
            cursor += taken;
            ChunkRead::Data
        };

        let mut buf = [0u8; 8];
        assert!(!fgets_with(&mut buf, &mut read_from_payload));
        assert_eq!(cstr_prefix(&buf), b"short\n");

        assert!(!fgets_with(&mut buf, &mut read_from_payload));
        assert_eq!(cstr_prefix(&buf), b"abcdefg");

        assert!(!fgets_with(&mut buf, &mut read_from_payload));
        assert_eq!(cstr_prefix(&buf), b"tail");

        assert!(fgets_with(&mut buf, &mut read_from_payload));
    }
}
