//! Retired C entry points for `upstream/neovim/src/nvim/os/os_win_console.c`.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::imp::{
    reovim_os_clear_hwnd, reovim_os_enable_ctrl_c, reovim_os_icon_init, reovim_os_icon_reset,
    reovim_os_open_conin_fd, reovim_os_replace_stdin_to_conin,
    reovim_os_replace_stdout_and_stderr_to_conout, reovim_os_swap_to_hidden_console,
    reovim_os_title_reset, reovim_os_title_save, reovim_os_tty_guess_term,
};

const MAXPATHL: usize = 4096;
const UV_TTY_SUPPORTED: i32 = 0;

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_enable_ctrl_c() {
    unsafe { reovim_os_enable_ctrl_c() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_open_conin_fd() -> i32 {
    unsafe { reovim_os_open_conin_fd() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_clear_hwnd() {
    unsafe { reovim_os_clear_hwnd() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_replace_stdin_to_conin() {
    unsafe { reovim_os_replace_stdin_to_conin() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_replace_stdout_and_stderr_to_conout() {
    unsafe { reovim_os_replace_stdout_and_stderr_to_conout() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_swap_to_hidden_console() {
    unsafe { reovim_os_swap_to_hidden_console() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_icon_reset() {
    unsafe { reovim_os_icon_reset() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_icon_init() {
    unsafe {
        reovim_os_icon_init(
            (&raw mut crate::startup::globals_retired::NameBuff).cast(),
            MAXPATHL,
        )
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_title_save() {
    unsafe { reovim_os_title_save() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_title_reset() {
    unsafe { reovim_os_title_reset() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_tty_guess_term(term: *mut *const u8, out_fd: i32) {
    unsafe { reovim_os_tty_guess_term(term, out_fd, UV_TTY_SUPPORTED) }
}
