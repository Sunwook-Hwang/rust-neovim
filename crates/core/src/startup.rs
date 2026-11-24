//! Command line and startup decisions from main.c.

mod buffers;
mod commands;
mod config;
mod diagnostics;
mod early;
mod entry;
mod globals_retired;
mod main_retired;
mod params;
mod remote;
mod scan;
mod windows;

pub(crate) use crate::event::lifecycle::leave::getout;

use core::ffi::{c_char, c_int};
use core::slice;

unsafe extern "C" {
    fn atoi(text: *const u8) -> c_int;
}

// Preserve the C runtime's behavior for numbers outside the range of an int.
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_get_number_arg(
    text: *const c_char,
    index: *mut c_int,
    default: c_int,
) -> c_int {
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

#[unsafe(no_mangle)]
extern "C" fn reovim_edit_stdin(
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

#[unsafe(no_mangle)]
extern "C" fn reovim_set_window_layout(
    diff: bool,
    layout: c_int,
    horizontal: extern "C" fn() -> bool,
) -> c_int {
    if diff && layout == 0 {
        if horizontal() { 1 } else { 2 }
    } else {
        layout
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_init_startuptime(
    argc: c_int,
    argv: *const *const c_char,
    compare: unsafe extern "C" fn(*const c_char, *const c_char) -> c_int,
    init: unsafe extern "C" fn(*const c_char, *const c_char),
    start: unsafe extern "C" fn(*const c_char),
) {
    if argc < 3 {
        return;
    }
    unsafe {
        let args = slice::from_raw_parts(argv.add(1), argc as usize - 1);
        // Both upstream scans omit the final argument, even for --embed.
        let mut options = args.windows(2);
        let embedded = options
            .clone()
            .any(|pair| compare(pair[0], c"--embed".as_ptr()) == 0);
        if let Some(pair) = options.find(|pair| compare(pair[0], c"--startuptime".as_ptr()) == 0) {
            let role = if embedded {
                c"Embedded"
            } else {
                c"Primary (or UI client)"
            };
            init(pair[1], role.as_ptr());
            start(c"--- NVIM STARTING ---".as_ptr());
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_check_and_set_isatty(
    stdin: *mut bool,
    stdout: *mut bool,
    stderr: *mut bool,
    isatty: extern "C" fn(c_int) -> bool,
    time_msg: extern "C" fn(*const c_char),
) {
    unsafe {
        *stdin = isatty(0);
        *stdout = isatty(1);
        *stderr = isatty(2);
    }
    time_msg(c"window checked".as_ptr());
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
                unsafe { reovim_get_number_arg(arg.as_ptr(), &mut index, -1) },
                value
            );
            assert_eq!(index, end);
        }
    }

    #[test]
    fn explicit_stdin_overrides_script_and_terminal_modes() {
        let decision = |explicit, embedded, fd, tty, edit_type, script| {
            reovim_edit_stdin(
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
