//! Shell command orchestration, v:shell_error and redirected output.
#![allow(dead_code)]
use super::{
    argv::shell_argv,
    io::{read_input, reovim_write_output},
    process::{OutputMode, run_system},
};
use crate::{
    allocation::xfree,
    message,
    os_signal::{reovim_signal_accept_deadly, reovim_signal_reject_deadly},
    upcalls_l4_eval::reovim_upcall_l4e_filter_command as reovim_filter_command,
};
use core::{ffi::CStr, ptr};
use std::{io::Read as _, path::Path};

pub(super) const SHELL_OPT_EXPAND: i32 = 2;
const SHELL_OPT_DO_OUT: i32 = 4;
pub(super) const SHELL_OPT_SILENT: i32 = 8;
const SHELL_OPT_READ: i32 = 16;
const SHELL_OPT_WRITE: i32 = 32;
pub(super) const SHELL_OPT_HIDE_MESS: i32 = 64;
const MODE_EXTERNCMD: i32 = 0x5000;
const PROF_YES: i32 = 1;
const VV_SHELL_ERROR: i32 = 6;
const UI_MESSAGES: i32 = 4;
pub(super) const MAXPATHL: usize = 4096;

pub(super) fn with_path_from_bytes<R>(bytes: &[u8], f: impl FnOnce(&Path) -> R) -> Option<R> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Some(f(Path::new(std::ffi::OsStr::from_bytes(bytes))))
    }
    #[cfg(not(unix))]
    {
        std::str::from_utf8(bytes).ok().map(|s| f(Path::new(s)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadTempError {
    Open,
    Read,
}

fn read_temp_from_path(path: &Path) -> Result<Vec<u8>, ReadTempError> {
    let mut file = std::fs::File::open(path).map_err(|_| ReadTempError::Open)?;
    let mut buf = Vec::new();
    let res = file.read_to_end(&mut buf);
    drop(file);
    let _ = std::fs::remove_file(path);
    res.map_err(|_| ReadTempError::Read)?;
    Ok(buf)
}

pub(super) use crate::filesystem::tempdir::tempname as vim_tempname;
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_write_secure as check_secure;

pub use crate::os_shell::reovim_text_gettext;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ShellIoPlan {
    enter_extern_mode: bool,
    read_input: bool,
    capture_output: bool,
    forward_output: bool,
}

fn plan_shell_io(flags: i32) -> ShellIoPlan {
    let enter_extern_mode = flags & (SHELL_OPT_HIDE_MESS | SHELL_OPT_EXPAND) == 0;
    if !enter_extern_mode {
        return ShellIoPlan {
            enter_extern_mode: false,
            read_input: false,
            capture_output: false,
            forward_output: false,
        };
    }
    let read_input = flags & SHELL_OPT_WRITE != 0;
    let capture_output = flags & SHELL_OPT_READ != 0;
    let forward_output = !capture_output && flags & SHELL_OPT_DO_OUT == 0;
    ShellIoPlan {
        enter_extern_mode: true,
        read_input,
        capture_output,
        forward_output,
    }
}

fn should_report_shell_error(emsg_silent: i32, code: i32, flags: i32) -> bool {
    emsg_silent == 0 && code != 0 && flags & SHELL_OPT_SILENT == 0
}

fn os_call_shell(cmd: Option<&CStr>, flags: i32, extra: Option<&CStr>) -> i32 {
    let previous = reovim_base::live_state::mode_state();
    let plan = plan_shell_io(flags);
    reovim_signal_reject_deadly();
    let input = if plan.enter_extern_mode {
        reovim_base::live_state::replace_mode_state(MODE_EXTERNCMD);
        if plan.read_input {
            read_input()
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };
    let output_mode = if plan.capture_output {
        OutputMode::Collect
    } else if plan.forward_output {
        OutputMode::Forward
    } else {
        OutputMode::Ignore
    };
    let emsg_silent = reovim_base::editor_globals::emsg_silent();
    let words = shell_argv(cmd, extra).into_iter();
    let argv = words
        .map(|word| std::ffi::CString::new(word).unwrap_or_default())
        .collect();
    let (code, mut output) = run_system(argv, input, output_mode, emsg_silent != 0);
    if !output.is_empty() {
        reovim_write_output(&mut output, true);
    }
    let silent_after = reovim_base::editor_globals::emsg_silent();
    if should_report_shell_error(silent_after, code, flags) {
        message::reovim_msg_ext_set_kind(reovim_base::message_kind::MessageKind::ShellRet);
        if !crate::upcalls_l6_ui::reovim_upcall_l6u_has(UI_MESSAGES) {
            message::reovim_msg_putchar(10);
        }
        crate::message::msg_puts_bytes(b"shell returned ");
        message::reovim_msg_outnum(code);
    }
    reovim_base::live_state::replace_mode_state(previous);
    reovim_signal_accept_deadly();
    code
}

/// Runs `cmd`, or the shell itself when there is none, and gives its exit code (`call_shell()`).
pub fn reovim_call_shell(cmd: Option<&CStr>, flags: i32, extra: Option<&CStr>) -> i32 {
    let shell = reovim_base::option_values::SHELL.read();
    if reovim_base::option_values::VERBOSE.get() > 3 {
        message::reovim_verbose_enter();
        message::smsg_fmt(
            0,
            c"Executing command: \"%s\"",
            &[message::FormatArg::Str(cmd.unwrap_or(&shell))],
        );
        message::reovim_msg_putchar(10);
        message::reovim_verbose_leave();
    }
    let mut time = 0;
    if reovim_base::editor_globals::do_profiling() == PROF_YES {
        time = crate::upcalls_features::reovim_upcall_feat_prof_child_enter();
    }
    let code = if shell.is_empty() {
        message::emsg_cstr(reovim_base::errors::E_SHELLEMPTY);
        -1
    } else {
        crate::upcalls_features::reovim_upcall_feat_tag_freematch();
        os_call_shell(cmd, flags, extra)
    };
    crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_nr(VV_SHELL_ERROR, i64::from(code));
    if reovim_base::editor_globals::do_profiling() == PROF_YES {
        crate::upcalls_features::reovim_upcall_feat_prof_child_exit(time);
    }
    code
}
fn replace_nuls(text: &mut [u8]) {
    for byte in text {
        if *byte == 0 {
            *byte = 1;
        }
    }
}

/// What is in the file `path`, a NUL as 0x01. The file is removed.
fn read_temp(path: &CStr) -> Option<Vec<u8>> {
    let result = with_path_from_bytes(path.to_bytes(), read_temp_from_path);
    let mut data = match result {
        Some(Ok(data)) => data,
        Some(Err(ReadTempError::Read)) => {
            message::semsg_fmt(
                reovim_base::errors::E_CANT_READ_FILE_STR,
                &[message::FormatArg::Str(path)],
            );
            return None;
        }
        Some(Err(ReadTempError::Open)) | None => {
            message::semsg_fmt(
                reovim_base::errors::E_CANNOT_READ_FROM_STR_2,
                &[message::FormatArg::Str(path)],
            );
            return None;
        }
    };
    replace_nuls(&mut data);
    Some(data)
}
/// `get_cmd_output()`: what the shell writes for `cmd`. `None`, and the user knows why, when it did not
/// run.
pub fn command_output(cmd: &CStr, flags: i32) -> Option<Vec<u8>> {
    if check_secure() {
        return None;
    }
    let Some(temp) = crate::filesystem::tempdir::next_name() else {
        message::emsg_cstr(reovim_base::errors::E_NOTMP);
        return None;
    };
    let command = reovim_filter_command(cmd, None, Some(&temp), false);
    reovim_base::editor_globals::set_no_check_timestamps(
        reovim_base::editor_globals::no_check_timestamps() + 1,
    );
    reovim_call_shell(
        Some(&command),
        SHELL_OPT_DO_OUT | SHELL_OPT_EXPAND | flags,
        None,
    );
    reovim_base::editor_globals::set_no_check_timestamps(
        reovim_base::editor_globals::no_check_timestamps() - 1,
    );
    read_temp(&temp)
}

pub use self::reovim_call_shell as entry_call_shell;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_shell_io_disables_extern_mode_on_hide_or_expand() {
        for flag in [
            SHELL_OPT_HIDE_MESS,
            SHELL_OPT_EXPAND,
            SHELL_OPT_HIDE_MESS | SHELL_OPT_READ | SHELL_OPT_WRITE,
        ] {
            assert_eq!(
                plan_shell_io(flag),
                ShellIoPlan {
                    enter_extern_mode: false,
                    read_input: false,
                    capture_output: false,
                    forward_output: false,
                }
            );
        }
    }

    #[test]
    fn plan_shell_io_routes_read_write_and_do_out_modes() {
        assert_eq!(
            plan_shell_io(0),
            ShellIoPlan {
                enter_extern_mode: true,
                read_input: false,
                capture_output: false,
                forward_output: true,
            }
        );
        assert_eq!(
            plan_shell_io(SHELL_OPT_WRITE | SHELL_OPT_READ),
            ShellIoPlan {
                enter_extern_mode: true,
                read_input: true,
                capture_output: true,
                forward_output: false,
            }
        );
        assert_eq!(
            plan_shell_io(SHELL_OPT_DO_OUT),
            ShellIoPlan {
                enter_extern_mode: true,
                read_input: false,
                capture_output: false,
                forward_output: false,
            }
        );
    }

    #[test]
    fn should_report_shell_error_requires_nonzero_unsilenced_exit() {
        assert!(should_report_shell_error(0, 1, 0));
        assert!(!should_report_shell_error(0, 0, 0));
        assert!(!should_report_shell_error(1, 1, 0));
        assert!(!should_report_shell_error(0, 1, SHELL_OPT_SILENT));
    }

    #[test]
    fn a_nul_in_the_output_of_a_command_becomes_0x01() {
        let mut text = *b"a\0b\0c";
        replace_nuls(&mut text);
        assert_eq!(text, *b"a\x01b\x01c");
    }

    #[test]
    fn plan_shell_io_write_only_still_forwards_output() {
        assert_eq!(
            plan_shell_io(SHELL_OPT_WRITE),
            ShellIoPlan {
                enter_extern_mode: true,
                read_input: true,
                capture_output: false,
                forward_output: true,
            }
        );
    }

    #[test]
    fn read_temp_from_path_reads_and_removes_file_or_reports_open_error() {
        let missing = std::env::temp_dir().join("reovim_f64_missing_temp_file_xyz");
        assert_eq!(read_temp_from_path(&missing), Err(ReadTempError::Open));

        let path =
            std::env::temp_dir().join(format!("reovim_f64_read_temp_{}.tmp", std::process::id()));
        std::fs::write(&path, b"hello\0world").unwrap();
        let bytes = read_temp_from_path(&path).unwrap();
        assert_eq!(bytes, b"hello\0world");
        assert!(!path.exists());
    }
}
