//! Shell command orchestration, v:shell_error and redirected output.
#![allow(dead_code)]
use super::{
    argv::reovim_shell_build_argv,
    io::{reovim_read_input, reovim_write_output},
    process::{OutputMode, run_system},
};
use crate::{
    allocation::{xfree, xmalloc},
    decoration::NativeVec,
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
pub(super) fn free(p: *mut u8) {
    // SAFETY: `p` is null or an `xmalloc`-owned shell string buffer.
    unsafe {
        xfree(p.cast());
    }
}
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

fn sanitize_cmd_output_nul(buf: &mut [u8], len: usize) {
    for b in &mut buf[..len] {
        if *b == 0 {
            *b = 1;
        }
    }
    buf[len] = 0;
}

pub unsafe extern "C" fn reovim_os_call_shell(cmd: *mut u8, flags: i32, extra: *mut u8) -> i32 {
    // SAFETY: Global editor state and optional C strings `cmd`/`extra` satisfy Neovim's shell call contract.
    unsafe {
        let previous = *crate::startup::globals_retired::State
            .get()
            .cast_const()
            .cast::<i32>();
        let mut input = NativeVec::<u8> {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        let plan = plan_shell_io(flags);
        reovim_signal_reject_deadly();
        if plan.enter_extern_mode {
            *crate::startup::globals_retired::State.get().cast::<i32>() = MODE_EXTERNCMD;
            if plan.read_input {
                reovim_read_input(&mut input);
            }
        }
        let output_mode = if plan.capture_output {
            OutputMode::Collect
        } else if plan.forward_output {
            OutputMode::Forward
        } else {
            OutputMode::Ignore
        };
        let input_slice = if input.items.is_null() || input.size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(input.items, input.size)
        };
        let emsg_silent = *crate::startup::globals_retired::emsg_silent
            .get()
            .cast_const()
            .cast::<i32>();
        let (code, mut output) = run_system(
            reovim_shell_build_argv(cmd, extra),
            input_slice,
            output_mode,
            emsg_silent != 0,
        );
        free(input.items);
        if !output.is_empty() {
            reovim_write_output(&mut output, true);
        }
        let silent_after = *crate::startup::globals_retired::emsg_silent
            .get()
            .cast_const()
            .cast::<i32>();
        if should_report_shell_error(silent_after, code, flags) {
            message::reovim_msg_ext_set_kind(c"shell_ret".as_ptr().cast());
            if !crate::upcalls_l6_ui::reovim_upcall_l6u_has(UI_MESSAGES) {
                message::reovim_msg_putchar(10);
            }
            message::reovim_msg_puts(reovim_text_gettext(c"shell returned ".as_ptr().cast()));
            message::reovim_msg_outnum(code);
        }
        *crate::startup::globals_retired::State.get().cast::<i32>() = previous;
        reovim_signal_accept_deadly();
        code
    }
}

pub unsafe extern "C" fn reovim_call_shell(cmd: *mut u8, flags: i32, extra: *mut u8) -> i32 {
    // SAFETY: `p_sh`/`p_verbose` are initialized editor globals and `cmd`/`extra` are null or NUL-terminated.
    unsafe {
        let p_sh = *crate::startup::globals_retired::p_sh
            .get()
            .cast_const()
            .cast::<*mut u8>();
        if *crate::startup::globals_retired::p_verbose
            .get()
            .cast_const()
            .cast::<i64>()
            > 3
        {
            message::reovim_verbose_enter();
            message::smsg_fmt(
                0,
                reovim_text_gettext(c"Executing command: \"%s\"".as_ptr().cast()),
                &[message::FormatArg::Str(if cmd.is_null() {
                    p_sh
                } else {
                    cmd
                })],
            );
            message::reovim_msg_putchar(10);
            message::reovim_verbose_leave();
        }
        let mut time = 0;
        if reovim_base::editor_globals::do_profiling() == PROF_YES {
            crate::upcalls_features::reovim_upcall_feat_prof_child_enter(&raw mut time);
        }
        let code = if *p_sh == 0 {
            message::emsg(reovim_text_gettext(
                (&raw const crate::startup::globals_retired::e_shellempty).cast(),
            ));
            -1
        } else {
            crate::upcalls_features::reovim_upcall_feat_tag_freematch();
            reovim_os_call_shell(cmd, flags, extra)
        };
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_nr(VV_SHELL_ERROR, i64::from(code));
        if reovim_base::editor_globals::do_profiling() == PROF_YES {
            crate::upcalls_features::reovim_upcall_feat_prof_child_exit(&raw mut time);
        }
        code
    }
}
fn read_temp(path: &CStr, ret_len: Option<&mut usize>) -> *mut u8 {
    let result = with_path_from_bytes(path.to_bytes(), read_temp_from_path);
    // SAFETY: `path` is a valid NUL-terminated path and static error format strings are valid.
    unsafe {
        let mut data = match result {
            Some(Ok(data)) => data,
            Some(Err(ReadTempError::Read)) => {
                message::semsg_fmt(
                    reovim_text_gettext(
                        (&raw const crate::startup::globals_retired::e_cant_read_file_str).cast(),
                    ),
                    &[message::FormatArg::Str(path.as_ptr().cast())],
                );
                return ptr::null_mut();
            }
            Some(Err(ReadTempError::Open)) | None => {
                message::semsg_fmt(
                    reovim_text_gettext(
                        (&raw const crate::startup::globals_retired::e_cannot_read_from_str_2)
                            .cast(),
                    ),
                    &[message::FormatArg::Str(path.as_ptr().cast())],
                );
                return ptr::null_mut();
            }
        };
        let len = data.len();
        data.push(0);
        match ret_len {
            None => sanitize_cmd_output_nul(&mut data, len),
            Some(out_len) => *out_len = len,
        }
        let out = xmalloc(len + 1).cast::<u8>();
        ptr::copy_nonoverlapping(data.as_ptr(), out, len + 1);
        out
    }
}
pub unsafe extern "C" fn reovim_get_cmd_output(
    cmd: *mut u8,
    input: *mut u8,
    flags: i32,
    ret_len: *mut usize,
) -> *mut u8 {
    // SAFETY: Caller passes valid NUL-terminated `cmd`, optional `input`, and null or writable `ret_len`.
    unsafe {
        if check_secure() {
            return ptr::null_mut();
        }
        let temp = vim_tempname();
        if temp.is_null() {
            message::emsg(reovim_text_gettext(
                (&raw const crate::startup::globals_retired::e_notmp).cast(),
            ));
            return ptr::null_mut();
        }
        let command = reovim_filter_command(cmd, input, temp, false);
        reovim_base::editor_globals::set_no_check_timestamps(
            reovim_base::editor_globals::no_check_timestamps() + 1,
        );
        reovim_call_shell(
            command,
            SHELL_OPT_DO_OUT | SHELL_OPT_EXPAND | flags,
            ptr::null_mut(),
        );
        reovim_base::editor_globals::set_no_check_timestamps(
            reovim_base::editor_globals::no_check_timestamps() - 1,
        );
        free(command);
        let output = read_temp(CStr::from_ptr(temp.cast()), ret_len.as_mut());
        free(temp);
        output
    }
}

pub use self::{
    reovim_call_shell as entry_call_shell, reovim_get_cmd_output as entry_get_cmd_output,
    reovim_os_call_shell as entry_os_call_shell,
};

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
    fn sanitize_cmd_output_nul_replaces_embedded_nuls_and_terminates() {
        let mut buf = [b'a', 0, b'b', 0, b'c', 0xff];
        sanitize_cmd_output_nul(&mut buf, 5);
        assert_eq!(buf, [b'a', 1, b'b', 1, b'c', 0]);

        let mut empty = [0xff];
        sanitize_cmd_output_nul(&mut empty, 0);
        assert_eq!(empty, [0]);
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
