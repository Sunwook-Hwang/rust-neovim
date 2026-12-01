//! Centralized `libc`, POSIX, and `iconv` external C bindings.

use core::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void};

#[cfg(unix)]
#[repr(C)]
pub struct Iovec {
    pub base: *mut u8,
    pub len: usize,
}

#[allow(clashing_extern_declarations, dead_code)]
#[cfg_attr(all(test, target_os = "macos"), link(name = "iconv"))]
unsafe extern "C" {
    pub(crate) fn abort() -> !;
    pub(crate) fn atan2(a: f64, b: f64) -> f64;
    pub(crate) fn atoi(s: *const u8) -> i32;
    pub(crate) fn atol(s: *const u8) -> c_long;
    pub(crate) fn calloc(count: usize, size: usize) -> *mut c_void;
    pub(crate) fn close(fd: i32) -> i32;
    #[cfg(not(windows))]
    pub(crate) fn dup(fd: i32) -> i32;
    pub(crate) fn exit(status: i32) -> !;
    pub(crate) fn fclose(file: *mut c_void) -> i32;
    pub(crate) fn fileno(stream: *mut c_void) -> i32;
    pub(crate) fn fmod(a: f64, b: f64) -> f64;
    pub(crate) fn fopen(path: *const u8, mode: *const u8) -> *mut c_void;
    pub(crate) fn fprintf(file: *mut c_void, fmt: *const u8, ...) -> i32;
    pub(crate) fn fputs(text: *const u8, stream: *mut c_void) -> i32;
    pub(crate) fn free(ptr: *mut c_void);
    #[cfg(unix)]
    pub(crate) fn setuid(uid: u32) -> c_int;
    #[cfg(unix)]
    pub(crate) fn setgid(gid: u32) -> c_int;

    #[cfg(unix)]
    pub(crate) fn fseeko(stream: *mut c_void, offset: i64, whence: i32) -> i32;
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
    pub(crate) fn isspace(c: i32) -> i32;
    pub(crate) fn isupper(c: i32) -> i32;
    #[cfg(unix)]
    pub(crate) fn kill(pid: i32, signal: i32) -> i32;
    pub(crate) fn malloc(size: usize) -> *mut c_void;
    pub(crate) fn memchr(data: *const c_void, byte: i32, length: usize) -> *mut c_void;
    pub(crate) fn mktime(tm: *mut c_void) -> i64;
    #[cfg(unix)]
    pub(crate) fn nl_langinfo(item: i32) -> *const u8;
    pub(crate) fn pow(a: f64, b: f64) -> f64;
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
    #[cfg_attr(windows, link_name = "_stricmp")]
    pub(crate) fn strcasecmp(a: *const u8, b: *const u8) -> i32;
    pub(crate) fn strchr(s: *const u8, c: i32) -> *mut u8;
    pub(crate) fn strcmp(a: *const u8, b: *const u8) -> i32;
    pub(crate) fn strcoll(a: *const u8, b: *const u8) -> i32;
    pub(crate) fn strftime(
        buf: *mut u8,
        size: usize,
        format: *const u8,
        tm: *const c_void,
    ) -> usize;
    #[cfg_attr(windows, link_name = "_strnicmp")]
    pub(crate) fn strncasecmp(a: *const u8, b: *const u8, n: usize) -> i32;
    pub(crate) fn strncmp(a: *const c_char, b: *const c_char, n: usize) -> c_int;
    pub(crate) fn strncpy(destination: *mut u8, source: *const u8, n: usize) -> *mut u8;
    pub(crate) fn strnlen(s: *const c_char, limit: usize) -> usize;
    pub(crate) fn strrchr(source: *const u8, byte: i32) -> *mut u8;
    pub(crate) fn strstr(text: *const u8, needle: *const u8) -> *mut u8;
    pub(crate) fn strtod(text: *const u8, end: *mut *mut u8) -> f64;
    pub(crate) fn strtoimax(source: *const c_char, end: *mut *mut c_char, base: c_int) -> i64;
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
    pub(crate) fn _fseeki64(stream: *mut c_void, offset: i64, whence: i32) -> i32;
    #[cfg(windows)]
    pub(crate) fn _putenv_s(name: *const u8, value: *const u8) -> i32;
    #[cfg(windows)]
    pub(crate) fn _strnicmp(a: *const u8, b: *const u8, n: usize) -> i32;
    pub(crate) fn fseek(f: *mut c_void, offset: c_long, whence: i32) -> i32;
    pub(crate) fn ftell(f: *mut c_void) -> c_long;
    pub(crate) fn fread(out: *mut c_void, size: usize, num: usize, f: *mut c_void) -> usize;
    pub(crate) fn getc(f: *mut c_void) -> i32;
    pub(crate) fn fdopen(fd: i32, mode: *const u8) -> *mut c_void;
    pub(crate) fn fflush(f: *mut c_void) -> i32;
    pub(crate) fn strerror(code: i32) -> *mut u8;
    #[cfg(not(windows))]
    pub(crate) fn lseek(fd: i32, offset: i64, whence: i32) -> i64;
    #[cfg(windows)]
    #[link_name = "_lseeki64"]
    pub(crate) fn lseek(fd: i32, offset: i64, whence: i32) -> i64;
    #[cfg(unix)]
    pub(crate) fn open(path: *const c_char, flags: i32, ...) -> i32;
    #[cfg(unix)]
    pub(crate) fn ptsname(fd: i32) -> *const u8;
    #[cfg(unix)]
    pub(crate) fn ioctl(fd: i32, request: c_ulong, ...) -> i32;
    #[cfg(unix)]
    pub(crate) fn tcsetattr(fd: i32, action: i32, termios: *const c_void) -> i32;
    #[cfg(unix)]
    pub(crate) fn setsid() -> i32;
    #[cfg(unix)]
    pub(crate) fn fork() -> i32;
    #[cfg(unix)]
    pub(crate) fn execvp(path: *const u8, argv: *mut *mut u8) -> i32;
    #[cfg(unix)]
    pub(crate) fn _exit(code: i32) -> !;
    #[cfg(unix)]
    pub(crate) fn waitpid(pid: i32, status: *mut i32, opts: i32) -> i32;
    #[cfg(unix)]
    pub(crate) fn signal(sig: i32, handler: usize) -> usize;
    #[cfg(target_os = "macos")]
    pub(crate) fn cfsetispeed(termios: *mut c_void, speed: c_ulong) -> i32;
    #[cfg(all(unix, not(target_os = "macos")))]
    pub(crate) fn cfsetispeed(termios: *mut c_void, speed: u32) -> i32;
    #[cfg(target_os = "macos")]
    pub(crate) fn cfsetospeed(termios: *mut c_void, speed: c_ulong) -> i32;
    #[cfg(all(unix, not(target_os = "macos")))]
    pub(crate) fn cfsetospeed(termios: *mut c_void, speed: u32) -> i32;
    #[cfg(unix)]
    pub(crate) fn forkpty(
        amaster: *mut i32,
        name: *mut u8,
        termp: *const c_void,
        winp: *const c_void,
    ) -> i32;
    #[cfg(target_os = "macos")]
    pub(crate) fn openpty(
        amaster: *mut i32,
        aslave: *mut i32,
        name: *mut u8,
        termp: *const c_void,
        winp: *const c_void,
    ) -> i32;
    #[cfg(target_os = "macos")]
    pub(crate) fn posix_spawn(
        pid: *mut i32,
        path: *const u8,
        file_actions: *const *mut c_void,
        attrp: *const *mut c_void,
        argv: *const *mut u8,
        envp: *const *mut u8,
    ) -> i32;
    #[cfg(target_os = "macos")]
    pub(crate) fn posix_spawn_file_actions_init(file_actions: *mut *mut c_void) -> i32;
    #[cfg(target_os = "macos")]
    pub(crate) fn posix_spawn_file_actions_destroy(file_actions: *mut *mut c_void) -> i32;
    #[cfg(target_os = "macos")]
    pub(crate) fn posix_spawn_file_actions_addopen(
        file_actions: *mut *mut c_void,
        fd: i32,
        path: *const u8,
        oflag: i32,
        mode: u16,
    ) -> i32;
    #[cfg(target_os = "macos")]
    pub(crate) fn posix_spawn_file_actions_adddup2(
        file_actions: *mut *mut c_void,
        fd: i32,
        newfd: i32,
    ) -> i32;
    #[cfg(target_os = "macos")]
    pub(crate) fn posix_spawn_file_actions_addchdir_np(
        file_actions: *mut *mut c_void,
        path: *const u8,
    ) -> i32;
    #[cfg(target_os = "macos")]
    pub(crate) fn posix_spawnattr_init(attr: *mut *mut c_void) -> i32;
    #[cfg(target_os = "macos")]
    pub(crate) fn posix_spawnattr_destroy(attr: *mut *mut c_void) -> i32;
    #[cfg(target_os = "macos")]
    pub(crate) fn posix_spawnattr_setflags(attr: *mut *mut c_void, flags: i16) -> i32;
    #[cfg(target_os = "macos")]
    pub(crate) fn posix_spawnattr_setsigdefault(
        attr: *mut *mut c_void,
        sigdefault: *const u32,
    ) -> i32;
    #[cfg(all(unix, not(target_os = "macos")))]
    pub(crate) static mut environ: *mut c_void;
    #[cfg(unix)]
    pub(crate) fn gethostname(name: *mut c_char, len: usize) -> i32;
    #[cfg(target_vendor = "apple")]
    pub(crate) fn task_self_trap() -> u32;
    #[cfg(target_vendor = "apple")]
    pub(crate) fn task_policy_set(task: u32, flavor: i32, policy: *const i32, count: u32) -> i32;
    #[cfg(target_vendor = "apple")]
    pub(crate) fn LocaleRefGetPartString(
        locale: *const c_void,
        mask: u32,
        max_len: u32,
        out: *mut u8,
    ) -> i32;
    #[cfg(unix)]
    pub(crate) fn setpwent();
    #[cfg(unix)]
    pub(crate) fn getpwent() -> *mut c_void;
    #[cfg(unix)]
    pub(crate) fn endpwent();
    #[cfg(unix)]
    pub(crate) fn getpwnam(name: *const u8) -> *mut c_void;
    #[cfg(unix)]
    pub(crate) fn getpwuid(uid: u32) -> *mut c_void;
    #[cfg(unix)]
    pub(crate) fn readlink(path: *const u8, out: *mut u8, len: usize) -> isize;
    pub(crate) fn dup2(oldfd: i32, newfd: i32) -> i32;
    pub(crate) fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    pub(crate) fn freopen(
        path: *const c_char,
        mode: *const c_char,
        stream: *mut c_void,
    ) -> *mut c_void;
    #[cfg_attr(target_os = "macos", link_name = "__stdoutp")]
    pub(crate) static stdout: *mut c_void;
    pub(crate) fn setbuf(stream: *mut c_void, buf: *mut c_char);
    #[cfg(unix)]
    pub(crate) fn tcdrain(fd: c_int) -> c_int;
    #[cfg(target_os = "linux")]
    pub(crate) fn listxattr(path: *const u8, list: *mut u8, size: usize) -> isize;
    #[cfg(target_os = "linux")]
    pub(crate) fn getxattr(path: *const u8, name: *const u8, value: *mut u8, size: usize) -> isize;
    #[cfg(target_os = "linux")]
    pub(crate) fn setxattr(
        path: *const u8,
        name: *const u8,
        value: *const u8,
        size: usize,
        flags: i32,
    ) -> i32;
    #[cfg(target_os = "dragonfly")]
    pub(crate) fn __error() -> *mut i32;
    #[cfg(any(target_os = "openbsd", target_os = "netbsd"))]
    pub(crate) fn __errno() -> *mut i32;
    #[cfg(windows)]
    #[link_name = "_dup"]
    pub(crate) fn dup(fd: i32) -> i32;
    #[cfg(unix)]
    pub(crate) fn read(fd: i32, buf: *mut c_void, len: usize) -> isize;
    #[cfg(unix)]
    pub(crate) fn write(fd: i32, buf: *const c_void, len: usize) -> isize;
    #[cfg(unix)]
    pub(crate) fn readv(fd: i32, iov: *mut Iovec, n: i32) -> isize;
    #[cfg(windows)]
    pub(crate) fn _read(fd: i32, buf: *mut u8, len: u32) -> i32;
    #[cfg(windows)]
    pub(crate) fn _write(fd: i32, buf: *const u8, len: u32) -> i32;
    #[cfg(windows)]
    pub(crate) fn _open_osfhandle(handle: isize, flags: i32) -> i32;
    #[cfg(windows)]
    pub(crate) fn _get_osfhandle(fd: i32) -> isize;
    #[cfg(windows)]
    pub(crate) fn _close(fd: i32) -> i32;
    #[cfg(windows)]
    pub(crate) fn _getdrive() -> i32;
    pub(crate) fn fgetc(stream: *mut c_void) -> i32;
    pub(crate) fn fputc(byte: i32, stream: *mut c_void) -> i32;
    pub(crate) fn fgets(buf: *mut u8, size: i32, stream: *mut c_void) -> *mut u8;
    pub(crate) fn ferror(stream: *mut c_void) -> i32;
    pub(crate) fn feof(stream: *mut c_void) -> i32;
    pub(crate) fn rewind(stream: *mut c_void);
    #[cfg(unix)]
    pub(crate) fn umask(mask: u16) -> u16;
    #[cfg(unix)]
    pub(crate) fn opendir(path: *const u8) -> *mut c_void;
    #[cfg(unix)]
    pub(crate) fn dirfd(dirp: *mut c_void) -> i32;
    #[cfg(unix)]
    pub(crate) fn flock(fd: i32, op: i32) -> i32;
    #[cfg(unix)]
    pub(crate) fn closedir(dirp: *mut c_void) -> i32;
    #[cfg(unix)]
    pub(crate) fn symlink(target: *const u8, linkpath: *const u8) -> i32;
    pub(crate) fn getnameinfo(
        addr: *const c_void,
        addrlen: u32,
        host: *mut c_char,
        hostlen: u32,
        serv: *mut c_char,
        servlen: u32,
        flags: i32,
    ) -> i32;
}

