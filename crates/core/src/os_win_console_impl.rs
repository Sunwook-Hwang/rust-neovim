//! Windows console attachment, terminal detection and saved window state.
use crate::runtime_rs::uv::legacy;
use crate::{
    allocation::xfree,
    environment::{reovim_os_getenv, reovim_os_getenv_noalloc},
    filesystem::os_path_exists,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
    sync::atomic::{AtomicPtr, Ordering},
};
use std::sync::Mutex;

type Handle = *mut c_void;
static WINDOW: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static SMALL_ICON: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static BIG_ICON: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static ORIGINAL_TITLE: Mutex<[u8; 256]> = Mutex::new([0; 256]);

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetConsoleWindow() -> Handle;
    fn FreeConsole() -> i32;
    fn AllocConsole() -> i32;
    fn SetConsoleCtrlHandler(
        handler: Option<unsafe extern "system" fn(u32) -> i32>,
        add: i32,
    ) -> i32;
    fn CreateFileA(
        name: *const u8,
        access: u32,
        share: u32,
        security: *mut c_void,
        creation: u32,
        flags: u32,
        template: Handle,
    ) -> Handle;
    fn GetConsoleTitleA(dst: *mut u8, len: u32) -> u32;
    fn SetConsoleTitleA(title: *const u8) -> i32;
    fn GetConsoleMode(h: Handle, mode: *mut u32) -> i32;
    fn SetConsoleMode(h: Handle, mode: u32) -> i32;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn ShowWindow(window: Handle, show: i32) -> i32;
    fn LoadImageA(
        instance: Handle,
        name: *const u8,
        kind: u32,
        x: i32,
        y: i32,
        flags: u32,
    ) -> Handle;
    fn SendMessageA(window: Handle, message: u32, what: usize, icon: isize) -> isize;
}
use crate::ffi::libc_ext::snprintf;

use crate::ffi::libc_ext::{_close, _get_osfhandle, _open_osfhandle};
fn device(name: &CStr) -> Handle {
    unsafe {
        // GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, OPEN_EXISTING
        let h = CreateFileA(
            name.as_ptr().cast(),
            0xc0000000,
            3,
            ptr::null_mut(),
            3,
            0,
            ptr::null_mut(),
        );
        debug_assert_ne!(h as isize, -1);
        h
    }
}
pub(crate) extern "C" fn reovim_os_enable_ctrl_c() {
    unsafe {
        SetConsoleCtrlHandler(None, 0);
    }
}
pub(crate) extern "C" fn reovim_os_open_conin_fd() -> i32 {
    unsafe {
        let fd = _open_osfhandle(device(c"CONIN$") as isize, 0);
        debug_assert_ne!(fd, -1);
        fd
    }
}
pub(crate) extern "C" fn reovim_os_replace_stdin_to_conin() {
    // SAFETY: plain CRT calls on descriptor 0, which belongs to the whole process.
    unsafe {
        _close(0);
        let fd = reovim_os_open_conin_fd();
        debug_assert_eq!(fd, 0);
    }
}
pub(crate) extern "C" fn reovim_os_replace_stdout_and_stderr_to_conout() {
    unsafe {
        let h = device(c"CONOUT$");
        for target in [1, 2] {
            _close(target);
            let fd = _open_osfhandle(h as isize, 0);
            debug_assert_eq!(fd, target);
        }
    }
}
pub(crate) extern "C" fn reovim_os_swap_to_hidden_console() {
    unsafe {
        FreeConsole();
        AllocConsole();
        ShowWindow(GetConsoleWindow(), 0);
        reovim_os_enable_ctrl_c();
        reovim_os_replace_stdin_to_conin();
        reovim_os_replace_stdout_and_stderr_to_conout();
    }
}
pub(crate) extern "C" fn reovim_os_clear_hwnd() {
    WINDOW.store(ptr::null_mut(), Ordering::Relaxed);
}
pub(crate) unsafe extern "C" fn reovim_os_icon_reset() {
    let window = WINDOW.load(Ordering::Relaxed);
    unsafe {
        if !window.is_null() {
            for (kind, slot) in [(0, &SMALL_ICON), (1, &BIG_ICON)] {
                let icon = slot.load(Ordering::Relaxed);
                if !icon.is_null() {
                    SendMessageA(window, 0x80, kind, icon as isize);
                }
            }
        }
    }
}
pub(crate) unsafe extern "C" fn reovim_os_icon_init(buffer: *mut u8, size: usize) {
    unsafe {
        let window = GetConsoleWindow();
        WINDOW.store(window, Ordering::Relaxed);
        if window.is_null() {
            return;
        }
        let runtime = reovim_os_getenv(c"VIMRUNTIME".as_ptr().cast());
        if !runtime.is_null() {
            snprintf(buffer, size, c"%s/neovim.ico".as_ptr().cast(), runtime);
            if os_path_exists(CStr::from_ptr(buffer.cast())) {
                let icon = LoadImageA(ptr::null_mut(), buffer, 1, 64, 64, 0x1010);
                let small = SendMessageA(window, 0x80, 0, icon as isize) as Handle;
                let big = SendMessageA(window, 0x80, 1, icon as isize) as Handle;
                SMALL_ICON.store(small, Ordering::Relaxed);
                BIG_ICON.store(big, Ordering::Relaxed);
            } else {
                crate::logging::log_line(
                    3,
                    c"os_icon_init",
                    line!(),
                    true,
                    format_args!(
                        "neovim.ico not found: {}",
                        crate::logging::cstr_lossy(buffer)
                    ),
                );
            }
            xfree(runtime.cast());
        }
    }
}
pub(crate) extern "C" fn reovim_os_title_save() {
    let mut title = ORIGINAL_TITLE.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: `title` is a writable 256-byte buffer.
    unsafe {
        GetConsoleTitleA(title.as_mut_ptr(), title.len() as u32);
    }
}
pub(crate) unsafe extern "C" fn reovim_os_title_reset() {
    let title = ORIGINAL_TITLE.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: `title` is a NUL-terminated 256-byte buffer.
    unsafe {
        SetConsoleTitleA(title.as_ptr());
    }
}
pub(crate) unsafe extern "C" fn reovim_os_tty_guess_term(
    term: *mut *const u8,
    out: i32,
    supported: i32,
) {
    unsafe {
        let ansi = reovim_os_getenv_noalloc(c"ConEmuANSI".as_ptr().cast());
        let conemu = !ansi.is_null() && CStr::from_ptr(ansi.cast()) == c"ON";
        let h = _get_osfhandle(out);
        let mut mode = 0;
        let vtp = h != -1
            && GetConsoleMode(h as Handle, &mut mode) != 0
            && SetConsoleMode(h as Handle, mode | 4) != 0;
        if (*term).is_null() {
            *term = (if vtp {
                c"vtpcon"
            } else if conemu {
                c"conemu"
            } else {
                c"win32con"
            })
            .as_ptr()
            .cast();
        }
        if conemu {
            legacy::set_tty_vterm_state(supported);
        }
    }
}
