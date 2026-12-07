//! Counted binary values and truncated text lines in editor-owned stdio streams.
use core::ffi::c_void;

#[cfg(test)]
use crate::ffi::libc_ext::{fclose, fopen, fwrite, rewind};
use crate::ffi::libc_ext::{feof, ferror, fgetc, fgets};

const EINTR: i32 = 4;

use crate::filesystem_buffered::errno_ptr;

#[inline]
fn line_was_truncated(sentinel: u8) -> bool {
    !matches!(sentinel, 0 | b'\n')
}

pub unsafe fn vim_fgets(buf: *mut u8, size: i32, stream: *mut c_void) -> bool {
    // SAFETY: Caller provides writable `buf[..size]` and a valid `FILE*` `stream`.
    unsafe { reovim_fileio_fgets(buf, size, stream, errno_ptr(), EINTR) }
}

pub unsafe extern "C" fn reovim_fileio_read_number(stream: *mut c_void, width: u32) -> i64 {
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
        if out.len() > 1 {
            out[out.len() - 2] = 0;
        }
        let mut result;
        loop {
            *errno = 0;
            result = fgets(out.as_mut_ptr(), size, stream);
            if !result.is_null() || *errno != eintr || ferror(stream) == 0 {
                break;
            }
        }
        if out.len() > 1 && line_was_truncated(out[out.len() - 2]) {
            out[out.len() - 1] = 0;
            let mut rest = [0u8; 200];
            loop {
                rest[198] = 0;
                *errno = 0;
                result = fgets(rest.as_mut_ptr(), rest.len() as i32, stream);
                if result.is_null() && (feof(stream) != 0 || *errno != eintr) {
                    break;
                }
                if !line_was_truncated(rest[198]) {
                    break;
                }
            }
        }
        result.is_null()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::ffi::CStr;
    use std::ffi::CString;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn vim_fgets_reads_truncates_and_reaches_eof() {
        #[cfg(unix)]
        assert_eq!(
            std::io::Error::from_raw_os_error(EINTR).kind(),
            std::io::ErrorKind::Interrupted
        );
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "reovim-stdio-fgets-{}-{unique}.tmp",
            std::process::id()
        ));
        let c_path = CString::new(path.to_str().unwrap()).unwrap();
        unsafe {
            let stream = fopen(c_path.as_ptr().cast(), c"w+b".as_ptr().cast());
            assert!(!stream.is_null());
            let payload = b"short\nabcdefghij\ntail";
            assert_eq!(
                fwrite(payload.as_ptr().cast(), 1, payload.len(), stream),
                payload.len()
            );
            rewind(stream);

            let mut buf = [0u8; 8];
            assert!(!vim_fgets(buf.as_mut_ptr(), buf.len() as i32, stream));
            assert_eq!(CStr::from_ptr(buf.as_ptr().cast()).to_bytes(), b"short\n");

            assert!(!vim_fgets(buf.as_mut_ptr(), buf.len() as i32, stream));
            assert_eq!(CStr::from_ptr(buf.as_ptr().cast()).to_bytes(), b"abcdefg");

            assert!(!vim_fgets(buf.as_mut_ptr(), buf.len() as i32, stream));
            assert_eq!(CStr::from_ptr(buf.as_ptr().cast()).to_bytes(), b"tail");

            assert!(vim_fgets(buf.as_mut_ptr(), buf.len() as i32, stream));
            fclose(stream);
        }
        let _ = std::fs::remove_file(&path);
    }
}
