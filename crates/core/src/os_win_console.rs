//! Windows console attachment, terminal detection and saved window state.
use crate::{
    allocation::{AllocationHost, reovim_xfree},
    environment::{reovim_os_getenv, reovim_os_getenv_noalloc},
    filesystem::reovim_os_path_exists,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

type Handle = *mut c_void;
static mut WINDOW: Handle = ptr::null_mut();
static mut SMALL_ICON: Handle = ptr::null_mut();
static mut BIG_ICON: Handle = ptr::null_mut();
static mut ORIGINAL_TITLE: [u8; 256] = [0; 256];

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
unsafe extern "C" {
    static reovim_allocation_host: AllocationHost;
    fn _open_osfhandle(handle: isize, flags: i32) -> i32;
    fn _get_osfhandle(fd: i32) -> isize;
    fn _close(fd: i32) -> i32;
    fn uv_tty_set_vterm_state(state: i32);
    fn snprintf(dst: *mut u8, len: usize, fmt: *const u8, ...) -> i32;
    fn logmsg(
        level: i32,
        context: *const u8,
        function: *const u8,
        line: i32,
        eol: bool,
        fmt: *const u8,
        ...
    ) -> bool;
}
unsafe fn device(name: &CStr) -> Handle {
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
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_enable_ctrl_c() {
    unsafe {
        SetConsoleCtrlHandler(None, 0);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_open_conin_fd() -> i32 {
    unsafe {
        let fd = _open_osfhandle(device(c"CONIN$") as isize, 0);
        debug_assert_ne!(fd, -1);
        fd
    }
}
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_os_replace_stdin_to_conin() {
    unsafe {
        _close(0);
        let fd = reovim_os_open_conin_fd();
        debug_assert_eq!(fd, 0);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_replace_stdout_and_stderr_to_conout() {
    unsafe {
        let h = device(c"CONOUT$");
        for target in [1, 2] {
            _close(target);
            let fd = _open_osfhandle(h as isize, 0);
            debug_assert_eq!(fd, target);
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_swap_to_hidden_console() {
    unsafe {
        FreeConsole();
        AllocConsole();
        ShowWindow(GetConsoleWindow(), 0);
        reovim_os_enable_ctrl_c();
        reovim_os_replace_stdin_to_conin();
        reovim_os_replace_stdout_and_stderr_to_conout();
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_clear_hwnd() {
    unsafe {
        WINDOW = ptr::null_mut();
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_icon_reset() {
    unsafe {
        if !WINDOW.is_null() {
            for (kind, icon) in [(0, SMALL_ICON), (1, BIG_ICON)] {
                if !icon.is_null() {
                    SendMessageA(WINDOW, 0x80, kind, icon as isize);
                }
            }
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_icon_init(buffer: *mut u8, size: usize) {
    unsafe {
        WINDOW = GetConsoleWindow();
        if WINDOW.is_null() {
            return;
        }
        let runtime = reovim_os_getenv(c"VIMRUNTIME".as_ptr().cast());
        if !runtime.is_null() {
            snprintf(buffer, size, c"%s/neovim.ico".as_ptr().cast(), runtime);
            if reovim_os_path_exists(buffer) {
                let icon = LoadImageA(ptr::null_mut(), buffer, 1, 64, 64, 0x1010);
                SMALL_ICON = SendMessageA(WINDOW, 0x80, 0, icon as isize) as Handle;
                BIG_ICON = SendMessageA(WINDOW, 0x80, 1, icon as isize) as Handle;
            } else {
                logmsg(
                    3,
                    ptr::null(),
                    c"os_icon_init".as_ptr().cast(),
                    line!() as i32,
                    true,
                    c"neovim.ico not found: %s".as_ptr().cast(),
                    buffer,
                );
            }
            reovim_xfree(runtime.cast(), &raw const reovim_allocation_host);
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_title_save() {
    unsafe {
        GetConsoleTitleA((&raw mut ORIGINAL_TITLE).cast(), 256);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_title_reset() {
    unsafe {
        SetConsoleTitleA((&raw const ORIGINAL_TITLE).cast());
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_tty_guess_term(term: *mut *const u8, out: i32, supported: i32) {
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
            uv_tty_set_vterm_state(supported);
        }
    }
}
