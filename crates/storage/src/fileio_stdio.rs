//! Counted binary values and truncated text lines in editor-owned stdio streams.
use crate::allocation::{reovim_time_to_bytes, reovim_xfree, reovim_xmallocz};
use core::{ffi::c_void, ptr};

#[cfg(target_os = "linux")]
use crate::ffi::libc_ext::__errno_location;
#[cfg(target_os = "android")]
use crate::ffi::libc_ext::__errno_location;
#[cfg(target_os = "macos")]
use crate::ffi::libc_ext::__error;
#[cfg(any(target_os = "ios", target_os = "freebsd", target_os = "dragonfly"))]
use crate::ffi::libc_ext::__error;
#[cfg(windows)]
use crate::ffi::libc_ext::_errno;
use crate::ffi::libc_ext::fwrite;
#[cfg(test)]
use crate::ffi::libc_ext::rewind;
#[cfg(test)]
use crate::ffi::libc_ext::{fclose, fopen};
use crate::ffi::libc_ext::{feof, ferror, fgetc, fgets, fputc};

const EINTR: i32 = 4;

unsafe fn errno_ptr() -> *mut i32 {
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "dragonfly"
    ))]
    // SAFETY: Platform libc returns thread-local `errno` pointer.
    unsafe {
        __error()
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    // SAFETY: Platform libc returns thread-local `errno` pointer.
    unsafe {
        __errno_location()
    }
    #[cfg(windows)]
    // SAFETY: Platform CRT returns thread-local `errno` pointer.
    unsafe {
        _errno()
    }
}

#[inline]
fn big_endian_byte(number: u64, byte_index_from_lsb: usize) -> u8 {
    number.wrapping_shr((byte_index_from_lsb as u32).wrapping_mul(8)) as u8
}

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

pub unsafe extern "C" fn reovim_fileio_read_string(stream: *mut c_void, len: usize) -> *mut u8 {
    // SAFETY: Caller passes a valid readable `FILE*` stream; `reovim_xmallocz(len)` allocates `len + 1` bytes.
    unsafe {
        let buf = reovim_xmallocz(len).cast::<u8>();
        let out = core::slice::from_raw_parts_mut(buf, len);
        for slot in out {
            let byte = fgetc(stream);
            if byte < 0 {
                reovim_xfree(buf.cast());
                return ptr::null_mut();
            }
            *slot = byte as u8;
        }
        buf
    }
}

pub unsafe extern "C" fn reovim_fileio_put_bytes(
    stream: *mut c_void,
    number: u64,
    len: usize,
) -> bool {
    for i in (0..len).rev() {
        let byte = big_endian_byte(number, i);
        // SAFETY: Caller passes a valid writable `FILE*` stream.
        if unsafe { fputc(i32::from(byte), stream) } < 0 {
            return false;
        }
    }
    true
}

pub unsafe extern "C" fn reovim_fileio_put_time(stream: *mut c_void, time: i64) -> i32 {
    let mut bytes = [0u8; 8];
    // SAFETY: `bytes` is 8 writable bytes and `stream` is a valid writable `FILE*`.
    unsafe {
        reovim_time_to_bytes(time, bytes.as_mut_ptr());
        // The pinned API compares the number of one-byte items written to one.
        i32::from(fwrite(bytes.as_ptr().cast(), 1, bytes.len(), stream) == 1)
    }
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
