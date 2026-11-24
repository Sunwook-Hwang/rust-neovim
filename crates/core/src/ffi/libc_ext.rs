//! Centralized `libc`, POSIX, and `iconv` external C bindings.

use core::ffi::{c_char, c_int, c_long, c_ulong, c_void};

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C" {
    pub(crate) fn abort() -> !;
    pub(crate) fn atoi(s: *const u8) -> i32;
    pub(crate) fn atol(s: *const u8) -> c_long;
    pub(crate) fn calloc(count: usize, size: usize) -> *mut c_void;
    pub(crate) fn close(fd: i32) -> i32;
    #[cfg(not(windows))]
    pub(crate) fn dup(fd: i32) -> i32;
    pub(crate) fn exit(status: i32) -> !;
    pub(crate) fn fclose(file: *mut c_void) -> i32;
    pub(crate) fn fopen(path: *const u8, mode: *const u8) -> *mut c_void;
    pub(crate) fn fprintf(file: *mut c_void, fmt: *const u8, ...) -> i32;
    pub(crate) fn fputs(text: *const u8, stream: *mut c_void) -> i32;
    pub(crate) fn free(ptr: *mut c_void);
    pub(crate) fn fwrite(buf: *const c_void, size: usize, count: usize, file: *mut c_void)
    -> usize;
    #[cfg(unix)]
    pub(crate) fn getgid() -> u32;
    #[cfg(unix)]
    pub(crate) fn getuid() -> u32;
    pub(crate) fn iconv(
        cd: *mut c_void,
        inbuf: *mut *const u8,
        inbytesleft: *mut usize,
        outbuf: *mut *mut u8,
        outbytesleft: *mut usize,
    ) -> usize;
    pub(crate) fn iconv_close(cd: *mut c_void) -> i32;
    pub(crate) fn iconv_open(tocode: *const u8, fromcode: *const u8) -> *mut c_void;
    pub(crate) fn isalnum(c: i32) -> i32;
    pub(crate) fn isalpha(c: i32) -> i32;
    pub(crate) fn isupper(c: i32) -> i32;
    #[cfg(unix)]
    pub(crate) fn kill(pid: i32, signal: i32) -> i32;
    pub(crate) fn malloc(size: usize) -> *mut c_void;
    pub(crate) fn memchr(data: *const c_void, byte: i32, length: usize) -> *mut c_void;
    pub(crate) fn mktime(tm: *mut c_void) -> i64;
    #[cfg(unix)]
    pub(crate) fn nl_langinfo(item: i32) -> *const u8;
    pub(crate) fn qsort(
        base: *mut c_void,
        length: usize,
        size: usize,
        compare: unsafe extern "C" fn(*const c_void, *const c_void) -> i32,
    );
    pub(crate) fn realloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    pub(crate) fn setlocale(category: i32, locale: *const u8) -> *const u8;
    #[cfg_attr(target_os = "macos", link_name = "__stderrp")]
    pub(crate) static stderr: *mut c_void;
    pub(crate) fn snprintf(output: *mut u8, capacity: usize, format: *const u8, ...) -> i32;
    pub(crate) fn sscanf(input: *const u8, fmt: *const u8, ...) -> i32;
    pub(crate) fn strcasecmp(a: *const u8, b: *const u8) -> i32;
    pub(crate) fn strchr(s: *const u8, c: i32) -> *mut u8;
    pub(crate) fn strcmp(a: *const u8, b: *const u8) -> i32;
    pub(crate) fn strftime(
        buf: *mut u8,
        size: usize,
        format: *const u8,
        tm: *const c_void,
    ) -> usize;
    pub(crate) fn strncasecmp(a: *const u8, b: *const u8, n: usize) -> i32;
    pub(crate) fn strncmp(a: *const c_char, b: *const c_char, n: usize) -> c_int;
    pub(crate) fn strncpy(destination: *mut u8, source: *const u8, n: usize) -> *mut u8;
    pub(crate) fn strnlen(s: *const c_char, limit: usize) -> usize;
    pub(crate) fn strstr(text: *const u8, needle: *const u8) -> *mut u8;
    pub(crate) fn strtol(text: *const u8, end: *mut *mut u8, base: i32) -> c_long;
    pub(crate) fn strtoul(s: *const u8, end: *mut *mut u8, base: i32) -> c_ulong;
    #[cfg(unix)]
    pub(crate) fn tcgetattr(fd: i32, termios_p: *mut c_void) -> i32;
    pub(crate) fn time(tloc: *mut i64) -> i64;
    pub(crate) fn tolower(c: i32) -> i32;
    pub(crate) fn toupper(c: i32) -> i32;
    pub(crate) fn towlower(c: u32) -> u32;
    pub(crate) fn towupper(c: u32) -> u32;
    #[cfg(windows)]
    pub(crate) fn wcslen(s: *const u16) -> usize;
    #[cfg(target_vendor = "apple")]
    pub(crate) fn _NSGetEnviron() -> *mut *mut *mut u8;
    #[cfg(target_os = "macos")]
    pub(crate) fn __error() -> *mut i32;
    #[cfg(target_os = "linux")]
    pub(crate) fn __errno_location() -> *mut i32;
    #[cfg(any(target_os = "ios", target_os = "freebsd"))]
    pub(crate) fn __error() -> *mut i32;
    #[cfg(target_os = "android")]
    pub(crate) fn __errno_location() -> *mut i32;
    #[cfg(windows)]
    pub(crate) fn _errno() -> *mut i32;
    #[cfg(windows)]
    pub(crate) fn _putenv_s(name: *const u8, value: *const u8) -> i32;
    #[cfg(windows)]
    pub(crate) fn _strnicmp(a: *const u8, b: *const u8, n: usize) -> i32;
    pub(crate) fn dup2(oldfd: i32, newfd: i32) -> i32;
    pub(crate) fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    pub(crate) fn freopen(
        path: *const c_char,
        mode: *const c_char,
        stream: *mut c_void,
    ) -> *mut c_void;
}

// `pthread_exit` force-unwinds the calling thread, so it keeps the `C-unwind` ABI its callers
// declared.
#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    pub(crate) fn pthread_exit(value: *mut c_void) -> !;
}
