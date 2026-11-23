//! Counted binary values and truncated text lines in editor-owned stdio streams.
use crate::allocation::{AllocationHost, reovim_time_to_bytes, reovim_xfree, reovim_xmallocz};
use core::{ffi::c_void, ptr};

unsafe extern "C" {
    fn fgetc(stream: *mut c_void) -> i32;
    fn fputc(byte: i32, stream: *mut c_void) -> i32;
    fn fwrite(data: *const c_void, size: usize, count: usize, stream: *mut c_void) -> usize;
    fn fgets(buf: *mut u8, size: i32, stream: *mut c_void) -> *mut u8;
    fn ferror(stream: *mut c_void) -> i32;
    fn feof(stream: *mut c_void) -> i32;
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "dragonfly"
    ))]
    fn __error() -> *mut i32;
    #[cfg(any(target_os = "linux", target_os = "android"))]
    fn __errno_location() -> *mut i32;
    #[cfg(windows)]
    fn _errno() -> *mut i32;
    #[cfg(test)]
    fn fopen(path: *const u8, mode: *const u8) -> *mut c_void;
    #[cfg(test)]
    fn rewind(stream: *mut c_void);
    #[cfg(test)]
    fn fclose(stream: *mut c_void) -> i32;
}

const EINTR: i32 = 4;

unsafe fn errno_ptr() -> *mut i32 {
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "dragonfly"
    ))]
    unsafe {
        __error()
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    unsafe {
        __errno_location()
    }
    #[cfg(windows)]
    unsafe {
        _errno()
    }
}

pub(crate) unsafe fn vim_fgets(buf: *mut u8, size: i32, stream: *mut c_void) -> bool {
    unsafe { reovim_fileio_fgets(buf, size, stream, errno_ptr(), EINTR) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_fileio_read_number(stream: *mut c_void, width: u32) -> i64 {
    unsafe {
        let mut value = 0u64;
        for _ in 0..width {
            let byte = fgetc(stream);
            if byte < 0 {
                return -1;
            }
            value = (value << 8) | u64::from(byte as u8);
        }
        value as i64
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_fileio_read_string(
    stream: *mut c_void,
    len: usize,
    allocation: *const AllocationHost,
) -> *mut u8 {
    unsafe {
        let buf = reovim_xmallocz(len, allocation).cast::<u8>();
        for i in 0..len {
            let byte = fgetc(stream);
            if byte < 0 {
                reovim_xfree(buf.cast(), allocation);
                return ptr::null_mut();
            }
            *buf.add(i) = byte as u8;
        }
        buf
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_fileio_put_bytes(stream: *mut c_void, number: u64, len: usize) -> bool {
    unsafe {
        for i in (0..len).rev() {
            let byte = number.wrapping_shr((i as u32).wrapping_mul(8)) as u8;
            if fputc(i32::from(byte), stream) < 0 {
                return false;
            }
        }
        true
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_fileio_put_time(
    stream: *mut c_void,
    time: i64,
    allocation: *const AllocationHost,
) -> i32 {
    unsafe {
        let mut bytes = [0u8; 8];
        reovim_time_to_bytes(time, bytes.as_mut_ptr(), allocation);
        // The pinned API compares the number of one-byte items written to one.
        i32::from(fwrite(bytes.as_ptr().cast(), 1, bytes.len(), stream) == 1)
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_fileio_fgets(
    buf: *mut u8,
    size: i32,
    stream: *mut c_void,
    errno: *mut i32,
    eintr: i32,
) -> bool {
    unsafe {
        debug_assert!(size > 0);
        if size > 1 {
            *buf.add(size as usize - 2) = 0;
        }
        let mut result;
        loop {
            *errno = 0;
            result = fgets(buf, size, stream);
            if !result.is_null() || *errno != eintr || ferror(stream) == 0 {
                break;
            }
        }
        if size > 1 && !matches!(*buf.add(size as usize - 2), 0 | b'\n') {
            *buf.add(size as usize - 1) = 0;
            let mut rest = [0u8; 200];
            loop {
                rest[198] = 0;
                *errno = 0;
                result = fgets(rest.as_mut_ptr(), rest.len() as i32, stream);
                if result.is_null() && (feof(stream) != 0 || *errno != eintr) {
                    break;
                }
                if matches!(rest[198], 0 | b'\n') {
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
