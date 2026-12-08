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

use core::ffi::{CStr, c_char, c_int};
use core::slice;

fn parse_number_arg(bytes: &[u8], index: &mut usize, default: c_int) -> c_int {
    let start = *index;
    if !bytes.get(start).is_some_and(u8::is_ascii_digit) {
        return default;
    }
    let mut end = start;
    let mut val: i64 = 0;
    while let Some(&b) = bytes.get(end) {
        if !b.is_ascii_digit() {
            break;
        }
        val = val.saturating_mul(10).saturating_add(i64::from(b - b'0'));
        end += 1;
    }
    *index = end;
    val.clamp(i64::from(c_int::MIN), i64::from(c_int::MAX)) as c_int
}

unsafe fn get_number_arg(text: *const c_char, index: *mut c_int, default: c_int) -> c_int {
    // SAFETY: Caller passes a valid NUL-terminated C string and writable `index`.
    unsafe {
        let bytes = CStr::from_ptr(text).to_bytes();
        let mut idx = (*index).max(0) as usize;
        let value = parse_number_arg(bytes, &mut idx, default);
        *index = idx as c_int;
        value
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
            reovim_base::editor_globals::headless_mode(),
            reovim_base::editor_globals::embedded_mode(),
            reovim_base::editor_globals::stdin_fd(),
            reovim_base::editor_globals::exmode_active(),
            p.input_istext,
            reovim_base::editor_globals::stdin_isatty(),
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
        reovim_base::editor_globals::set_stdin_isatty(main_retired::os_isatty(0));
        reovim_base::editor_globals::set_stdout_isatty(main_retired::os_isatty(1));
        *globals_retired::stderr_isatty.get().cast::<bool>() = main_retired::os_isatty(2);
        main_retired::startup_time_msg(c"window checked".as_ptr());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::ptr;

    #[test]
    fn window_counts_leave_the_next_option_letter_unconsumed() {
        for (arg, value, end) in [
            (b"-o123R".as_slice(), 123, 5),
            (b"-oR", -1, 2),
            (b"-o", -1, 2),
        ] {
            let mut index = 2;
            assert_eq!(parse_number_arg(arg, &mut index, -1), value);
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

    #[test]
    fn startup_params_shortmess_and_remote_keys_are_safe() {
        let params = params::StartupParams::for_argv(3, ptr::null_mut());
        assert_eq!(params.argc, 3);
        assert_eq!(params.use_debug_break_level, -1);
        assert_eq!(params.window_count, -1);
        assert_eq!(params.lua_arg0, -1);
        assert!(!params.clean);

        let shm = windows::format_shortmess_with_f(b"ltToOCF");
        assert_eq!(&shm[..8], b"FltToOCF");
        assert_eq!(shm[8], 0);

        let long_input = [b'a'; 120];
        let truncated = windows::format_shortmess_with_f(&long_input);
        assert_eq!(truncated[0], b'F');
        assert_eq!(truncated[98], b'a');
        assert_eq!(truncated[99], 0);

        assert_eq!(
            remote::RemoteReplyKey::from_bytes(b"errmsg"),
            Some(remote::RemoteReplyKey::ErrMsg)
        );
        assert_eq!(
            remote::RemoteReplyKey::from_bytes(b"tabbed")
                .map(remote::RemoteReplyKey::expected_obj_kind),
            Some(1)
        );
        assert_eq!(remote::RemoteReplyKey::from_bytes(b"unknown"), None);
    }
}