// `pthread_exit` force-unwinds the calling thread, so it keeps the `C-unwind` ABI its callers
// declared.
#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    pub(crate) fn pthread_exit(value: *mut c_void) -> !;
}

// `execinfo.h` (`logging` stack capture).
#[cfg(unix)]
unsafe extern "C" {
    #[allow(dead_code)]
    pub(crate) fn backtrace(array: *mut *mut c_void, size: c_int) -> c_int;
}

// Consolidated libc declarations moved from os_pty/os_proc/os_signal/os_time/tag/ex_session.
#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C" {
    #[cfg(unix)]
    pub(crate) fn mmap(
        addr: *mut c_void,
        len: usize,
        prot: c_int,
        flags: c_int,
        fd: c_int,
        offset: i64,
    ) -> *mut c_void;
    #[cfg(unix)]
    pub(crate) fn munmap(addr: *mut c_void, len: usize) -> c_int;
    #[cfg(feature = "steel")]
    pub(crate) fn mi_collect(force: bool);
    #[cfg(feature = "steel")]
    pub(crate) fn mi_option_set(option: i32, value: core::ffi::c_long);
    #[cfg(all(test, feature = "steel"))]
    pub(crate) fn mi_option_get(option: i32) -> core::ffi::c_long;
    pub(crate) fn strpbrk(text: *const u8, accept: *const u8) -> *mut u8;
    pub(crate) fn putc(character: i32, file: *mut c_void) -> i32;
    #[cfg(not(windows))]
    pub(crate) fn killpg(pid: i32, signal: i32) -> i32;
    #[cfg(not(windows))]
    pub(crate) fn poll(fds: *mut c_void, count: c_ulong, timeout: i32) -> i32;
    #[cfg(any(
        target_vendor = "apple",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "dragonfly"
    ))]
    pub(crate) fn sysctl(
        mib: *const i32,
        count: u32,
        old: *mut c_void,
        len: *mut usize,
        new: *mut c_void,
        new_len: usize,
    ) -> i32;
    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub(crate) fn fscanf(file: *mut c_void, format: *const u8, ...) -> i32;
    #[cfg(not(windows))]
    pub(crate) fn sigemptyset(set: *mut c_void) -> i32;
    #[cfg(not(windows))]
    pub(crate) fn pthread_sigmask(how: i32, set: *const c_void, oldset: *mut c_void) -> i32;
    #[cfg(unix)]
    pub(crate) fn pthread_self() -> usize;
    #[cfg(unix)]
    pub(crate) fn pthread_equal(t1: usize, t2: usize) -> c_int;
    #[cfg(unix)]
    pub(crate) fn pthread_create(
        thread: *mut usize,
        attr: *const c_void,
        start_routine: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
        arg: *mut c_void,
    ) -> c_int;
    #[cfg(unix)]
    pub(crate) fn pthread_join(thread: usize, retval: *mut *mut c_void) -> c_int;
    #[cfg(unix)]
    pub(crate) fn pthread_detach(thread: usize) -> c_int;
    #[cfg(unix)]
    pub(crate) fn pthread_attr_init(attr: *mut c_void) -> c_int;
    #[cfg(unix)]
    pub(crate) fn pthread_attr_destroy(attr: *mut c_void) -> c_int;
    #[cfg(unix)]
    pub(crate) fn pthread_attr_setstacksize(attr: *mut c_void, stacksize: usize) -> c_int;
    #[cfg(unix)]
    pub(crate) fn pthread_mutex_init(mutex: *mut c_void, attr: *const c_void) -> c_int;
    #[cfg(unix)]
    pub(crate) fn pthread_mutex_destroy(mutex: *mut c_void) -> c_int;
    #[cfg(unix)]
    pub(crate) fn pthread_mutex_lock(mutex: *mut c_void) -> c_int;
    #[cfg(unix)]
    pub(crate) fn pthread_mutex_unlock(mutex: *mut c_void) -> c_int;
    #[cfg(unix)]
    pub(crate) fn pthread_getschedparam(
        thread: usize,
        policy: *mut c_int,
        param: *mut c_void,
    ) -> c_int;
    #[cfg(unix)]
    pub(crate) fn pthread_setschedparam(
        thread: usize,
        policy: c_int,
        param: *const c_void,
    ) -> c_int;
    #[cfg(unix)]
    pub(crate) fn sched_get_priority_min(policy: c_int) -> c_int;
    #[cfg(unix)]
    pub(crate) fn sched_get_priority_max(policy: c_int) -> c_int;
    #[cfg(unix)]
    pub(crate) fn pthread_getname_np(thread: usize, name: *mut c_char, len: usize) -> c_int;
    #[cfg(target_os = "macos")]
    pub(crate) fn pthread_setname_np(name: *const c_char) -> c_int;
    #[cfg(target_os = "linux")]
    pub(crate) fn pthread_setname_np(thread: usize, name: *const c_char) -> c_int;
    #[cfg(target_os = "linux")]
    pub(crate) fn sched_getcpu() -> c_int;
    #[cfg(target_os = "linux")]
    pub(crate) fn pthread_getaffinity_np(
        thread: usize,
        cpusetsize: usize,
        cpuset: *mut c_void,
    ) -> c_int;
    #[cfg(target_os = "linux")]
    pub(crate) fn pthread_setaffinity_np(
        thread: usize,
        cpusetsize: usize,
        cpuset: *const c_void,
    ) -> c_int;
    #[cfg(unix)]
    pub(crate) fn pipe(fds: *mut c_int) -> c_int;
    #[cfg(unix)]
    pub(crate) fn socketpair(domain: c_int, kind: c_int, protocol: c_int, sv: *mut c_int) -> c_int;
    #[cfg(unix)]
    pub(crate) fn isatty(fd: c_int) -> c_int;
    #[cfg(unix)]
    pub(crate) fn getsockopt(
        socket: c_int,
        level: c_int,
        name: c_int,
        value: *mut c_void,
        option_len: *mut u32,
    ) -> c_int;
    #[cfg(unix)]
    pub(crate) fn setsockopt(
        socket: c_int,
        level: c_int,
        name: c_int,
        value: *const c_void,
        option_len: u32,
    ) -> c_int;
    #[cfg(unix)]
    pub(crate) fn getsockname(socket: c_int, address: *mut c_void, address_len: *mut u32) -> c_int;
    #[cfg(target_os = "macos")]
    pub(crate) fn arc4random_buf(buf: *mut c_void, nbytes: usize);
    #[cfg(unix)]
    pub(crate) fn tzset();
    #[cfg(unix)]
    pub(crate) fn localtime_r(clock: *const i64, result: *mut c_void) -> *mut c_void;
    #[cfg(unix)]
    pub(crate) fn strptime(input: *const u8, fmt: *const u8, out: *mut c_void) -> *mut u8;
    #[cfg(windows)]
    pub(crate) fn _time64(t: *mut i64) -> i64;
    #[cfg(windows)]
    pub(crate) fn _localtime64(clock: *const i64) -> *mut c_void;
    pub(crate) fn vsnprintf(
        out: *mut u8,
        size: usize,
        format: *const u8,
        args: core::ffi::VaList<'_>,
    ) -> i32;
    pub(crate) fn setvbuf(file: *mut c_void, buffer: *mut u8, mode: i32, size: usize) -> i32;
    pub(crate) fn isdigit(c: i32) -> i32;
    pub(crate) fn ungetc(c: i32, fd: *mut c_void) -> i32;
    #[cfg(unix)]
    pub(crate) fn ftello(stream: *mut c_void) -> i64;
    #[cfg(windows)]
    pub(crate) fn _ftelli64(stream: *mut c_void) -> i64;
    #[cfg(target_os = "macos")]
    pub(crate) fn kqueue() -> c_int;
    #[cfg(target_os = "macos")]
    pub(crate) fn kevent(
        kq: c_int,
        changelist: *const c_void,
        nchanges: c_int,
        eventlist: *mut c_void,
        nevents: c_int,
        timeout: *const c_void,
    ) -> c_int;
    #[cfg(target_os = "linux")]
    pub(crate) fn epoll_create1(flags: c_int) -> c_int;
    #[cfg(target_os = "linux")]
    pub(crate) fn epoll_ctl(epfd: c_int, op: c_int, fd: c_int, event: *mut c_void) -> c_int;
    #[cfg(target_os = "linux")]
    pub(crate) fn epoll_wait(
        epfd: c_int,
        events: *mut c_void,
        maxevents: c_int,
        timeout: c_int,
    ) -> c_int;
    // Consolidated libuv native stateless OS / IP / dl bindings.
    #[cfg(unix)]
    pub(crate) fn if_nametoindex(ifname: *const c_char) -> u32;
    #[cfg(unix)]
    pub(crate) fn if_indextoname(ifindex: c_uint, ifname: *mut c_char) -> *mut c_char;
    #[cfg(unix)]
    pub(crate) fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
    #[cfg(unix)]
    pub(crate) fn dlclose(handle: *mut c_void) -> c_int;
    #[cfg(unix)]
    pub(crate) fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    #[cfg(unix)]
    pub(crate) fn dlerror() -> *const c_char;
    pub(crate) fn strdup(s: *const c_char) -> *mut c_char;
    #[cfg(unix)]
    pub(crate) fn clock_gettime(clk_id: c_int, tp: *mut c_void) -> c_int;
    #[cfg(unix)]
    pub(crate) fn gettimeofday(tv: *mut c_void, tz: *mut c_void) -> c_int;
    #[cfg(unix)]
    pub(crate) fn getcwd(buf: *mut c_char, size: usize) -> *mut c_char;
    #[cfg(unix)]
    pub(crate) fn chdir(path: *const c_char) -> c_int;
    #[cfg(unix)]
    pub(crate) fn getpid() -> c_int;
    #[cfg(unix)]
    pub(crate) fn getppid() -> c_int;
    pub(crate) fn getenv(name: *const c_char) -> *const c_char;
    #[cfg(unix)]
    pub(crate) fn setenv(name: *const c_char, value: *const c_char, overwrite: c_int) -> c_int;
    #[cfg(unix)]
    pub(crate) fn unsetenv(name: *const c_char) -> c_int;
    #[cfg(unix)]
    pub(crate) fn getloadavg(loadavg: *mut f64, nelem: c_int) -> c_int;
    #[cfg(unix)]
    pub(crate) fn getpriority(which: c_int, who: c_uint) -> c_int;
    #[cfg(unix)]
    pub(crate) fn setpriority(which: c_int, who: c_uint, prio: c_int) -> c_int;
    #[cfg(unix)]
    pub(crate) fn getrusage(who: c_int, usage: *mut c_void) -> c_int;
    #[cfg(unix)]
    pub(crate) fn uname(buf: *mut c_void) -> c_int;
    #[cfg(unix)]
    pub(crate) fn getpwuid_r(
        uid: u32,
        pwd: *mut c_void,
        buf: *mut c_char,
        buflen: usize,
        result: *mut *mut c_void,
    ) -> c_int;
    #[cfg(unix)]
    pub(crate) fn realpath(path: *const c_char, resolved: *mut c_char) -> *mut c_char;
    #[cfg(unix)]
    pub(crate) fn sysconf(name: c_int) -> c_long;
    #[cfg(target_os = "macos")]
    pub(crate) fn clock_gettime_nsec_np(clk_id: c_int) -> u64;
    #[cfg(target_os = "macos")]
    pub(crate) fn _NSGetExecutablePath(buf: *mut c_char, bufsize: *mut u32) -> c_int;
    #[cfg(target_os = "macos")]
    pub(crate) fn mach_host_self() -> c_uint;
    #[cfg(target_os = "macos")]
    pub(crate) fn host_statistics64(
        host: c_uint,
        flavor: c_int,
        info: *mut c_void,
        count: *mut c_uint,
    ) -> c_int;
    #[cfg(target_os = "macos")]
    pub(crate) fn task_info(
        task: c_uint,
        flavor: c_uint,
        info: *mut c_void,
        count: *mut c_uint,
    ) -> c_int;
    #[cfg(target_os = "macos")]
    pub(crate) fn mach_thread_self() -> c_uint;
    #[cfg(target_os = "macos")]
    pub(crate) fn thread_info(
        target_act: c_uint,
        flavor: c_uint,
        info: *mut c_void,
        count: *mut c_uint,
    ) -> c_int;
    #[cfg(target_os = "macos")]
    pub(crate) fn mach_port_deallocate(task: c_uint, name: c_uint) -> c_int;
}
