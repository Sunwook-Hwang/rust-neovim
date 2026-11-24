//! PTY allocation on systems without forkpty(3).
use core::{
    ffi::{c_char, c_ulong, c_void},
    ptr,
};

#[repr(C)]
struct Config {
    rdwr: i32,
    noctty: i32,
    flush: i32,
    push: c_ulong,
    setctty: c_ulong,
    setwinsz: c_ulong,
    default_handler: usize,
    chld_signal: unsafe extern "C" fn(usize) -> usize,
    grant_pty: unsafe extern "C" fn(i32) -> i32,
    unlock_pty: unsafe extern "C" fn(i32) -> i32,
}
use crate::ffi::libc_ext::close;

unsafe extern "C" {
    fn open(path: *const c_char, flags: i32, ...) -> i32;
    fn ptsname(fd: i32) -> *const u8;
    fn ioctl(fd: i32, request: c_ulong, ...) -> i32;
    fn tcsetattr(fd: i32, action: i32, termios: *const c_void) -> i32;
    fn setsid() -> i32;
    fn dup2(fd: i32, target: i32) -> i32;
    fn fork() -> i32;
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_vim_openpty(
    master: *mut i32,
    slave: *mut i32,
    termios: *mut c_void,
    winsize: *mut c_void,
    h: &Config,
) -> i32 {
    unsafe {
        let m = open(c"/dev/ptmx".as_ptr().cast(), h.rdwr);
        if m < 0 {
            return -1;
        }
        // grantpt may wait for a child on systems with a setuid grant helper.
        let saved = (h.chld_signal)(h.default_handler);
        let granted = (h.grant_pty)(m);
        (h.chld_signal)(saved);
        let s = if granted < 0 || (h.unlock_pty)(m) < 0 {
            -1
        } else {
            let path = ptsname(m);
            if path.is_null() {
                -1
            } else {
                open(path.cast(), h.rdwr | h.noctty)
            }
        };
        if s < 0 {
            close(m);
            return -1;
        }
        for module in [c"ptem", c"ldterm", c"ttcompat"] {
            ioctl(s, h.push, module.as_ptr());
        }
        if !termios.is_null() {
            tcsetattr(s, h.flush, termios);
        }
        if !winsize.is_null() {
            ioctl(s, h.setwinsz, winsize);
        }
        *master = m;
        *slave = s;
        0
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_vim_login_tty(fd: i32, h: &Config) -> i32 {
    unsafe {
        setsid();
        if ioctl(fd, h.setctty, ptr::null::<c_void>()) < 0 {
            return -1;
        }
        for target in 0..=2 {
            dup2(fd, target);
        }
        if fd > 2 {
            close(fd);
        }
        0
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_vim_forkpty(
    master: *mut i32,
    termios: *mut c_void,
    winsize: *mut c_void,
    h: &Config,
) -> i32 {
    unsafe {
        let (mut m, mut s) = (-1, -1);
        if reovim_vim_openpty(&mut m, &mut s, termios, winsize, h) < 0 {
            return -1;
        }
        let pid = fork();
        match pid {
            -1 => {
                close(m);
                close(s);
            }
            0 => {
                close(m);
                reovim_vim_login_tty(s, h);
            }
            _ => {
                close(s);
                *master = m;
            }
        }
        pid
    }
}
