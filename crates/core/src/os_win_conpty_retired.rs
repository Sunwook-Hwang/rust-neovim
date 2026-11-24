//! Retired C entry points and globals for `upstream/neovim/src/nvim/os/pty_conpty_win.c`.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::imp::{
    Close, Create, Handle, Layout, Resize, reovim_os_conpty_free, reovim_os_conpty_init,
    reovim_os_conpty_set_size, reovim_os_conpty_spawn, reovim_os_dyn_conpty_init,
    reovim_os_has_conpty_working,
};

#[unsafe(no_mangle)]
pub static mut pCreatePseudoConsole: Option<Create> = None;

#[unsafe(no_mangle)]
pub static mut pResizePseudoConsole: Option<Resize> = None;

#[unsafe(no_mangle)]
pub static mut pClosePseudoConsole: Option<Close> = None;

// 64-bit Windows (`x86_64-pc-windows-msvc` / `aarch64-pc-windows-msvc`) layout:
// - `STARTUPINFOW` is 104 bytes (align 8)
// - `STARTUPINFOEXW` is 112 bytes with `lpAttributeList` at offset 104
// - `conpty_t { HPCON pty; STARTUPINFOEXW si_ex; }` is 120 bytes with `si_ex` at offset 8
//   and `si_ex.lpAttributeList` at offset 112.
#[unsafe(no_mangle)]
pub static reovim_conpty_layout: Layout = Layout {
    size: 120,         // sizeof(conpty_t)
    startup: 8,        // offsetof(conpty_t, si_ex)
    startup_size: 112, // sizeof(STARTUPINFOEXW)
    attributes: 112,   // offsetof(conpty_t, si_ex.lpAttributeList)
};

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_has_conpty_working() -> bool {
    unsafe { reovim_os_has_conpty_working() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_dyn_conpty_init() -> i32 {
    unsafe { reovim_os_dyn_conpty_init() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_conpty_init(
    in_name: *mut *mut u8,
    out_name: *mut *mut u8,
    width: u16,
    height: u16,
) -> Handle {
    unsafe { reovim_os_conpty_init(in_name, out_name, width, height) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_conpty_spawn(
    conpty_object: Handle,
    proc_handle: *mut Handle,
    name: *const u16,
    cmd_line: *mut u16,
    cwd: *const u16,
    env: *mut u16,
) -> bool {
    unsafe { reovim_os_conpty_spawn(conpty_object, proc_handle, name, cmd_line, cwd, env) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_conpty_set_size(conpty_object: Handle, width: u16, height: u16) {
    unsafe { reovim_os_conpty_set_size(conpty_object, width, height) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_conpty_free(data: Handle) {
    unsafe { reovim_os_conpty_free(data) }
}
