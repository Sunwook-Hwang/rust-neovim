//! Windows console attachment, terminal detection and saved window state.
use crate::environment::access::getenv_bytes;
use crate::runtime_rs::uv::legacy;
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
struct Hicon(NonNull<c_void>);

#[repr(transparent)]
#[derive(Clone, Copy)]
struct ConsoleHandle(isize);

#[repr(u32)]
#[derive(Clone, Copy)]
enum WmSetIcon {
    SetIcon = 0x80,
}

#[repr(usize)]
#[derive(Clone, Copy)]
enum IconKind {
    Small = 0,
    Big = 1,
}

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
    safe fn GetConsoleMode(h: ConsoleHandle, mode: &mut u32) -> i32;
    safe fn SetConsoleMode(h: ConsoleHandle, mode: u32) -> i32;
}
#[link(name = "user32")]
unsafe extern "system" {
    safe fn ShowWindow(window: Hwnd, show: i32) -> i32;
    #[link_name = "SendMessageA"]
    safe fn send_set_icon(window: Hwnd, message: WmSetIcon, kind: IconKind, icon: Hicon) -> isize;
}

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
pub extern "C" fn reovim_os_open_conin_fd() -> i32 {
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
pub(crate) extern "C" fn reovim_os_icon_reset() {
    if let Some(window) = NonNull::new(WINDOW.load(Ordering::Relaxed)).map(Hwnd) {
        for (kind, slot) in [(IconKind::Small, &SMALL_ICON), (IconKind::Big, &BIG_ICON)] {
            if let Some(icon) = NonNull::new(slot.load(Ordering::Relaxed)).map(Hicon) {
                send_set_icon(window, WmSetIcon::SetIcon, kind, icon);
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
pub fn reovim_os_tty_guess_term(out: i32, supported: i32) -> &'static CStr {
    let conemu = getenv_bytes(c"ConEmuANSI").as_deref() == Some(b"ON".as_slice());
    let h = _get_osfhandle(out);
    let mut mode = 0;
    let vtp = h != -1
        && GetConsoleMode(ConsoleHandle(h), &mut mode) != 0
        && SetConsoleMode(ConsoleHandle(h), mode | 4) != 0;
    if conemu {
        legacy::set_tty_vterm_state(supported);
    }
    if vtp {
        c"vtpcon"
    } else if conemu {
        c"conemu"
    } else {
        c"win32con"
    }
}
