//! Windows console attachment, terminal detection and saved window state.
use crate::runtime_rs::uv::legacy;
use crate::{allocation::xfree, environment::access::getenv_bytes, filesystem::os_path_exists};
use core::{
    ffi::{CStr, c_void},
    ptr::{self, NonNull},
    sync::atomic::{AtomicPtr, Ordering},
};
use reovim_base::cstr_arg::CStrArg;
use std::sync::Mutex;

type Handle = *mut c_void;

#[repr(transparent)]
#[derive(Clone, Copy)]
struct Hwnd(NonNull<c_void>);

#[repr(transparent)]
#[derive(Clone, Copy)]
struct NullPtr(*mut c_void);

const NULL_PTR: NullPtr = NullPtr(ptr::null_mut());

#[repr(transparent)]
struct ConsoleTitleBuf([u8; 256]);

#[repr(transparent)]
#[derive(Clone, Copy)]
struct ConsoleTitleCap(u32);

const CONSOLE_TITLE_CAP: ConsoleTitleCap = ConsoleTitleCap(256);

static WINDOW: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static SMALL_ICON: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static BIG_ICON: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static ORIGINAL_TITLE: Mutex<ConsoleTitleBuf> = Mutex::new(ConsoleTitleBuf([0; 256]));

#[link(name = "kernel32")]
unsafe extern "system" {
    safe fn GetConsoleWindow() -> Option<Hwnd>;
    safe fn FreeConsole() -> i32;
    safe fn AllocConsole() -> i32;
    safe fn SetConsoleCtrlHandler(handler: NullPtr, add: i32) -> i32;
    safe fn CreateFileA(
        name: CStrArg<'_>,
        access: u32,
        share: u32,
        security: NullPtr,
        creation: u32,
        flags: u32,
        template: NullPtr,
    ) -> Handle;
    safe fn GetConsoleTitleA(dst: &mut ConsoleTitleBuf, len: ConsoleTitleCap) -> u32;
    safe fn SetConsoleTitleA(title: CStrArg<'_>) -> i32;
    fn GetConsoleMode(h: Handle, mode: *mut u32) -> i32;
    fn SetConsoleMode(h: Handle, mode: u32) -> i32;
}
#[link(name = "user32")]
unsafe extern "system" {
    safe fn ShowWindow(window: Hwnd, show: i32) -> i32;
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
    // GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, OPEN_EXISTING
    let h = CreateFileA(CStrArg::new(name), 0xc0000000, 3, NULL_PTR, 3, 0, NULL_PTR);
    debug_assert_ne!(h as isize, -1);
    h
}
pub(crate) extern "C" fn reovim_os_enable_ctrl_c() {
    SetConsoleCtrlHandler(NULL_PTR, 0);
}
pub(crate) extern "C" fn reovim_os_open_conin_fd() -> i32 {
    let fd = _open_osfhandle(device(c"CONIN$") as isize, 0);
    debug_assert_ne!(fd, -1);
    fd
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
    FreeConsole();
    AllocConsole();
    if let Some(window) = GetConsoleWindow() {
        ShowWindow(window, 0);
    }
    reovim_os_enable_ctrl_c();
    reovim_os_replace_stdin_to_conin();
    reovim_os_replace_stdout_and_stderr_to_conout();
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
    let window = GetConsoleWindow().map_or(ptr::null_mut(), |w| w.0.as_ptr());
    WINDOW.store(window, Ordering::Relaxed);
    if window.is_null() {
        return;
    }
    unsafe {
        if let Some(runtime) = getenv_bytes(c"VIMRUNTIME") {
            let icon = [runtime.as_slice(), b"/neovim.ico"].concat();
            reovim_base::text::strlcpy_bytes(core::slice::from_raw_parts_mut(buffer, size), &icon);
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
                        CStr::from_ptr(buffer.cast()).to_string_lossy()
                    ),
                );
            }
        }
    }
}
pub(crate) extern "C" fn reovim_os_title_save() {
    let mut title = ORIGINAL_TITLE.lock().unwrap_or_else(|e| e.into_inner());
    GetConsoleTitleA(&mut title, CONSOLE_TITLE_CAP);
    title.0[255] = 0;
}
pub(crate) extern "C" fn reovim_os_title_reset() {
    let title = ORIGINAL_TITLE.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(text) = CStr::from_bytes_until_nul(&title.0) {
        SetConsoleTitleA(CStrArg::new(text));
    }
}
pub(crate) unsafe extern "C" fn reovim_os_tty_guess_term(
    term: *mut *const u8,
    out: i32,
    supported: i32,
) {
    unsafe {
        let conemu = getenv_bytes(c"ConEmuANSI").as_deref() == Some(b"ON".as_slice());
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
