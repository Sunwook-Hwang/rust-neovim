//! Command line and startup decisions from main.c.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

mod buffers;
mod commands;
mod config;
mod diagnostics;
mod early;
mod entry;
pub use reovim_base::globals_retired;
pub mod main_retired;
mod params;
mod remote;
mod scan;
pub mod shutdown;
mod windows;

pub(crate) use crate::event::lifecycle::leave::getout;

use core::ffi::{c_char, c_int};
use core::slice;
use core::sync::atomic::{AtomicBool, Ordering};

use crate::ffi::libc_ext::atoi;

static BUILD_CACHE: AtomicBool = AtomicBool::new(false);

/// `--build-cache`: this process only runs the startup headless to fill the startup cache.
pub fn build_cache_mode() -> bool {
    BUILD_CACHE.load(Ordering::Relaxed)
}

// Preserve the C runtime's behavior for numbers outside the range of an int.
unsafe fn get_number_arg(text: *const c_char, index: *mut c_int, default: c_int) -> c_int {
    unsafe {
        let mut digit = text.offset(*index as isize);
        if !(*digit as u8).is_ascii_digit() {
            return default;
        }
        let number = atoi(digit.cast());
        while (*digit as u8).is_ascii_digit() {
            *index += 1;
            digit = digit.add(1);
        }
        number
    }
}

#[allow(clippy::too_many_arguments)]
fn edit_stdin(
    explicit: bool,
    headless: bool,
    embedded: bool,
    fd: c_int,
    exmode: bool,
    text: bool,
    tty: bool,
    edit_type: c_int,
    scriptin: *const c_char,
) -> bool {
    explicit
        || (!headless
            && (!embedded || fd > 0)
            && (!exmode || text)
            && !tty
            && edit_type <= 2
            && scriptin.is_null())
}

unsafe fn edit_stdin_params(parmp: *mut params::StartupParams) -> bool {
    unsafe {
        let p = &*parmp;
        edit_stdin(
            p.had_stdin_file,
            *(&raw const globals_retired::headless_mode).cast::<bool>(),
            *(&raw const globals_retired::embedded_mode).cast::<bool>(),
            *(&raw const globals_retired::stdin_fd).cast::<c_int>(),
            *(&raw const globals_retired::exmode_active).cast::<bool>(),
            p.input_istext,
            *(&raw const globals_retired::stdin_isatty).cast::<bool>(),
            p.edit_type,
            p.scriptin,
        )
    }
}

unsafe fn set_window_layout(diff: bool, layout: c_int) -> c_int {
    if diff && layout == 0 {
        if main_retired::diffopt_horizontal() {
            1
        } else {
            2
        }
    } else {
        layout
    }
}

unsafe fn init_startuptime(argc: c_int, argv: *const *const c_char) {
    if argc < 3 {
        return;
    }
    unsafe {
        let args = slice::from_raw_parts(argv.add(1), argc as usize - 1);
        // Both upstream scans omit the final argument, even for --embed.
        let mut options = args.windows(2);
        let embedded = options
            .clone()
            .any(|pair| main_retired::startup_stricmp(pair[0], c"--embed".as_ptr()) == 0);
        if let Some(pair) = options
            .find(|pair| main_retired::startup_stricmp(pair[0], c"--startuptime".as_ptr()) == 0)
        {
            let role = if embedded {
                c"Embedded"
            } else {
                c"Primary (or UI client)"
            };
            main_retired::time_init(pair[1], role.as_ptr());
            main_retired::time_start(c"--- NVIM STARTING ---".as_ptr());
        }
    }
}

unsafe fn check_and_set_isatty() {
    unsafe {
        *(&raw mut globals_retired::stdin_isatty).cast::<bool>() = main_retired::os_isatty(0);
        *(&raw mut globals_retired::stdout_isatty).cast::<bool>() = main_retired::os_isatty(1);
        *(&raw mut globals_retired::stderr_isatty).cast::<bool>() = main_retired::os_isatty(2);
        main_retired::startup_time_msg(c"window checked".as_ptr());
    }
}

#[cfg(feature = "steel")]
pub fn trace_steel_startup(message: &core::ffi::CStr) {
    // SAFETY: The Steel startup cache calls this on the editor thread, and
    // the C string remains live for the duration of the call.
    unsafe { main_retired::startup_time_msg(message.as_ptr()) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::ptr;

    #[test]
    fn window_counts_leave_the_next_option_letter_unconsumed() {
        for (arg, value, end) in [(c"-o123R", 123, 5), (c"-oR", -1, 2), (c"-o", -1, 2)] {
            let mut index = 2;
            assert_eq!(
                unsafe { get_number_arg(arg.as_ptr(), &mut index, -1) },
                value
            );
            assert_eq!(index, end);
        }
    }

    #[test]
    fn explicit_stdin_overrides_script_and_terminal_modes() {
        let decision = |explicit, embedded, fd, tty, edit_type, script| {
            edit_stdin(
                explicit, false, embedded, fd, false, false, tty, edit_type, script,
            )
        };
        assert!(decision(true, true, -1, true, 4, c"-".as_ptr()));
        assert!(decision(false, true, 1, false, 2, ptr::null()));
        assert!(!decision(false, true, 0, false, 2, ptr::null()));
        assert!(!decision(false, false, -1, true, 2, ptr::null()));
        assert!(!decision(false, false, -1, false, 3, ptr::null()));
        assert!(!decision(false, false, -1, false, 2, c"-".as_ptr()));
    }
}
